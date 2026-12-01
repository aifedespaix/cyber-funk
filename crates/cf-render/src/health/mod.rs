//! Le voyant de santé de l'application : images/s, audio, MIDI, watchdog, sauvegarde continue, verrou final et
//! enregistrement des entrées, agrégés en vert / orange / rouge (logique pure : [`logic`]).
//!
//! ```text
//! Update (4 fois par seconde)  collect : DiagnosticsSnapshot, AudioStatus, ControlsStatus, DebugLog (gels),
//!                                       AutosaveStatus, FinalLock, RecordStatus ─▶ HealthInputs
//!                              assess ─▶ HealthTracker (hystérésis 2 s, rouge immédiat) ─▶ Res<HealthStatus>
//!                              changement de couleur ─▶ journal `health` (couleur, précédente, causes)
//! ```
//!
//! Lu par la barre d'onglets de l'opérateur (à côté de « Image mesurée ») ; sans opérateur, le journal le garde.

pub mod logic;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cf_debuglog::Level;
use serde_json::json;

pub use logic::{Cause, Health, HealthInputs, HealthTracker, Light, assess};

use crate::audio::{AudioFeatures, AudioStatus};
use crate::controls::{ControlsStatus, MidiEnabled};
use crate::debuglog::DebugLog;
use crate::diagnostics::DiagnosticsSnapshot;
use crate::postfx::FinalLock;
use crate::run::RunPhase;
use crate::show::{AutosaveStatus, RecordStatus};

/// Pas d'évaluation (s).
const EVERY_S: f64 = 0.25;
/// Aucune évaluation avant ce temps (s) : les instantanés (audio, contrôles) se remplissent à leur propre cadence
/// après les premières images ; les lire vides donnerait une fausse alarme au lancement.
const WARMUP_S: f64 = 1.0;
/// Fenêtre (en évaluations) des compteurs « récents » : 10 s.
const WINDOW: usize = 40;

/// Le voyant affiché, écrit par le seul système de santé.
#[derive(Resource, Debug, Clone, Default)]
pub struct HealthStatus(pub Health);

/// Branche le voyant. Sans les sources (tests, auto-test), il signale ce qui manque sans rougir.
#[derive(Debug, Default)]
pub struct HealthPlugin;

impl Plugin for HealthPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HealthStatus>().add_systems(Update, watch_health);
    }
}

/// Compteurs cumulés relevés à chaque évaluation, pour en tirer les hausses des 10 dernières secondes.
#[derive(Debug, Clone, Copy, Default)]
struct Counters {
    underruns: u64,
    device_errors: u64,
    record_skipped: u64,
}

/// Mémoire du système entre deux évaluations.
#[derive(Debug, Default)]
struct Memory {
    tracker: HealthTracker,
    last_eval: f64,
    ring: Vec<Counters>,
    cursor: usize,
    stalls: u64,
    last_stall_at: Option<f64>,
    max_midi: usize,
}

impl Memory {
    /// Hausse d'un compteur depuis la plus vieille mesure de la fenêtre.
    fn recent(&mut self, now: Counters) -> Counters {
        if self.ring.len() < WINDOW {
            self.ring.push(now);
            let oldest = self.ring[0];
            return delta(now, oldest);
        }
        let oldest = self.ring[self.cursor];
        self.ring[self.cursor] = now;
        self.cursor = (self.cursor + 1) % WINDOW;
        delta(now, oldest)
    }
}

fn delta(now: Counters, then: Counters) -> Counters {
    Counters {
        underruns: now.underruns.saturating_sub(then.underruns),
        device_errors: now.device_errors.saturating_sub(then.device_errors),
        record_skipped: now.record_skipped.saturating_sub(then.record_skipped),
    }
}

/// Les sources du voyant (toutes facultatives).
#[derive(SystemParam)]
struct Sources<'w> {
    diagnostics: Option<Res<'w, DiagnosticsSnapshot>>,
    audio: Option<Res<'w, AudioStatus>>,
    features: Option<Res<'w, AudioFeatures>>,
    controls: Option<Res<'w, ControlsStatus>>,
    midi_enabled: Option<Res<'w, MidiEnabled>>,
    log: Option<Res<'w, DebugLog>>,
    autosave: Option<Res<'w, AutosaveStatus>>,
    lock: Option<Res<'w, FinalLock>>,
    record: Option<Res<'w, RecordStatus>>,
    run_phase: Option<Res<'w, RunPhase>>,
}

impl Sources<'_> {
    fn inputs(&self, now: f64, memory: &mut Memory) -> HealthInputs {
        let player = self.audio.as_deref().and_then(|a| a.demo.as_ref());
        let record = self.record.as_deref().map(RecordStatus::snapshot);
        let recent = memory.recent(Counters {
            underruns: player.map_or(0, |p| p.underruns),
            device_errors: player.map_or(0, |p| p.device_errors),
            record_skipped: record.map_or(0, |r| r.blocks_skipped),
        });
        if let Some(log) = self.log.as_deref() {
            let stalls = log.0.stalls();
            if stalls > memory.stalls {
                memory.stalls = stalls;
                memory.last_stall_at = Some(now);
            }
        }
        let show_running = self.run_phase.as_deref().is_none_or(RunPhase::settled);
        HealthInputs {
            frames: self
                .diagnostics
                .as_deref()
                .filter(|d| d.frame_samples > 0)
                .map(|d| logic::FrameInputs {
                    fps: d.fps,
                    p99_ms: d.frame_p99_ms,
                }),
            audio: self.audio.as_deref().map(|a| logic::AudioInputs {
                analysis_running: a.analysis_running,
                capture_lost: matches!(a.capture, Some(crate::audio::CaptureState::Waiting { .. })),
                live: self.features.as_deref().is_some_and(|f| f.live),
                show_running,
                recent_underruns: recent.underruns,
                recent_device_errors: recent.device_errors,
            }),
            midi: self.controls.as_deref().map(|c| {
                let connected = c.ports.connected.len();
                memory.max_midi = memory.max_midi.max(connected);
                logic::MidiInputs {
                    wanted: c.midi_requested && self.midi_enabled.as_deref().is_none_or(|m| m.0),
                    running: c.midi_running,
                    connected,
                    max_connected: memory.max_midi,
                }
            }),
            last_stall_s: memory.last_stall_at.map(|at| now - at),
            autosave: self.autosave.as_deref().map(|a| logic::AutosaveInputs {
                armed: a.armed,
                age_s: a.last_posted_s.map(|at| now - at),
                skipped: a.skipped,
                write_errors: a.write_errors,
            }),
            lock: self.lock.as_deref().map(|l| {
                let status = l.status();
                logic::LockInputs {
                    measuring: status.measuring,
                    engaged: status.level > 0.0,
                    blind: status.blind,
                }
            }),
            record: record.map(|r| logic::RecordInputs {
                recent_skipped: recent.record_skipped,
                skipped: r.blocks_skipped,
                write_errors: r.write_errors,
                stopped: r.stopped,
            }),
        }
    }
}

fn watch_health(time: Res<Time<Real>>, sources: Sources, mut status: ResMut<HealthStatus>, mut memory: Local<Memory>) {
    let now = time.elapsed_secs_f64();
    if now < WARMUP_S || (now - memory.last_eval < EVERY_S && memory.last_eval > 0.0) {
        return;
    }
    memory.last_eval = now;
    let inputs = sources.inputs(now, &mut memory);
    let changed = memory.tracker.update(now, assess(&inputs));
    let shown = memory.tracker.shown();
    if status.0 != *shown {
        status.0.clone_from(shown);
    }
    let Some(previous) = changed else { return };
    let causes: Vec<String> = shown
        .causes
        .iter()
        .filter(|c| c.light != Light::Green)
        .map(|c| format!("{} : {}", c.domain, c.text))
        .collect();
    let level = match shown.light {
        Light::Green => Level::Info,
        Light::Orange => Level::Warn,
        Light::Red => Level::Error,
    };
    let label = causes.first().map_or_else(|| "tout va bien".to_owned(), Clone::clone);
    if let Some(log) = sources.log.as_deref() {
        log.0.point(
            level,
            "health",
            Some(shown.light.name()),
            Some(&label),
            json!({ "light": shown.light.name(), "previous": previous.name(), "causes": causes }),
        );
    }
}

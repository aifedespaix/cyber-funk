//! Le verrou final, côté monde principal : la mesure de l'image arrive, le plafond décide, la passe l'applique.
//!
//! ```text
//! rendu de l'image N : … tonemapping → grain → cf_flash_ceiling (pente bornée) → cf_flash_measure (grille 16×9)
//!                                                                                   ↓ copie + lecture asynchrone
//! image N + k (k ≈ 2 à 4) : CeilingInbox → FlashCeiling::observe → update → uniformes de l'image N + k, budget
//! ```
//!
//! La mesure porte sur **la sortie** de la passe de plafonnement : ce que voit le public (boucle fermée). La logique
//! et la preuve (retard de la lecture compris) sont dans [`cf_show::limiter::ceiling`] ; ici, l'aller-retour avec le
//! monde de rendu ([`super::ceiling_node`]) et le journal :
//!
//! - `flash.measured` : une ligne par seconde qui a compté au moins un flash mesuré (flashs, transitions, pic de
//!   variation, part de l'écran, rouge, action prise, retard de la mesure en images) ;
//! - `flash.ducked` : début (`phase: start`, motif, transitions) et fin (`phase: end`, durée) du plafonnement ;
//! - `flash.summary` : le bilan cumulé depuis le lancement (part du temps plafonné, flashs/s hors drop et en drop),
//!   chaque minute et à la fermeture : le verrou doit rester un filet (cible : < 5 % du temps, ≤ 1 flash/s hors drop).
//!
//! Hors du verrou : la surcouche 2D (titres), posée après le post-process par l'`OverlayCompositor`, dont les entrées
//! et sorties sont des fondus d'au moins `MIN_FADE`.

use std::sync::{Arc, Mutex, PoisonError};

use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use cf_debuglog::Level;
use cf_show::limiter::ceiling::RED_SLEW_RATIO;
use cf_show::limiter::{CeilingPolicy, DuckEvent, FlashCeiling, FlashTally, LumaFrame, MeasuredReport, TallySummary};
use serde_json::json;

use super::CurrentShowFx;
use crate::debuglog::DebugLog;
use crate::{Compositor, FlashBudget};

/// Période (s) du bilan `flash.summary` : une ligne par minute, cumulée depuis le lancement (une répétition coupée net
/// garde son dernier bilan).
const SUMMARY_PERIOD_S: f64 = 60.0;

/// Lectures en attente au plus (le monde de rendu en livre une par image ; la boîte est vidée à chaque image).
const INBOX: usize = 4;

/// La boîte aux lettres entre le monde de rendu (qui y dépose les grilles lues) et le monde principal (qui les vide à
/// chaque image). Taille fixe, aucun tas : un `Mutex` hors du fil audio, tenu le temps d'une copie de 1 Ko.
#[derive(Debug)]
pub struct CeilingInbox {
    queue: Mutex<Inbox>,
}

#[derive(Debug)]
struct Inbox {
    frames: [LumaFrame; INBOX],
    len: usize,
    dropped: u64,
}

impl Default for CeilingInbox {
    fn default() -> Self {
        Self {
            queue: Mutex::new(Inbox {
                frames: [LumaFrame::uniform(0, 0.0, 0.0, 0.0); INBOX],
                len: 0,
                dropped: 0,
            }),
        }
    }
}

impl CeilingInbox {
    /// Dépose une grille lue (monde de rendu, ou test). Pleine, la plus ancienne est perdue : la plus récente compte.
    pub fn push(&self, frame: &LumaFrame) {
        let mut q = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        if q.len == INBOX {
            q.frames.copy_within(1.., 0);
            q.len -= 1;
            q.dropped += 1;
        }
        let len = q.len;
        q.frames[len] = *frame;
        q.len += 1;
    }

    /// Vide la boîte dans `f`, dans l'ordre de dépôt.
    fn drain(&self, mut f: impl FnMut(&LumaFrame)) {
        let mut q = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        let len = q.len;
        q.frames[..len].iter().for_each(&mut f);
        q.len = 0;
    }
}

/// Uniformes de la passe de plafonnement, portés par la caméra du compositeur.
#[derive(Component, ExtractComponent, ShaderType, Debug, Clone, Copy, PartialEq)]
#[extract_app(RenderApp)]
pub struct CeilingUniforms {
    /// Variation de luminance relative permise à un pixel dans cette image (`R · dt`) ; 0 : image tenue.
    pub max_step: f32,
    /// 1 : plafonné ; 0 : l'image passe telle quelle (l'historique suit quand même).
    pub enabled: f32,
    /// Rapport de pente de la grandeur rouge (`RED_SLEW_RATIO`).
    pub red_ratio: f32,
    /// Texture d'historique lue cette image (0 ou 1) ; l'autre est écrite.
    pub parity: u32,
}

impl Default for CeilingUniforms {
    fn default() -> Self {
        Self {
            max_step: 0.0,
            enabled: 0.0,
            red_ratio: RED_SLEW_RATIO,
            parity: 0,
        }
    }
}

/// Le tampon de l'image, porté par la caméra du compositeur et extrait avec elle : la lecture GPU le renvoie avec sa
/// grille, pour que le plafond sache **quelle** image il a mesurée (`k = image courante − frame`).
#[derive(Component, ExtractComponent, Debug, Clone, Copy, Default, PartialEq)]
#[extract_app(RenderApp)]
pub struct CeilingStamp {
    /// Numéro de l'image (compteur du verrou final).
    pub frame: u64,
    /// Instant (s, horloge réelle).
    pub t: f64,
}

/// Ce que l'opérateur voit du verrou final (voyant « image mesurée »).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeasuredStatus {
    /// Des mesures arrivent (faux sans carte graphique, ou avant la première lecture).
    pub measuring: bool,
    /// Flashs mesurés sur la dernière seconde glissante.
    pub flashes: u8,
    /// Part de l'écran qui a flashé (0..1).
    pub share: f32,
    /// Niveau du plafond, 0 (libre) → 1.
    pub level: f32,
    /// Mesure en retard (plafond engagé par prudence).
    pub blind: bool,
    /// Retard de la dernière mesure, en images.
    pub lag_frames: u64,
}

/// Le verrou final : logique, boîte aux lettres et état pour l'opérateur. Écrit par le seul système du verrou.
#[derive(Resource, Debug)]
pub struct FinalLock {
    logic: FlashCeiling,
    inbox: Arc<CeilingInbox>,
    frame: u64,
    status: MeasuredStatus,
    last_report: Option<MeasuredReport>,
    tally: FlashTally,
    next_summary_s: Option<f64>,
    /// Les grilles relevées à cette image (outils de calibration : la répétition filmée les écrit sur disque).
    observed: [LumaFrame; INBOX],
    observed_len: usize,
}

impl Default for FinalLock {
    fn default() -> Self {
        Self {
            logic: FlashCeiling::default(),
            inbox: Arc::default(),
            frame: 0,
            status: MeasuredStatus::default(),
            last_report: None,
            tally: FlashTally::default(),
            next_summary_s: None,
            observed: [LumaFrame::uniform(0, 0.0, 0.0, 0.0); INBOX],
            observed_len: 0,
        }
    }
}

impl FinalLock {
    /// La boîte aux lettres (le monde de rendu y dépose les grilles ; un test peut y injecter des luminances).
    #[must_use]
    pub fn inbox(&self) -> &Arc<CeilingInbox> {
        &self.inbox
    }

    /// L'état pour l'opérateur.
    #[must_use]
    pub const fn status(&self) -> &MeasuredStatus {
        &self.status
    }

    /// Le dernier bilan `flash.measured`.
    #[must_use]
    pub const fn last_report(&self) -> Option<&MeasuredReport> {
        self.last_report.as_ref()
    }

    /// Les grilles mesurées relevées à la dernière image, dans l'ordre (souvent une, parfois zéro ou plusieurs).
    #[must_use]
    pub fn observed(&self) -> &[LumaFrame] {
        &self.observed[..self.observed_len]
    }

    /// Le bilan cumulé (`flash.summary`).
    #[must_use]
    pub fn summary(&self) -> TallySummary {
        self.tally.summary()
    }

    /// Image courante du verrou (celle dont les uniformes viennent d'être posés).
    #[must_use]
    pub const fn frame(&self) -> u64 {
        self.frame
    }
}

/// `CfSet::Present`, avant `FlashServe` : relève les mesures, décide, pose les uniformes de l'image et retient le
/// budget pendant le plafonnement. Horloge réelle (comme le budget).
pub(super) fn update_final_lock(
    time: Option<Res<Time<Real>>>,
    show: Option<Res<CurrentShowFx>>,
    mut lock: ResMut<FinalLock>,
    budget: Option<ResMut<FlashBudget>>,
    log: Option<Res<DebugLog>>,
    mut compositors: Query<(&mut CeilingUniforms, &mut CeilingStamp), With<Compositor>>,
) {
    let Some(time) = time else { return };
    let now = time.elapsed_secs_f64();
    let lock = &mut *lock;
    lock.frame += 1;
    let frame = lock.frame;
    let logic = &mut lock.logic;
    let (observed, observed_len) = (&mut lock.observed, &mut lock.observed_len);
    *observed_len = 0;
    lock.inbox.drain(|f| {
        logic.observe(f);
        if let Some(slot) = observed.get_mut(*observed_len) {
            *slot = *f;
            *observed_len += 1;
        }
    });
    let show = show.as_deref().map(|s| s.0);
    if show.is_some_and(|s| s.drop.is_some()) {
        lock.tally.drop_hit(now);
    }
    let policy = CeilingPolicy {
        flashes: show.is_some_and(|s| s.flashes),
        breathing: show.is_none_or(|s| s.breathing),
    };
    let out = lock.logic.update(frame, now, policy);
    if let Some(mut budget) = budget {
        budget.set_ceiling_hold(out.hold_starts);
    }
    let dt = time.delta_secs().min(cf_show::limiter::MAX_STEP);
    for (mut uniforms, mut stamp) in &mut compositors {
        *uniforms = CeilingUniforms {
            max_step: out.slew_per_s.map_or(0.0, |r| r * dt),
            enabled: if out.slew_per_s.is_some() { 1.0 } else { 0.0 },
            red_ratio: RED_SLEW_RATIO,
            parity: (frame & 1) as u32,
        };
        *stamp = CeilingStamp { frame, t: now };
    }
    let reading = lock.logic.meter().reading();
    lock.status = MeasuredStatus {
        measuring: lock.logic.meter().last_frame().is_some() && !out.blind,
        flashes: reading.flashes,
        share: reading.share,
        level: out.level,
        blind: out.blind,
        lag_frames: out.lag_frames,
    };
    lock.tally.frame(now, f64::from(time.delta_secs()), out.level > 0.0);
    if let Some(report) = out.report {
        lock.last_report = Some(report);
        lock.tally.report(now, &report);
    }
    let summary_due = *lock.next_summary_s.get_or_insert(now + SUMMARY_PERIOD_S) <= now;
    if summary_due {
        lock.next_summary_s = Some(now + SUMMARY_PERIOD_S);
    }
    let Some(log) = log.as_deref() else { return };
    if summary_due {
        log_summary(log, &lock.tally.summary(), false);
    }
    if let Some(report) = out.report {
        log.0
            .point(Level::Info, "flash.measured", None, Some(action(&report)), {
                let mut data = measured_data(&report);
                data["lag_frames"] = json!(out.lag_frames);
                data
            });
    }
    match out.event {
        Some(DuckEvent::Start {
            at_s,
            reason,
            transitions,
        }) => log.0.point(
            Level::Warn,
            "flash.ducked",
            None,
            Some("plafonnement de l'image"),
            json!({ "phase": "start", "at_s": at_s, "reason": reason.name(), "transitions": transitions }),
        ),
        Some(DuckEvent::End { at_s, duration_s }) => log.0.point(
            Level::Info,
            "flash.ducked",
            None,
            Some("image libre"),
            json!({ "phase": "end", "at_s": at_s, "duration_s": duration_s }),
        ),
        None => {}
    }
}

/// `Last` : à la fermeture, le bilan final.
pub(super) fn final_lock_summary(lock: Res<FinalLock>, log: Option<Res<DebugLog>>, mut exits: MessageReader<AppExit>) {
    if exits.read().count() == 0 {
        return;
    }
    if let Some(log) = log.as_deref() {
        log_summary(log, &lock.tally.summary(), true);
    }
}

fn log_summary(log: &DebugLog, s: &TallySummary, last: bool) {
    let level = if s.ducked_share > DUCKED_TARGET || s.calm_flashes_per_s > CALM_TARGET {
        Level::Warn
    } else {
        Level::Info
    };
    log.0.point(
        level,
        "flash.summary",
        None,
        Some(if last {
            "bilan final du verrou"
        } else {
            "bilan du verrou"
        }),
        summary_data(s, last),
    );
}

/// Part du temps plafonné au-delà de laquelle le bilan avertit : le verrou travaille au lieu de veiller.
const DUCKED_TARGET: f64 = 0.05;
/// Flashs mesurés par seconde hors drop au-delà desquels le bilan avertit.
const CALM_TARGET: f64 = 1.0;

/// Les données de la ligne `flash.summary`.
#[must_use]
pub fn summary_data(s: &TallySummary, last: bool) -> serde_json::Value {
    json!({
        "elapsed_s": round2(s.elapsed_s),
        "ducked_pct": round2(s.ducked_share * 100.0),
        "calm_flashes_per_s": round2(s.calm_flashes_per_s),
        "drop_flashes_per_s": round2(s.drop_flashes_per_s),
        "drop_s": round2(s.drop_s),
        "calm_peak": s.calm_peak,
        "drop_peak": s.drop_peak,
        "calm_seconds_over_one": s.calm_seconds_over_one,
        "final": last,
    })
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Pose les composants du verrou sur le compositeur (une fois).
pub(super) fn equip_final_lock(
    mut commands: Commands,
    compositors: Query<Entity, (With<Compositor>, Without<CeilingUniforms>)>,
) {
    for entity in &compositors {
        commands
            .entity(entity)
            .insert((CeilingUniforms::default(), CeilingStamp::default()));
    }
}

/// L'action prise pendant la seconde.
fn action(report: &MeasuredReport) -> &'static str {
    if report.ducked { "plafonné" } else { "aucune" }
}

/// Les données de la ligne `flash.measured`.
#[must_use]
pub fn measured_data(report: &MeasuredReport) -> serde_json::Value {
    json!({
        "at_s": report.at_s,
        "flashes": report.flashes,
        "transitions": report.transitions,
        "red": report.red,
        "peak_delta": report.peak_delta,
        "share": report.share,
        "action": if report.ducked { "ducked" } else { "none" },
        "zone": report.cells.zone(),
        "cells": report.cells.rows(),
    })
}

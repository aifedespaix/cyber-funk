//! Une image du spectacle : actions reçues + analyse audio ─▶ `ShowDirector::update` ─▶ `ShowState` et faits.
//!
//! Avec l'enregistreur des entrées ([`super::record`]) : entrées et gestes du monde écrits avant l'image, réponse du
//! guichet de flashs et empreinte de l'état après. Le chef reçoit toujours l'audio **compacté** et l'heure **quantifiée**
//! (même sans enregistreur) : ce qui est enregistré est exactement ce qu'il a vu. En rejeu rendu
//! ([`super::replay_drive`]), les entrées viennent de l'enregistrement au lieu des contrôles et de l'analyse.

use std::time::{SystemTime, UNIX_EPOCH};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cf_show::director::ShowInput;
use cf_show::guard::GuardOutcome;
use cf_show::replay::{Fingerprint, FrameInput, ShowAudio, local_ms};

use super::record::InputRecording;
use super::replay_drive::ReplayDrive;
use super::{CurrentShow, ShowEventMessage, ShowRuntime};
use crate::audio::AudioFeatures;
use crate::controls::ControlAction;
use crate::sim::SimClock;

/// Secondes dans un jour.
const DAY_S: u64 = 86_400;

/// Heure locale en secondes depuis minuit.
fn local_time_s(utc_offset_s: f64) -> f64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    (since_epoch + utc_offset_s).rem_euclid(DAY_S as f64)
}

/// L'enregistreur et le rejeu rendu, s'ils sont installés.
#[derive(SystemParam)]
pub(crate) struct ShowTaps<'w> {
    recording: Option<ResMut<'w, InputRecording>>,
    drive: Option<ResMut<'w, ReplayDrive>>,
}

/// Une image du spectacle : actions reçues + analyse audio ─▶ `ShowState` et faits.
#[allow(
    clippy::too_many_arguments,
    reason = "système Bevy : chaque paramètre est une ressource lue"
)]
pub(crate) fn run_show(
    mut runtime: ResMut<ShowRuntime>,
    mut current: ResMut<CurrentShow>,
    time: Res<Time<Real>>,
    clock: Res<SimClock>,
    features: Res<AudioFeatures>,
    mut received: MessageReader<ControlAction>,
    mut events: MessageWriter<ShowEventMessage>,
    flash: Option<Res<crate::FlashBudget>>,
    mut taps: ShowTaps,
) {
    let runtime = &mut *runtime;
    if let Some(drive) = taps.drive.as_deref_mut() {
        // Rejeu rendu : les contrôles de l'image sont lus et jetés, l'enregistrement fait foi.
        received.clear();
        drive.frame(runtime, &mut current.0);
        for event in runtime.events.drain(..) {
            events.write(ShowEventMessage(event));
        }
        return;
    }
    if runtime.guard.is_disabled() {
        // Chef désactivé après trois paniques : rien ne tourne, rien n'est enregistré (le rejeu s'arrêtera au trou de
        // la panique, qu'il signalera comme écart).
        received.clear();
        return;
    }
    if let Some(flash) = flash.as_deref() {
        runtime.director.link_flashes(flash.gate());
    }
    runtime.actions.clear();
    runtime.actions.extend(received.read().map(|a| a.0.action.clone()));
    let compact = ShowAudio::capture(&features.0);
    let audio = compact.apply_to(&features.0);
    let local = local_ms(local_time_s(runtime.utc_offset_s));
    let dt = time.delta_secs();
    // Horloge de simulation : elle ne compte pas les pauses, le chef ne voit donc pas de saut à la reprise.
    let now = clock.sim_s();
    let segment = runtime.segment.take();
    if let Some(recording) = taps.recording.as_deref_mut() {
        if let Some(segment) = &segment {
            recording.recorder.segment(segment);
        }
        recording.recorder.begin_frame(&FrameInput {
            dt,
            now,
            local_ms: local,
            audio: compact,
            // Aucun détecteur de drop réel dans l'analyse pour l'instant (voir plus bas).
            real_drop: false,
            actions: &runtime.actions,
            tape: runtime.director.tape(),
        });
    }
    let input = ShowInput {
        dt,
        now,
        local_time_s: f64::from(local) / 1000.0,
        audio: &audio,
        // Aucun détecteur de drop réel dans l'analyse pour l'instant : le chef d'orchestre du drop se fie à
        // l'intensité (voir `DropConductor`) et à l'action `ForceDrop`.
        real_drop: false,
        actions: &runtime.actions,
    };
    let ShowRuntime { director, guard, .. } = runtime;
    let outcome = guard.run(|| current.0.clone_from(director.update(&input)));
    match outcome {
        GuardOutcome::Ran | GuardOutcome::Skipped => {}
        GuardOutcome::Panicked { streak } => tracing::error!(streak, "panique du chef du spectacle, image ignorée"),
        GuardOutcome::Disabled => {
            tracing::error!("le chef du spectacle a paniqué trop souvent : désactivé, le dernier état reste affiché");
        }
    }
    runtime.events.clear();
    runtime.events.extend(runtime.director.drain_events());
    if let Some(recording) = taps.recording.as_deref_mut() {
        let fingerprint = Fingerprint::of(runtime.director.state(), &runtime.events);
        recording
            .recorder
            .end_frame(runtime.director.density_gate(), &fingerprint);
    }
    for event in runtime.events.drain(..) {
        events.write(ShowEventMessage(event));
    }
}

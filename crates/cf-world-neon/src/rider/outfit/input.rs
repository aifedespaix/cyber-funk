//! Ce que les tenues lisent de l'analyse et du spectacle, à un seul endroit (comme `hyper/input.rs`) : le rythme passe
//! par `FilteredSignals` (contrat rythmique, `docs/rythme.md`), `AudioFeatures` ne donne que les niveaux et le tempo.

use bevy::ecs::system::SystemParam;
use bevy::prelude::{Res, Time};
use cf_render::audio::FilteredSignals;
use cf_render::{AudioFeatures, CurrentShowFx};

use super::signals::OutfitInput;

/// Les signaux de l'image, lus des ressources (au repos sans analyse).
pub(crate) fn read_input<'a>(
    time: &Time,
    signals: Option<&'a FilteredSignals>,
    features: Option<&AudioFeatures>,
    show: Option<&CurrentShowFx>,
) -> OutfitInput<'a> {
    let f = features.map(|f| f.0);
    OutfitInput {
        dt_s: time.delta_secs(),
        now: time.elapsed_secs_f64(),
        policy: show.map(|s| (s.0.flashes, s.0.breathing)),
        pulse: signals.map_or(0.0, FilteredSignals::kick_pulse),
        kick_ages: signals.map_or([60.0; 4], |s| s.kick_wave.ages()),
        z_transient: f.map_or(0.0, |f| f.z_tr),
        bands: f.map_or([0.0; 3], |f| [f.bass, f.mid, f.high]),
        loud: f.map_or(0.0, |f| f.loud),
        spectrum: signals.map(|s| &s.spectrum),
        beat_phase: signals.map_or(0.0, |s| s.beat_phase),
        bar_phase: signals.map_or(0.0, |s| s.bar_phase),
        beat: signals.map_or(0.0, FilteredSignals::dance_beat),
        bpm: f.and_then(|f| f.bpm).unwrap_or(120.0),
        grid_trust: signals.map_or(0.0, |s| s.grid_trust),
    }
}

/// Les ressources lues par les tenues (absentes : au repos).
#[allow(missing_debug_implementations)] // Paramètre système : des accès à des ressources.
#[derive(SystemParam)]
pub struct Sources<'w> {
    signals: Option<Res<'w, FilteredSignals>>,
    features: Option<Res<'w, AudioFeatures>>,
    show: Option<Res<'w, CurrentShowFx>>,
}

impl Sources<'_> {
    /// Les signaux de l'image.
    #[must_use]
    pub fn read(&self, time: &Time) -> OutfitInput<'_> {
        read_input(
            time,
            self.signals.as_deref(),
            self.features.as_deref(),
            self.show.as_deref(),
        )
    }
}

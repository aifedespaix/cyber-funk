//! Les étapes internes d'une image : fondus, chef d'orchestre du drop, densité visuelle.

use rand_core::Rng;

use super::{Frame, Prepared, ShowState};
use super::{PHRASE_BEATS, PREDROP_MIN_INTENSITY, ShowDirector};
use crate::density::DensityInput;
use crate::drop::DropInput;

impl<R: Rng> ShowDirector<R> {
    /// Fondus de sécurité et de l'opérateur : ils suivent leur consigne à vitesse bornée.
    pub(super) fn step_fades(&mut self, dt: f32) {
        self.blackout.set_target(if self.state.blackout_on { 1.0 } else { 0.0 });
        self.state.blackout = self.blackout.step(dt);
        self.state.master = self.master.step(dt);
        for fade in &mut self.layer_fades {
            fade.step(dt);
        }
    }

    /// Le chef d'orchestre du drop : repère la montée, prépare, frappe.
    pub(super) fn run_conductor(&mut self) {
        let forced = std::mem::take(&mut self.force_drop);
        let input = drop_input(&self.state, &self.frame, &self.prepared, forced);
        self.conductor.update(&mut self.freshness, &input);
        self.state.drop_now = self.conductor.drop_now();
    }

    /// Avance la densité visuelle `Δ`. Le creux d'avant-drop n'est offert que lorsqu'une montée a armé un drop (un plan
    /// est publié) et que la fin de phrase, où tombent les drops, est à portée.
    pub(super) fn run_density(&mut self) {
        let audio = &self.frame.audio;
        let strike_in_beats = self
            .conductor
            .plan()
            .filter(|_| audio.live && audio.intensity >= PREDROP_MIN_INTENSITY)
            .map(|_| PHRASE_BEATS as f32 - (audio.beat % f64::from(PHRASE_BEATS)) as f32);
        let input = DensityInput {
            dt: self.frame.dt,
            now: self.frame.now,
            bpm: audio.bpm,
            section: audio.section,
            intensity: audio.intensity,
            count: audio.count,
            strike_in_beats,
            drop_now: self.state.drop_now,
            flashes: self.state.flashes,
            breathing: self.state.breathing,
        };
        // La réponse du guichet de flashs est enregistrée avec les entrées : le rejeu la rend telle quelle.
        let _stale = self.density.take_gate_answer();
        self.state.density = *self.density.update(&input);
        self.density_gate = self.density.take_gate_answer();
    }
}

/// Les entrées du chef d'orchestre du drop pour l'image en cours.
pub(super) fn drop_input<'a>(state: &'a ShowState, frame: &Frame, prepared: &Prepared, forced: bool) -> DropInput<'a> {
    DropInput {
        dt: frame.dt,
        now: frame.now,
        intensity: frame.audio.intensity,
        real_drop: frame.real_drop,
        forced,
        gates: state.gates(),
        heat: state.heat,
        level: state.level,
        flashes: state.flashes && !state.breathing,
        language: prepared.language,
    }
}

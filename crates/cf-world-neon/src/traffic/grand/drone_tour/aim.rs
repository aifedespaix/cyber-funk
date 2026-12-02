//! Le regard du drone : orientation de la caméra à chaque temps de la visite (fondus entre les regards de l'habitacle),
//! champ de vision et cap.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use bevy::color::LinearRgba;
use bevy::math::{DVec3, Quat, Vec3};
use bevy::prelude::Transform;
use cf_render::SceneColor;
use crate::traffic::event::{EventCtx, PovView, TrafficEvent};
use crate::traffic::events::common::{index, pin, range, smooth};

use super::plan::{Phase, Plan};

impl Plan {
    /// Orientation du regard au temps `phase`, évaluée à `t` (au besoin au-delà de ses bornes, pour les fondus).
    pub(super) fn orientation_of(&self, phase: Phase, t: f32) -> Quat {
        match phase {
            Phase::Approach | Phase::Enter => {
                let h = 0.25;
                let ahead = self.position(t + h) - self.position(t - h);
                let mut f = ahead.normalize_or(Vec3::NEG_Z);
                // Un drone en vol regarde un peu vers le bas.
                f.y = f.y.min(-0.05);
                let moving = look(f);
                if phase == Phase::Enter {
                    // Au fond du passage la vitesse tombe : le regard rejoint celui de l'habitacle au lieu de suivre un reste
                    // de vitesse qui tourne dans tous les sens.
                    let first = look(dir(self.looks[0].0, self.looks[0].1));
                    moving.slerp(first, smooth(0.5, 1.0, self.progress(Phase::Enter, t)))
                } else {
                    // En arrivant, le drone tourne la tête vers la voiture qu'il va contourner.
                    moving.slerp(
                        look(CAR_CENTRE - self.position(t)),
                        smooth(0.55, 1.0, self.progress(Phase::Approach, t)),
                    )
                }
            }
            Phase::Orbit => look(CAR_CENTRE - self.position(t)),
            Phase::Inside => {
                let progress = self.progress(Phase::Inside, t);
                // Quatre regards : chacun tenu un moment, puis un fondu vers le suivant.
                let slot = progress * 3.0;
                let from = (slot.floor() as usize).min(2);
                let local = slot - from as f32;
                let hold = 0.3;
                let ease = smooth(hold, 1.0, local);
                let before = look(dir(self.looks[from].0, self.looks[from].1));
                let after = look(dir(self.looks[from + 1].0, self.looks[from + 1].1));
                before.slerp(after, ease)
            }
            Phase::Exit => {
                let u = self.progress(Phase::Exit, t);
                // Le dernier regard de l'habitacle, puis la voiture qu'on quitte à reculons, regard sur elle (jamais « vers la
                // sortie » : ce serait un demi-tour au milieu de la vitre). Pas de regard déduit de la vitesse, presque nulle
                // au départ de la sortie.
                let last = look(dir(self.looks[3].0, self.looks[3].1));
                let behind = look(CAR_CENTRE - self.position(t));
                last.slerp(behind, smooth(0.1, 0.8, u))
            }
            Phase::Back => {
                let tau = t - self.start(Phase::Back);
                // Le regard reste sur la voiture, avec une petite dérive : un opérateur de drone ne cadre jamais au cordeau.
                let aim = CAR_CENTRE
                    + Vec3::new(
                        ((tau * 0.6) + self.wander[2]).sin() * 0.8,
                        0.5 + (tau * 0.45).sin() * 0.4,
                        0.0,
                    );
                look(aim - self.position(t))
            }
        }
    }

    /// Orientation du drone à `t` : le temps en cours, fondu depuis le précédent pendant `TURN_S`.
    pub(crate) fn orientation(&self, t: f32) -> Quat {
        let t = t.clamp(0.0, self.total());
        let phase = self.phase_at(t);
        let now = self.orientation_of(phase, t);
        let rank = PHASES.iter().position(|&p| p == phase).unwrap_or(0);
        let since = t - self.start(phase);
        if rank > 0 && since < TURN_S {
            // Le temps d'avant est figé dans l'état où il s'est terminé : il ne continue pas d'évoluer sous le fondu.
            let before = self.orientation_of(PHASES[rank - 1], self.start(phase));
            before.slerp(now, smooth(0.0, TURN_S, since))
        } else {
            now
        }
    }

    /// Champ de vision voulu à `t`, degrés : serré en vol, très ouvert dans l'habitacle.
    pub(crate) fn fov(&self, t: f32) -> f32 {
        let phase = self.phase_at(t.clamp(0.0, self.total()));
        let of = |p: Phase| match p {
            Phase::Approach => 76.0,
            Phase::Orbit => 84.0,
            Phase::Enter | Phase::Exit => 96.0,
            Phase::Inside => 106.0,
            Phase::Back => 72.0,
        };
        let rank = PHASES.iter().position(|&p| p == phase).unwrap_or(0);
        let since = t - self.start(phase);
        if rank > 0 && since < 1.2 {
            let before = of(PHASES[rank - 1]);
            before + (of(phase) - before) * smooth(0.0, 1.2, since)
        } else {
            of(phase)
        }
    }

    /// Direction de marche à `t` (unitaire).
    pub(super) fn heading(&self, t: f32) -> Vec3 {
        (self.position(t + 0.15) - self.position(t - 0.15)).normalize_or(Vec3::NEG_Z)
    }
}

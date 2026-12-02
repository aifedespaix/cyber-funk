//! La trajectoire de la visite : le tirage ([`Plan::roll`]), les six temps et la position du drone dans le repère de
//! la voiture. Une fonction du temps, sans simulation.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use bevy::color::LinearRgba;
use bevy::math::{DVec3, Quat, Vec3};
use bevy::prelude::Transform;
use cf_render::SceneColor;
use crate::traffic::event::{EventCtx, PovView, TrafficEvent};
use crate::traffic::events::common::{index, pin, range, smooth};


/// La caméra suit le drone par l'arrière jusqu'à `CHASE_FROM`, puis glisse dedans jusqu'à `CHASE_TO`, s.
pub(super) const CHASE_FROM: f32 = 3.4;
pub(super) const CHASE_TO: f32 = 5.6;
/// Recul de la caméra qui suit le drone, m.
pub(super) const CHASE_BACK_M: f32 = 7.5;
/// Le milieu de la voiture, que le drone regarde.
pub(super) const CAR_CENTRE: Vec3 = Vec3::new(0.0, 0.9, 0.2);
/// Fondu de l'orientation au début de chaque temps, s.
pub(super) const TURN_S: f32 = 0.9;
/// Entre dans l'habitacle : la vitre est à `|x| = WINDOW_X`.
pub(super) const WINDOW_X: f32 = 0.92;
/// Hauteur de la vitre latérale, m.
pub(super) const WINDOW_Y: f32 = 1.12;
/// Le drone ne s'éloigne jamais de la voiture au-delà de cette distance, m (toit des immeubles à 15 m de l'axe).
pub(super) const MAX_REACH_M: f32 = 40.0;

/// Direction du regard pour un lacet et une assiette (la voiture roule vers −z : lacet nul = droit devant).
pub(super) fn dir(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos())
}

/// L'orientation qui regarde dans la direction `forward` (le haut du monde reste en haut).
pub(super) fn look(forward: Vec3) -> Quat {
    let f = forward.normalize_or(Vec3::NEG_Z);
    Transform::IDENTITY.looking_to(f, Vec3::Y).rotation
}

/// Courbe d'Hermite cubique de `p0` à `p1`, tangentes `m0` et `m1` exprimées pour le paramètre entier `0..1`.
pub(super) fn hermite(p0: Vec3, p1: Vec3, m0: Vec3, m1: Vec3, u: f32) -> Vec3 {
    let (u2, u3) = (u * u, u * u * u);
    p0 * (2.0 * u3 - 3.0 * u2 + 1.0) + m0 * (u3 - 2.0 * u2 + u) + p1 * (-2.0 * u3 + 3.0 * u2) + m1 * (u3 - u2)
}

/// Les regards possibles dans l'habitacle : (lacet, assiette) en radians.
pub(super) const LOOKS: [(f32, f32); 6] = [
    (0.0, -0.66),  // tableau de bord et écrans
    (0.0, 0.02),   // pare-brise : la route devant
    (1.48, 0.08),  // vitre côté +x (regard vers −x)
    (-1.48, 0.08), // vitre opposée
    (PI, 0.1),     // lunette arrière
    (2.6, -0.45),  // banquette arrière
];

/// Les temps de la visite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Approach,
    Orbit,
    Enter,
    Inside,
    Exit,
    Back,
}

pub(super) const PHASES: [Phase; 6] = [
    Phase::Approach,
    Phase::Orbit,
    Phase::Enter,
    Phase::Inside,
    Phase::Exit,
    Phase::Back,
];

/// Tout ce que le tirage décide, une fois à la naissance.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    /// Côté d'entrée par la vitre (+1 ou −1 en x) et de sortie.
    pub(super) enter_side: f32,
    pub(super) exit_side: f32,
    /// Sens de l'orbite (+1 ou −1), angle de départ (0 : derrière la voiture, +π/2 : à sa droite) et angle total parcouru,
    /// rad.
    pub(super) spin: f32,
    pub(super) start_angle: f32,
    pub(super) sweep: f32,
    pub(super) radius: f32,
    pub(super) height: f32,
    /// Durées des six temps, s.
    pub(super) durations: [f32; 6],
    /// Regards de l'habitacle : le premier suit l'entrée, les autres sont tirés.
    pub(super) looks: [(f32, f32); 4],
    /// Vue finale : devant la voiture et tournée vers l'arrière (`true`), ou derrière elle (`false`).
    pub(super) reverse_shot: bool,
    /// Côté de la vue finale.
    pub(super) back_side: f32,
    /// Hauteur de la vue finale, m.
    pub(super) back_height: f32,
    /// Phases des dérives, rad.
    pub(super) wander: [f32; 3],
}

impl Plan {
    pub(crate) fn roll(ctx: &mut EventCtx<'_>) -> Self {
        let side = |ctx: &mut EventCtx<'_>| if ctx.rng.coin() { 1.0 } else { -1.0 };
        let enter_side = side(ctx);
        let exit_side = if ctx.rng.unit() < 0.7 { -enter_side } else { enter_side };
        // Le premier regard suit le passage dans la vitre ; les trois suivants sont tirés, jamais deux fois le même d'affilée.
        let mut looks = [(enter_side * 1.45, 0.05); 4];
        let mut last = usize::MAX;
        for slot in looks.iter_mut().skip(1) {
            let mut k = index(ctx.rng, LOOKS.len());
            if k == last {
                k = (k + 1) % LOOKS.len();
            }
            last = k;
            *slot = LOOKS[k];
        }
        // Le dernier regard ne vise pas la vitre de sortie : on la franchit en reculant, regard sur la voiture, et un demi-tour
        // exact au milieu de la vitre n'aurait pas de sens (aucun sens de rotation n'est le bon).
        let (yaw, pitch) = looks[3];
        if -yaw.sin() * pitch.cos() * exit_side > 0.9 {
            looks[3] = LOOKS[1];
        }
        // Le drone arrive de derrière et prend l'orbite du côté d'où il vient, dans le sens où il file déjà (vers l'avant) :
        // sa vitesse d'arrivée prolonge celle de l'orbite, sans demi-tour. Il tourne ensuite jusqu'à la vitre d'entrée,
        // au moins un demi-tour.
        let spin = side(ctx);
        let start_angle = spin * range(ctx.rng, 0.44, 1.3);
        let base = ((enter_side * FRAC_PI_2 - start_angle) * spin).rem_euclid(TAU);
        let sweep = if base < PI { base + TAU } else { base };
        let orbit_s = (sweep / range(ctx.rng, 0.72, 0.95)).clamp(6.0, 11.0);
        Self {
            enter_side,
            exit_side,
            spin,
            start_angle,
            sweep,
            radius: range(ctx.rng, 4.2, 5.2),
            height: range(ctx.rng, 1.9, 2.8),
            durations: [
                range(ctx.rng, 5.8, 6.6),
                orbit_s,
                range(ctx.rng, 2.2, 2.8),
                range(ctx.rng, 7.5, 10.0),
                range(ctx.rng, 2.0, 2.6),
                range(ctx.rng, 9.0, 12.0),
            ],
            looks,
            reverse_shot: ctx.rng.coin(),
            back_side: side(ctx),
            back_height: range(ctx.rng, 2.6, 6.5),
            wander: [
                range(ctx.rng, 0.0, TAU),
                range(ctx.rng, 0.0, TAU),
                range(ctx.rng, 0.0, TAU),
            ],
        }
    }

    /// Durée totale, s.
    pub(crate) fn total(&self) -> f32 {
        self.durations.iter().sum()
    }

    /// Début du temps `phase`, s.
    pub(super) fn start(&self, phase: Phase) -> f32 {
        let rank = PHASES.iter().position(|&p| p == phase).unwrap_or(0);
        self.durations[..rank].iter().sum()
    }

    pub(super) fn duration(&self, phase: Phase) -> f32 {
        self.durations[PHASES.iter().position(|&p| p == phase).unwrap_or(0)]
    }

    /// Le temps en cours à `t`.
    pub(super) fn phase_at(&self, t: f32) -> Phase {
        let mut start = 0.0;
        for (phase, d) in PHASES.iter().zip(self.durations) {
            if t < start + d {
                return *phase;
            }
            start += d;
        }
        Phase::Back
    }

    /// Progression `0..1` dans `phase`, bornée : hors du temps, la valeur du bord (les fondus prolongent le temps d'avant).
    pub(super) fn progress(&self, phase: Phase, t: f32) -> f32 {
        ((t - self.start(phase)) / self.duration(phase)).clamp(0.0, 1.0)
    }

    // --- L'orbite --------------------------------------------------------------------------------------------------------

    /// Angle de l'orbite au départ ; on finit sur le côté (`enter_side × 90°`) après `sweep`.
    pub(super) fn theta0(&self) -> f32 {
        self.start_angle
    }

    pub(super) fn orbit_at(&self, u: f32) -> Vec3 {
        let theta = self.theta0() + self.spin * self.sweep * u;
        let tau = u * self.duration(Phase::Orbit);
        let r = self.radius * (1.0 + 0.1 * (tau * 0.8 + self.wander[0]).sin());
        let y = self.height + 0.8 * (tau * 0.9 + self.wander[1]).sin();
        Vec3::new(CAR_CENTRE.x + r * theta.sin(), y, CAR_CENTRE.z + r * theta.cos())
    }

    /// Vitesse sur l'orbite, m/s (module).
    pub(super) fn orbit_speed(&self) -> f32 {
        self.radius * self.sweep / self.duration(Phase::Orbit)
    }

    /// Tangente unitaire de l'orbite à la part `u`.
    pub(super) fn orbit_tangent(&self, u: f32) -> Vec3 {
        let theta = self.theta0() + self.spin * self.sweep * u;
        (Vec3::new(theta.cos(), 0.0, -theta.sin()) * self.spin).normalize_or_zero()
    }

    // --- L'habitacle -----------------------------------------------------------------------------------------------------

    pub(super) fn window_in(&self) -> Vec3 {
        Vec3::new(self.enter_side * WINDOW_X, WINDOW_Y, 0.05)
    }

    pub(super) fn window_out(&self) -> Vec3 {
        Vec3::new(self.exit_side * WINDOW_X, WINDOW_Y + 0.08, 0.0)
    }

    /// Les trois étapes de la promenade dans l'habitacle.
    pub(super) fn cabin_stops(&self) -> [Vec3; 3] {
        [
            Vec3::new(self.enter_side * 0.3, 1.15, 0.15),
            Vec3::new(0.0, 1.1, -0.35),
            Vec3::new(self.exit_side * 0.3, 1.18, 0.4),
        ]
    }

    pub(super) fn exit_point(&self) -> Vec3 {
        Vec3::new(self.exit_side * 5.5, 2.6, 1.2)
    }

    // --- La vue finale ---------------------------------------------------------------------------------------------------

    pub(super) fn back_goal(&self) -> Vec3 {
        let z = if self.reverse_shot { -24.0 } else { 20.0 };
        Vec3::new(self.back_side * 4.5, self.back_height, z)
    }

    pub(super) fn back_wander(&self, tau: f32, ramp: f32) -> Vec3 {
        Vec3::new(
            (tau * 0.7 + self.wander[0]).sin() * 2.2,
            (tau * 0.5 + self.wander[1]).sin() * 0.9,
            (tau * 0.4 + self.wander[2]).sin() * 3.0,
        ) * ramp
    }

    // --- La position -----------------------------------------------------------------------------------------------------

    /// Position du drone à `t`, dans le repère de la voiture : x à droite, y en haut, z vers l'arrière.
    pub(crate) fn position(&self, t: f32) -> Vec3 {
        let t = t.clamp(0.0, self.total());
        match self.phase_at(t) {
            Phase::Approach => {
                let u = self.progress(Phase::Approach, t);
                let end = self.orbit_at(0.0);
                let start = Vec3::new(end.x + 7.0 * self.spin, end.y + 7.0, 78.0);
                let dur = self.duration(Phase::Approach);
                let m0 = (end - start) * 1.6;
                let m1 = self.orbit_tangent(0.0) * self.orbit_speed() * dur;
                hermite(start, end, m0, m1, u)
            }
            Phase::Orbit => self.orbit_at(self.progress(Phase::Orbit, t)),
            Phase::Enter => {
                let u = self.progress(Phase::Enter, t);
                let dur = self.duration(Phase::Enter);
                let split = 0.6;
                let inward = Vec3::new(-self.enter_side, 0.0, 0.0);
                let [first, ..] = self.cabin_stops();
                if u < split {
                    let d = split * dur;
                    hermite(
                        self.orbit_at(1.0),
                        self.window_in(),
                        self.orbit_tangent(1.0) * self.orbit_speed() * d,
                        inward * 3.2 * d,
                        u / split,
                    )
                } else {
                    let d = (1.0 - split) * dur;
                    hermite(
                        self.window_in(),
                        first,
                        inward * 3.2 * d,
                        inward * 0.3 * d,
                        (u - split) / (1.0 - split),
                    )
                }
            }
            Phase::Inside => {
                let u = self.progress(Phase::Inside, t);
                let stops = self.cabin_stops();
                let tau = u * self.duration(Phase::Inside);
                // Deux étapes, avec un arrêt doux à chacune ; le drone flotte en place.
                let base = if u < 0.5 {
                    stops[0].lerp(stops[1], smooth(0.0, 0.5, u))
                } else {
                    stops[1].lerp(stops[2], smooth(0.5, 1.0, u))
                };
                base + Vec3::new(
                    (tau * 1.3).sin() * 0.02,
                    (tau * 1.7).sin() * 0.025,
                    (tau * 1.1).cos() * 0.03,
                )
            }
            Phase::Exit => {
                let u = self.progress(Phase::Exit, t);
                let dur = self.duration(Phase::Exit);
                let split = 0.45;
                let outward = Vec3::new(self.exit_side, 0.0, 0.0);
                let [.., last] = self.cabin_stops();
                if u < split {
                    let d = split * dur;
                    hermite(last, self.window_out(), outward * 0.5 * d, outward * 3.4 * d, u / split)
                } else {
                    let d = (1.0 - split) * dur;
                    let target = self.exit_point();
                    hermite(
                        self.window_out(),
                        target,
                        outward * 3.4 * d,
                        (target - self.window_out()) * 0.5,
                        (u - split) / (1.0 - split),
                    )
                }
            }
            Phase::Back => {
                let tau = t - self.start(Phase::Back);
                let u = self.progress(Phase::Back, t);
                let ramp = smooth(0.0, 0.25, u);
                let reach = smooth(0.0, 0.45, u);
                let base = self.exit_point().lerp(self.back_goal(), reach);
                // Dans les dernières secondes le drone s'éloigne franchement.
                let away = smooth(0.8, 1.0, u);
                let drift = Vec3::new(0.0, 1.5, if self.reverse_shot { -18.0 } else { 18.0 }) * away;
                let mut p = base + self.back_wander(tau, ramp) + drift;
                p.x = p.x.clamp(-MAX_REACH_M, MAX_REACH_M);
                p
            }
        }
    }
}

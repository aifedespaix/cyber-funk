//! La finition de la caméra (C9, DA §4.1, P2 §2.3) : ce qui passe entre la pose du réalisateur et le rig.
//!
//! ```text
//! pose du réalisateur ─▶ bornes (rotation, focale) ─▶ base ─▶ + tremblement, + coup de focale ─▶ CameraPose
//! ```
//!
//! - **Bornes** ([`motion`]) : vitesse angulaire ≤ 60°/s (panoramique éclair 400°/s pendant 0,25 s au plus),
//!   accélération ≤ 180°/s², ressort critique 1,5 Hz ; focale ≤ 20°/s, `τ = 0,2 s`. Une coupe recale tout d'un coup.
//! - **Un mouvement à la fois** : quand la caméra panoramique, la focale ralentit à 4°/s ; deux mouvements ensemble
//!   seulement dans les deux mesures qui suivent un drop. La translation n'est pas bornée ici : les plans suivent un
//!   sujet qui file à 40 m/s, et le réalisateur borne déjà les sauts de position (`choreo::is_jump`).
//! - **Accents** ([`shake`]) : tremblement par `trauma` et coup de focale `Δfov = 1,5°·k(t)` (≤ 2°), ajoutés après les
//!   bornes : ce sont des accents calés sur le kick (couche « Accents » du contrat rythmique, `docs/rythme.md`), pas des
//!   mouvements. Le coup de FOV des événements de quartier ([`CameraAccents`], ≤ 6°, l'hyperdrive d'EV2), lui, est un
//!   mouvement de focale : il passe par les bornes.
//!
//! Rien ici n'est une variation de luminance : la finition ne touche qu'à la pose.

pub mod motion;
pub mod shake;
#[cfg(test)]
mod tests;

use bevy::math::{Quat, Vec3};
use bevy::prelude::Resource;
use cf_render::CameraPose;

pub use motion::{AngularLimiter, FovLimiter, MotionTuning, RotationStep, rotation_vector};
pub use shake::{ShakeOffset, ShakeTuning, Trauma};

/// Coup de focale des événements de quartier, en degrés (≥ 0 : la focale s'ouvre). Écrit par le monde en
/// `CfSet::Simulate`, lu par la finition en `CfSet::Direct` ; borné à [`ACCENT_FOV_MAX_DEG`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct CameraAccents {
    /// Ouverture demandée (°).
    pub fov_deg: f32,
}

/// Coup de FOV maximal d'un événement de quartier (P1 §1, EV2 : `Δ ≤ 6°`).
pub const ACCENT_FOV_MAX_DEG: f32 = 6.0;
/// Coup de focale du kick par unité de signal (P2 §2.3).
pub const FOV_PUNCH_DEG: f32 = 1.5;
/// Borne du coup de focale du kick (DA §4.1).
pub const FOV_PUNCH_MAX_DEG: f32 = 2.0;
/// Après un drop, deux mouvements peuvent aller ensemble pendant ce nombre de temps (deux mesures).
pub const TWO_MOVES_BEATS: f32 = 8.0;
/// Un plan dont la durée maximale atteint ce seuil (s) est un plan long : pas de tremblement.
pub const LONG_SHOT_S: f32 = 18.0;

/// Ce que la finition lit de l'image.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[allow(clippy::struct_excessive_bools)] // Drapeaux d'état de l'image, chacun lu une fois.
pub struct FinishInput {
    /// Pas de l'image (s).
    pub dt: f32,
    /// Temps (s).
    pub time: f64,
    /// Le réalisateur vient de couper (transition `Cut`, saut de plan, démarrage).
    pub cut: bool,
    /// Un panoramique éclair (`Whip`) commence cette image.
    pub whip: bool,
    /// Force du kick de cette image (0 sans kick), pour `trauma`.
    pub kick: f32,
    /// Secousse que la voiture inflige (atterrissage, déploiement), 0..1.
    pub car_shake: f32,
    /// Signal du coup de focale (`Target::CameraFov`), 0..1.
    pub fov_kick: f32,
    /// Coup de focale des événements de quartier (°).
    pub accent_fov_deg: f32,
    /// Tempo, s'il est établi.
    pub bpm: Option<f32>,
    /// Calme, respiration ou plan long : pas d'accent.
    pub quiet: bool,
    /// Le drop frappe cette image.
    pub drop_now: bool,
}

/// Ce que la finition a fait depuis son démarrage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FinishStats {
    /// Coupes reçues du réalisateur.
    pub cuts: u64,
    /// Recalages faute de coupe annoncée (écart > `snap_deg`), admis par le plafond de cadence.
    pub snaps: u64,
    /// Panoramiques éclair.
    pub bursts: u64,
}

/// Réglages de la finition.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CameraTuning {
    /// Bornes du mouvement.
    pub motion: MotionTuning,
    /// Tremblement.
    pub shake: ShakeTuning,
}

/// La finition de la caméra. Ressource Bevy, écrite par le système du réalisateur juste après lui.
#[derive(Resource, Debug, Clone)]
pub struct CameraFinish {
    tuning: CameraTuning,
    angular: AngularLimiter,
    fov: FovLimiter,
    trauma: Trauma,
    base: CameraPose,
    out: CameraPose,
    started: bool,
    two_moves_until: f64,
    last_step: RotationStep,
    stats: FinishStats,
}

impl Default for CameraFinish {
    fn default() -> Self {
        Self::new(CameraTuning::default())
    }
}

impl CameraFinish {
    /// Finition avec ces réglages.
    #[must_use]
    pub fn new(tuning: CameraTuning) -> Self {
        Self {
            tuning,
            angular: AngularLimiter::default(),
            fov: FovLimiter::default(),
            trauma: Trauma::default(),
            base: CameraPose::default(),
            out: CameraPose::default(),
            started: false,
            two_moves_until: f64::NEG_INFINITY,
            last_step: RotationStep::Bounded,
            stats: FinishStats::default(),
        }
    }

    /// Pose bornée, avant les accents (ce que mesurent les tests de bornes).
    #[must_use]
    pub const fn base(&self) -> &CameraPose {
        &self.base
    }

    /// Ce qu'a fait la dernière étape de rotation.
    #[must_use]
    pub const fn last_step(&self) -> RotationStep {
        self.last_step
    }

    /// Vitesse angulaire de la base (rad/s).
    #[must_use]
    pub fn angular_speed(&self) -> f32 {
        self.angular.omega().length()
    }

    /// Niveau de `trauma`.
    #[must_use]
    pub const fn trauma(&self) -> f32 {
        self.trauma.level()
    }

    /// Bilan depuis le démarrage.
    #[must_use]
    pub const fn stats(&self) -> FinishStats {
        self.stats
    }

    /// La pose finie de l'image, depuis la pose voulue `target`, sans coupe de recalage possible (tests, démos).
    pub fn apply(&mut self, target: &CameraPose, input: &FinishInput) -> &CameraPose {
        self.apply_with(target, input, &mut || false)
    }

    /// Comme [`Self::apply`] ; `may_cut` est consulté quand la pose voulue s'écarte trop pour être suivie dans les bornes
    /// (voir [`MotionTuning::snap_deg`]) : il fait passer la coupe par le plafond de cadence du réalisateur.
    pub fn apply_with(
        &mut self,
        target: &CameraPose,
        input: &FinishInput,
        may_cut: &mut dyn FnMut() -> bool,
    ) -> &CameraPose {
        let m = self.tuning.motion;
        // Une pose voulue non finie (sujet perdu, division par un `dt` nul en amont) n'est pas suivie : un recalage
        // sur elle (coupe, démarrage) rendrait la caméra NaN jusqu'à la coupe suivante. On garde la dernière pose.
        if !(target.rotation.is_finite() && target.position.is_finite() && target.fov_deg.is_finite()) {
            return &self.out;
        }
        let accent = if input.accent_fov_deg.is_finite() {
            input.accent_fov_deg.clamp(0.0, ACCENT_FOV_MAX_DEG)
        } else {
            0.0
        };
        let fov_target = target.fov_deg + accent;
        if input.drop_now {
            let beat = input.bpm.filter(|b| *b > 0.0).map_or(0.5, |b| 60.0 / b);
            self.two_moves_until = input.time + f64::from(TWO_MOVES_BEATS * beat);
        }
        if !self.started || input.cut {
            self.started = true;
            self.stats.cuts += u64::from(input.cut);
            self.angular.snap(target.rotation);
            self.fov.snap(fov_target);
            self.last_step = RotationStep::Snapped;
        } else {
            if input.whip {
                self.angular.start_burst(&m);
                self.stats.bursts += 1;
            }
            self.last_step = self.angular.step(target.rotation, input.dt, &m, may_cut);
            if self.last_step == RotationStep::Snapped {
                self.stats.snaps += 1;
                self.fov.snap(fov_target);
            } else {
                let panning = self.angular.omega().length() > m.pan_threshold_deg.to_radians()
                    && input.time >= self.two_moves_until;
                let burst = self.last_step == RotationStep::Burst;
                self.fov.step(fov_target, input.dt, panning, burst, &m);
            }
        }
        self.base = *target;
        self.base.rotation = self.angular.rotation();
        self.base.fov_deg = self.fov.fov();

        let shake = self.tuning.shake;
        let fast = input.bpm.is_some_and(|b| b > shake.max_bpm);
        let allowed = !input.quiet && !fast;
        self.trauma
            .step(input.kick + input.car_shake, allowed, input.dt, &shake);
        let offset = self.trauma.offset(input.time, &shake);
        self.out = self.base;
        let local = Quat::from_scaled_axis(offset.rotation);
        self.out.rotation = (self.base.rotation * local).normalize();
        self.out.position += (self.base.rotation * offset.shift).as_dvec3();
        let punch = if allowed {
            (FOV_PUNCH_DEG * input.fov_kick.clamp(0.0, 1.0)).min(FOV_PUNCH_MAX_DEG)
        } else {
            0.0
        };
        self.out.fov_deg = self.base.fov_deg + punch;
        &self.out
    }
}

/// Angle (rad) de la rotation qui mène de `a` à `b`.
#[must_use]
pub fn angle_between(a: Quat, b: Quat) -> f32 {
    rotation_vector(b * a.inverse()).length()
}

/// Vecteur de vitesse angulaire (rad/s) mesuré entre deux orientations à `dt` d'écart.
#[must_use]
pub fn measured_omega(before: Quat, after: Quat, dt: f32) -> Vec3 {
    if dt <= 0.0 {
        return Vec3::ZERO;
    }
    rotation_vector(after * before.inverse()) / dt
}

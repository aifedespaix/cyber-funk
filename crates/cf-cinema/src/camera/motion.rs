//! Bornes du mouvement de caméra (DA §4.1) : vitesse et accélération angulaires, focale.
//!
//! Le réalisateur et ses plans écrivent une pose « voulue » ; ce module la suit avec un ressort critique en rotation
//! (`f_n = 1,5 Hz`) dont la vitesse et l'accélération sont bornées, et une focale lissée (`τ = 0,2 s`) dont la vitesse
//! est bornée. La vitesse de la cible est anticipée (terme d'avance) : un panoramique régulier est suivi sans retard,
//! seuls les à-coups sont lissés. Tout est indépendant de la cadence : l'état est intégré avec le `dt` de l'image.
//!
//! La vitesse angulaire est un vecteur du repère monde et la rotation est intégrée par multiplication à gauche : la
//! vitesse mesurée entre deux images est exactement `|ω|`, et l'accélération mesurée `|Δω|/dt` est celle que borne le
//! ressort. C'est ce qui rend les bornes vérifiables sur une session simulée.

use bevy::math::{Quat, Vec3};

/// Réglages du mouvement (DA §4.1). Valeurs de départ des documents, regroupées ici.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionTuning {
    /// Vitesse angulaire maximale hors panoramique éclair (°/s).
    pub max_rate_deg: f32,
    /// Vitesse angulaire du panoramique éclair (°/s), tenue au plus [`Self::burst_s`].
    pub burst_rate_deg: f32,
    /// Durée maximale d'un panoramique éclair (s).
    pub burst_s: f32,
    /// Accélération angulaire maximale hors panoramique éclair (°/s²).
    pub max_accel_deg: f32,
    /// Fréquence propre du ressort critique de rotation (Hz).
    pub rotation_hz: f32,
    /// Vitesse maximale de la focale (°/s).
    pub fov_rate_deg: f32,
    /// Constante de temps du lissage de la focale (s).
    pub fov_tau_s: f32,
    /// Au-dessus de cette vitesse angulaire (°/s), la caméra « panoramique » : la focale ralentit (un mouvement à la fois).
    pub pan_threshold_deg: f32,
    /// Vitesse maximale de la focale pendant un panoramique (°/s).
    pub fov_rate_while_pan_deg: f32,
    /// Au-delà de cet écart (°) entre la pose voulue et la pose suivie, on recale d'un coup : c'est une coupe que le
    /// réalisateur n'a pas annoncée (un plan qui passe de l'autre côté du sujet, un passage rasant) ; elle passe par
    /// le plafond de cadence des coupes.
    pub snap_deg: f32,
}

impl Default for MotionTuning {
    fn default() -> Self {
        Self {
            max_rate_deg: 60.0,
            burst_rate_deg: 400.0,
            burst_s: 0.25,
            max_accel_deg: 180.0,
            rotation_hz: 1.5,
            fov_rate_deg: 20.0,
            fov_tau_s: 0.2,
            pan_threshold_deg: 15.0,
            fov_rate_while_pan_deg: 4.0,
            snap_deg: 45.0,
        }
    }
}

/// Plafond d'accélération pendant un panoramique éclair (°/s²) : pratiquement libre, la vitesse reste bornée.
const BURST_ACCEL_DEG: f32 = 20_000.0;
/// Vitesse de focale pendant un panoramique éclair (°/s) : la bouffée de champ du `Whip`.
const BURST_FOV_RATE_DEG: f32 = 200.0;

/// Vecteur de rotation (axe × angle, rad) du quaternion, par le plus court chemin.
#[must_use]
pub fn rotation_vector(q: Quat) -> Vec3 {
    let q = if q.w < 0.0 { -q } else { q };
    let v = Vec3::new(q.x, q.y, q.z);
    let s = v.length();
    if s < 1e-9 {
        return v * 2.0;
    }
    v * (2.0 * s.atan2(q.w) / s)
}

fn clamp_len(v: Vec3, max: f32) -> Vec3 {
    let len = v.length();
    if len > max && len > 0.0 { v * (max / len) } else { v }
}

/// Ce qu'a fait une étape du suivi de rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotationStep {
    /// Suivi borné ordinaire.
    Bounded,
    /// Panoramique éclair : vitesse ≤ `burst_rate_deg`, accélération libre.
    Burst,
    /// Recalage d'un coup (écart trop grand) : à compter comme une coupe.
    Snapped,
}

/// Suivi de rotation borné : ressort critique avec avance, vitesse et accélération plafonnées.
#[derive(Debug, Clone, Copy)]
pub struct AngularLimiter {
    rotation: Quat,
    omega: Vec3,
    prev_target: Option<Quat>,
    burst_left: f32,
}

impl Default for AngularLimiter {
    fn default() -> Self {
        Self {
            rotation: Quat::IDENTITY,
            omega: Vec3::ZERO,
            prev_target: None,
            burst_left: 0.0,
        }
    }
}

impl AngularLimiter {
    /// Recale sur `q`, à l'arrêt (coupe).
    pub fn snap(&mut self, q: Quat) {
        self.rotation = q.normalize();
        self.omega = Vec3::ZERO;
        self.prev_target = Some(self.rotation);
        self.burst_left = 0.0;
    }

    /// Ouvre la fenêtre d'un panoramique éclair.
    pub fn start_burst(&mut self, tuning: &MotionTuning) {
        self.burst_left = tuning.burst_s;
    }

    /// Orientation suivie.
    #[must_use]
    pub const fn rotation(&self) -> Quat {
        self.rotation
    }

    /// Vitesse angulaire (rad/s, repère monde).
    #[must_use]
    pub const fn omega(&self) -> Vec3 {
        self.omega
    }

    /// Avance d'une image vers `target`. Au-delà de `snap_deg` d'écart, `may_snap` est consulté : vrai, le suivi se
    /// recale d'un coup (c'est une coupe, que l'appelant fait passer par le plafond de cadence) ; faux, il reste borné.
    pub fn step(
        &mut self,
        target: Quat,
        dt: f32,
        tuning: &MotionTuning,
        may_snap: &mut dyn FnMut() -> bool,
    ) -> RotationStep {
        let target = target.normalize();
        if dt <= 0.0 || !target.is_finite() {
            return RotationStep::Bounded;
        }
        let bursting = self.burst_left > 0.0;
        let (rate, accel) = if bursting {
            (tuning.burst_rate_deg.to_radians(), BURST_ACCEL_DEG.to_radians())
        } else {
            (tuning.max_rate_deg.to_radians(), tuning.max_accel_deg.to_radians())
        };
        let lead = self.prev_target.map_or(Vec3::ZERO, |p| {
            clamp_len(rotation_vector(target * p.inverse()) / dt, rate)
        });
        self.prev_target = Some(target);
        let error = rotation_vector(target * self.rotation.inverse());
        if error.length() > tuning.snap_deg.to_radians() && !bursting && may_snap() {
            self.snap(target);
            return RotationStep::Snapped;
        }
        let wn = std::f32::consts::TAU * tuning.rotation_hz;
        let alpha = clamp_len(error * (wn * wn) + (lead - self.omega) * (2.0 * wn), accel);
        self.omega = clamp_len(self.omega + alpha * dt, rate);
        if bursting {
            self.burst_left -= dt;
            if self.burst_left <= 0.0 {
                // Fin de la fenêtre : la vitesse retombe sous le plafond ordinaire dans la même image (comptée dans la
                // fenêtre, hors des bornes ordinaires).
                self.omega = clamp_len(self.omega, tuning.max_rate_deg.to_radians());
            }
        }
        self.rotation = (Quat::from_scaled_axis(self.omega * dt) * self.rotation).normalize();
        if bursting {
            RotationStep::Burst
        } else {
            RotationStep::Bounded
        }
    }
}

/// Focale lissée et bornée en vitesse.
#[derive(Debug, Clone, Copy)]
pub struct FovLimiter {
    fov: f32,
}

impl Default for FovLimiter {
    fn default() -> Self {
        Self {
            fov: cf_render::layers::DEFAULT_FOV_DEG,
        }
    }
}

impl FovLimiter {
    /// Recale sur `fov` (coupe).
    pub fn snap(&mut self, fov: f32) {
        self.fov = fov;
    }

    /// Focale suivie (°).
    #[must_use]
    pub const fn fov(&self) -> f32 {
        self.fov
    }

    /// Avance d'une image vers `target`. `panning` : un panoramique est en cours (la focale ralentit) ; `burst` : un
    /// panoramique éclair (sa bouffée de champ passe).
    pub fn step(&mut self, target: f32, dt: f32, panning: bool, burst: bool, tuning: &MotionTuning) {
        if dt <= 0.0 || !target.is_finite() {
            return;
        }
        let rate = if burst {
            BURST_FOV_RATE_DEG
        } else if panning {
            tuning.fov_rate_while_pan_deg
        } else {
            tuning.fov_rate_deg
        };
        let want = (target - self.fov) * (1.0 - (-dt / tuning.fov_tau_s.max(1e-3)).exp());
        self.fov += want.clamp(-rate * dt, rate * dt);
    }
}

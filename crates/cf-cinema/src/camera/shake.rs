//! Tremblement de caméra par `trauma` (P2 §2.3) : un accent du kick, jamais un mouvement.
//!
//! ```text
//! trauma = min(1, trauma + 0.35·kick)·exp(−Δt/0.25)     s = trauma²
//! δ_i    = A_i·s·N1(i, t·f)                              f = 9 Hz, rotation ≤ 0,6°, translation ≤ 4 cm
//! ```
//!
//! `N1` est un bruit de valeur 1D lissé (hachage entier, pas de `sin`), un canal par axe. Le tremblement est coupé
//! (`s ← 0`, par une porte qui glisse en 0,1 s pour ne pas sauter) au-dessus de 170 BPM, en mode calme ou respiration,
//! et dans les plans longs du réalisateur.

use bevy::math::Vec3;

/// Réglages du tremblement (P2 §2.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShakeTuning {
    /// Ajout de `trauma` par kick plein.
    pub per_kick: f32,
    /// Constante de temps de la décroissance de `trauma` (s).
    pub tau_s: f32,
    /// Fréquence du bruit (Hz).
    pub freq_hz: f32,
    /// Rotation maximale (°), norme des trois axes.
    pub max_rotation_deg: f32,
    /// Translation maximale (m), norme des trois axes.
    pub max_shift_m: f32,
    /// Au-dessus de ce tempo, le tremblement est coupé (doubles croches de kick : il deviendrait un vrombissement).
    pub max_bpm: f32,
    /// Vitesse de la porte (1/s).
    pub gate_rate: f32,
}

impl Default for ShakeTuning {
    fn default() -> Self {
        Self {
            per_kick: 0.35,
            tau_s: 0.25,
            freq_hz: 9.0,
            max_rotation_deg: 0.6,
            max_shift_m: 0.04,
            max_bpm: 170.0,
            gate_rate: 10.0,
        }
    }
}

/// Hachage entier (`lowbias32`), vers `[-1, 1]`.
fn hash_signed(channel: u32, i: i64) -> f32 {
    let mut x = (i as u32) ^ channel.wrapping_mul(0x9e37_79b9) ^ ((i >> 32) as u32).wrapping_mul(0x85eb_ca6b);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Bruit de valeur 1D lissé, dans `[-1, 1]`, continu en `x` et de dérivée continue.
#[must_use]
pub fn noise(channel: u32, at: f64) -> f32 {
    let cell = at.floor();
    let frac = (at - cell) as f32;
    let index = cell as i64;
    let lo = hash_signed(channel, index);
    let hi = hash_signed(channel, index + 1);
    let ease = frac * frac * (3.0 - 2.0 * frac);
    lo + (hi - lo) * ease
}

/// Le tremblement : `trauma`, la porte et les décalages de l'image.
#[derive(Debug, Clone, Copy, Default)]
pub struct Trauma {
    level: f32,
    gate: f32,
}

/// Décalage du tremblement, dans le repère de la caméra.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShakeOffset {
    /// Petits angles (rad) : tangage (x), lacet (y), roulis (z).
    pub rotation: Vec3,
    /// Translation (m).
    pub shift: Vec3,
}

impl Trauma {
    /// Niveau de `trauma`, 0..1.
    #[must_use]
    pub const fn level(&self) -> f32 {
        self.level
    }

    /// Avance d'une image. `impulse` : force du kick de l'image (0 sans kick) plus les secousses de la voiture ;
    /// `allowed` : le tremblement est permis (tempo, calme, plan long).
    pub fn step(&mut self, impulse: f32, allowed: bool, dt: f32, tuning: &ShakeTuning) {
        // Un NaN ici resterait pour toujours (`clamp` le laisse passer) et la caméra entière deviendrait NaN.
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let impulse = if impulse.is_finite() { impulse } else { 0.0 };
        let add = if allowed {
            tuning.per_kick * impulse.clamp(0.0, 1.0 / tuning.per_kick.max(1e-3))
        } else {
            0.0
        };
        self.level = ((self.level + add).min(1.0) * (-dt / tuning.tau_s.max(1e-3)).exp()).clamp(0.0, 1.0);
        let goal = if allowed { 1.0 } else { 0.0 };
        let step = tuning.gate_rate * dt;
        self.gate += (goal - self.gate).clamp(-step, step);
    }

    /// Décalage à l'instant `t` (s).
    #[must_use]
    pub fn offset(&self, t: f64, tuning: &ShakeTuning) -> ShakeOffset {
        let s = self.level * self.level * self.gate;
        if s <= 0.0 {
            return ShakeOffset::default();
        }
        let x = t * f64::from(tuning.freq_hz);
        // Trois canaux par grandeur ; chaque composante est bornée par `max/√3`, la norme par `max`.
        let axis = |c: u32| Vec3::new(noise(c, x), noise(c + 1, x), noise(c + 2, x)) / 3f32.sqrt();
        ShakeOffset {
            rotation: axis(0) * (tuning.max_rotation_deg.to_radians() * s),
            shift: axis(3) * (tuning.max_shift_m * s),
        }
    }
}

//! Le colosse holographique (DA §5, idée n° 5) : une silhouette filaire de 400 m qui marche derrière l'horizon, masquée
//! par les tours, et donne l'échelle de toute la ville.
//!
//! - Squelette de [`BONES`] capsules (bassin, ventre, poitrine, cou, tête, bras, avant-bras, cuisses, tibias, pieds),
//!   animé par un cycle de marche procédural : `θ_hanche = A·sin(π·φ)`, `φ` en demi-mesures (un pas par blanche).
//! - Il vient sur les sommets longs (`Δ > 0,8` depuis 4 mesures), reste 8 à 16 mesures, puis se dissout par tranches
//!   (2 mesures). Arrivée `easeOutExpo` sur un temps.
//! - Matériau : l'instance additive d'Hyper-Transit (`Kind::Colossus`, `hyper.wesl`), préchauffée à l'ouverture ; les
//!   15 entités sont créées à l'ouverture, cachées. Rien n'est créé ni chargé en show.
//! - Lisibilité : il reste au fond (à 1,7 km, sur un côté de la route), son sommet sous 40 % de la demi-hauteur
//!   d'image au-dessus de l'horizon, jamais au centre (le sujet).
//!
//! Ce n'est pas un éclat : la lumière monte sur un temps au moins, et chaque tranche s'éteint en fondu (`SLICE_SOFT`)
//! sur une petite part de l'image. La pente de luminance est bornée par test ; le limiteur n'a rien à trancher.

use bevy::math::{Quat, Vec3};

/// Nombre de capsules.
pub const BONES: usize = 15;
/// Hauteur du colosse (m).
pub const HEIGHT_M: f32 = 400.0;
/// Distance à la caméra (m), le long de la route.
pub const DISTANCE_M: f32 = 1700.0;
/// Décalage latéral (part de la distance) : jamais derrière le sujet.
pub const SIDE: f32 = 0.42;
/// Identifiant d'idée.
pub const IDEA_COLOSSUS: &str = "rupture:colossus";

/// Amplitude de la hanche (rad).
const HIP_SWING: f32 = 0.42;
/// Flexion du genou au passage (rad).
const KNEE_BEND: f32 = 0.7;
/// Temps de sommet avant l'arrivée.
const HIGH_BEATS: f64 = 16.0;
/// Durées de présence (temps) : au moins 8 mesures, au plus 16.
const MIN_BEATS: f64 = 32.0;
const MAX_BEATS: f64 = 64.0;
/// Arrivée (temps) et dissolution (temps).
const ARRIVE_BEATS: f64 = 4.0;
const DISSOLVE_BEATS: f64 = 8.0;
/// Seuil de densité des sommets.
const PEAK_DELTA: f32 = 0.8;

/// Une capsule posée : centre et orientation dans le repère du colosse (pieds au sol, y vers le haut), demi-longueur
/// et rayon (m). La capsule unité va de −1 à 1 en y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bone {
    /// Centre.
    pub center: Vec3,
    /// Orientation.
    pub rotation: Quat,
    /// Demi-longueur (échelle y).
    pub half: f32,
    /// Rayon (échelle x et z).
    pub radius: f32,
}

/// Un segment qui part de `from` selon l'angle `angle` (rad, depuis la verticale vers le bas, dans le plan x-y).
fn segment(from: Vec3, angle: f32, length: f32, radius: f32) -> (Bone, Vec3) {
    let dir = Vec3::new(angle.sin(), -angle.cos(), 0.0);
    let end = from + dir * length;
    (
        Bone {
            center: (from + end) / 2.0,
            rotation: Quat::from_rotation_z(angle),
            half: length / 2.0,
            radius,
        },
        end,
    )
}

/// La pose du squelette au temps de marche `phi` (en demi-mesures). Vu de profil : il marche selon +x.
#[must_use]
pub fn pose(phi: f64) -> [Bone; BONES] {
    let h = HEIGHT_M;
    let s = (std::f64::consts::PI * phi).sin() as f32;
    let c = (std::f64::consts::PI * phi).cos() as f32;
    let bob = 0.008 * h * (2.0 * std::f32::consts::PI * phi as f32).cos();
    let hip = Vec3::new(0.0, 0.5 * h + bob, 0.0);
    let mut bones = [Bone {
        center: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        half: 1.0,
        radius: 1.0,
    }; BONES];
    // Tronc et tête : verticaux, du bassin vers le haut.
    let column = [
        (0.52, 0.03, 0.07),
        (0.60, 0.04, 0.06),
        (0.70, 0.05, 0.08),
        (0.79, 0.015, 0.025),
        (0.86, 0.025, 0.055),
    ];
    for (bone, (y, half, r)) in bones.iter_mut().zip(column) {
        *bone = Bone {
            center: Vec3::new(0.0, y * h + bob, 0.0),
            rotation: Quat::IDENTITY,
            half: half * h,
            radius: r * h,
        };
    }
    // Jambes : la hanche balance, le genou plie quand la jambe revient (cos > 0 pour la gauche).
    let mut i = 5;
    for (side, swing, bend) in [(-1.0f32, s, c.max(0.0)), (1.0, -s, (-c).max(0.0))] {
        let root = hip + Vec3::new(0.0, 0.0, side * 0.05 * h);
        let thigh_angle = HIP_SWING * swing;
        let (thigh, knee) = segment(root, thigh_angle, 0.24 * h, 0.04 * h);
        let shin_angle = thigh_angle - KNEE_BEND * bend;
        let (shin, ankle) = segment(knee, shin_angle, 0.23 * h, 0.032 * h);
        let (foot, _) = segment(ankle, shin_angle + std::f32::consts::FRAC_PI_2, 0.07 * h, 0.018 * h);
        bones[i] = thigh;
        bones[i + 1] = shin;
        bones[i + 2] = foot;
        i += 3;
    }
    // Bras : à l'opposé des jambes.
    let shoulder_y = 0.76 * h + bob;
    for (side, swing) in [(-1.0f32, -s), (1.0, s)] {
        let root = Vec3::new(0.0, shoulder_y, side * 0.1 * h);
        let arm_angle = 0.6 * HIP_SWING * swing;
        let (upper, elbow) = segment(root, arm_angle, 0.17 * h, 0.028 * h);
        let (fore, _) = segment(elbow, arm_angle - 0.3, 0.16 * h, 0.024 * h);
        bones[i] = upper;
        bones[i + 1] = fore;
        i += 2;
    }
    bones
}

/// Phase de la présence.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Away,
    On {
        since: f64,
    },
    Dissolving {
        since: f64,
    },
}

/// Ce que le meneur rend à l'image.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ColossusFrame {
    /// Visible du tout.
    pub shown: bool,
    /// Part des tranches encore là (1 : entier).
    pub slices: f32,
    /// Lumière (0..1, arrivée `easeOutExpo`).
    pub glow: f32,
    /// Côté de la route (−1 ou 1).
    pub side: f32,
    /// Fin de l'épisode à cette image.
    pub ended: bool,
}

/// Le meneur du colosse.
#[derive(Debug, Clone, Copy, Default)]
pub struct ColossusDriver {
    phase: Phase,
    high: f64,
    last_beat: Option<f64>,
    episodes: u32,
}

impl ColossusDriver {
    /// Avance d'une image. `delta` : densité visuelle ; `may_start(secondes)` : budget de mise en scène.
    pub fn update(
        &mut self,
        beat: f64,
        delta: f32,
        allowed: bool,
        beat_s: f64,
        may_start: &mut dyn FnMut(f64) -> bool,
    ) -> ColossusFrame {
        let d_beat = self.last_beat.map_or(0.0, |b| (beat - b).max(0.0));
        self.last_beat = Some(beat);
        self.high = if delta > PEAK_DELTA { self.high + d_beat } else { 0.0 };
        let side = if self.episodes.is_multiple_of(2) { 1.0 } else { -1.0 };
        let mut frame = ColossusFrame {
            side,
            ..ColossusFrame::default()
        };
        match self.phase {
            Phase::Away => {
                if allowed && self.high >= HIGH_BEATS && may_start(MAX_BEATS * beat_s) {
                    self.phase = Phase::On { since: beat };
                }
            }
            Phase::On { since } => {
                let age = beat - since;
                if (age >= MIN_BEATS && delta <= PEAK_DELTA) || age >= MAX_BEATS || !allowed {
                    self.phase = Phase::Dissolving { since: beat };
                }
            }
            Phase::Dissolving { since } => {
                if beat - since >= DISSOLVE_BEATS {
                    self.phase = Phase::Away;
                    self.episodes = self.episodes.wrapping_add(1);
                    frame.ended = true;
                }
            }
        }
        match self.phase {
            Phase::Away => {}
            Phase::On { since } => {
                let u = ((beat - since) / ARRIVE_BEATS).clamp(0.0, 1.0) as f32;
                frame.shown = true;
                frame.slices = 1.0;
                frame.glow = if u >= 1.0 { 1.0 } else { 1.0 - 2f32.powf(-10.0 * u) };
            }
            Phase::Dissolving { since } => {
                frame.shown = true;
                frame.glow = 1.0;
                frame.slices = (1.0 - (beat - since) / DISSOLVE_BEATS).clamp(0.0, 1.0) as f32;
            }
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_squelette_tient_debout_et_marche() {
        for i in 0..64 {
            let bones = pose(f64::from(i) * 0.125);
            let top = bones.iter().map(|b| b.center.y + b.half + b.radius).fold(0.0, f32::max);
            let bottom = bones
                .iter()
                .map(|b| b.center.y - b.half - b.radius)
                .fold(f32::MAX, f32::min);
            assert!(top <= HEIGHT_M * 1.0 && top > HEIGHT_M * 0.85, "{top}");
            assert!(bottom > -0.06 * HEIGHT_M, "les pieds passent sous le sol : {bottom}");
            assert!(bones.iter().all(|b| b.center.is_finite() && b.rotation.is_normalized()));
        }
        // Un pas par demi-mesure : les cuisses s'inversent en une demi-mesure.
        let a = pose(0.5);
        let b = pose(1.5);
        assert!((a[5].rotation.angle_between(b[8].rotation)).abs() < 1e-4);
    }

    #[test]
    fn sommet_long_huit_a_seize_mesures_puis_dissolution() {
        let mut d = ColossusDriver::default();
        let step = 0.05;
        let mut beat = 0.0;
        let (mut first, mut gone, mut prev_glow) = (None, None, 0.0f32);
        let mut max_slope = 0.0f32;
        while beat < 200.0 {
            beat += step;
            // Sommet de 0 à 80 temps, puis la densité retombe.
            let delta = if beat < 80.0 { 0.9 } else { 0.5 };
            let f = d.update(beat, delta, true, 0.47, &mut |_| true);
            if f.shown && first.is_none() {
                first = Some(beat);
            }
            if f.ended {
                gone = Some(beat);
            }
            // Pente de lumière par temps : l'arrivée tient au moins un temps (pas un éclat).
            max_slope = max_slope.max((f.glow * f.slices - prev_glow).abs() / step as f32);
            prev_glow = f.glow * f.slices;
        }
        let first = first.expect("jamais venu");
        assert!((16.0..17.0).contains(&first), "{first}");
        let gone = gone.expect("jamais parti");
        // Présent jusqu'à 80 (≥ 32 temps, ≤ 64), puis 8 temps de dissolution.
        assert!(
            gone - first <= MAX_BEATS + DISSOLVE_BEATS + 0.2 && gone - first >= MIN_BEATS,
            "{first} → {gone}"
        );
        assert!(max_slope <= 7.0, "pente de lumière {max_slope}/temps");
    }

    #[test]
    fn sans_sommet_long_ou_refuse_il_ne_vient_pas() {
        let mut d = ColossusDriver::default();
        for i in 0..2000 {
            let beat = f64::from(i) * 0.05;
            let delta = if (i / 100) % 2 == 0 { 0.9 } else { 0.5 };
            assert!(!d.update(beat, delta, true, 0.47, &mut |_| true).shown, "{beat}");
        }
        let mut d = ColossusDriver::default();
        for i in 0..2000 {
            assert!(!d.update(f64::from(i) * 0.05, 0.95, true, 0.47, &mut |_| false).shown);
        }
    }
}

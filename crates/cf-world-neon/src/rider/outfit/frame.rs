//! Le repère d'un pilote, mesuré une fois sur son maillage à l'ouverture (`rider_mesh` du GLB) : tête, épaules, dos,
//! taille, sternum, longueur des coutures et capsule du torse. Les coutures, les rubans et la cape s'y accrochent.
//!
//! Repère « corps » : celui du nœud `rider_mesh`, en mètres du modèle (les positions du maillage multipliées par l'échelle
//! du nœud). Le pilote regarde vers +Z, +Y est le haut (`rider::anim`).

use bevy::math::Vec3;

use super::style::Anchor;
use super::verlet::Capsule;

/// Le repère d'un pilote, repère corps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiderFrame {
    /// Le haut de la tête (moyenne des points du haut).
    pub head: Vec3,
    /// Le sternum : la source de l'onde de kick des coutures.
    pub sternum: Vec3,
    /// Épaules gauche (+X) et droite.
    pub shoulders: (Vec3, Vec3),
    /// Haut du dos, au milieu.
    pub back: Vec3,
    /// Taille, au dos.
    pub waist: Vec3,
    /// La plus grande distance au sternum : la longueur des coutures `L_c` (m).
    pub seam_length_m: f32,
    /// Hauteur du corps (m).
    pub height_m: f32,
    /// Le torse, pour la collision de la cape.
    pub torso: Capsule,
}

impl RiderFrame {
    /// Mesure le repère sur les positions `points` du maillage (repère du nœud), mises à l'échelle `scale`. `None` sans
    /// points.
    #[must_use]
    pub fn measure(points: &[[f32; 3]], scale: f32) -> Option<Self> {
        let p = |q: &[f32; 3]| Vec3::from(*q) * scale;
        let (lo, hi) = points
            .iter()
            .map(p)
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), q| {
                (lo.min(q), hi.max(q))
            });
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        let h = (hi.y - lo.y).max(0.05);
        let band = |from: f32, to: f32| {
            points
                .iter()
                .map(p)
                .filter(move |q| (hi.y - q.y) >= from * h && (hi.y - q.y) < to * h)
        };
        let mean = |it: &mut dyn Iterator<Item = Vec3>| {
            let (sum, n) = it.fold((Vec3::ZERO, 0u32), |(s, n), q| (s + q, n + 1));
            (n > 0).then(|| sum / n as f32)
        };
        let head = mean(&mut band(0.0, 0.12)).unwrap_or(Vec3::new(0.0, hi.y, 0.0));
        // Les épaules : la moitié arrière de la tranche (les bras d'un motard vont vers l'avant, au guidon).
        let shoulder_z = mean(&mut band(0.2, 0.32)).map_or(0.0, |m| m.z);
        let (mut sl, mut sr) = (
            Vec3::new(0.0, hi.y - 0.27 * h, shoulder_z),
            Vec3::new(0.0, hi.y - 0.27 * h, shoulder_z),
        );
        let mut back_z = f32::INFINITY;
        let mut front_z = f32::NEG_INFINITY;
        for q in band(0.2, 0.32) {
            if q.z <= shoulder_z {
                if q.x > sl.x {
                    sl = q;
                }
                if q.x < sr.x {
                    sr = q;
                }
            }
            if q.x.abs() < 0.12 * h {
                back_z = back_z.min(q.z);
                front_z = front_z.max(q.z);
            }
        }
        // Un motard tient son guidon à hauteur d'épaule : ses mains ne sont pas ses épaules.
        let reach = 0.22 * h;
        sl.x = sl.x.min(reach);
        sr.x = sr.x.max(-reach);
        if !back_z.is_finite() {
            (back_z, front_z) = (lo.z, hi.z);
        }
        let shoulder_y = hi.y - 0.27 * h;
        let back = Vec3::new(0.0, shoulder_y, back_z);
        let sternum = Vec3::new(0.0, hi.y - 0.3 * h, front_z - 0.02);
        let waist_z = band(0.5, 0.6)
            .filter(|q| q.x.abs() < 0.12 * h)
            .map(|q| q.z)
            .fold(f32::INFINITY, f32::min);
        let waist = Vec3::new(0.0, hi.y - 0.55 * h, if waist_z.is_finite() { waist_z } else { back_z });
        let seam_length_m = points
            .iter()
            .map(p)
            .map(|q| q.distance(sternum))
            .fold(0.0, f32::max)
            .max(0.1);
        let radius = (0.6 * 0.5 * (sl.x - sr.x)).clamp(0.08, 0.25);
        let mid_z = f32::midpoint(back_z, front_z);
        Some(Self {
            head,
            sternum,
            shoulders: (sl, sr),
            back,
            waist,
            seam_length_m,
            height_m: h,
            torso: Capsule {
                a: Vec3::new(0.0, shoulder_y, mid_z),
                b: Vec3::new(0.0, waist.y, mid_z),
                radius: radius.min(0.5 * (front_z - back_z).max(0.1)),
            },
        })
    }

    /// Le point d'attache d'un ruban.
    #[must_use]
    pub fn anchor(&self, anchor: Anchor) -> Vec3 {
        match anchor {
            Anchor::Head => self.head + Vec3::new(0.0, -0.06, -0.08),
            Anchor::Back => self.back,
            Anchor::ShoulderLeft => self.shoulders.0,
            Anchor::ShoulderRight => self.shoulders.1,
            Anchor::Waist => self.waist,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car::model::{CarModelAsset, MaterialRole};

    /// Un pilote synthétique : une colonne de points de 1,6 m, épaules à ±0,2 m, regard vers +Z.
    fn column() -> Vec<[f32; 3]> {
        let mut pts = Vec::new();
        for j in 0..=40 {
            let y = j as f32 * 0.04;
            let half = if y > 1.1 && y < 1.3 { 0.2 } else { 0.12 };
            for &(x, z) in &[(-half, 0.0), (half, 0.0), (0.0, 0.1), (0.0, -0.1)] {
                pts.push([x, y, z]);
            }
        }
        pts
    }

    #[test]
    fn le_repere_d_une_colonne_est_a_sa_place() {
        let f = RiderFrame::measure(&column(), 1.0).unwrap_or_else(|| unreachable!());
        assert!(f.head.y > 1.45, "{f:?}");
        assert!(f.sternum.z > f.back.z && f.sternum.y < f.head.y, "{f:?}");
        assert!(f.shoulders.0.x > 0.15 && f.shoulders.1.x < -0.15, "{f:?}");
        assert!(f.waist.y < f.sternum.y && f.seam_length_m > 1.0, "{f:?}");
    }

    #[test]
    fn sans_points_pas_de_repere() {
        assert!(RiderFrame::measure(&[], 1.0).is_none());
    }

    /// Sur les vrais pilotes (conducteur et motard) : la tête au-dessus du sternum, le dos derrière lui.
    #[test]
    fn le_repere_des_vrais_pilotes_est_plausible() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/models/");
        for file in [
            "characters/driver-car.glb",
            "motos/moto-1-low.glb",
            "motos/moto-2-low.glb",
            "motos/moto-3-low.glb",
        ] {
            let Ok(bytes) = std::fs::read(format!("{root}{file}")) else {
                continue;
            };
            let Ok(model) = CarModelAsset::from_glb(&bytes) else {
                unreachable!("{file} illisible");
            };
            let frame = super::super::measure_model(&model).unwrap_or_else(|| unreachable!("{file} : pas de repère"));
            assert!(frame.head.y > frame.sternum.y + 0.1, "{file} : {frame:?}");
            assert!(frame.back.z < frame.sternum.z, "{file} : {frame:?}");
            assert!((0.4..2.0).contains(&frame.height_m), "{file} : {frame:?}");
            assert!(model.materials.iter().any(|m| m.role == MaterialRole::BodyPaint));
        }
    }
}

//! Pli du monde (DA §5, idée n° 3) : la route et la ville se courbent vers le ciel pendant la montée et retombent à plat
//! sur la frappe.
//!
//! ```text
//! repère caméra (−z devant) : z = profondeur, x = côté
//! y += κ·min(z, z_max)²                                  (la flèche)
//! (x, y) ← (R·sin(x_e/R) + (x − x_e), y + R·(1 − cos(x_e/R)))   x_e = clamp(x, ±z_max·T)   (l'enroulement)
//! ```
//!
//! La même fonction est appliquée au vertex par tous les shaders du monde (`atmo_fold` de `atmosphere.wesl`, lue dans le
//! bloc `SceneLight`) ; [`fold_view`] en est le miroir exact. La profondeur ne change pas : seuls la hauteur et le côté
//! bougent, vers le haut et vers le centre.
//!
//! # Culling : un frustum élargi, jamais `NoFrustumCulling`
//!
//! Bevy teste les `Aabb` d'origine contre le frustum de la caméra. Un objet qui était sous le bas de l'image ou hors de
//! ses côtés peut y entrer une fois plié : [`widen_frusta`] incline le plan du bas vers le bas de
//! `β = atan(z_max·(|κ| + T²·|1/R|/2))` et ouvre les côtés de `γ = atan(z_max²·T³/(6R²))`, les bornes de la flèche et
//! de l'enroulement (voir [`margins`]). Le haut reste en place (rien ne descend, sauf au rebond du ressort, où c'est le
//! haut qui s'ouvre). Un test le vérifie sur des points tirés dans toute la ville.

use bevy::camera::primitives::Frustum;
use bevy::prelude::*;
use bevy::shape::HalfSpace;

/// Réglages du pli.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoldTuning {
    /// Courbure maximale `κ_max` (1/m) : 36 m de flèche à 300 m, 144 m à 600 m.
    pub kappa_max: f32,
    /// Enroulement maximal `1/R` (1/m), atteint avec `κ_max`.
    pub inv_radius_max: f32,
    /// Profondeur au-delà de laquelle la flèche cesse de croître (m) ; au-delà de la portée de brume.
    pub z_max: f32,
    /// Pente latérale au-delà de laquelle l'enroulement cesse de croître (`|x| ≤ z_max·T`).
    pub lateral: f32,
}

impl Default for FoldTuning {
    fn default() -> Self {
        Self {
            kappa_max: 4.0e-4,
            inv_radius_max: 4.0e-4,
            z_max: 1000.0,
            lateral: 2.0,
        }
    }
}

/// Le pli de l'image, écrit par la mise en scène, lu par l'atmosphère (uniforme) et par le culling.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct WorldFold {
    /// Courbure `κ` (1/m), signée (le rebond du ressort passe sous zéro).
    pub kappa: f32,
    /// Enroulement `1/R` (1/m), même signe que `κ`.
    pub inv_radius: f32,
}

impl WorldFold {
    /// Pli à la part `amount` (−1..1) de `κ_max`.
    #[must_use]
    pub fn at(amount: f32, tuning: &FoldTuning) -> Self {
        let a = amount.clamp(-1.0, 1.0);
        Self {
            kappa: tuning.kappa_max * a,
            inv_radius: tuning.inv_radius_max * a,
        }
    }

    /// Le monde est-il plié ?
    #[must_use]
    pub fn active(&self) -> bool {
        self.kappa != 0.0 || self.inv_radius != 0.0
    }
}

/// Le pli d'un point du repère caméra (miroir de `atmo_fold`).
#[must_use]
pub fn fold_view(p: Vec3, fold: &WorldFold, tuning: &FoldTuning) -> Vec3 {
    let depth = (-p.z).max(0.0).min(tuning.z_max);
    let mut lift = fold.kappa * depth * depth;
    let mut x = p.x;
    if fold.inv_radius != 0.0 {
        let reach = tuning.z_max * tuning.lateral;
        let xe = p.x.clamp(-reach, reach);
        let a = xe * fold.inv_radius;
        x = a.sin() / fold.inv_radius + (p.x - xe);
        lift += (1.0 - a.cos()) / fold.inv_radius;
    }
    Vec3::new(x, p.y + lift, p.z)
}

/// Élargissements du frustum `(bas, haut, côtés)`, en radians, qui couvrent le pli `fold`.
#[must_use]
pub fn margins(fold: &WorldFold, tuning: &FoldTuning) -> (f32, f32, f32) {
    let t = tuning.lateral;
    let z = tuning.z_max;
    let ir = fold.inv_radius.abs();
    let vertical = (z * (fold.kappa.abs() + t * t * ir / 2.0)).atan();
    let side = (z * z * t * t * t * ir * ir / 6.0).atan();
    // Marge numérique : les plans sont en `f32` et la flèche est exacte.
    let pad = 1e-3;
    let (down, up) = if fold.kappa >= 0.0 {
        (vertical + pad, 0.0)
    } else {
        (0.0, vertical + pad)
    };
    (down, up, if ir > 0.0 { side + pad } else { 0.0 })
}

/// Les quatre plans latéraux d'un frustum perspectif (repère monde), élargis des angles donnés. `fov` : champ vertical
/// (rad) ; `aspect` : largeur/hauteur. Ordre de Bevy : gauche, droite, bas, haut.
#[must_use]
pub fn side_planes(view: &GlobalTransform, fov: f32, aspect: f32, widen: (f32, f32, f32)) -> [HalfSpace; 4] {
    let half_v = fov / 2.0;
    let half_h = (half_v.tan() * aspect).atan();
    let (down, up, side) = widen;
    let cap = std::f32::consts::FRAC_PI_2 - 1e-3;
    let tan = |a: f32| a.min(cap).tan();
    let (t_side, t_bottom, t_top) = (tan(half_h + side), tan(half_v + down), tan(half_v + up));
    // Repère caméra : un point est dedans si `x − z·t ≥ 0` (gauche), etc. (`z` négatif devant).
    let local = [
        Vec3::new(1.0, 0.0, -t_side),
        Vec3::new(-1.0, 0.0, -t_side),
        Vec3::new(0.0, 1.0, -t_bottom),
        Vec3::new(0.0, -1.0, -t_top),
    ];
    let (_, rotation, eye) = view.to_scale_rotation_translation();
    local.map(|n| {
        let n = (rotation * n).normalize();
        HalfSpace::new(n.extend(-n.dot(eye)))
    })
}

/// `PostUpdate`, après le calcul des frustums de Bevy : élargit celui de la caméra du monde tant que le monde est plié,
/// et le recalcule une image de plus au retour à plat (Bevy ne le recalcule que si la caméra bouge).
pub fn widen_frusta(
    fold: Option<Res<WorldFold>>,
    mut was_active: Local<bool>,
    mut cameras: Query<(&crate::layers::LayerCamera, &GlobalTransform, &Projection, &mut Frustum)>,
) {
    let fold = fold.as_deref().copied().unwrap_or_default();
    let active = fold.active();
    if !active && !*was_active {
        return;
    }
    *was_active = active;
    let tuning = FoldTuning::default();
    let widen = margins(&fold, &tuning);
    for (layer, transform, projection, mut frustum) in &mut cameras {
        if layer.0 != crate::layers::Layer::World {
            continue;
        }
        let base = projection.compute_frustum(transform);
        let Projection::Perspective(p) = projection else {
            *frustum = base;
            continue;
        };
        let mut next = base;
        if active {
            let sides = side_planes(transform, p.fov, p.aspect_ratio, widen);
            next.half_spaces[..4].copy_from_slice(&sides);
        }
        *frustum = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(planes: &[HalfSpace], p: Vec3) -> bool {
        planes.iter().all(|h| h.normal_d().dot(p.extend(1.0)) >= 0.0)
    }

    #[test]
    fn a_plat_les_plans_sont_ceux_de_bevy() {
        let view = GlobalTransform::from(
            Transform::from_xyz(3.0, 2.0, -50.0).looking_at(Vec3::new(10.0, 0.0, -400.0), Vec3::Y),
        );
        let projection = PerspectiveProjection {
            fov: 62f32.to_radians(),
            aspect_ratio: 16.0 / 9.0,
            ..PerspectiveProjection::default()
        };
        let bevy = Projection::Perspective(projection.clone()).compute_frustum(&view);
        let ours = side_planes(&view, projection.fov, projection.aspect_ratio, (0.0, 0.0, 0.0));
        for (a, b) in ours.iter().zip(&bevy.half_spaces[..4]) {
            assert!(
                (a.normal_d() - b.normal_d()).length() < 2e-3,
                "{:?} {:?}",
                a.normal_d(),
                b.normal_d()
            );
        }
    }

    #[test]
    fn la_fleche_et_l_enroulement_sont_ceux_de_la_formule() {
        let tuning = FoldTuning::default();
        let fold = WorldFold::at(1.0, &tuning);
        let p = fold_view(Vec3::new(0.0, 0.0, -300.0), &fold, &tuning);
        assert!((p.y - 36.0).abs() < 1e-3, "{p}");
        let far = fold_view(Vec3::new(0.0, 0.0, -5000.0), &fold, &tuning);
        assert!((far.y - tuning.kappa_max * tuning.z_max * tuning.z_max).abs() < 1e-2);
        let side = fold_view(Vec3::new(400.0, 0.0, 0.0), &fold, &tuning);
        assert!(side.x < 400.0 && side.y > 0.0 && side.z == 0.0);
        assert_eq!(
            fold_view(Vec3::new(5.0, 1.0, -9.0), &WorldFold::default(), &tuning),
            Vec3::new(5.0, 1.0, -9.0)
        );
    }

    /// Le critère de C9 : à `κ_max` (et au rebond), aucun point qui se voit une fois plié n'est hors du frustum élargi.
    #[test]
    fn a_kappa_max_aucun_objet_visible_n_est_coupe() {
        let tuning = FoldTuning::default();
        let view = GlobalTransform::IDENTITY;
        let (fov, aspect) = (62f32.to_radians(), 16.0 / 9.0);
        let normal = side_planes(&view, fov, aspect, (0.0, 0.0, 0.0));
        let mut seed = 0x1234_5678u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        for amount in [1.0, 0.5, -0.25] {
            let fold = WorldFold::at(amount, &tuning);
            let wide = side_planes(&view, fov, aspect, margins(&fold, &tuning));
            let mut seen = 0;
            for _ in 0..200_000 {
                let p = Vec3::new((next() - 0.5) * 6000.0, (next() - 0.6) * 2000.0, -next() * 3000.0);
                if inside(&normal, fold_view(p, &fold, &tuning)) {
                    seen += 1;
                    assert!(inside(&wide, p), "coupé à tort : {p} (pli {amount})");
                }
            }
            assert!(seen > 5_000, "{seen}");
        }
    }
}

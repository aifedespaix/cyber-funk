//! La voiture sur la route pliée (pli du monde, C9) : la caisse est **posée** sur la route pliée par un déplacement
//! rigide calculé sur le CPU, au lieu de plier ses sommets.
//!
//! # Pourquoi un déplacement rigide plutôt qu'un vertex plié
//!
//! - La caisse est faite de `StandardMaterial` (pièces du GLB) et de deux extensions (`car_paint.wesl`, `car_glass.wesl`).
//!   Plier leurs sommets demanderait d'envelopper chaque `StandardMaterial` dans une extension de plus, avec son vertex,
//!   son passage de profondeur et son vertex d'ombre pliés, et un bloc `SceneLight` à une autre liaison que `@binding(9)`
//!   (prise par `StandardMaterial`) : trois familles de pipelines nouvelles pour un objet de 4,5 m.
//! - Sur 4,5 m, la flèche est presque une droite : à 14 m de la caméra, `κ_max·14² = 7,8 cm` de soulèvement et une pente de
//!   `2·κ·z = 0,64°`. Un déplacement rigide (translation + pente) qui épouse la courbe au centre de la voiture s'en écarte
//!   de quelques millimètres aux pare-chocs (test `la_caisse_rigide_epouse_la_route_pliee`).
//! - Le pilote et les vraies lumières (projecteurs, lueurs), enfants du châssis, suivent sans rien de plus.
//!
//! Le déplacement est écrit sur l'entité « carrosserie » ([`CarBody`], identité sinon) : la racine garde sa position
//! logique, que lisent la caméra, les faisceaux et le trafic. Il ne vaut que pour la caméra du monde (le pli est défini dans
//! son repère, comme dans `atmo_fold`).
//!
//! Les lumières additives longues (faisceaux de 28 m, flaques de 22 m, traînée, fumée) se plient au vertex
//! (`car_light.wesl`) : un déplacement rigide s'en écarterait de 19 cm au bout d'une flaque. Elles sont donc **hors** de la
//! carrosserie (filles de la racine, ou racines). Celles qui sont portées par la caisse (halos des optiques, pads des
//! roues) sont marquées rigides ([`CarLightMaterial::on_body`](super::CarLightMaterial::on_body)) et ne se plient pas
//! deux fois.

use bevy::math::{Affine3A, Quat, Vec3};
use bevy::prelude::*;
use cf_render::culling::fold::fold_view;
use cf_render::culling::{FoldTuning, WorldFold};
use cf_render::{Layer, LayerCamera};

/// L'entité « carrosserie » d'une voiture : fille de la racine, mère du modèle et de tout ce qui est porté par la caisse.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct CarBody;

/// Le déplacement rigide (repère monde rendu) qui pose un objet centré en `at` sur le monde plié vu de `camera` : la
/// translation du pli en `at` et la rotation de sa pente (profondeur) et de son enroulement (côté). Identité à plat.
#[must_use]
pub fn rigid_fold(at: Vec3, camera: &Transform, fold: &WorldFold, tuning: &FoldTuning) -> Affine3A {
    if !fold.active() {
        return Affine3A::IDENTITY;
    }
    let to_view = camera.rotation.inverse();
    let v = to_view * (at - camera.translation);
    let lift = camera.rotation * (fold_view(v, fold, tuning) - v);
    // Pente de la flèche le long de la profondeur : `d(κ·z²)/dz = 2·κ·z`, nulle derrière la caméra et au-delà de `z_max`.
    let depth = -v.z;
    let slope = if depth > 0.0 && depth < tuning.z_max {
        2.0 * fold.kappa * depth
    } else {
        0.0
    };
    // Enroulement : le côté `x_e` tourne de `x_e/R` autour de l'axe de visée.
    let reach = tuning.z_max * tuning.lateral;
    let roll = if v.x.abs() < reach { v.x * fold.inv_radius } else { 0.0 };
    let (right, back) = (camera.rotation * Vec3::X, camera.rotation * Vec3::Z);
    let rotation = Quat::from_axis_angle(back, roll) * Quat::from_axis_angle(right, slope.atan());
    Affine3A::from_translation(at + lift) * Affine3A::from_quat(rotation) * Affine3A::from_translation(-at)
}

/// `PostUpdate`, après les positions absolues et avant la propagation : pose la carrosserie de chaque voiture sur la
/// route pliée. Sans pli (ou sans caméra du monde), elle revient à l'identité.
pub(super) fn fold_car_bodies(
    fold: Option<Res<WorldFold>>,
    cameras: Query<(&LayerCamera, &Transform), Without<CarBody>>,
    roots: Query<&Transform, (Without<CarBody>, Without<LayerCamera>)>,
    mut bodies: Query<(&ChildOf, &mut Transform), With<CarBody>>,
) {
    let fold = fold.as_deref().copied().unwrap_or_default();
    let camera = cameras.iter().find(|(layer, _)| layer.0 == Layer::World).map(|(_, t)| *t);
    let tuning = FoldTuning::default();
    for (parent, mut body) in &mut bodies {
        let next = match (camera, roots.get(parent.parent())) {
            (Some(camera), Ok(root)) if fold.active() => {
                let root = root.compute_affine();
                let world = rigid_fold(root.translation.into(), &camera, &fold, &tuning);
                Transform::from_matrix((root.inverse() * world * root).into())
            }
            _ => Transform::IDENTITY,
        };
        body.set_if_neq(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Caméra de poursuite : 7 m au-dessus de la route et 14 m derrière la voiture, qui regarde un peu vers le bas.
    fn chase() -> Transform {
        Transform::from_xyz(0.0, 7.0, 14.0).looking_at(Vec3::new(0.0, 1.0, -20.0), Vec3::Y)
    }

    fn fold_world(p: Vec3, camera: &Transform, fold: &WorldFold, tuning: &FoldTuning) -> Vec3 {
        let v = camera.rotation.inverse() * (p - camera.translation);
        camera.translation + camera.rotation * fold_view(v, fold, tuning)
    }

    #[test]
    fn la_caisse_rigide_epouse_la_route_pliee() {
        let tuning = FoldTuning::default();
        let fold = WorldFold::at(1.0, &tuning);
        let camera = chase();
        for x in [0.0, 3.0, -6.0] {
            let at = Vec3::new(x, 0.0, 0.0);
            let rigid = rigid_fold(at, &camera, &fold, &tuning);
            // Le centre monte de la flèche exacte (≈ 8 cm à 14 m).
            let lifted = rigid.transform_point3(at) - at;
            assert!(lifted.y > 0.06 && lifted.y < 0.12, "x = {x} : {lifted}");
            // Les quatre coins au sol (voiture de 4,6 × 2 m) restent sur la route pliée exacte. Le toit, lui, s'incline
            // avec la pente (une voiture dans une côte) là où le pli exact le cisaillerait : on ne le compare pas.
            for corner in [
                Vec3::new(1.0, 0.0, -2.3),
                Vec3::new(-1.0, 0.0, 2.3),
                Vec3::new(1.0, 0.0, 2.3),
                Vec3::new(-1.0, 0.0, -2.3),
            ] {
                let p = at + corner;
                let gap = (rigid.transform_point3(p) - fold_world(p, &camera, &fold, &tuning)).length();
                assert!(gap < 0.006, "x = {x}, coin {corner} : {gap} m");
            }
        }
        // Le contre-exemple : sans pente, le seul soulèvement du centre laisse les pare-chocs à 2,6 cm de la route.
        let at = Vec3::ZERO;
        let lift = rigid_fold(at, &camera, &fold, &tuning).transform_point3(at) - at;
        let nose = Vec3::new(0.0, 0.0, -2.3);
        assert!(((nose + lift) - fold_world(nose, &camera, &fold, &tuning)).length() > 0.02);
    }

    #[test]
    fn a_plat_la_caisse_ne_bouge_pas() {
        let tuning = FoldTuning::default();
        let rigid = rigid_fold(Vec3::new(2.0, 0.0, -5.0), &chase(), &WorldFold::default(), &tuning);
        assert_eq!(rigid, Affine3A::IDENTITY);
    }

    #[test]
    fn la_carrosserie_suit_le_pli_en_repere_de_la_racine() {
        let tuning = FoldTuning::default();
        let mut app = App::new();
        app.insert_resource(WorldFold::at(1.0, &tuning))
            .add_systems(Update, fold_car_bodies);
        app.world_mut().spawn((LayerCamera(Layer::World), chase()));
        // Racine tournée et réduite (la voiture qui apparaît grandit : `sync_scale`).
        let root = app
            .world_mut()
            .spawn(Transform::from_xyz(1.0, 0.0, 0.0).with_rotation(Quat::from_rotation_y(0.3)).with_scale(Vec3::splat(0.5)))
            .id();
        let body = app.world_mut().spawn((CarBody, Transform::IDENTITY, ChildOf(root))).id();
        app.update();
        let root_t = *app.world().entity(root).get::<Transform>().expect("racine");
        let body_t = *app.world().entity(body).get::<Transform>().expect("caisse");
        let world = root_t.compute_affine() * body_t.compute_affine();
        let expected = rigid_fold(Vec3::new(1.0, 0.0, 0.0), &chase(), &WorldFold::at(1.0, &tuning), &tuning)
            * root_t.compute_affine();
        let p = Vec3::new(0.4, 0.2, -1.0);
        assert!((world.transform_point3(p) - expected.transform_point3(p)).length() < 1e-4);
        // Retour à plat : identité.
        app.insert_resource(WorldFold::default());
        app.update();
        assert_eq!(*app.world().entity(body).get::<Transform>().expect("caisse"), Transform::IDENTITY);
    }
}

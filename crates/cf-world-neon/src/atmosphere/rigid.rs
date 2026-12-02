//! Le pli du monde pour les objets compacts faits de `StandardMaterial` (C9) : la voiture, l'enseigne du DJ, le portique
//! du DJ. Ils sont **posés** sur le monde plié par un déplacement rigide calculé sur le CPU, au lieu de plier leurs
//! sommets.
//!
//! # Pourquoi un déplacement rigide plutôt qu'un vertex plié
//!
//! - Ces objets sont faits de `StandardMaterial` (pièces du GLB de la voiture, métal de l'ossature et du portique) et de
//!   deux extensions (`car_paint.wesl`, `car_glass.wesl`). Plier leurs sommets demanderait d'envelopper chaque
//!   `StandardMaterial` dans une extension de plus, avec son vertex, son passage de profondeur et son vertex d'ombre pliés,
//!   et un bloc `SceneLight` à une autre liaison que `@binding(9)` (prise par `StandardMaterial`) : trois familles de
//!   pipelines nouvelles à préchauffer, pour des objets de quelques mètres.
//! - À leur échelle, le pli est presque affine. La voiture (4,6 m, à 14 m de la caméra) : `κ_max·14² = 7,8 cm` de
//!   soulèvement et une pente de `2·κ·z = 0,64°` ; un déplacement qui épouse la courbe en son centre (translation et pente)
//!   laisse ses roues à quelques millimètres de la route pliée (test `la_caisse_rigide_epouse_la_route_pliee`). Une
//!   enseigne ou un portique, debout face à la caméra, sont presque à profondeur constante : la flèche y est une simple
//!   translation, l'enroulement latéral les déforme de moins de 20 cm sur 60 m de large.
//! - Tout ce qui en descend (pilote, vraies lumières, lettres) suit sans rien de plus.
//!
//! **Pente ou pas** ([`FoldBody::tilt`]) : le pli exact est un cisaillement (la hauteur ne dépend que de la profondeur
//! et du côté), pas une rotation. Un objet couché sur la route (la voiture) prend la pente de la route, comme une voiture
//! dans une côte ; un objet debout face à la caméra (enseigne, portique) n'en prend pas : à 300 m, la pente vaut 14° et
//! le pencher le ferait basculer en arrière, alors que les tours pliées restent droites. Les deux prennent l'enroulement
//! (rotation autour de l'axe de visée) : sans lui, le bord d'une enseigne de 60 m décalée de 20 m monterait de 40 cm de
//! moins que les tours voisines.
//!
//! Le déplacement est écrit sur une entité « pivot » ([`FoldBody`], à l'identité sinon), fille de la racine : la racine
//! garde sa position logique, que lisent la caméra, les faisceaux et le trafic. Il ne vaut que pour la caméra du monde (le
//! pli est défini dans son repère, comme dans `atmo_fold`). Ce qui est sous le pivot ne doit pas se plier au vertex en
//! plus (voir `CarLightMaterial::on_body`).

use bevy::math::{Affine3A, Quat, Vec3};
use bevy::prelude::*;
use cf_render::culling::fold::fold_view;
use cf_render::{Layer, LayerCamera};
use cf_render::{culling::FoldTuning, culling::WorldFold};

/// Le pivot d'un objet posé sur le monde plié : fils de la racine, père de tout ce qui doit suivre le pli.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FoldBody {
    /// L'objet prend aussi la pente et l'enroulement du pli (objet couché sur la route) ; sinon, translation seule.
    pub tilt: bool,
}

impl FoldBody {
    /// Couché sur la route : translation, pente et enroulement (la voiture).
    pub const LYING: Self = Self { tilt: true };
    /// Debout face à la caméra : translation seule (enseigne, portique).
    pub const STANDING: Self = Self { tilt: false };
}

/// Le déplacement (repère monde rendu) qui pose un objet ancré en `at` sur le monde plié vu de `camera` : la translation
/// du pli en `at`, la rotation de son enroulement (côté) et, avec `tilt`, celle de sa pente (profondeur). Identité à plat.
#[must_use]
pub fn rigid_fold(at: Vec3, camera: &Transform, fold: &WorldFold, tilt: bool) -> Affine3A {
    if !fold.active() {
        return Affine3A::IDENTITY;
    }
    let tuning = FoldTuning::default();
    let to_view = camera.rotation.inverse();
    let v = to_view * (at - camera.translation);
    let lift = camera.rotation * (fold_view(v, fold, &tuning) - v);
    // Pente de la flèche le long de la profondeur : `d(κ·z²)/dz = 2·κ·z`, nulle derrière la caméra et au-delà de `z_max`.
    let depth = -v.z;
    let slope = if tilt && depth > 0.0 && depth < tuning.z_max {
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

/// `PostUpdate`, après les positions absolues et avant la propagation : pose chaque pivot sur le monde plié, ancré à
/// l'origine de sa racine. Sans pli (ou sans caméra du monde), il revient à l'identité.
pub(super) fn fold_bodies(
    fold: Option<Res<WorldFold>>,
    cameras: Query<(&LayerCamera, &Transform), Without<FoldBody>>,
    roots: Query<&Transform, (Without<FoldBody>, Without<LayerCamera>)>,
    mut bodies: Query<(&FoldBody, &ChildOf, &mut Transform)>,
) {
    let fold = fold.as_deref().copied().unwrap_or_default();
    let camera = cameras
        .iter()
        .find(|(layer, _)| layer.0 == Layer::World)
        .map(|(_, t)| *t);
    for (kind, parent, mut body) in &mut bodies {
        let next = match (camera, roots.get(parent.parent())) {
            (Some(camera), Ok(root)) if fold.active() => {
                let root = root.compute_affine();
                let world = rigid_fold(root.translation.into(), &camera, &fold, kind.tilt);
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

    fn fold_world(p: Vec3, camera: &Transform, fold: WorldFold) -> Vec3 {
        let v = camera.rotation.inverse() * (p - camera.translation);
        camera.translation + camera.rotation * fold_view(v, &fold, &FoldTuning::default())
    }

    fn max_fold() -> WorldFold {
        WorldFold::at(1.0, &FoldTuning::default())
    }

    #[test]
    fn la_caisse_rigide_epouse_la_route_pliee() {
        let (fold, camera) = (max_fold(), chase());
        for x in [0.0, 3.0, -6.0] {
            let at = Vec3::new(x, 0.0, 0.0);
            let rigid = rigid_fold(at, &camera, &fold, true);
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
                let gap = (rigid.transform_point3(p) - fold_world(p, &camera, fold)).length();
                assert!(gap < 0.006, "x = {x}, coin {corner} : {gap} m");
            }
        }
        // Le contre-exemple : sans pente, le seul soulèvement du centre laisse les pare-chocs à 2,6 cm de la route.
        let lift = rigid_fold(Vec3::ZERO, &camera, &fold, false).transform_point3(Vec3::ZERO);
        let nose = Vec3::new(0.0, 0.0, -2.3);
        assert!(((nose + lift) - fold_world(nose, &camera, fold)).length() > 0.02);
    }

    #[test]
    fn une_enseigne_debout_monte_sans_basculer() {
        // Enseigne de 60 × 12 m sur un toit à 300 m devant la caméra, face à elle : translation seule.
        let (fold, camera) = (max_fold(), Transform::from_xyz(0.0, 7.0, 0.0));
        let at = Vec3::new(20.0, 40.0, -300.0);
        let rigid = rigid_fold(at, &camera, &fold, false);
        for corner in [
            Vec3::new(-30.0, 0.0, 0.0),
            Vec3::new(30.0, 12.0, 0.0),
            Vec3::new(0.0, 12.0, -0.3),
        ] {
            let p = at + corner;
            let gap = (rigid.transform_point3(p) - fold_world(p, &camera, fold)).length();
            assert!(gap < 0.25, "coin {corner} : {gap} m");
        }
        // Penchée de la pente (14° à 300 m), son sommet partirait de plusieurs mètres.
        let tilted = rigid_fold(at, &camera, &fold, true);
        let top = at + Vec3::new(0.0, 12.0, 0.0);
        assert!((tilted.transform_point3(top) - fold_world(top, &camera, fold)).length() > 2.0);
    }

    #[test]
    fn a_plat_rien_ne_bouge() {
        for tilt in [true, false] {
            let rigid = rigid_fold(Vec3::new(2.0, 0.0, -5.0), &chase(), &WorldFold::default(), tilt);
            assert_eq!(rigid, Affine3A::IDENTITY);
        }
    }

    #[test]
    fn le_pivot_suit_le_pli_en_repere_de_la_racine() {
        let mut app = App::new();
        app.insert_resource(max_fold()).add_systems(Update, fold_bodies);
        app.world_mut().spawn((LayerCamera(Layer::World), chase()));
        // Racine tournée et réduite (la voiture qui apparaît grandit : `sync_scale`).
        let root_t = Transform::from_xyz(1.0, 0.0, 0.0)
            .with_rotation(Quat::from_rotation_y(0.3))
            .with_scale(Vec3::splat(0.5));
        let root = app.world_mut().spawn(root_t).id();
        let body = app
            .world_mut()
            .spawn((FoldBody::LYING, Transform::IDENTITY, ChildOf(root)))
            .id();
        app.update();
        let body_t = *app.world().entity(body).get::<Transform>().expect("pivot");
        let world = root_t.compute_affine() * body_t.compute_affine();
        let expected = rigid_fold(root_t.translation, &chase(), &max_fold(), true) * root_t.compute_affine();
        let p = Vec3::new(0.4, 0.2, -1.0);
        assert!((world.transform_point3(p) - expected.transform_point3(p)).length() < 1e-4);
        // Retour à plat : identité.
        app.insert_resource(WorldFold::default());
        app.update();
        assert_eq!(
            *app.world().entity(body).get::<Transform>().expect("pivot"),
            Transform::IDENTITY
        );
    }
}

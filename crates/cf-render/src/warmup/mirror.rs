//! Les entités de préchauffe : copies de rendu minuscules, posées devant la caméra qui les voit.
//!
//! Un pipeline de matériau est spécialisé quand une entité **visible** passe devant une caméra, pour la combinaison
//! (disposition des sommets, mode alpha, format et MSAA de la caméra…). Pour compiler exactement les pipelines du show,
//! on fait donc voir à chaque caméra une copie de chaque combinaison : même `Mesh3d`, même matériau, mêmes
//! `RenderLayers`, mais réduite et posée au milieu de son volume de vision. Sans masque de visibilité à lever ni
//! système du monde à tromper : les entités du monde (cachées, en pool) ne sont pas touchées.

use std::collections::HashSet;

use bevy::camera::primitives::MeshAabb;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Camera, Projection};
use bevy::pbr::{Material, MeshMaterial3d};
use bevy::prelude::*;

use super::curtain::Curtain;

/// Fraction du volume de vision (en distance) que le rayon d'une copie occupe : assez petite pour ne rien couvrir.
const ANGULAR_SIZE: f32 = 0.05;

/// Une copie de préchauffe. Retirée au passage à `Ready`.
#[derive(Component, Debug, Clone, Copy)]
pub struct WarmEntity {
    /// Rayon de l'enveloppe du maillage (m), pour fixer l'échelle ; 0 si inconnu.
    pub radius: f32,
}

/// Copie une entité de rendu de chaque combinaison (maillage, mode alpha, couches) du matériau `M`.
pub(super) fn mirror_material<M: Material>(world: &mut World) -> Vec<Entity> {
    let sources: Vec<(Handle<Mesh>, Handle<M>, RenderLayers)> = world
        .query_filtered::<(&Mesh3d, &MeshMaterial3d<M>, Option<&RenderLayers>), (Without<WarmEntity>, Without<Curtain>)>()
        .iter(world)
        .map(|(mesh, material, layers)| (mesh.0.clone(), material.0.clone(), layers.cloned().unwrap_or_default()))
        .collect();
    let mut seen = HashSet::new();
    let mut picked = Vec::new();
    {
        let meshes = world.resource::<Assets<Mesh>>();
        let Some(materials) = world.get_resource::<Assets<M>>() else {
            return Vec::new();
        };
        for (mesh_handle, material_handle, layers) in sources {
            let (Some(mesh), Some(material)) = (meshes.get(&mesh_handle), materials.get(&material_handle)) else {
                continue;
            };
            // Un maillage `RENDER_WORLD` seul a rendu ses sommets au monde de rendu dès sa première image : ses
            // attributs ne sont plus lisibles ici (la préchauffe passe après plusieurs images de chargement). On ne
            // sait alors plus quelle disposition il partage avec les autres : il a sa propre copie (une de trop au
            // pire, jamais un pipeline oublié).
            let layout = match mesh.try_attributes() {
                Ok(attributes) => format!(
                    "{:?}",
                    attributes.map(|(attribute, _)| attribute.name).collect::<Vec<_>>()
                ),
                Err(_) => format!("extrait:{:?}", mesh_handle.id()),
            };
            let key = format!(
                "{:?}|{layout}|{:?}|{layers:?}",
                mesh.primitive_topology(),
                material.alpha_mode()
            );
            if !seen.insert(key) {
                continue;
            }
            let radius = mesh.get_aabb().map_or(0.0, |aabb| aabb.half_extents.length());
            picked.push((mesh_handle, material_handle, layers, radius));
        }
    }
    picked
        .into_iter()
        .map(|(mesh, material, layers, radius)| {
            world
                .spawn((
                    Name::new("préchauffe"),
                    WarmEntity { radius },
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    layers,
                    Transform::default(),
                    Visibility::Visible,
                ))
                .id()
        })
        .collect()
}

/// Distance à laquelle poser une copie devant une caméra : au milieu (géométrique) de son volume de vision.
fn view_distance(projection: &Projection) -> f32 {
    let (near, far) = match projection {
        Projection::Perspective(p) => (p.near, p.far),
        Projection::Orthographic(o) => (o.near, o.far),
        Projection::Custom(_) => (0.1, 100.0),
    };
    if near > 0.0 {
        (near * far).sqrt()
    } else {
        // Caméra orthographique à plans symétriques (la 2D) : le milieu.
        f32::midpoint(near, far)
    }
}

/// Images passées devant chaque caméra avant de passer à la suivante : la visibilité calculée une image est extraite et
/// spécialisée à la même image ; deux images laissent une marge. Un tour complet reste sous `STABLE_FRAMES`.
const FRAMES_PER_CAMERA: usize = 2;

/// Pose chaque copie au milieu du volume de vision des caméras actives qui partagent une de ses couches, **l'une après
/// l'autre** : un pipeline se spécialise par caméra (format, MSAA, prépasses). S'en tenir à la première laissait au
/// hasard de l'ordre des archétypes, qui change d'un binaire à l'autre, le choix entre la caméra du monde et les écrans
/// de la voiture ; l'autre compilait alors ses pipelines en plein show.
///
/// Rejouée à chaque image de chargement : les caméras bougent (réalisateur, point suivi). Une copie sans caméra
/// correspondante reste où elle est (elle n'est alors vue de personne, aucun pipeline à compiler pour elle).
pub(super) fn place_warm_entities(
    cameras: Query<(&Camera, &GlobalTransform, &Projection, Option<&RenderLayers>), Without<Curtain>>,
    mut warm: Query<(&WarmEntity, &RenderLayers, &mut Transform)>,
    mut frame: Local<usize>,
) {
    let turn = *frame / FRAMES_PER_CAMERA;
    *frame = frame.wrapping_add(1);
    for (entity, layers, mut transform) in &mut warm {
        let seeing = || {
            cameras.iter().filter(|(camera, _, _, camera_layers)| {
                camera.is_active && camera_layers.cloned().unwrap_or_default().intersects(layers)
            })
        };
        let count = seeing().count();
        if count == 0 {
            continue;
        }
        let Some((_, camera_transform, projection, _)) = seeing().nth(turn % count) else {
            continue;
        };
        let distance = view_distance(projection);
        let scale = if entity.radius > 1e-4 {
            ANGULAR_SIZE * distance / entity.radius
        } else {
            ANGULAR_SIZE * distance
        };
        transform.translation = camera_transform.translation() + camera_transform.forward() * distance;
        transform.scale = Vec3::splat(scale);
    }
}

#[cfg(test)]
mod tests {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    use super::*;

    fn triangle(usage: RenderAssetUsages) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, usage)
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            )
            .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
    }

    /// Crash de la 0.1.108 : un maillage `RENDER_WORLD` seul, déjà rendu une image (donc extrait) avant la préchauffe,
    /// faisait paniquer `Mesh::attributes`. La préchauffe doit le copier quand même, avec son enveloppe.
    #[test]
    fn un_maillage_deja_extrait_vers_le_rendu_ne_fait_pas_paniquer_la_prechauffe() {
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        let mut extracted = triangle(RenderAssetUsages::RENDER_WORLD);
        // Ce que fait l'extraction : les sommets partent au monde de rendu, l'enveloppe reste.
        extracted.take_gpu_data().expect("extraction simulée");
        let fresh = triangle(RenderAssetUsages::default());
        let (extracted, fresh) = {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            (meshes.add(extracted), meshes.add(fresh))
        };
        let material = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        for mesh in [extracted, fresh] {
            world.spawn((Mesh3d(mesh), MeshMaterial3d(material.clone())));
        }
        let copies = mirror_material::<StandardMaterial>(&mut world);
        assert_eq!(copies.len(), 2, "le maillage extrait a sa propre copie");
        let radii: Vec<f32> = copies
            .iter()
            .filter_map(|&e| world.get::<WarmEntity>(e))
            .map(|w| w.radius)
            .collect();
        assert!(
            radii.iter().all(|r| *r > 0.1),
            "enveloppe connue même après extraction : {radii:?}"
        );
    }

    #[test]
    fn la_distance_est_dans_le_volume_de_vision() {
        let perspective = Projection::Perspective(PerspectiveProjection {
            near: 0.1,
            far: 2_600.0,
            ..default()
        });
        let d = view_distance(&perspective);
        assert!(d > 0.1 && d < 2_600.0, "d = {d}");
        let overlay = Projection::Orthographic(OrthographicProjection {
            near: -1_000.0,
            far: 1_000.0,
            ..OrthographicProjection::default_3d()
        });
        assert!(view_distance(&overlay).abs() < f32::EPSILON);
    }

    /// Une copie passe devant **toutes** les caméras actives de sa couche, quel que soit leur ordre, en moins d'images
    /// que la préchauffe n'en attend sans nouveau pipeline avant d'ouvrir.
    #[test]
    fn chaque_copie_passe_devant_toutes_les_cameras_de_sa_couche() {
        let mut app = App::new();
        app.add_systems(Update, place_warm_entities);
        let camera = |x: f32, layers: RenderLayers, is_active: bool| {
            (
                Camera { is_active, ..default() },
                Projection::Perspective(PerspectiveProjection::default()),
                GlobalTransform::from_xyz(x, 0.0, 0.0),
                layers,
            )
        };
        app.world_mut().spawn(camera(1_000.0, RenderLayers::layer(1), true));
        app.world_mut()
            .spawn(camera(2_000.0, RenderLayers::from_layers(&[0, 1]), true));
        app.world_mut().spawn(camera(3_000.0, RenderLayers::layer(1), false));
        app.world_mut().spawn(camera(4_000.0, RenderLayers::layer(2), true));
        let copy = app
            .world_mut()
            .spawn((WarmEntity { radius: 1.0 }, RenderLayers::layer(1), Transform::default()))
            .id();
        let mut seen = HashSet::new();
        for _ in 0..super::super::plugin::STABLE_FRAMES {
            app.update();
            if let Some(at) = app.world().get::<Transform>(copy) {
                seen.insert(at.translation.x.round() as i32);
            }
        }
        assert_eq!(seen, HashSet::from([1_000, 2_000]));
    }
}

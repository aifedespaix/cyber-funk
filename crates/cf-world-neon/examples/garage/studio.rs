//! Le studio : la voiture seule sur un sol gris.
//!
//! Rien n'est caché ni retiré du monde : la caméra de la couche monde regarde simplement une autre couche de rendu, où
//! seuls la voiture (avec son conducteur, sa traînée, sa fumée), la pluie et le studio ont leur place. Revenir à la route
//! ne fait que rendre sa couche à la caméra ; aucun système du show ne s'en aperçoit.

use bevy::camera::visibility::RenderLayers;
use bevy::math::DVec3;
use bevy::prelude::*;
use cf_render::layers::WORLD_INDEX;
use cf_render::{AbsolutePosition, Layer, LayerCamera, LayerOpacity};
use cf_world_neon::car::Car;
use cf_world_neon::car::effects::{CarSmoke, CarTrail};
use cf_world_neon::weather::Rain;

use crate::bench::{Bench, Decor};

/// Couche de rendu du studio : hors des quatre couches du rig et de ses deux compositeurs (0 à 5).
const STUDIO_INDEX: usize = 8;
/// Rayon du sol et du fond, m.
const RADIUS_M: f32 = 120.0;
/// Fondu de la lampe, s (règle 7 : jamais de saut de lumière).
const LAMP_S: f32 = 0.6;
/// Éclairement des deux lampes du studio, lux : devant à droite, derrière à gauche.
const LAMPS_LUX: [f32; 2] = [2600.0, 1100.0];

/// Le sol et le fond : ils suivent la voiture.
#[derive(Component, Debug)]
pub(crate) struct StudioSet;

/// Une lampe du studio et son éclairement.
#[derive(Component, Debug)]
pub(crate) struct StudioLamp(f32);

/// `Startup` : le sol, le fond, les lampes.
pub(crate) fn spawn_studio(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let layer = || RenderLayers::layer(STUDIO_INDEX);
    commands.spawn((
        Name::new("studio : sol"),
        StudioSet,
        AbsolutePosition::default(),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(RADIUS_M * 2.0, RADIUS_M * 2.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.12, 0.12, 0.125),
            perceptual_roughness: 0.85,
            ..default()
        })),
        layer(),
    ));
    commands.spawn((
        Name::new("studio : fond"),
        StudioSet,
        AbsolutePosition::default(),
        Mesh3d(meshes.add(Sphere::new(RADIUS_M))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.018, 0.018, 0.02),
            unlit: true,
            cull_mode: None,
            ..default()
        })),
        layer(),
    ));
    let from = [Vec3::new(3.0, 5.0, -4.0), Vec3::new(-4.0, 3.5, 4.0)];
    for (lux, at) in LAMPS_LUX.into_iter().zip(from) {
        commands.spawn((
            Name::new("studio : lampe"),
            StudioLamp(lux),
            DirectionalLight {
                illuminance: 0.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(at).looking_at(Vec3::ZERO, Vec3::Y),
            layer(),
        ));
    }
}

/// Les racines de ce qui se voit dans le studio, en plus du studio lui-même.
type Shown = Or<(With<Car>, With<CarTrail>, With<CarSmoke>, With<Rain>)>;

/// `CfSet::Present` : ajoute la couche du studio à la voiture et à tout ce qui en descend. Repassé à chaque image : un
/// changement de voiture repose toutes ses pièces.
pub(crate) fn tag_car(
    mut commands: Commands,
    roots: Query<Entity, Shown>,
    children: Query<&Children>,
    layers: Query<&RenderLayers>,
) {
    let both = RenderLayers::from_layers(&[WORLD_INDEX, STUDIO_INDEX]);
    let world = Layer::World.render_layers();
    for root in &roots {
        for entity in std::iter::once(root).chain(children.iter_descendants(root)) {
            if layers.get(entity).is_ok_and(|current| *current == world) {
                commands.entity(entity).insert(both.clone());
            }
        }
    }
}

/// `CfSet::Present` : donne à la caméra du monde la couche du décor choisi, éteint le ciel dans le studio, fait suivre
/// le sol et règle la lampe.
pub(crate) fn apply_decor(
    time: Res<Time>,
    bench: Res<Bench>,
    mut opacity: ResMut<LayerOpacity>,
    mut cameras: Query<(&LayerCamera, &mut RenderLayers)>,
    cars: Query<&AbsolutePosition, (With<Car>, Without<StudioSet>)>,
    mut set: Query<&mut AbsolutePosition, With<StudioSet>>,
    mut lamps: Query<(&StudioLamp, &mut DirectionalLight, &mut Visibility)>,
    mut level: Local<f32>,
) {
    let studio = bench.decor == Decor::Studio;
    let wanted = if studio {
        RenderLayers::layer(STUDIO_INDEX)
    } else {
        Layer::World.render_layers()
    };
    for (camera, mut layers) in &mut cameras {
        if camera.0 == Layer::World {
            layers.set_if_neq(wanted.clone());
        }
    }
    let sky = if studio { 0.0 } else { 1.0 };
    if (opacity.get(Layer::Background) - sky).abs() > f32::EPSILON {
        opacity.set(Layer::Background, sky);
    }
    if let Ok(car) = cars.single() {
        for mut position in &mut set {
            position.set_if_neq(AbsolutePosition(DVec3::new(car.0.x, 0.0, car.0.z)));
        }
    }
    let target = if bench.lamp { 1.0 } else { 0.0 };
    let step = time.delta_secs() / LAMP_S;
    *level += (target - *level).clamp(-step, step);
    for (lamp, mut light, mut visibility) in &mut lamps {
        let lux = lamp.0 * *level;
        if (light.illuminance - lux).abs() > f32::EPSILON {
            light.illuminance = lux;
        }
        // Sur la route et en ville, la lampe n'existe pas : la voiture porte aussi la couche du studio.
        visibility.set_if_neq(if studio && lux > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

//! L'ouverture du quartier, appelée par `NeonWorld::setup` : maillages, matériaux, familles de pièces du streaming et
//! entité d'horizon. Tout est créé ici, une fois ; rien en show.

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::ecs::world::World as EcsWorld;
use bevy::math::Vec3A;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use cf_render::{BackgroundLayer, PieceRegistry, WorldLayer};

use super::cull::HyperCullFamilies;
use super::material::{HyperMaterial, Kind, tag};
use super::meshes;
use super::plan::{CAPACITY, HyperFamilies};
use super::systems::HyperAssets;

/// Rayon (m) et hauteur (m) de la bande d'horizon, dans la couche de fond (la voûte a 1 000 m de rayon).
pub const HORIZON_RADIUS_M: f32 = 900.0;
const HORIZON_HEIGHT_M: f32 = 320.0;

/// Le volume d'une pièce du tube en repère du maillage : la section (rayon ≤ 1), la respiration (+15 %) et la courbure
/// saturée (15 m de côté, 10 m vers le bas, rapportés au rayon de 30 m).
fn tube_aabb() -> Aabb {
    Aabb {
        center: Vec3A::ZERO,
        half_extents: Vec3A::new(1.15 + 0.5, 1.15 + 0.34, 0.5),
    }
}

/// Le tore : grand rayon 0,82, petit rayon 0,18 gonflé jusqu'à ×1,6.
fn torus_aabb() -> Aabb {
    Aabb {
        center: Vec3A::ZERO,
        half_extents: Vec3A::new(1.15, 0.32, 1.15),
    }
}

/// L'arc : de 0 à 1 le long de x, écart du bruit jusqu'à ±3 m (et ±1,8 m en z) sur un ruban de ±0,35 m.
fn arc_aabb() -> Aabb {
    Aabb {
        center: Vec3A::new(0.5, 0.0, 0.0),
        half_extents: Vec3A::new(0.5, 3.5, 2.0),
    }
}

/// Crée maillages, matériaux, familles et horizon. `None` sans `Assets<HyperMaterial>` (tests sans rendu).
pub fn setup(ecs: &mut EcsWorld, pieces: &mut PieceRegistry, block: &Handle<Mesh>) -> Option<HyperFamilies> {
    let mut materials = ecs.get_resource_mut::<Assets<HyperMaterial>>()?;
    let opaque = materials.add(HyperMaterial::default());
    let opaque_cap = opaque.clone();
    let additive = materials.add(HyperMaterial {
        additive: true,
        ..HyperMaterial::default()
    });
    let additive_colossus = additive.clone();
    let horizon_material = materials.add(HyperMaterial {
        additive: true,
        ..HyperMaterial::default()
    });
    let mut meshes_assets = ecs.get_resource_mut::<Assets<Mesh>>()?;
    let tube = meshes_assets.add(meshes::tube());
    let arc = meshes_assets.add(meshes::arc_strip());
    let disc = meshes_assets.add(Circle::new(1.0));
    let torus = meshes_assets.add(Torus::new(0.64, 1.0));
    let fog = crate::scenery::fog_range();
    let deformed = |mesh: &Handle<Mesh>, material: &Handle<HyperMaterial>, aabb: Aabb| {
        (
            WorldLayer,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            fog.clone(),
            aabb,
            NoAutoAabb,
        )
    };
    let plain = |mesh: &Handle<Mesh>| {
        (
            WorldLayer,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(opaque.clone()),
            fog.clone(),
        )
    };
    let families = HyperFamilies {
        wall: pieces.add("tube : paroi", CAPACITY[0], deformed(&tube, &opaque, tube_aabb())),
        rib: pieces.add("tube : nervures", CAPACITY[1], deformed(&tube, &opaque, tube_aabb())),
        card: pieces.add("tube : bouche", CAPACITY[2], deformed(&disc, &additive, tube_aabb())),
        block: pieces.add("plaine : sol et pylônes", CAPACITY[3], plain(block)),
        cable: pieces.add("plaine : câbles", CAPACITY[4], plain(block)),
        arc: pieces.add("plaine : arcs", CAPACITY[5], deformed(&arc, &additive, arc_aabb())),
        torus: pieces.add(
            "plaine : générateur",
            CAPACITY[6],
            deformed(&torus, &opaque, torus_aabb()),
        ),
    };
    // L'horizon : la bande du tube unité, couchée (axe vertical), autour de la caméra de fond. Son `Aabb` est celui du
    // maillage (aucune déformation au vertex pour cette sorte).
    let horizon = ecs
        .spawn((
            BackgroundLayer,
            Mesh3d(tube),
            MeshMaterial3d(horizon_material.clone()),
            MeshTag::new(tag(Kind::Horizon, 0, 0)),
            Transform {
                translation: Vec3::new(0.0, HORIZON_HEIGHT_M / 2.0 - 40.0, 0.0),
                rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                scale: Vec3::new(HORIZON_RADIUS_M, HORIZON_RADIUS_M, HORIZON_HEIGHT_M),
            },
            Name::new("Hyper-Transit : horizon"),
            Visibility::Hidden,
        ))
        .id();
    ecs.insert_resource(HyperAssets {
        opaque,
        additive,
        horizon: horizon_material,
        horizon_entity: horizon,
    });
    let caps = [(); 2].map(|()| {
        ecs.spawn((
            WorldLayer,
            Mesh3d(disc.clone()),
            MeshMaterial3d(opaque_cap.clone()),
            MeshTag::new(tag(Kind::Cap, 0, 0)),
            tube_aabb(),
            NoAutoAabb,
            Transform::from_scale(Vec3::splat(crate::hyper::TUBE_RADIUS_M * 1.3)),
            Visibility::Hidden,
            Name::new("Hyper-Transit : fond de tube"),
        ))
        .id()
    });
    // Le colosse (C9) : quinze capsules créées à l'ouverture, cachées ; `colossus_sys` les pose et les montre.
    let capsule = ecs
        .get_resource_mut::<Assets<Mesh>>()
        .map(|mut meshes| meshes.add(Capsule3d::new(1.0, 2.0)));
    if let Some(capsule) = capsule {
        let bones = std::array::from_fn(|i| {
            ecs.spawn((
                WorldLayer,
                Mesh3d(capsule.clone()),
                MeshMaterial3d(additive_colossus.clone()),
                MeshTag::new(tag(Kind::Colossus, i as u32, 0)),
                Transform::default(),
                Visibility::Hidden,
                Name::new("Colosse holographique"),
            ))
            .id()
        });
        ecs.insert_resource(super::colossus_sys::ColossusRig { bones });
    }
    ecs.insert_resource(HyperCullFamilies(families));
    ecs.insert_resource(super::cull::TubeCaps(caps));
    Some(families)
}

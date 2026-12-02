//! C5 : la ville procédurale (Ruche, Monolithes, Fonderie) dans une vraie `App` Bevy, sans rendu. Elle se pose dans les
//! réserves du streaming, sans créer d'entité en régime établi, et aucune pièce ne porte `NoFrustumCulling` (leur `Aabb`
//! est élargi des déformations au vertex).

#![allow(clippy::expect_used, clippy::panic)]

use std::time::Duration;

use bevy::camera::primitives::Aabb;
// Le composant n'est importé que pour vérifier qu'aucune pièce ne le porte : leur `Aabb` est élargi à la main.
use bevy::camera::visibility::NoFrustumCulling;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use cf_render::ChunkStream;
use cf_render::streaming::StreamedPiece;
use cf_runtime::CorePlugin;
use cf_show::district::{DistrictId, DistrictKind};
use cf_world_neon::scenery::SceneryAssets;
use cf_world_neon::scenery::city::{CITY_POOL, DEFORM_HALF_EXTENTS, MAX_CITY_PARTS};
use cf_world_neon::{ChasePlugin, NeonWorld, NeonWorldPlugin, RunnerConfig};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        TransformPlugin,
        CorePlugin,
        NeonWorldPlugin::embedded(),
        ChasePlugin {
            config: RunnerConfig {
                start_z_m: 0.0,
                speed_mps: 80.0,
            },
        },
    ))
    .init_asset::<Image>()
    .init_asset::<Mesh>()
    .init_asset::<StandardMaterial>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(16_667)));
    app
}

#[test]
fn la_ville_procedurale_se_recycle_sans_creer_d_entite() {
    let mut app = app();
    for _ in 0..10 {
        app.update();
    }
    let entities = app.world().entities().len();
    let city_family = app.world().resource::<SceneryAssets>().city_pieces;
    for kind in [DistrictKind::Hive, DistrictKind::Monolith, DistrictKind::Foundry] {
        {
            let mut world = app.world_mut().resource_mut::<NeonWorld>();
            world.set_districts_active(true);
            assert!(world.push_district(i64::MIN + 10, i64::MIN + 100, DistrictId { kind, variant: 0 }, 0));
        }
        app.world_mut().resource_mut::<ChunkStream<NeonWorld>>().replan_all();
        for _ in 0..300 {
            app.update();
        }
        let shown = {
            let stream = app.world().resource::<ChunkStream<NeonWorld>>();
            let mut entities = Vec::new();
            // Tous les emplacements du pool (`filled` ne rend que les tronçons remplis à cette image) : famille
            // partagée, chacun n'a que les pièces que son plan place.
            for slot in 0..stream.layout().count() as usize {
                assert!(stream.pieces(slot, city_family).len() <= MAX_CITY_PARTS);
                entities.extend_from_slice(stream.pieces(slot, city_family));
            }
            assert!(entities.len() <= CITY_POOL as usize);
            let shown = entities
                .iter()
                .filter(|e| {
                    app.world()
                        .get::<Visibility>(**e)
                        .is_some_and(|v| *v != Visibility::Hidden)
                })
                .count();
            // La Ruche a des centaines de pièces sous 2 px : le LOD par taille projetée en cache (`city::lod`).
            if kind == DistrictKind::Hive {
                assert!(
                    entities.len() - shown > 200,
                    "LOD : {} cachées sur {}",
                    entities.len() - shown,
                    entities.len()
                );
            }
            shown
        };
        let world = app.world().resource::<NeonWorld>();
        let generated: usize = (0..40)
            .map(|k| {
                cf_world_neon::scenery::layout::Row::generate(k, world.scenery())
                    .city_parts()
                    .len()
            })
            .sum();
        assert!(
            shown > 50,
            "{kind:?} : la ville procédurale est là ({shown} pièces, {generated} générées, actifs {}, plan {:?}, stats {:?})",
            world.scenery().districts_active(),
            world.scenery().districts(),
            app.world().resource::<cf_render::StreamStats>()
        );
        assert_eq!(app.world().entities().len(), entities, "{kind:?} : aucune entité créée");
        let stats = app.world().resource::<cf_render::StreamStats>();
        assert_eq!(
            stats.pieces_refused, 0,
            "{kind:?} : le réservoir partagé suffit ({stats:?})"
        );
    }
    // Aucune pièce sans culling : l'`Aabb` élargi des déformations suffit (règle 6).
    let mut unculled = app
        .world_mut()
        .query_filtered::<(), (With<StreamedPiece>, With<NoFrustumCulling>)>();
    assert_eq!(unculled.iter(app.world()).count(), 0);
    // L'`Aabb` des pièces procédurales est celui, élargi, posé à la main.
    let stream = app.world().resource::<ChunkStream<NeonWorld>>();
    let first = (0..stream.layout().count() as usize)
        .find_map(|slot| stream.pieces(slot, city_family).first().copied())
        .expect("au moins une pièce procédurale prêtée");
    let aabb = app.world().get::<Aabb>(first).expect("aabb");
    assert_eq!(aabb.half_extents.to_array(), DEFORM_HALF_EXTENTS);
}

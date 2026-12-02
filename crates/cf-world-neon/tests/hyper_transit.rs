//! C7 : le quartier Hyper-Transit dans une vraie `App` Bevy, sans rendu. Il se pose dans les réserves du streaming sans
//! créer d'entité en régime établi ; au milieu du tube, aucune rangée extérieure n'est active ; aucune pièce ne porte
//! `NoFrustumCulling`.

#![allow(clippy::expect_used, clippy::panic)]

use std::time::Duration;

// Importé pour vérifier qu'aucune pièce ne le porte : leur `Aabb` est élargi à la main.
use bevy::camera::visibility::NoFrustumCulling;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use cf_render::streaming::StreamedPiece;
use cf_render::{AbsolutePosition, ChunkStream};
use cf_runtime::CorePlugin;
use cf_show::district::{DistrictId, DistrictKind};
use cf_world_neon::hyper::cull::TubeCut;
use cf_world_neon::hyper::layout::{APPROACH_ROWS, TUBE_ROWS};
use cf_world_neon::hyper::{Zone, zone_at};
use cf_world_neon::signs::rig::SignUnitIndex;
use cf_world_neon::traffic::render::TrafficBody;
use cf_world_neon::{ChasePlugin, NeonWorld, NeonWorldPlugin, RunnerConfig};

const SPEED: f64 = 120.0;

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
                speed_mps: SPEED,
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
fn le_tube_se_recycle_et_coupe_l_exterieur_en_son_milieu() {
    let mut app = app();
    for _ in 0..10 {
        app.update();
    }
    let entities = app.world().entities().len();
    {
        let mut world = app.world_mut().resource_mut::<NeonWorld>();
        world.set_districts_active(true);
        let id = DistrictId {
            kind: DistrictKind::Tunnel,
            variant: 0,
        };
        assert!(world.push_district(i64::MIN + 10, i64::MIN + 100, id, 0));
    }
    app.world_mut().resource_mut::<ChunkStream<NeonWorld>>().replan_all();
    // Le milieu du premier tube : rangée APPROACH_ROWS + TUBE_ROWS/2, à 26 m la rangée.
    let middle_m = (APPROACH_ROWS + TUBE_ROWS / 2) as f64 * 26.0 + 13.0;
    let frames = (middle_m / SPEED * 60.0) as usize;
    for _ in 0..frames {
        app.update();
    }
    assert_eq!(
        app.world().entities().len(),
        entities,
        "aucune entité créée en régime établi"
    );

    let stream = app.world().resource::<ChunkStream<NeonWorld>>();
    let world = app.world().resource::<NeonWorld>();
    let focus = stream.focus();
    let index = (-focus.z / 26.0).floor() as i64;
    let plan = world.scenery().districts();
    assert!(
        matches!(zone_at(plan, index), Zone::Tube { depth } if depth > 20),
        "la voiture est au cœur du tube : rangée {index}, {:?}",
        zone_at(plan, index)
    );
    let (mut outside, mut tube_shown) = (0, 0);
    for chunk in stream.live().iter() {
        let slot = stream.slot_of(chunk.index).expect("emplacement");
        let root = stream.root(slot).expect("racine");
        let visible = app
            .world()
            .get::<Visibility>(root)
            .is_some_and(|v| *v != Visibility::Hidden);
        if zone_at(plan, chunk.index).is_tube() {
            tube_shown += usize::from(visible);
        } else {
            outside += 1;
            assert!(!visible, "rangée extérieure {} active au milieu du tube", chunk.index);
        }
    }
    assert!(outside > 0, "la fenêtre déborde du tube : le test a une valeur");
    assert!(tube_shown > 20, "le tube proche reste dessiné ({tube_shown})");
    // Ce qui n'est pas une pièce de tronçon suit la même coupe : véhicules et enseignes de route des rangées coupées
    // sont cachés (C7 les laissait dessinés).
    let cut = app.world().resource::<TubeCut>().clone();
    assert!(!cut.hides(focus.z), "la rangée de la voiture n'est pas coupée");
    assert!(
        cut.hides(focus.z - 1_500.0) && cut.hides(focus.z + 1_500.0),
        "hors fenêtre : coupé"
    );
    // Sans spectacle, la flotte et les enseignes restent au repos (cachées) : la boucle garde le contrat quand il y en a,
    // la coupe elle-même est prouvée par `cull::tests::la_coupe_cache_ce_que_cachent_les_rangees`.
    let mut shown = app
        .world_mut()
        .query_filtered::<(&AbsolutePosition, &Visibility), Or<(With<TrafficBody>, With<SignUnitIndex>)>>();
    for (position, visibility) in shown.iter(app.world()) {
        if cut.hides(position.0.z) {
            assert_eq!(
                *visibility,
                Visibility::Hidden,
                "objet dessiné dans une rangée coupée en {}",
                position.0
            );
        }
    }
    // Aucune pièce sans culling : l'`Aabb` élargi des déformations suffit (règle 6).
    let mut unculled = app
        .world_mut()
        .query_filtered::<(), (With<StreamedPiece>, With<NoFrustumCulling>)>();
    assert_eq!(unculled.iter(app.world()).count(), 0);
}

/// Revue C5-C7 : les arches cachées au cœur du tube reviennent dès que la coupe les libère, sans attendre que le plan
/// de route change (C7 les cachait dans `cull_tunnel` et rien ne les rendait : sans la correction, l'arche en
/// z ≈ −1 203 m reste cachée hors de la coupe).
#[test]
fn les_arches_reviennent_a_la_sortie_du_tube() {
    use cf_world_neon::RoutePlan;
    use cf_world_neon::hyper::layout::{GAP_ROWS, PERIOD_ROWS};
    use cf_world_neon::scenery::arches::ArchPool;
    let mut app = app();
    for _ in 0..10 {
        app.update();
    }
    {
        let mut world = app.world_mut().resource_mut::<NeonWorld>();
        world.set_districts_active(true);
        let id = DistrictId {
            kind: DistrictKind::Tunnel,
            variant: 0,
        };
        assert!(world.push_district(i64::MIN + 10, i64::MIN + 100, id, 0));
    }
    app.world_mut().resource_mut::<ChunkStream<NeonWorld>>().replan_all();
    // Du départ à la fin de la troisième plaine : trois tubes traversés.
    let end_m = (APPROACH_ROWS + 2 * PERIOD_ROWS + TUBE_ROWS + GAP_ROWS) as f64 * 26.0;
    let frames = (end_m / SPEED * 60.0) as usize;
    let mut checked = 0;
    let mut previous = TubeCut::default();
    for _ in 0..frames {
        app.update();
        let world = app.world();
        let cut = world.resource::<TubeCut>();
        let plan = world.resource::<RoutePlan>();
        let pool = world.resource::<ArchPool>();
        for (slot, bridge) in plan.bridges.slots().iter().enumerate() {
            let Some(bridge) = bridge else { continue };
            for &entity in &pool.entities()[slot * 3..slot * 3 + 3] {
                let visible = world
                    .get::<Visibility>(entity)
                    .is_some_and(|v| *v != Visibility::Hidden);
                // Une image de retard à la coupe (lue avant `cull_tunnel`) : on ne juge qu'une coupe stable.
                if cut.hides(bridge.z) != previous.hides(bridge.z) {
                    continue;
                }
                if cut.hides(bridge.z) {
                    assert!(!visible, "arche dessinée dans une rangée coupée en {}", bridge.z);
                } else {
                    checked += 1;
                    assert!(visible, "arche en {} restée cachée hors de la coupe", bridge.z);
                }
            }
        }
        previous = cut.clone();
    }
    assert!(checked > 0, "le test a une valeur : {checked} vues");
}

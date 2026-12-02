//! Familles partagées du streaming dans une vraie `App` : un réservoir unique prêté aux tronçons qui en placent, sans
//! créer d'entité, chaque pièce sous la racine du tronçon qui l'affiche.

#![allow(clippy::expect_used)]

use bevy::ecs::system::SystemParamItem;
use bevy::ecs::world::World as EcsWorld;
use bevy::math::DVec3;
use bevy::prelude::*;
use cf_render::{
    AbsolutePosition, ChunkInfo, ChunkPlan, ChunkStream, PieceRegistry, Replan, StreamFocus, StreamLayout, StreamStats,
    World, WorldError, WorldPlugin,
};
use cf_render::{streaming::ArchetypeId, streaming::ChunkRoot, streaming::StreamedPiece};
use cf_render::{world::SubjectContext, world::SubjectSink};
use cf_runtime::CorePlugin;
use cf_show::model::ShowGates;

/// Un tronçon sur `EVERY` place `PER_CHUNK` pièces partagées, et chaque tronçon une pièce ordinaire.
const EVERY: i64 = 4;
const PER_CHUNK: u16 = 6;

#[derive(Resource, Clone, Debug)]
struct RareWorld {
    pooled: u32,
    family: ArchetypeId,
    shared: ArchetypeId,
}

impl World for RareWorld {
    const ID: &'static str = "rare";
    type SubjectParam = ();

    fn layout(&self) -> StreamLayout {
        StreamLayout {
            chunk_length_m: 26.0,
            behind: 8,
            ahead: 11,
            seed: 0,
        }
    }

    fn setup(&mut self, _: &mut EcsWorld, pieces: &mut PieceRegistry) -> Result<(), WorldError> {
        self.family = pieces.add("ordinaire", 1, Transform::default());
        self.shared = pieces.add_shared("partagée", PER_CHUNK, self.pooled, Transform::default());
        Ok(())
    }

    fn plan_chunk(&self, chunk: &ChunkInfo, plan: &mut ChunkPlan) {
        plan.push(self.family, Transform::default(), 0);
        if chunk.index.rem_euclid(EVERY) == 0 {
            for k in 0..PER_CHUNK {
                plan.push(
                    self.shared,
                    Transform::from_xyz(f32::from(k), 0.0, -1.0),
                    chunk.index as u32,
                );
            }
        }
    }

    fn apply_gates(&mut self, _: &ShowGates) -> Replan {
        Replan::Keep
    }

    fn subjects(&self, _: &SubjectContext<'_>, &(): &SystemParamItem<'_, '_, ()>, _: &mut SubjectSink<'_>) {}
}

fn app(pooled: u32) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        CorePlugin,
        WorldPlugin::new(RareWorld {
            pooled,
            family: ArchetypeId::default(),
            shared: ArchetypeId::default(),
        }),
    ))
    .init_resource::<Assets<Mesh>>()
    .init_resource::<Assets<StandardMaterial>>();
    let car = app.world_mut().spawn((StreamFocus, AbsolutePosition::default())).id();
    (app, car)
}

fn drive(app: &mut App, car: Entity, z: f64) {
    if let Some(mut position) = app.world_mut().get_mut::<AbsolutePosition>(car) {
        position.0 = DVec3::new(0.0, 0.0, z);
    }
    app.update();
}

/// Vérifie chaque pièce partagée affichée : sous la racine de son tronçon, avec le tag (index) de ce tronçon et la
/// position absolue qui va avec. Rend leur nombre.
fn check_shared(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut roots = world.query::<(Entity, &ChunkRoot, &AbsolutePosition)>();
    let roots: Vec<_> = roots.iter(world).map(|(e, r, p)| (e, r.slot, p.0)).collect();
    let mut pieces = world.query::<(&StreamedPiece, &Visibility, &ChildOf, &bevy::mesh::MeshTag)>();
    let mut shown = 0;
    for (piece, visibility, parent, tag) in pieces.iter(world) {
        if piece.archetype.index() != 1 || *visibility == Visibility::Hidden {
            continue;
        }
        let &(_, slot, anchor) = roots
            .iter()
            .find(|(e, ..)| *e == parent.parent())
            .expect("une pièce partagée est sous une racine de tronçon");
        assert_eq!(slot, piece.slot, "l'emplacement noté est celui du parent");
        let index = (-anchor.z / 26.0).round() as i64;
        assert_eq!(
            i64::from(tag.value.cast_signed()),
            index,
            "la pièce affiche le tronçon de sa racine"
        );
        assert_eq!(index.rem_euclid(EVERY), 0);
        shown += 1;
    }
    shown
}

#[test]
fn le_reservoir_partage_suit_la_fenetre_sans_creer_d_entite() {
    // Fenêtre de 20 tronçons, un sur quatre en place 6 : 5 × 6 = 30 au plus, pour 120 en familles ordinaires.
    let (mut app, car) = app(30);
    drive(&mut app, car, 0.0);
    drive(&mut app, car, 0.0);
    let entities = app.world().entities().len();
    let stats = *app.world().resource::<StreamStats>();
    assert_eq!(stats.pieces_pooled, 20 + 30, "20 ordinaires + le réservoir, pas 20 × 6");
    assert_eq!(check_shared(&mut app), 30);
    let mut z = 0.0;
    for step in 0..400 {
        // Vitesses variées, dont des sauts de plusieurs tronçons dans une image (recyclage dans le désordre).
        z -= [7.0, 26.0, 61.0, 130.0][step % 4];
        drive(&mut app, car, z);
        app.update();
        let shown = check_shared(&mut app);
        assert!((25..=30).contains(&shown), "image {step} : {shown} pièces partagées");
    }
    assert_eq!(app.world().entities().len(), entities, "aucune entité créée");
    assert_eq!(app.world().resource::<StreamStats>().pieces_refused, 0);
    // Les systèmes du monde retrouvent les pièces prêtées à un emplacement.
    let stream = app.world().resource::<ChunkStream<RareWorld>>();
    let lent: usize = (0..20)
        .map(|slot| stream.pieces(slot, ArchetypeId::default()).len())
        .sum();
    assert_eq!(lent, 20, "famille ordinaire : une pièce par emplacement");
}

#[test]
fn un_reservoir_trop_petit_refuse_sans_creer() {
    let (mut app, car) = app(10);
    drive(&mut app, car, 0.0);
    let entities = app.world().entities().len();
    assert_eq!(check_shared(&mut app), 10);
    assert_eq!(app.world().resource::<StreamStats>().pieces_refused, 20);
    drive(&mut app, car, -26.0 * 40.0);
    assert_eq!(check_shared(&mut app), 10);
    assert_eq!(app.world().entities().len(), entities);
}

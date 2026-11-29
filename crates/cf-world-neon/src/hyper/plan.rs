//! Une rangée d'Hyper-Transit devenue pièces : le tube (paroi, nervures, carte de bouche) ou la plaine (grille de sol,
//! pylônes à arcs, câbles suspendus, générateur plasma). Pur et sans allocation, comme `scenery::plan_row`.
//!
//! Repère du tronçon : la rangée couvre z ∈ [−26, 0], l'axe de la route est x = 0.

use bevy::math::{Quat, Vec3};
use bevy::prelude::Transform;
use cf_render::ChunkPlan;
use cf_render::streaming::ArchetypeId;

use super::layout::{GAP_ROWS, RING_SPACING_M, TUBE_CENTER_Y_M, TUBE_RADIUS_M, Zone};
use super::material::{Kind, tag};
use super::sight::MOUTH_DEPTH_ROWS;
use crate::rng::hash;
use crate::world::CHUNK_LENGTH_M;

/// Les familles de pièces du quartier (déclarées dans `World::setup`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HyperFamilies {
    /// Paroi du tube (maillage tube, matériau opaque).
    pub wall: ArchetypeId,
    /// Nervures (maillage tube).
    pub rib: ArchetypeId,
    /// Carte de bouche (disque, matériau additif).
    pub card: ArchetypeId,
    /// Sol et pylônes (pavé unité, opaque).
    pub block: ArchetypeId,
    /// Câbles (pavé unité, opaque) : une famille à part pour leur LOD.
    pub cable: ArchetypeId,
    /// Arcs (ruban, additif).
    pub arc: ArchetypeId,
    /// Générateur (tore, opaque).
    pub torus: ArchetypeId,
}

/// Capacités par tronçon : paroi, nervures, carte, sol et pylônes, câbles, arcs, tore.
pub const CAPACITY: [u16; 7] = [1, 2, 1, 12, 24, 2, 1];

/// Les pylônes : un toutes les deux rangées (52 m), de part et d'autre, à cette distance de l'axe (m).
pub const PYLON_X_M: f32 = 64.0;
/// Hauteur d'un pylône (m) et demi-envergure de sa traverse (m).
pub const PYLON_H_M: f32 = 46.0;
const ARM_HALF_M: f32 = 9.0;
/// Segments d'un câble (caténaire de 52 m, flèche de 5 m).
pub const CABLE_SEGMENTS: usize = 6;
const CABLE_SAG_M: f32 = 5.0;
/// Rayon d'un câble (m) : c'est lui que lit le LOD (`THIN_OUT_PX`).
pub const CABLE_RADIUS_M: f32 = 0.18;
/// Le générateur plasma : rayon du tore (m), position (côté gauche, en hauteur), rangée dans la plaine.
pub const TORUS_RADIUS_M: f32 = 34.0;
const TORUS_X_M: f32 = -120.0;
const TORUS_Y_M: f32 = 46.0;
/// Largeur de la grille de sol (m).
const GROUND_HALF_M: f32 = 700.0;

/// La rangée `index` porte-t-elle le générateur ? Une rangée sur `GAP_ROWS`, au milieu des plaines.
#[must_use]
pub fn has_generator(index: i64) -> bool {
    index.rem_euclid(GAP_ROWS) == GAP_ROWS / 2
}

/// Position du générateur de la rangée `index` en repère absolu (m) : la source de l'anneau de choc.
#[must_use]
pub fn generator_position(index: i64) -> Vec3 {
    Vec3::new(TORUS_X_M, TORUS_Y_M, -(index as f32 + 0.5) * CHUNK_LENGTH_M)
}

fn push(plan: &mut ChunkPlan, family: ArchetypeId, translation: Vec3, rotation: Quat, scale: Vec3, tag: u32) {
    plan.push(
        family,
        Transform {
            translation,
            rotation,
            scale,
        },
        tag,
    );
}

/// Un pavé entre deux points (câble), d'épaisseur `r`.
fn beam(plan: &mut ChunkPlan, family: ArchetypeId, a: Vec3, b: Vec3, r: f32, tag: u32) {
    let d = b - a;
    let len = d.length().max(1e-3);
    // Le pavé unité a sa base à y = 0 : on l'oriente selon +y.
    let rotation = Quat::from_rotation_arc(Vec3::Y, d / len);
    push(plan, family, a, rotation, Vec3::new(2.0 * r, len, 2.0 * r), tag);
}

/// Remplit `plan` avec la rangée `index` de zone `zone`. Rien hors du quartier.
pub fn plan_hyper_row(index: i64, zone: Zone, families: &HyperFamilies, plan: &mut ChunkPlan) {
    let len = CHUNK_LENGTH_M;
    let seed = (index.rem_euclid(256)) as u32;
    match zone {
        Zone::Elsewhere => {}
        Zone::Tube { depth } => {
            let r = TUBE_RADIUS_M;
            let center = Vec3::new(0.0, TUBE_CENTER_Y_M, -len / 2.0);
            push(
                plan,
                families.wall,
                center,
                Quat::IDENTITY,
                Vec3::new(r, r, len),
                tag(Kind::Wall, seed, 0),
            );
            for k in 0..2 {
                let z = -(k as f32 + 0.5) * RING_SPACING_M;
                let rib_seed = seed.wrapping_mul(2).wrapping_add(k);
                push(
                    plan,
                    families.rib,
                    Vec3::new(0.0, TUBE_CENTER_Y_M, z),
                    Quat::IDENTITY,
                    Vec3::new(r * 0.985, r * 0.985, 0.8),
                    tag(Kind::Rib, rib_seed, 0),
                );
            }
            if depth == MOUTH_DEPTH_ROWS {
                push(
                    plan,
                    families.card,
                    Vec3::new(0.0, TUBE_CENTER_Y_M, -len / 2.0),
                    Quat::IDENTITY,
                    Vec3::splat(r * 0.98),
                    tag(Kind::Card, seed, 0),
                );
            }
        }
        Zone::Plain => {
            push(
                plan,
                families.block,
                Vec3::new(0.0, -0.4, -len),
                Quat::IDENTITY,
                Vec3::new(2.0 * GROUND_HALF_M, 0.3, len),
                tag(Kind::Ground, seed, 0),
            );
            // Le pavé unité est centré en x et z, base en y = 0 : la grille ci-dessus couvre z ∈ [−26 − 13, −26 + 13].
            if index.rem_euclid(2) == 0 {
                plan_pylons(index, families, plan);
            }
            if has_generator(index) {
                let p = generator_position(index);
                push(
                    plan,
                    families.torus,
                    Vec3::new(p.x, p.y, -len / 2.0),
                    Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                    Vec3::splat(TORUS_RADIUS_M),
                    tag(Kind::Torus, seed, 0),
                );
            }
        }
    }
}

/// Deux pylônes (jambes, traverse, tête), leurs câbles vers les pylônes suivants (52 m) et leurs arcs.
fn plan_pylons(index: i64, families: &HyperFamilies, plan: &mut ChunkPlan) {
    let span = 2.0 * CHUNK_LENGTH_M;
    let z0 = -CHUNK_LENGTH_M / 2.0;
    for (side, sx) in [(0u32, -1.0_f32), (1, 1.0)] {
        let x = sx * PYLON_X_M;
        let jitter = (hash(index as f64, f64::from(side) + 3.0) as f32 - 0.5) * 4.0;
        let h = PYLON_H_M + jitter;
        let seed = (index.rem_euclid(128) as u32) * 2 + side;
        // Deux jambes inclinées vers la tête, traverse, tête.
        for leg in [-1.0_f32, 1.0] {
            let foot = Vec3::new(x + leg * 5.0, 0.0, z0);
            let top = Vec3::new(x + leg * 1.2, h, z0);
            beam(plan, families.block, foot, top, 0.7, tag(Kind::Pylon, seed, 0));
        }
        push(
            plan,
            families.block,
            Vec3::new(x, h - 6.0, z0),
            Quat::IDENTITY,
            Vec3::new(2.0 * ARM_HALF_M, 1.0, 1.2),
            tag(Kind::Pylon, seed, 0),
        );
        push(
            plan,
            families.block,
            Vec3::new(x, h, z0),
            Quat::IDENTITY,
            Vec3::new(1.6, 4.0, 1.6),
            tag(Kind::Pylon, seed, 0),
        );
        // Câbles : des bouts de la traverse au pylône suivant, en caténaire approchée (parabole de même flèche).
        for tip in [-1.0_f32, 1.0] {
            let a = Vec3::new(x + tip * ARM_HALF_M, h - 5.5, z0);
            let b = Vec3::new(a.x, a.y, z0 - span);
            let at = |u: f32| a.lerp(b, u) - Vec3::Y * (4.0 * CABLE_SAG_M * u * (1.0 - u));
            for k in 0..CABLE_SEGMENTS {
                let (u0, u1) = (k as f32 / CABLE_SEGMENTS as f32, (k + 1) as f32 / CABLE_SEGMENTS as f32);
                beam(
                    plan,
                    families.cable,
                    at(u0),
                    at(u1),
                    CABLE_RADIUS_M,
                    tag(Kind::Cable, seed, 0),
                );
            }
        }
        // L'arc : entre les têtes de deux pylônes voisins, ruban de 0 à 1 le long de x (maillage `arc_strip`).
        let a = Vec3::new(x, h + 1.5, z0);
        let b = Vec3::new(x, h + 1.5, z0 - span);
        let rotation = Quat::from_rotation_arc(Vec3::X, (b - a).normalize());
        push(
            plan,
            families.arc,
            a,
            rotation,
            Vec3::new(span, 1.0, 1.0),
            tag(Kind::Arc, seed, 0),
        );
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Component;
    use cf_render::PieceRegistry;

    use super::*;

    #[derive(Component, Clone)]
    struct Marker;

    pub(crate) fn families(registry: &mut PieceRegistry) -> HyperFamilies {
        let names = ["paroi", "nervures", "carte", "plaine", "câbles", "arcs", "tore"];
        let ids: Vec<ArchetypeId> = names
            .iter()
            .zip(CAPACITY)
            .map(|(n, c)| registry.add(n, c, Marker))
            .collect();
        HyperFamilies {
            wall: ids[0],
            rib: ids[1],
            card: ids[2],
            block: ids[3],
            cable: ids[4],
            arc: ids[5],
            torus: ids[6],
        }
    }

    #[test]
    fn les_capacites_suffisent() {
        let mut registry = PieceRegistry::default();
        let f = families(&mut registry);
        let mut plan = ChunkPlan::new(&registry);
        for index in 0..200 {
            for zone in [
                Zone::Plain,
                Zone::Tube { depth: 0 },
                Zone::Tube {
                    depth: MOUTH_DEPTH_ROWS,
                },
            ] {
                plan.clear();
                plan_hyper_row(index, zone, &f, &mut plan);
                assert_eq!(plan.refused(), 0, "rangée {index} {zone:?}");
            }
        }
        plan.clear();
        plan_hyper_row(3, Zone::Elsewhere, &f, &mut plan);
        assert!(plan.is_empty());
    }

    /// Revue C5-C7 : `cull_tunnel` bascule **toutes** les pièces de l'emplacement des nervures, des câbles et de la
    /// carte (`ChunkStream::pieces` d'une famille ordinaire rend aussi les pièces non placées). Il ne doit donc jamais
    /// rester de pièce non placée dans ces familles là où il les montre, sinon une pièce à la pose périmée apparaîtrait.
    #[test]
    fn le_culling_du_tunnel_ne_montre_que_des_pieces_placees() {
        let mut registry = PieceRegistry::default();
        let f = families(&mut registry);
        let mut plan = ChunkPlan::new(&registry);
        for index in -50..50 {
            for depth in 0..=MOUTH_DEPTH_ROWS + 2 {
                plan.clear();
                plan_hyper_row(index, Zone::Tube { depth }, &f, &mut plan);
                assert_eq!(plan.pieces(f.rib).len(), usize::from(CAPACITY[1]), "nervures");
                if depth == MOUTH_DEPTH_ROWS {
                    assert_eq!(plan.pieces(f.card).len(), usize::from(CAPACITY[2]), "carte");
                }
            }
            if index.rem_euclid(2) == 0 {
                plan.clear();
                plan_hyper_row(index, Zone::Plain, &f, &mut plan);
                assert_eq!(
                    plan.pieces(f.cable).len(),
                    usize::from(CAPACITY[4]),
                    "câbles de la rangée {index}"
                );
            }
        }
    }

    /// Budgets de P2 §3.4 au palier **bas** (200 bâtiments, 700 sockets, 200 câbles, 0,5 M triangles), sur la pire
    /// fenêtre de streaming (85 rangées) : toute en plaine, ou toute en tube.
    #[test]
    fn budgets_du_palier_bas_tenus() {
        use crate::world::{AHEAD, BEHIND};
        let mut registry = PieceRegistry::default();
        let f = families(&mut registry);
        let mut plan = ChunkPlan::new(&registry);
        let window = i64::from(BEHIND + AHEAD + 1);
        // Triangles par pièce : tube 768, pavé 12, disque 32, tore (Bevy : 24 × 32 quads) 1 536, ruban d'arc 64.
        let tris = |family: ArchetypeId| -> u64 {
            match family {
                x if x == f.wall || x == f.rib => u64::from(super::super::meshes::TUBE_TRIANGLES),
                x if x == f.card => 32,
                x if x == f.torus => 1_536,
                x if x == f.arc => 64,
                _ => 12,
            }
        };
        for zone in [
            Zone::Plain,
            Zone::Tube {
                depth: MOUTH_DEPTH_ROWS,
            },
        ] {
            let (mut pylons, mut cables, mut triangles) = (0_u64, 0_u64, 0_u64);
            for index in 0..window {
                plan.clear();
                plan_hyper_row(index, zone, &f, &mut plan);
                // Un pylône = deux jambes, une traverse, une tête ; un câble = six segments.
                pylons += (plan.pieces(f.block).len() as u64).saturating_sub(1) / 4;
                cables += plan.pieces(f.cable).len() as u64 / CABLE_SEGMENTS as u64;
                for family in [f.wall, f.rib, f.card, f.block, f.cable, f.arc, f.torus] {
                    triangles += plan.pieces(family).len() as u64 * tris(family);
                }
            }
            assert!(pylons <= 200, "{zone:?} : {pylons} bâtiments");
            assert!(cables <= 200, "{zone:?} : {cables} câbles");
            assert!(triangles <= 500_000, "{zone:?} : {triangles} triangles");
        }
    }
}

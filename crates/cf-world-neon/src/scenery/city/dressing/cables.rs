//! Appariement des câbles (P2 §3.3) : ancres `edge` et `corner` des cellules voisines 3×3, portée de 8 à 60 m, accepté
//! si `h(min(id0, id1), max(id0, id1)) < p_câble(q)`, degré au plus 3 par ancre, dégagement de 7 m au-dessus de la route.
//!
//! Le câble est posé par la cellule la plus petite des deux (ordre lexicographique de `(i, j)`) : chaque paire n'est tirée
//! qu'une fois, et toujours de la même façon quelle que soit la rangée générée en premier.

use super::super::archetypes::{SocketKind, compose};
use super::super::cells::{Building, building};
use super::super::row::{CityPart, frame_of};
use super::place::{CABLE_SPAN_M, cable};
use super::{Dressed, Dressing, Fill, dress, p_type};
use crate::rng::{Seed, label, lowbias32};

/// Câbles au plus par ancre.
pub const MAX_DEGREE: usize = 3;

/// Identifiant d'une ancre : la cellule et le rang du socket.
fn anchor_id(b: &Building, item: &Dressed) -> u64 {
    let cell = u64::from(lowbias32(b.seed.0));
    cell << 8 | u64::from(item.index)
}

fn is_anchor(item: &Dressed) -> bool {
    item.fill == Fill::Cable && matches!(item.socket.kind, SocketKind::Edge | SocketKind::Corner)
}

/// Point d'accroche d'une ancre : le coin, ou le milieu de l'arête.
fn anchor_point(item: &Dressed) -> [f32; 3] {
    let s = &item.socket;
    if s.kind == SocketKind::Edge {
        [
            s.pos[0] + s.span[0] / 2.0,
            s.pos[1] + s.span[1] / 2.0,
            s.pos[2] + s.span[2] / 2.0,
        ]
    } else {
        s.pos
    }
}

/// Pose les câbles que le bâtiment `b` (habillé de `own`) tire vers ses voisins. Rend le nombre de câbles posés.
pub fn cables_of(
    b: &Building,
    own: &Dressing,
    neighbours: &mut super::occlusion::Neighbours<'_>,
    index: i64,
    emit: &mut impl FnMut(CityPart) -> bool,
) -> usize {
    let config = neighbours.config;
    let p_cable = p_type(b.district.kind)[5];
    let k_max = config.sockets_per_building();
    let mut degree = [0usize; super::MAX_DRESSED];
    let mut count = 0;
    let (i, j) = b.cell;
    for (di, dj) in [(0, 1), (1, -1), (1, 0), (1, 1)] {
        // Voisins « plus grands » seulement : la paire est tirée une fois.
        let Some(other) = building(b.district, i + di, j + dj, config) else {
            continue;
        };
        let theirs = dress(&other, &compose(other.arch, &frame_of(&other)), k_max, neighbours);
        let mut their_degree = [0usize; super::MAX_DRESSED];
        for (ka, a) in own.items().iter().enumerate() {
            if !is_anchor(a) {
                continue;
            }
            for (kb, c) in theirs.items().iter().enumerate() {
                if !is_anchor(c) || degree[ka] >= MAX_DEGREE || their_degree[kb] >= MAX_DEGREE {
                    continue;
                }
                let (pa, pc) = (anchor_point(a), anchor_point(c));
                let span = f64::from((pa[0] - pc[0]).hypot(pa[2] - pc[2]));
                if !(CABLE_SPAN_M[0]..=CABLE_SPAN_M[1]).contains(&span) {
                    continue;
                }
                let (ida, idc) = (anchor_id(b, a), anchor_id(&other, c));
                let pair = Seed(lowbias32(ida.min(idc) as u32 ^ (ida.min(idc) >> 32) as u32))
                    .child(lowbias32(ida.max(idc) as u32 ^ (ida.max(idc) >> 32) as u32));
                if pair.draw(label("cable")) >= f64::from(p_cable) {
                    continue;
                }
                let slack = 0.03 + 0.12 * pair.draw(label("slack"));
                if cable(b, pa, pc, slack, index, (ka * 16 + kb) as u32, emit) {
                    degree[ka] += 1;
                    their_degree[kb] += 1;
                    count += 1;
                }
            }
        }
    }
    count
}

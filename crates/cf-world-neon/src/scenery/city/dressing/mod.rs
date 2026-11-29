//! L'habillage des bâtiments procéduraux (C6, P2 §3.3) : quels sockets sont occupés, et par quoi.
//!
//! 1. Score de visibilité `v_k = (n_k·d̂_route)⁺·sat(1 − d_route/600 m)·(1 − occlusion_k)` ; les sockets tournés vers le
//!    ciel (toit, arête) valent `0,5·sat(1 − d/600)`. L'occlusion (binaire, voisins proches seulement) : [`occlusion`].
//! 2. Occupé si `h(graine_socket, "occ") < p_type(q)·(0,3 + 0,7·v_k)`, pour le premier usage du type de socket qui passe.
//! 3. Les `K_max` sockets de plus haut `v_k` sont gardés (16 / 8 / 4 selon le palier).
//! 4. Les visuels se tirent sans doublon : `item_n = (a0 + n·pas) mod 30`, `pas` premier avec 30 ; chaque `n` ne sert
//!    qu'une fois par bâtiment, donc aucun visuel ne revient avant que les 30 soient passés.

#![allow(clippy::many_single_char_names)] // notations de P2 §3.3 (b, p, k, v, n, i, j)

pub mod cables;
pub mod catalog;
pub mod occlusion;
pub mod place;

pub use catalog::{CATALOG, Size, Visual, VisualKind, motif_step};

use super::archetypes::{Shape, Socket, SocketKind};
use super::cells::{Building, district_seed};
use crate::rng::{Seed, label};
use cf_show::district::DistrictKind;

/// Sockets habillés au plus par bâtiment (`K_max` du palier haut).
pub const MAX_DRESSED: usize = 16;
/// Pas du tirage des visuels : premiers avec 30.
pub const STEPS: [u32; 7] = [7, 11, 13, 17, 19, 23, 29];
/// Distance en dessous de laquelle un second hologramme est refusé, en m.
pub const HOLO_SPACING_M: f32 = 40.0;
/// Un graffiti exige un socket sous cette altitude (ou une sous-face), en m.
pub const GRAFFITI_MAX_Y_M: f32 = 12.0;
/// Distance à la route au-delà de laquelle un socket ne se voit plus, en m.
pub const VISIBILITY_RANGE_M: f32 = 600.0;

/// Ce qui occupe un socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fill {
    /// Un visuel du catalogue (rang `0..30`).
    Visual(u8),
    /// Antennes (toit).
    Antenna,
    /// Conduite de vapeur (face) ou évent (sous-face).
    Duct,
    /// Ancre de câble (arête, coin).
    Cable,
    /// Liseré néon (arête, sous-face).
    Neon,
}

/// Usage tiré pour un socket, avant le tirage du visuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Visual(VisualKind),
    Other(Fill),
}

/// Probabilités d'occupation `p_type(q)` : hologramme, enseigne, graffiti, antenne, conduite, câble (P2 §3.3).
#[must_use]
pub fn p_type(kind: DistrictKind) -> [f32; 6] {
    match kind {
        DistrictKind::Monolith => [0.5, 0.2, 0.1, 0.6, 0.1, 0.1],
        DistrictKind::Foundry => [0.1, 0.3, 0.5, 0.4, 0.9, 0.5],
        _ => [0.2, 0.9, 0.8, 0.7, 0.5, 0.9],
    }
}

/// Les usages essayés pour un type de socket, dans l'ordre, avec le rang de leur probabilité dans [`p_type`].
fn uses(kind: SocketKind) -> &'static [(Use, usize)] {
    use Use::{Other, Visual};
    match kind {
        SocketKind::Face => &[
            (Visual(VisualKind::Holo), 0),
            (Visual(VisualKind::Sign), 1),
            (Visual(VisualKind::Graffiti), 2),
            (Other(Fill::Duct), 4),
        ],
        SocketKind::Edge => &[(Other(Fill::Cable), 5), (Other(Fill::Neon), 1)],
        SocketKind::Roof => &[(Other(Fill::Antenna), 3)],
        SocketKind::Corner => &[(Visual(VisualKind::Sign), 1), (Other(Fill::Cable), 5)],
        SocketKind::Under => &[
            (Visual(VisualKind::Graffiti), 2),
            (Other(Fill::Neon), 1),
            (Other(Fill::Duct), 4),
        ],
    }
}

/// Un socket habillé, en repère monde (x absolu, y, z absolu).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dressed {
    /// Le socket, position et normale tournées dans le monde.
    pub socket: Socket,
    /// Rang du socket dans l'archétype.
    pub index: u8,
    /// Ce qui l'occupe.
    pub fill: Fill,
    /// Score de visibilité `v_k`.
    pub visibility: f32,
    /// Graine du socket.
    pub seed: Seed,
}

impl Dressed {
    const EMPTY: Self = Self {
        socket: Socket {
            kind: SocketKind::Face,
            pos: [0.0; 3],
            normal: [0.0; 3],
            span: [0.0; 3],
            extent: [0.0; 2],
        },
        index: 0,
        fill: Fill::Neon,
        visibility: 0.0,
        seed: Seed(0),
    };
}

/// L'habillage d'un bâtiment. Taille fixe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dressing {
    items: [Dressed; MAX_DRESSED],
    len: usize,
}

impl Dressing {
    /// Les sockets habillés, du plus visible au moins visible.
    #[must_use]
    pub fn items(&self) -> &[Dressed] {
        &self.items[..self.len]
    }
}

/// Le socket `s` du bâtiment `b`, tourné et posé dans le monde.
#[must_use]
pub fn world_socket(b: &Building, s: &Socket) -> Socket {
    let (sin, cos) = (b.yaw as f32).sin_cos();
    let rot = |v: [f32; 3]| [v[0] * cos + v[2] * sin, v[1], -v[0] * sin + v[2] * cos];
    let p = rot(s.pos);
    Socket {
        pos: [b.site.1 as f32 + p[0], p[1], -b.site.0 as f32 + p[2]],
        normal: rot(s.normal),
        span: rot(s.span),
        ..*s
    }
}

/// Score de visibilité d'un socket posé dans le monde (route droite le long de z, axe en x = 0).
#[must_use]
pub fn visibility(s: &Socket) -> f32 {
    let x = s.pos[0];
    let range = (1.0 - x.abs() / VISIBILITY_RANGE_M).clamp(0.0, 1.0);
    if s.normal[1].abs() > 0.5 {
        return 0.5 * range;
    }
    let toward = -x.signum() * s.normal[0];
    toward.max(0.0) * range
}

/// L'élément `n` de la suite des visuels du bâtiment de graine `cell` : `(a0 + n·pas) mod 30`.
#[must_use]
pub fn sequence(cell: Seed, n: u32) -> u8 {
    let a0 = cell.below(label("visual.a0"), 30);
    let step = STEPS[cell.below(label("visual.step"), STEPS.len() as u32) as usize];
    ((a0 + n * step) % 30) as u8
}

/// Habille le bâtiment `b` de forme `shape`, en gardant au plus `k_max` sockets ; `neighbours` donne ses voisins
/// (occlusion).
#[must_use]
pub fn dress(b: &Building, shape: &Shape, k_max: usize, neighbours: &mut occlusion::Neighbours<'_>) -> Dressing {
    let p = p_type(b.district.kind);
    let mut out = Dressing {
        items: [Dressed::EMPTY; MAX_DRESSED],
        len: 0,
    };
    // Occupation : on garde les `k_max` plus visibles (insertion triée, sans tampon).
    let mut wanted: [(Dressed, Use); MAX_DRESSED] = [(Dressed::EMPTY, Use::Other(Fill::Neon)); MAX_DRESSED];
    let mut count = 0;
    let k_max = k_max.min(MAX_DRESSED);
    let screens = occlusion::screens_of(b, neighbours);
    for (k, local) in shape.sockets().iter().enumerate() {
        let socket = world_socket(b, local);
        let v = visibility(&socket) * (1.0 - occlusion::occlusion(&screens, &socket));
        let seed = b
            .seed
            .child(label("socket"))
            .child(local.kind as u32)
            .index(i64::from(k as u32));
        let Some(use_) = uses(local.kind)
            .iter()
            .find(|(_, rank)| seed.draw(label("occ") ^ (*rank as u32)) < f64::from(p[*rank] * (0.3 + 0.7 * v)))
            .map(|(u, _)| *u)
        else {
            continue;
        };
        let item = Dressed {
            socket,
            index: k as u8,
            fill: Fill::Neon,
            visibility: v,
            seed,
        };
        // Insertion triée par visibilité décroissante (à égalité, l'ordre des sockets).
        let at = wanted[..count]
            .iter()
            .position(|(d, _)| d.visibility < v)
            .unwrap_or(count);
        if at >= k_max {
            continue;
        }
        let end = count.min(k_max - 1);
        wanted.copy_within(at..end, at + 1);
        wanted[at] = (item, use_);
        count = (count + 1).min(k_max);
    }
    // Visuels : la suite du bâtiment, chaque rang servi une fois.
    let q = district_seed(b.district);
    let (i, j) = b.cell;
    let neighbours = [q.cell(i - 1, j), q.cell(i, j - 1)];
    let mut n = 0u32;
    let mut holos: [[f32; 3]; MAX_DRESSED] = [[0.0; 3]; MAX_DRESSED];
    let mut holo_count = 0;
    for &(mut item, use_) in &wanted[..count] {
        item.fill = match use_ {
            Use::Other(fill) => fill,
            Use::Visual(kind) => {
                let mut found = None;
                while n < 30 {
                    let candidate = sequence(b.seed, n);
                    let rank = n;
                    n += 1;
                    let visual = CATALOG[usize::from(candidate)];
                    let s = &item.socket;
                    let size = match s.kind {
                        SocketKind::Face | SocketKind::Under => Size::of_face(s.extent[0], s.extent[1]),
                        _ => Size::S,
                    };
                    let near_holo = holos[..holo_count]
                        .iter()
                        .any(|h| (h[0] - s.pos[0]).hypot(h[2] - s.pos[2]).hypot(h[1] - s.pos[1]) < HOLO_SPACING_M);
                    let ok = visual.kind == kind
                        && visual.size <= size
                        && !(kind == VisualKind::Holo && near_holo)
                        && !(kind == VisualKind::Graffiti
                            && s.pos[1] >= GRAFFITI_MAX_Y_M
                            && s.kind != SocketKind::Under)
                        && neighbours.iter().all(|&o| sequence(o, rank) != candidate);
                    if ok {
                        found = Some(candidate);
                        break;
                    }
                }
                let Some(visual) = found else { continue };
                if kind == VisualKind::Holo && holo_count < MAX_DRESSED {
                    holos[holo_count] = item.socket.pos;
                    holo_count += 1;
                }
                Fill::Visual(visual)
            }
        };
        out.items[out.len] = item;
        out.len += 1;
    }
    out
}

#[cfg(test)]
mod tests;

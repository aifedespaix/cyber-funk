//! La rangée des quartiers annexes : quels lots lui appartiennent, et leurs pièces.
//!
//! Une rangée est une tranche de 26 m de route (`SPACING_M`) : elle possède les lots dont le centre `s` y tombe, de
//! `26·r − 13` (inclus) à `26·r + 13` (exclu). Un grand monolithe déborde de sa tranche, mais ses pièces vivent et meurent
//! avec elle : le streaming charge 18 rangées devant et en garde 15 derrière, ce qui couvre largement une emprise de 110 m.

use super::archetypes::compose;
use super::lot::{Lot, lot};
use super::params::Annex;
use crate::rng::Seed;
use crate::scenery::layout::{BASE_DEPTH_M, MAX_PARTS, Part, SPACING_M, Tier};

/// Lots au plus par rangée (B : 14 cellules en travers de la route).
pub const MAX_LOTS: usize = 20;
/// Au-delà de cet écart à la route, un lot est dessiné en tour d'arrière-plan (plages de fenêtres, sans ruissellement).
const FAR_FROM_M: f64 = 260.0;

/// Les lots d'une rangée, du plus proche de la route au plus lointain.
#[derive(Debug, Clone, Copy)]
pub struct RowLots {
    items: [Option<Lot>; MAX_LOTS],
    len: usize,
}

impl RowLots {
    /// Les lots, du plus proche de l'axe au plus lointain.
    pub fn iter(&self) -> impl Iterator<Item = &Lot> {
        self.items[..self.len].iter().flatten()
    }

    /// Nombre de lots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Aucun lot ?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn insert(&mut self, new: Lot) {
        if self.len == MAX_LOTS {
            return;
        }
        // Insertion triée par écart à la route : si le budget de pièces manque, ce sont les plus lointains qui tombent.
        let mut at = self.len;
        while at > 0 && self.items[at - 1].is_some_and(|l| l.x.abs() > new.x.abs()) {
            self.items[at] = self.items[at - 1];
            at -= 1;
        }
        self.items[at] = Some(new);
        self.len += 1;
    }
}

/// Début (inclus) et fin (exclue) de la tranche de la rangée `index`, en `s`.
#[must_use]
pub fn row_span(index: i64) -> (f64, f64) {
    let centre = index as f64 * SPACING_M;
    (centre - SPACING_M / 2.0, centre + SPACING_M / 2.0)
}

/// Les lots de la rangée `index` pour le quartier `annex`. Fonction pure de `(world, annex, index)`.
#[must_use]
pub fn row_lots(world: Seed, annex: Annex, index: i64) -> RowLots {
    let p = annex.params();
    let (s0, s1) = row_span(index);
    let mut out = RowLots {
        items: [None; MAX_LOTS],
        len: 0,
    };
    // Un site s'écarte de sa maille d'au plus ½·jitter·c : on regarde une maille de chaque côté.
    let i_first = (s0 / p.cell_m).floor() as i32 - 1;
    let i_last = (s1 / p.cell_m).ceil() as i32;
    let j_reach = (p.x_reach_m / p.cell_m).ceil() as i32;
    for i in i_first..=i_last {
        for j in -j_reach..j_reach {
            let Some(l) = lot(world, annex, i, j) else {
                continue;
            };
            if l.s >= s0 && l.s < s1 && l.x.abs() <= p.x_reach_m {
                out.insert(l);
            }
        }
    }
    out
}

/// Ajoute à `parts` les pièces du lot, en repère de rangée. Renvoie le nombre de pièces ajoutées (0 si `parts` est plein :
/// un lot n'est jamais coupé en deux).
///
/// `row_index` ancre le repère : la rangée `r` est à `z = −26·r`, une pièce porte son `z` relatif.
pub fn push_parts(lot: &Lot, row_index: i64, parts: &mut [Part; MAX_PARTS], count: &mut usize) -> usize {
    let boxes = compose(lot);
    let specs = boxes.as_slice();
    if *count + specs.len() > MAX_PARTS {
        return 0;
    }
    let u = lot.radius / std::f64::consts::SQRT_2;
    let (ux, uz) = (u * f64::from(lot.scale[0]), u * f64::from(lot.scale[1]));
    let yaw = f64::from(lot.yaw);
    let (sin, cos) = yaw.sin_cos();
    let base = f64::from(BASE_DEPTH_M);
    let tier = if lot.x.abs() > FAR_FROM_M { Tier::Far } else { Tier::Body };
    let temper = annex_temper(lot);
    let tint = (lot.palette[0] + lot.palette[1]) % 6;
    let seed01 = (lot.seed.draw(0x5EED) * 1000.0).floor() as u16;
    let row_z = -(row_index as f64) * SPACING_M;
    for spec in specs {
        // Le repère du lot : x en travers de la route, z le long de la route (vers `−s`).
        let (ox, oz) = (f64::from(spec.c[0]) * ux, f64::from(spec.c[1]) * uz);
        let (wx, wz) = (ox * cos + oz * sin, -ox * sin + oz * cos);
        let h = lot.height;
        let (y0, y1) = (f64::from(spec.y[0]) * h, f64::from(spec.y[1]) * h);
        // Le pied d'un pavé qui touche le sol plonge sous la route (aucun bâtiment ne flotte au-dessus du vide).
        let (y, height) = if spec.grounded() { (-base, y1 + base) } else { (y0, y1 - y0) };
        let slot = Part {
            tier,
            x: (lot.x + wx) as f32,
            y: y as f32,
            z: (-lot.s + wz - row_z) as f32,
            size: [
                (f64::from(spec.half[0]) * 2.0 * ux) as f32,
                height as f32,
                (f64::from(spec.half[1]) * 2.0 * uz) as f32,
            ],
            tint,
            seed: seed01,
            spot_floor: 0,
            temper,
            graffiti: 0,
            yaw: lot.yaw + spec.yaw,
        };
        if let Some(dst) = parts.get_mut(*count) {
            *dst = slot;
            *count += 1;
        }
    }
    specs.len()
}

/// Le tempérament de façade d'un lot : poids propres à chaque quartier (A lent et calme, B nerveux, C pulsé).
fn annex_temper(lot: &Lot) -> u8 {
    const A: [f64; 8] = [0.5, 0.2, 0.2, 0.1, 0.0, 0.0, 0.0, 0.0];
    const B: [f64; 8] = [0.1, 0.05, 0.05, 0.1, 0.3, 0.15, 0.1, 0.15];
    const C: [f64; 8] = [0.2, 0.05, 0.05, 0.1, 0.15, 0.1, 0.25, 0.1];
    let weights = match lot.annex {
        Annex::Monoliths => &A,
        Annex::Hive => &B,
        Annex::Foundry => &C,
    };
    crate::scenery::districts::weighted_temper(weights, lot.seed.draw(0x7E3))
}

//! Index des boîtes de collision de la ville procédurale : on va droit aux cellules autour du point demandé.
//!
//! Un bâtiment est rangé dans la rangée de son site mais déborde de son emprise (jusqu'à 162 m chez les Monolithes) :
//! les requêtes régénéraient donc toutes les rangées à `city_reach_m` (13 rangées complètes, habillage compris, pour un
//! seul point). La grille de Voronoï donne l'index gratuitement : le site de la cellule `(i, j)` tombe dans
//! `[i·c, (i + 1)·c] × [j·c, (j + 1)·c]` (jitter ≤ 0,8), donc seules les cellules dont la maille touche le rectangle
//! demandé, élargi du rayon d'emprise maximal du quartier, peuvent porter un bâtiment qui le touche. On les tire une à
//! une (`building`, une fonction pure), on garde celles que la rangée de leur site aurait gardées (même règle que
//! `buildings_of_row` : tirage du dégradé, portée latérale) et on rend leur boîte exacte (`place`). Rien n'est alloué.

#![allow(clippy::many_single_char_names)] // notations de P2 §3.2 (s, x, t, c, q, r)

use bevy::math::DVec3;
use cf_show::district::DistrictId;

use super::cells::{district_seed, site};
use super::row::{city_reach_m, place};
use super::{Building, DistrictTuning, PROCEDURAL, building, tuning};
use crate::rng::Seed;
use crate::scenery::SceneryConfig;
use crate::scenery::layout::{Hitbox, SPACING_M};

/// Quartiers distincts au plus autour d'un point (un dégradé en met deux ; trois couvrent un segment très court). Large :
/// la marge `z` d'une requête de façade allonge la plage de rangées, et une suite de quartiers courts (relèves de DJ
/// rapprochées) peut en mettre davantage ; au-delà, le surplus serait ignoré (jamais de panique en show).
const MAX_IDS: usize = 8;

/// La rangée qui range un site à l'abscisse curviligne `s` (m) : `s ∈ [26·r − 13, 26·r + 13)`.
fn row_of(s: f64) -> i64 {
    ((s + SPACING_M / 2.0) / SPACING_M).floor() as i64
}

/// Le bâtiment de la cellule `(i, j)` du quartier `id` tel que la rangée de son site le garde (même règle que
/// `buildings_of_row` : portée latérale, tirage du dégradé), avec l'index de cette rangée ; `None` sinon.
#[must_use]
pub(crate) fn kept_building(
    id: DistrictId,
    t: &DistrictTuning,
    q: Seed,
    i: i64,
    j: i64,
    config: &SceneryConfig,
) -> Option<(Building, i64)> {
    let (cs, cx) = site(t, q, i, j);
    if cx.abs() > t.reach_m {
        return None;
    }
    // Même tirage que la rangée du site : une cellule du dégradé appartient à un seul des deux quartiers.
    let index = row_of(cs);
    let cell_seed = f64::from(q.cell(i, j).0 % 1_000_003);
    if config.districts().blend_at(index, cell_seed) != id {
        return None;
    }
    building(id, i, j, config).map(|b| (b, index))
}

/// Visite les boîtes des bâtiments procéduraux qui peuvent toucher le rectangle `x ± margin.x`, `z ± margin.z`
/// (positions absolues, `z` vers −s). `visit` rend `true` pour arrêter ; la fonction rend alors `true`.
///
/// Les boîtes visitées sont exactement celles des rangées voisines (`Row::hitboxes`) dont le bâtiment peut toucher le
/// rectangle (test `l_index_rend_les_boites_des_rangees`).
pub fn visit_hitboxes(
    config: &SceneryConfig,
    at: DVec3,
    margin: [f64; 2],
    mut visit: impl FnMut(&Hitbox) -> bool,
) -> bool {
    if !config.districts_active() || config.is_empty() {
        return false;
    }
    let s = -at.z;
    let [mx, mz] = [margin[0].max(0.0), margin[1].max(0.0)];
    // Les quartiers procéduraux des rangées dont un site peut toucher le rectangle.
    let reach = city_reach_m(config);
    let mut ids = [None::<DistrictId>; MAX_IDS];
    for index in row_of(s - mz - reach)..=row_of(s + mz + reach) {
        for id in config.districts().ids_near(index).into_iter().flatten() {
            if !PROCEDURAL.contains(&id.kind) || ids.contains(&Some(id)) {
                continue;
            }
            // Plein : le surplus est ignoré (voir `MAX_IDS`).
            if let Some(slot) = ids.iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(id);
            }
        }
    }
    for id in ids.into_iter().flatten() {
        let Some(t) = tuning(id.kind) else { continue };
        let (c, q) = (t.cell_m, district_seed(id));
        let r = c * (1.0 + t.jitter) / 2.0;
        let (s0, s1) = (s - mz - r, s + mz + r);
        let (x0, x1) = (at.x - mx - r, at.x + mx + r);
        for i in (s0 / c).floor() as i64 - 1..=(s1 / c).floor() as i64 + 1 {
            for j in (x0 / c).floor() as i64 - 1..=(x1 / c).floor() as i64 + 1 {
                let (cs, cx) = site(t, q, i, j);
                if cs < s0 || cs > s1 || cx < x0 || cx > x1 {
                    continue;
                }
                let Some((b, index)) = kept_building(id, t, q, i, j, config) else {
                    continue;
                };
                let bounds = place(&b, index, &mut |_| true);
                if bounds[4] <= 0.0 {
                    continue;
                }
                let hit = Hitbox {
                    x: [bounds[0] as f32, bounds[1] as f32],
                    z: [bounds[2], bounds[3]],
                    top: bounds[4] as f32,
                };
                if visit(&hit) {
                    return true;
                }
            }
        }
    }
    false
}

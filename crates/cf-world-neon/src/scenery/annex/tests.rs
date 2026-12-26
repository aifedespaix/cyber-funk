//! Preuves de C5 : distribution sans répétition, cellule régénérée seule, canaux de circulation respectés, tronçons figés.

use proptest::prelude::*;

use super::channels::{avenue_start, road_clearance_m, touches_avenue};
use super::lot::{district_seed, lot};
use super::params::{AVENUE_EVERY_CELLS, Annex};
use super::row::{push_parts, row_lots, row_span};
use super::{CITY_SEED, archetype_of};
use crate::rng::Seed;
use crate::scenery::layout::{MAX_PARTS, Part};

fn annex_of(k: u8) -> Annex {
    Annex::ALL[usize::from(k % 3)]
}

proptest! {
    /// Aucun archétype ne se répète dans le voisinage 5×5 d'une cellule (P2 §3.2).
    #[test]
    fn aucun_archetype_repete_dans_le_voisinage_5x5(w in any::<u32>(), k in 0u8..3, i in -5000i32..5000, j in -5000i32..5000) {
        let (world, annex) = (Seed::world(w), annex_of(k));
        let here = archetype_of(world, annex, i, j);
        for di in -2..=2 {
            for dj in -2..=2 {
                if (di, dj) != (0, 0) {
                    prop_assert_ne!(here, archetype_of(world, annex, i + di, j + dj), "({}, {}) + ({}, {})", i, j, di, dj);
                }
            }
        }
    }

    /// Une cellule régénérée seule est identique, et la rangée qui la possède la contient telle quelle.
    #[test]
    fn une_cellule_regeneree_seule_est_identique(w in any::<u32>(), k in 0u8..3, i in -300i32..300, j in -8i32..8) {
        let (world, annex) = (Seed::world(w), annex_of(k));
        let first = lot(world, annex, i, j);
        prop_assert_eq!(first, lot(world, annex, i, j));
        if let Some(l) = first {
            let index = (l.s / 26.0).round() as i64;
            let found = row_lots(world, annex, index).iter().any(|r| *r == l);
            prop_assert!(found || l.x.abs() > annex.params().x_reach_m, "le lot ({}, {}) manque à sa rangée {}", i, j, index);
        }
    }

    /// Aucune emprise ne coupe un canal de circulation : route, avenues transversales.
    #[test]
    fn aucune_emprise_ne_coupe_un_canal(w in any::<u32>(), k in 0u8..3, i in -200i32..200, j in -8i32..8) {
        let (world, annex) = (Seed::world(w), annex_of(k));
        if let Some(l) = lot(world, annex, i, j) {
            let dseed = district_seed(world, annex);
            let p = annex.params();
            // On balaie le disque d'emprise : aucun point ne tombe dans le couloir de la route ni sur une avenue.
            for step in 0..=24 {
                let a = f64::from(step) * std::f64::consts::TAU / 24.0;
                for scale in [0.5, 1.0] {
                    let (s, x) = (l.s + l.radius * scale * a.cos(), l.x + l.radius * scale * a.sin());
                    prop_assert!(x.abs() >= road_clearance_m(), "route : x = {} (lot {} {})", x, i, j);
                    let l_av = AVENUE_EVERY_CELLS * p.cell_m;
                    let k0 = (s / l_av).floor() as i64;
                    for kk in k0 - 2..=k0 + 2 {
                        let start = avenue_start(dseed, annex, kk);
                        prop_assert!(!(s > start && s < start + p.avenue_m), "avenue : s = {} dans [{}, {}]", s, start, start + p.avenue_m);
                    }
                }
            }
            prop_assert!(!touches_avenue(dseed, annex, l.s, l.radius));
        }
    }

    /// Toutes les pièces d'un lot tiennent dans son cercle d'emprise et au-dessous de sa hauteur.
    #[test]
    fn les_pieces_tiennent_dans_l_emprise(w in any::<u32>(), k in 0u8..3, i in -200i32..200, j in -8i32..8) {
        let (world, annex) = (Seed::world(w), annex_of(k));
        if let Some(l) = lot(world, annex, i, j) {
            let index = (l.s / 26.0).round() as i64;
            let mut parts = [Part::default(); MAX_PARTS];
            let mut count = 0;
            let added = push_parts(&l, index, &mut parts, &mut count);
            prop_assert!(added > 0 && count == added);
            let row_z = -(index as f64) * 26.0;
            for part in &parts[..count] {
                let (sin, cos) = part.yaw.sin_cos();
                for (sx, sz) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let (lx, lz) = (sx * part.size[0] / 2.0, sz * part.size[2] / 2.0);
                    let cx = f64::from(part.x + lx * cos + lz * sin) - l.x;
                    let cz = f64::from(part.z) + row_z + l.s + f64::from(-lx * sin + lz * cos);
                    prop_assert!(cx.hypot(cz) <= l.radius * 1.001 + 0.01, "coin hors du cercle ({cx}, {cz}) > {}", l.radius);
                }
                // Le pied d'un pavé au sol plonge sous la route, jamais au niveau de la chaussée.
                if part.y < 0.0 {
                    prop_assert!(part.y <= -crate::scenery::layout::BASE_DEPTH_M + 0.01);
                }
            }
        }
    }
}

#[test]
fn les_trois_quartiers_donnent_des_lots() {
    let world = Seed::world(CITY_SEED);
    for annex in Annex::ALL {
        let total: usize = (0..200).map(|r| row_lots(world, annex, r).len()).sum();
        assert!(total > 20, "{annex:?} : {total} lots sur 200 rangées");
    }
}

#[test]
fn une_rangee_possede_ses_lots_sans_doublon() {
    let world = Seed::world(CITY_SEED);
    for annex in Annex::ALL {
        for r in 0..120 {
            let (s0, s1) = row_span(r);
            let lots = row_lots(world, annex, r);
            assert!(lots.iter().all(|l| l.s >= s0 && l.s < s1));
            let mut seen: Vec<(i32, i32)> = lots.iter().map(|l| (l.i, l.j)).collect();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), lots.len(), "cellule en double dans la rangée {r}");
        }
    }
}

#[test]
fn le_budget_de_pieces_tient_pour_toute_rangee() {
    let world = Seed::world(CITY_SEED);
    for annex in Annex::ALL {
        let mut most = 0;
        for r in 0..400 {
            let mut parts = [Part::default(); MAX_PARTS];
            let mut count = 0;
            for l in row_lots(world, annex, r).iter() {
                push_parts(l, r, &mut parts, &mut count);
            }
            assert!(count <= MAX_PARTS);
            most = most.max(count);
        }
        assert!(most > 0, "{annex:?} : aucune pièce");
    }
}

/// Un tronçon à graine fixe par quartier : les lots de six rangées consécutives, en une ligne chacun.
#[test]
fn troncon_a_graine_fixe_par_quartier() {
    let world = Seed::world(CITY_SEED);
    for annex in Annex::ALL {
        let mut text = String::new();
        for r in 40..46 {
            for l in row_lots(world, annex, r).iter() {
                text.push_str(&format!(
                    "r{r} {}  cellule ({:>3},{:>3})  s {:>8.2}  x {:>8.2}  R {:>6.2}  H {:>6.1}  lacet {:>5.2}  N {}\n",
                    super::archetypes::name(annex, l.archetype),
                    l.i,
                    l.j,
                    l.s,
                    l.x,
                    l.radius,
                    l.height,
                    l.yaw,
                    l.shape_n,
                ));
            }
        }
        insta::assert_snapshot!(format!("troncon_{}", annex.letter()), text);
    }
}

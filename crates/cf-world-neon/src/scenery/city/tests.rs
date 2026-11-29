use std::fmt::Write as _;

use cf_show::district::{DistrictId, DistrictKind};
use proptest::prelude::*;

use super::cells::{archetype, avenue_gap, district_seed, drone_x, inscribed, site};
use super::row::{ARCH_FLAG, buildings_of_row};
use super::*;
use crate::scenery::layout::Row;
use crate::scenery::{Clearing, SceneryConfig};

/// Une route entièrement dans le quartier `id`.
fn config_of(id: DistrictId) -> SceneryConfig {
    let mut config = SceneryConfig::default();
    config.set_districts_active(true);
    assert!(config.push_district(-1_000_000, -999_000, id, 0));
    config
}

fn kind_of(k: u8) -> DistrictKind {
    PROCEDURAL[usize::from(k) % 3]
}

proptest! {
    /// `π_q[(i + 3j + o_q) mod 10]` : aucun archétype ne se répète dans un voisinage 5×5.
    #[test]
    fn aucun_archetype_repete_dans_un_voisinage_5x5(k in 0u8..3, variant in 0u8..8, i in -10_000i64..10_000, j in -40i64..40) {
        let id = DistrictId { kind: kind_of(k), variant };
        let q = district_seed(id);
        let here = archetype(id, q, i, j);
        for di in -2..=2 {
            for dj in -2..=2 {
                if di != 0 || dj != 0 {
                    prop_assert_ne!(archetype(id, q, i + di, j + dj), here, "({}, {}) et ({}, {})", i, j, i + di, j + dj);
                }
            }
        }
    }

    /// Une cellule régénérée seule est identique : le bâtiment ne dépend ni de l'ordre ni des cellules voisines déjà
    /// tirées, et la rangée qui le porte non plus.
    #[test]
    fn une_cellule_regeneree_seule_est_identique(k in 0u8..3, variant in 0u8..8, index in -5_000i64..5_000, other in -5_000i64..5_000) {
        let id = DistrictId { kind: kind_of(k), variant };
        let config = config_of(id);
        let alone = Row::generate(index, &config);
        let _ = Row::generate(other, &config);
        let _ = Row::generate(index + 1, &config);
        let again = Row::generate(index, &config);
        prop_assert_eq!(alone.city_parts(), again.city_parts());
        let mut out = [Building::EMPTY; MAX_CITY_BUILDINGS];
        let n = buildings_of_row(index, &config, &mut out);
        for b in &out[..n] {
            prop_assert_eq!(Some(*b), building(id, b.cell.0, b.cell.1, &config));
        }
    }

    /// Aucune emprise ne coupe un canal de circulation : couloir de la route, avenues transversales, zones dégagées ; sous
    /// un couloir de drones, le plafond tient ; deux emprises voisines gardent la rue entre elles.
    #[test]
    fn aucune_emprise_ne_coupe_un_canal(k in 0u8..3, variant in 0u8..8, i in -3_000i64..3_000, j in -20i64..20, cz in -30_000.0f64..30_000.0) {
        let id = DistrictId { kind: kind_of(k), variant };
        let mut config = config_of(id);
        let clearing = Clearing { z0: cz - 40.0, z1: cz + 40.0, side: 0 };
        config.set_clearings(&[clearing]);
        let t = tuning(id.kind).ok_or_else(|| TestCaseError::fail("quartier"))?;
        let q = district_seed(id);
        // Le site le plus proche de la zone dégagée, pour la mettre à l'épreuve à chaque cas.
        let i_near = (-cz / t.cell_m).floor() as i64;
        for (ci, cj) in [(i, j), (i_near, j), (i_near + 1, j)] {
            let Some(b) = building(id, ci, cj, &config) else { continue };
            let (s, x) = b.site;
            prop_assert!(x.abs() - b.radius >= ROAD_CORRIDOR_M - 1e-9, "couloir de la route : x = {}, R = {}", x, b.radius);
            prop_assert!(avenue_gap(t, q, s) >= b.radius - 1e-9, "avenue");
            prop_assert!(-s + b.radius < clearing.z0 - 8.0 || -s - b.radius > clearing.z1 + 8.0, "zone dégagée");
            if (x - drone_x(s)).abs() < DRONE_HALF_M + b.radius {
                prop_assert!(b.height <= DRONE_ALTITUDE_M - 10.0 + 1e-9, "couloir de drones");
            }
            for (di, dj) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
                if let Some(o) = building(id, ci + di, cj + dj, &config) {
                    let gap = (o.site.0 - s).hypot(o.site.1 - x) - b.radius - o.radius;
                    prop_assert!(gap >= t.street_m - 1e-6, "rue entre deux emprises : {}", gap);
                }
            }
            prop_assert!(b.radius <= inscribed(t, q, ci, cj));
        }
    }
}

#[test]
fn les_sites_restent_dans_leur_cellule() {
    for kind in PROCEDURAL {
        let t = tuning(kind).expect("procédural");
        let q = district_seed(DistrictId { kind, variant: 0 });
        for i in -50..50 {
            for j in -10..10 {
                let (s, x) = site(t, q, i, j);
                assert!(s >= t.cell_m * i as f64 && s < t.cell_m * (i + 1) as f64);
                assert!(x >= t.cell_m * j as f64 && x < t.cell_m * (j + 1) as f64);
            }
        }
    }
}

#[test]
fn chaque_quartier_bati_ses_dix_archetypes_et_respecte_ses_hauteurs() {
    for kind in PROCEDURAL {
        let id = DistrictId { kind, variant: 2 };
        let config = config_of(id);
        let t = tuning(kind).expect("procédural");
        let mut seen = [0u32; 30];
        let mut built = 0;
        let mut out = [Building::EMPTY; MAX_CITY_BUILDINGS];
        for index in 0..1_500 {
            let n = buildings_of_row(index, &config, &mut out);
            for b in &out[..n] {
                seen[usize::from(b.arch.0)] += 1;
                built += 1;
                let floor = (t.height_m[0] * 0.78).min(DRONE_ALTITUDE_M - 10.0);
                assert!(
                    b.height >= floor - 1e-9 && b.height <= t.height_m[1] * 1.22 + 1e-9,
                    "{}",
                    b.height
                );
                assert_ne!(b.palette[0], b.palette[1]);
                assert!(b.radius >= t.min_radius_m);
            }
            let row = Row::generate(index, &config);
            assert!(
                row.parts().is_empty(),
                "les couronnes de Sillage s'effacent en quartier procédural"
            );
            assert!(row.city_parts().iter().all(|p| p.tag & ARCH_FLAG != 0));
        }
        let first = usize::from(Arch::of(kind, 0).0);
        assert!(seen[first..first + 10].iter().all(|&n| n > 0), "{kind:?} : {seen:?}");
        assert!(built > 100, "{kind:?} : {built} bâtiments");
    }
}

#[test]
fn le_quartier_neon_par_defaut_ne_change_pas() {
    let config = SceneryConfig::default();
    for index in -20..200 {
        assert_eq!(Row::generate(index, &config).city_parts().len(), 0);
    }
    assert!(city_reach_m(&config) < f64::EPSILON);
}

#[test]
fn une_rangee_pose_tous_ses_corps_de_batiment() {
    use super::archetypes::compose;
    use super::row::frame_of;
    for kind in PROCEDURAL {
        let config = config_of(DistrictId { kind, variant: 0 });
        let mut out = [Building::EMPTY; MAX_CITY_BUILDINGS];
        let mut most = 0;
        for index in 0..3_000 {
            let n = buildings_of_row(index, &config, &mut out);
            assert!(
                n < MAX_CITY_BUILDINGS,
                "{kind:?} rangée {index} : {n} bâtiments, la rangée est pleine"
            );
            let bodies: usize = out[..n]
                .iter()
                .map(|b| compose(b.arch, &frame_of(b)).pieces().len())
                .sum();
            let row = Row::generate(index, &config);
            assert!(bodies <= row.city_parts().len() && row.city_parts().len() <= MAX_CITY_PARTS);
            most = most.max(bodies);
        }
        assert!(
            most < MAX_CITY_PARTS * 3 / 4,
            "{kind:?} : {most} pièces de corps dans une rangée"
        );
    }
}

/// Résumé lisible d'une rangée (arrondi au décimètre : l'instantané ne dépend pas des derniers bits des flottants).
fn summary(id: DistrictId, rows: std::ops::Range<i64>) -> String {
    let config = config_of(id);
    let mut out = String::new();
    let mut buildings = [Building::EMPTY; MAX_CITY_BUILDINGS];
    for index in rows {
        let n = buildings_of_row(index, &config, &mut buildings);
        let parts = Row::generate(index, &config).city_parts().len();
        let _ = writeln!(out, "rangée {index} : {n} bâtiments, {parts} pièces");
        for b in &buildings[..n] {
            let _ = writeln!(
                out,
                "  {} ({}, {}) s={:.1} x={:.1} R={:.1} H={:.1} lacet={:.2} N={} palette={:?} bande={:?} tempérament={}",
                b.arch.code(),
                b.cell.0,
                b.cell.1,
                b.site.0,
                b.site.1,
                b.radius,
                b.height,
                b.yaw,
                b.n,
                b.palette,
                b.band,
                b.temper
            );
        }
    }
    out
}

#[test]
fn instantane_d_un_troncon_par_quartier() {
    insta::assert_snapshot!(
        "monolithes",
        summary(
            DistrictId {
                kind: DistrictKind::Monolith,
                variant: 1
            },
            100..140
        )
    );
    insta::assert_snapshot!(
        "ruche",
        summary(
            DistrictId {
                kind: DistrictKind::Hive,
                variant: 1
            },
            100..104
        )
    );
    insta::assert_snapshot!(
        "fonderie",
        summary(
            DistrictId {
                kind: DistrictKind::Foundry,
                variant: 1
            },
            100..116
        )
    );
}

/// Budgets de P2 §3.4 par palier (bâtiments visibles, sockets, câbles, triangles), comptés sur la fenêtre visible : les
/// 18 rangées devant la caméra (468 m, au-delà la brume a tout avalé). Le pire cas sur 200 fenêtres par quartier ;
/// l'instantané garde les compteurs (journal de `CHANTIERS.md`).
#[test]
fn budgets_de_p2_tenus_aux_trois_paliers() {
    use super::archetypes::compose;
    use super::dressing::place::{CABLE_SEGMENTS, CABLE_WIDTH_M};
    use super::dressing::{dress, occlusion::Neighbours};
    use super::row::frame_of;
    // (palier, niveau de qualité, bâtiments, sockets, câbles, triangles)
    let tiers = [
        ("haut", 0, 600, 4000, 1500, 2_500_000),
        ("moyen", 2, 350, 1800, 600, 1_200_000),
        ("bas", 3, 200, 700, 200, 500_000),
    ];
    let mut report = String::new();
    for kind in PROCEDURAL {
        for (name, level, max_b, max_s, max_c, max_t) in tiers {
            let mut config = config_of(DistrictId { kind, variant: 0 });
            config.set_quality(level);
            let mut worst = [0usize; 4];
            let mut out = [Building::EMPTY; MAX_CITY_BUILDINGS];
            for start in (0..4_000).step_by(20) {
                let mut c = [0usize; 4];
                for index in start..start + 18 {
                    let n = buildings_of_row(index, &config, &mut out);
                    c[0] += n;
                    for b in &out[..n] {
                        c[1] += dress(
                            b,
                            &compose(b.arch, &frame_of(b)),
                            config.sockets_per_building(),
                            &mut Neighbours::new(&config),
                        )
                        .items()
                        .len();
                    }
                    let parts = Row::generate(index, &config);
                    let cable_segments = parts
                        .city_parts()
                        .iter()
                        .filter(|p| (p.size[0] - CABLE_WIDTH_M).abs() < 1e-6 && p.size[2] > p.size[0])
                        .count();
                    c[2] += cable_segments.div_ceil(CABLE_SEGMENTS);
                    c[3] += 12 * parts.city_parts().len();
                }
                for k in 0..4 {
                    worst[k] = worst[k].max(c[k]);
                }
            }
            let _ = writeln!(
                report,
                "{kind:?} {name} : {} bâtiments, {} sockets, {} câbles, {} triangles",
                worst[0], worst[1], worst[2], worst[3]
            );
            assert!(
                worst[0] <= max_b && worst[1] <= max_s && worst[2] <= max_c && worst[3] <= max_t,
                "{kind:?} {name} : {worst:?}"
            );
        }
    }
    insta::assert_snapshot!("budgets", report);
}

/// Le réservoir partagé des pièces procédurales (`CITY_POOL`) couvre la pire fenêtre du streaming : 85 rangées
/// consécutives, chaque variante des trois quartiers. Sinon des pièces seraient refusées (et comptées) en plein show.
#[test]
fn le_reservoir_couvre_la_pire_fenetre() {
    let window = (crate::world::BEHIND + crate::world::AHEAD + 1) as usize;
    let mut worst = 0;
    for kind in PROCEDURAL {
        for variant in 0u8..6 {
            let config = config_of(DistrictId { kind, variant });
            let counts: Vec<usize> = (-3_000..3_000)
                .map(|i| Row::generate(i, &config).city_parts().len())
                .collect();
            let most = counts
                .windows(window)
                .map(|w| w.iter().sum::<usize>())
                .max()
                .unwrap_or(0);
            worst = worst.max(most);
        }
    }
    assert!(worst <= CITY_POOL as usize, "pire fenêtre {worst} > {CITY_POOL}");
    // Ni sous-dimensionné, ni beaucoup plus grand que le besoin (l'ancienne réserve par tronçon en faisait 16 320).
    assert!(
        worst * 10 > CITY_POOL as usize * 8,
        "réservoir surdimensionné : pire fenêtre {worst}"
    );
    assert!((CITY_POOL as usize) < window * MAX_CITY_PARTS * 6 / 10);
}

/// Revue C5-C7 : l'index des collisions (`hits`) rend les bâtiments gardés par la rangée de leur site sans refaire la
/// rangée ; il suppose qu'une rangée ne tronque jamais ses bâtiments (`MAX_CITY_BUILDINGS`) ni leurs corps
/// (`MAX_CITY_PARTS`), sinon un bâtiment non dessiné serait percuté. Vérifié sur chaque quartier seul et sur les
/// dégradés (deux quartiers dans la même rangée), toutes variantes.
#[test]
fn une_rangee_ne_tronque_jamais_ses_batiments() {
    use super::archetypes::compose;
    use super::row::frame_of;
    let check = |config: &SceneryConfig, rows: std::ops::Range<i64>, what: &str| {
        for index in rows {
            let mut out = [Building::EMPTY; MAX_CITY_BUILDINGS];
            let n = buildings_of_row(index, config, &mut out);
            assert!(n < MAX_CITY_BUILDINGS, "{what} : rangée {index} pleine");
            let parts: usize = out[..n]
                .iter()
                .map(|b| compose(b.arch, &frame_of(b)).pieces().len())
                .sum();
            assert!(
                parts <= MAX_CITY_PARTS,
                "{what} : rangée {index}, {parts} pièces de corps"
            );
        }
    };
    for kind in PROCEDURAL {
        for variant in 0u8..6 {
            check(
                &config_of(DistrictId { kind, variant }),
                -1_500..1_500,
                &format!("{kind:?} {variant}"),
            );
        }
    }
    for (a, b) in [(1, 0), (1, 2), (0, 2)] {
        for variant in 0u8..6 {
            let mut config = SceneryConfig::default();
            config.set_districts_active(true);
            let from = DistrictId {
                kind: PROCEDURAL[a],
                variant,
            };
            let to = DistrictId {
                kind: PROCEDURAL[b],
                variant: (variant + 3) % 6,
            };
            assert!(config.push_district(-1_000_000, -999_000, from, 0));
            assert!(config.push_district(-999_000, 100, to, 60));
            check(&config, 80..200, &format!("{from:?} → {to:?}"));
        }
    }
}

use cf_show::district::DistrictId;
use proptest::prelude::*;

use super::occlusion::Neighbours;
use super::*;
use crate::scenery::SceneryConfig;
use crate::scenery::city::archetypes::compose;
use crate::scenery::city::row::frame_of;
use crate::scenery::city::{PROCEDURAL, building};

fn config_of(id: DistrictId) -> SceneryConfig {
    let mut config = SceneryConfig::default();
    config.set_districts_active(true);
    assert!(config.push_district(-1_000_000, -999_000, id, 0));
    config
}

#[test]
fn la_suite_des_visuels_passe_par_les_trente_avant_de_revenir() {
    for k in 0..200 {
        let cell = Seed(k);
        let mut seen = [false; 30];
        for n in 0..30 {
            let item = usize::from(sequence(cell, n));
            assert!(!seen[item], "graine {k} : {item} revient au rang {n}");
            seen[item] = true;
        }
    }
}

proptest! {
    /// Aucun visuel répété sur un bâtiment de moins de 30 sockets ; les contraintes de P2 §3.3 tiennent (graffiti bas
    /// ou en sous-face, hologrammes espacés de 40 m, sockets gardés du plus visible au moins visible, plafond `K_max`).
    #[test]
    fn aucun_visuel_repete_et_contraintes_tenues(k in 0u8..3, variant in 0u8..8, i in -2_000i64..2_000, j in -12i64..12, level in 0usize..4) {
        let id = DistrictId { kind: PROCEDURAL[usize::from(k)], variant };
        let config = config_of(id);
        let Some(b) = building(id, i, j, &config) else { return Ok(()) };
        let shape = compose(b.arch, &frame_of(&b));
        prop_assume!(shape.sockets().len() < 30);
        let k_max = crate::scenery::city::SOCKETS_BY_QUALITY[level];
        let dressing = dress(&b, &shape, k_max, &mut Neighbours::new(&config));
        prop_assert!(dressing.items().len() <= k_max);
        let mut seen = [false; 30];
        for pair in dressing.items().windows(2) {
            prop_assert!(pair[0].visibility >= pair[1].visibility);
        }
        let holos: Vec<[f32; 3]> = dressing
            .items()
            .iter()
            .filter(|d| matches!(d.fill, Fill::Visual(v) if CATALOG[usize::from(v)].kind == VisualKind::Holo))
            .map(|d| d.socket.pos)
            .collect();
        for (a, pa) in holos.iter().enumerate() {
            for pb in &holos[a + 1..] {
                let d = (pa[0] - pb[0]).hypot(pa[1] - pb[1]).hypot(pa[2] - pb[2]);
                prop_assert!(d >= HOLO_SPACING_M, "deux hologrammes à {} m", d);
            }
        }
        for item in dressing.items() {
            if let Fill::Visual(v) = item.fill {
                prop_assert!(!seen[usize::from(v)], "{} répété sur {}", CATALOG[usize::from(v)].code, b.arch.code());
                seen[usize::from(v)] = true;
                if CATALOG[usize::from(v)].kind == VisualKind::Graffiti {
                    prop_assert!(item.socket.pos[1] < GRAFFITI_MAX_Y_M || item.socket.kind == SocketKind::Under);
                }
            }
        }
    }
}

#[test]
fn la_ruche_s_habille_plus_que_les_monolithes() {
    let mut share = [0.0f64; 3];
    for (q, kind) in PROCEDURAL.into_iter().enumerate() {
        let id = DistrictId { kind, variant: 0 };
        let config = config_of(id);
        let (mut dressed, mut sockets) = (0usize, 0usize);
        for i in 0..400 {
            for j in -6..6 {
                if let Some(b) = building(id, i, j, &config) {
                    let shape = compose(b.arch, &frame_of(&b));
                    sockets += shape.sockets().len().min(MAX_DRESSED);
                    dressed += dress(&b, &shape, MAX_DRESSED, &mut Neighbours::new(&config))
                        .items()
                        .len();
                }
            }
        }
        share[q] = dressed as f64 / sockets.max(1) as f64;
    }
    assert!(share[1] > share[0], "{share:?}");
}

//! L'index de cellules des requêtes de collision rend les mêmes réponses que la régénération de toutes les rangées à
//! `city_reach_m` (la version de C5, gardée ici comme référence), et il coûte bien moins.

use bevy::math::DVec3;
use cf_show::district::{DistrictId, DistrictKind};

use super::{collides, facade, roof_at};
use crate::scenery::SceneryConfig;
use crate::scenery::city::city_reach_m;
use crate::scenery::layout::{BASE_DEPTH_M, Hitbox, Row};

/// Référence : toutes les boîtes des rangées complètes à `reach + city_reach_m`.
fn boxes(config: &SceneryConfig, z: f64, reach: f64) -> Vec<Hitbox> {
    Row::rows_near(z, reach + city_reach_m(config))
        .flat_map(|index| Row::generate(index, config).hitboxes().to_vec())
        .collect()
}

fn collides_ref(config: &SceneryConfig, at: DVec3, radius: f64) -> bool {
    let reach = radius * 0.7;
    boxes(config, at.z, reach).iter().any(|hit| {
        at.y < f64::from(hit.top) + reach
            && at.x > f64::from(hit.x[0]) - reach
            && at.x < f64::from(hit.x[1]) + reach
            && at.z > hit.z[0] - reach
            && at.z < hit.z[1] + reach
    }) && at.y > -f64::from(BASE_DEPTH_M)
}

fn roof_ref(config: &SceneryConfig, x: f64, z: f64) -> Option<f32> {
    boxes(config, z, 0.0)
        .iter()
        .filter(|hit| x > f64::from(hit.x[0]) && x < f64::from(hit.x[1]) && z > hit.z[0] && z < hit.z[1])
        .map(|hit| hit.top)
        .reduce(f32::max)
}

fn facade_ref(config: &SceneryConfig, side: i8, z: f64, depth: f64) -> Option<f32> {
    boxes(config, z, depth)
        .iter()
        .filter(|hit| hit.top >= 5.0 && hit.z[1] >= z - depth && hit.z[0] <= z + depth)
        .filter_map(|&Hitbox { x, .. }| {
            let (inner, straddles) = if side < 0 {
                (-x[1], x[1] > 0.0)
            } else {
                (x[0], x[0] < 0.0)
            };
            (!straddles && inner < 26.0).then_some(inner)
        })
        .reduce(f32::min)
}

fn config_of(ids: &[(DistrictId, i64, u32)]) -> SceneryConfig {
    let mut config = SceneryConfig::default();
    config.set_districts_active(true);
    let mut last = -1_000_000;
    for &(id, from, blend) in ids {
        assert!(config.push_district(last, from, id, blend), "{id:?} dès {from}");
        last = from;
    }
    config
}

fn id(kind: DistrictKind, variant: u8) -> DistrictId {
    DistrictId { kind, variant }
}

/// Les routes testées : chaque quartier procédural seul, puis deux dégradés (Ruche → Fonderie, Monolithes → Ruche).
fn configs() -> Vec<SceneryConfig> {
    let mut out: Vec<SceneryConfig> = [DistrictKind::Monolith, DistrictKind::Hive, DistrictKind::Foundry]
        .into_iter()
        .map(|kind| config_of(&[(id(kind, 2), -999_000, 0)]))
        .collect();
    out.push(config_of(&[
        (id(DistrictKind::Hive, 1), -999_000, 0),
        (id(DistrictKind::Foundry, 4), 60, 30),
    ]));
    out.push(config_of(&[
        (id(DistrictKind::Monolith, 0), -999_000, 0),
        (id(DistrictKind::Hive, 5), 50, 40),
    ]));
    out.push(SceneryConfig::default());
    out
}

#[test]
fn l_index_rend_les_reponses_des_rangees_completes() {
    let mut hits = 0;
    for config in configs() {
        for row in 0..140 {
            let z = -f64::from(row) * 26.0 - 7.3;
            for x in [
                -170.0, -95.0, -48.0, -31.0, -19.0, 0.0, 17.0, 29.0, 44.0, 77.0, 130.0, 210.0,
            ] {
                for (y, radius) in [(4.0, 1.0), (30.0, 4.0), (90.0, 12.0)] {
                    let at = DVec3::new(x, y, z);
                    let hit = collides(&config, at, radius);
                    assert_eq!(
                        hit,
                        collides_ref(&config, at, radius),
                        "collision en {at} (r = {radius})"
                    );
                    hits += usize::from(hit);
                }
                assert_eq!(roof_at(&config, x, z), roof_ref(&config, x, z), "toit en ({x}, {z})");
            }
            for side in [-1, 1] {
                for depth in [10.0, 30.0] {
                    assert_eq!(
                        facade(&config, side, z, depth),
                        facade_ref(&config, side, z, depth),
                        "façade {side} en {z} (±{depth})"
                    );
                }
            }
        }
    }
    assert!(
        hits > 500,
        "le balayage touche des immeubles ({hits}) : test avec valeur"
    );
}

/// Mesure (lancée à la main, `--ignored --nocapture`) : temps d'une requête de collision, référence contre index.
#[test]
#[ignore = "mesure de temps, dépend de la machine"]
fn mesure_le_cout_des_requetes() {
    use std::time::Instant;
    for (name, config) in ["Monolithes", "Ruche", "Fonderie"].iter().zip(configs()) {
        let points: Vec<DVec3> = (0..2_000)
            .map(|k| DVec3::new(f64::from(k % 41) * 4.0 - 80.0, 20.0, -f64::from(k) * 3.1))
            .collect();
        let t = Instant::now();
        let a = points.iter().filter(|&&p| collides_ref(&config, p, 2.0)).count();
        let reference = t.elapsed().as_secs_f64() * 1e6 / points.len() as f64;
        let t = Instant::now();
        let b = points.iter().filter(|&&p| collides(&config, p, 2.0)).count();
        let index = t.elapsed().as_secs_f64() * 1e6 / points.len() as f64;
        assert_eq!(a, b);
        println!("{name} : {reference:.1} µs → {index:.1} µs par requête ({a} touchés sur 2 000)");
    }
}

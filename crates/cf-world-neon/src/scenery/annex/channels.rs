//! Canaux de circulation (P2 §3.2) : les zones où l'on ne bâtit pas, testées avant tout le reste.
//!
//! Une emprise est un cercle `(s, x, R)` : `s` le long de la route, `x` l'écart latéral signé. Les canaux de la route et
//! des avenues sont des bandes ; celui des drones borne seulement la hauteur. Les portails du tunnel et les cônes de vue
//! des repères relèvent de C7 (le tunnel n'existe pas encore) : les repères déjà là passent par les zones dégagées de
//! `SceneryConfig`.

use super::params::{
    AVENUE_EVERY_CELLS, Annex, DRONE_CEILING_M, DRONE_CLEARANCE_M, DRONE_HALF_WIDTH_M, DRONE_PERIOD_M, DRONE_SWAY_M,
    ROAD_MARGIN_M,
};
use crate::rng::Seed;
use crate::route::ROAD_HALF_WIDTH_M;

/// Étiquette de la phase des avenues dans la graine du quartier.
const AVENUE_LABEL: u32 = 0xA7E;

/// Distance en dessous de laquelle l'axe de la route est trop proche pour bâtir.
#[must_use]
pub fn road_clearance_m() -> f64 {
    f64::from(ROAD_HALF_WIDTH_M) + ROAD_MARGIN_M
}

/// L'emprise de rayon `r` empiète-t-elle sur le couloir de la route ?
#[must_use]
pub fn touches_road(x: f64, r: f64) -> bool {
    x.abs() - r < road_clearance_m()
}

/// Début de chaque avenue transversale : `s = (k − φ)·L_av`, `φ` tiré de la graine du quartier. La bande va de ce début à
/// `+ w_av`.
#[must_use]
pub fn avenue_start(district: Seed, annex: Annex, k: i64) -> f64 {
    let l_av = AVENUE_EVERY_CELLS * annex.params().cell_m;
    (k as f64 - district.draw(AVENUE_LABEL)) * l_av
}

/// L'emprise de rayon `r` centrée en `s` empiète-t-elle sur une avenue transversale ?
#[must_use]
pub fn touches_avenue(district: Seed, annex: Annex, s: f64, r: f64) -> bool {
    let p = annex.params();
    let l_av = AVENUE_EVERY_CELLS * p.cell_m;
    let k0 = ((s / l_av) + district.draw(AVENUE_LABEL)).floor() as i64;
    (k0 - 1..=k0 + 1).any(|k| {
        let start = avenue_start(district, annex, k);
        start < s + r && start + p.avenue_m > s - r
    })
}

/// Position latérale du couloir des drones en `s`.
#[must_use]
pub fn drone_lane_x(s: f64) -> f64 {
    DRONE_SWAY_M * (std::f64::consts::TAU * s / DRONE_PERIOD_M).sin()
}

/// Hauteur maximale d'un bâtiment dont l'emprise `(s, x, r)` touche le couloir des drones (`None` : aucune limite).
#[must_use]
pub fn drone_ceiling(s: f64, x: f64, r: f64) -> Option<f64> {
    // Le couloir bouge avec `s` : on le teste sur l'étendue de l'emprise, au plus près de son centre latéral.
    let mut worst: Option<f64> = None;
    for k in -2_i32..=2 {
        let sk = s + f64::from(k) * r * 0.5;
        if (x - drone_lane_x(sk)).abs() < DRONE_HALF_WIDTH_M + r {
            worst = Some(DRONE_CEILING_M - DRONE_CLEARANCE_M);
            break;
        }
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_route_est_un_canal() {
        assert!(touches_road(0.0, 1.0));
        assert!(touches_road(road_clearance_m() + 4.0, 5.0));
        assert!(!touches_road(road_clearance_m() + 6.0, 5.0));
        assert!(!touches_road(-(road_clearance_m() + 6.0), 5.0));
    }

    #[test]
    fn les_avenues_sont_periodiques() {
        let d = Seed::world(1).child(100);
        let a = Annex::Monoliths;
        let start = avenue_start(d, a, 3);
        assert!(touches_avenue(d, a, start + 10.0, 1.0));
        assert!(!touches_avenue(d, a, start - 20.0, 5.0));
        let l_av = AVENUE_EVERY_CELLS * a.params().cell_m;
        assert!((avenue_start(d, a, 4) - start - l_av).abs() < 1e-9);
    }
}

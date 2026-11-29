//! Où est le tube dans le quartier Hyper-Transit : une fonction pure de l'index de rangée et du plan de quartiers.
//!
//! Un segment `Tunnel` du plan commence par son dégradé d'entrée (les emplacements de l'ancien quartier s'y mêlent), puis
//! [`APPROACH_ROWS`] rangées de plaine, puis alterne tube ([`TUBE_ROWS`]) et plaine ([`GAP_ROWS`]) jusqu'au segment
//! suivant. Le tube s'arrête net au début du segment suivant : une bouche de plus, jamais un tube coupé sans bouche.
//!
//! Le plan ne change qu'au-delà des rangées générées et garde l'origine de chaque segment (`DistrictSpan::origin`) : la
//! zone d'une rangée vivante ne bouge donc jamais, et les bouches non plus.

use cf_show::district::DistrictKind;

use crate::scenery::DistrictPlan;
use crate::world::CHUNK_LENGTH_M;

/// Rangées de plaine entre la fin du dégradé et la première bouche.
pub const APPROACH_ROWS: i64 = 8;
/// Longueur d'un tube, en rangées : 72 × 26 m = 1 872 m. Assez long pour qu'au milieu aucune bouche ne soit en vue
/// (`sight::tube_sight_m` ≈ 894 m au repos), voir le test du milieu du tube.
pub const TUBE_ROWS: i64 = 72;
/// Plaine entre deux tubes, en rangées (624 m).
pub const GAP_ROWS: i64 = 24;
/// Période du motif tube + plaine.
pub const PERIOD_ROWS: i64 = TUBE_ROWS + GAP_ROWS;

/// Rayon circonscrit de la section du tube `R0`, en m (P1 §1.1). Les étages de vol montent à 38,5 m : le plafond est à
/// `TUBE_CENTER_Y_M + R0·cos(π/8)` ≈ 52 m, les parois à ±27,7 m de l'axe, la route (±9 m) loin des parois.
pub const TUBE_RADIUS_M: f32 = 30.0;
/// Hauteur de l'axe du tube au-dessus de la route, en m : le bas de l'octogone passe 2,7 m sous la chaussée.
pub const TUBE_CENTER_Y_M: f32 = 25.0;
/// Largeur utile du tube `w` (deux apothèmes de l'octogone), en m : c'est elle que lit la portée de vue.
pub const TUBE_WIDTH_M: f64 = 2.0 * TUBE_RADIUS_M as f64 * 0.923_879_532_511_286_7;
/// Écart entre deux anneaux `L`, en m (deux anneaux par rangée).
pub const RING_SPACING_M: f32 = CHUNK_LENGTH_M / 2.0;

/// La zone d'une rangée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// Hors du quartier Hyper-Transit.
    Elsewhere,
    /// La plaine du quartier (extérieur du tube).
    Plain,
    /// Dans le tube. `depth` : rangées jusqu'à la bouche la plus proche (0 : la rangée de la bouche).
    Tube {
        /// Rangées jusqu'à la bouche la plus proche.
        depth: i64,
    },
}

impl Zone {
    /// La rangée est-elle dans le tube ?
    #[must_use]
    pub fn is_tube(self) -> bool {
        matches!(self, Self::Tube { .. })
    }

    /// La rangée appartient-elle au quartier (plaine ou tube) ?
    #[must_use]
    pub fn is_hyper(self) -> bool {
        !matches!(self, Self::Elsewhere)
    }
}

/// La zone de la rangée `index` d'après le plan de quartiers. Pur, sans allocation.
#[must_use]
pub fn zone_at(plan: &DistrictPlan, index: i64) -> Zone {
    let span = plan.span_at(index);
    if span.id.kind != DistrictKind::Tunnel {
        return Zone::Elsewhere;
    }
    // Le segment du plan par défaut n'a pas d'origine, et un segment posé « depuis toujours » (démos, tests : très loin
    // dans le passé) non plus : on compte alors depuis la rangée 0.
    let origin = if span.origin < i64::MIN / 2 { 0 } else { span.origin };
    let lead = origin.saturating_add(i64::from(span.blend_rows) + APPROACH_ROWS);
    if index < lead {
        return Zone::Plain;
    }
    let k = (index - lead).rem_euclid(PERIOD_ROWS);
    if k >= TUBE_ROWS {
        return Zone::Plain;
    }
    let mut depth = k.min(TUBE_ROWS - 1 - k);
    if let Some(next) = span.next_start {
        // Le tube s'arrête au segment suivant : la dernière rangée avant lui est une bouche.
        depth = depth.min(next - 1 - index);
    }
    Zone::Tube { depth }
}

/// Distance le long de la route (m, `s = −z`) du début de la rangée `index`.
#[must_use]
pub fn row_start_s(index: i64) -> f64 {
    index as f64 * f64::from(CHUNK_LENGTH_M)
}

/// La bouche la plus proche de `s` (m le long de la route) parmi les rangées `[first, last]` : sa distance le long de la
/// route, en m. Une bouche est une frontière entre une rangée du tube et une rangée qui n'en est pas. `None` sans bouche
/// dans la plage. Pur, sans allocation : au plus `last − first` lectures du plan.
#[must_use]
pub fn nearest_mouth_m(plan: &DistrictPlan, first: i64, last: i64, s: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    let mut prev = zone_at(plan, first).is_tube();
    for index in first + 1..=last {
        let tube = zone_at(plan, index).is_tube();
        if tube != prev {
            let d = (row_start_s(index) - s).abs();
            best = Some(best.map_or(d, |b: f64| b.min(d)));
        }
        prev = tube;
    }
    best
}

/// Une sphère (centre `at`, rayon `radius`, positions absolues) touche-t-elle la paroi du tube ? Pour les météores et la
/// caméra (`NeonWorld::collides`) : sans elle, un astre traversait le plafond et finissait sur la route du tube.
///
/// La section mêle hexagone et octogone (`mix(r6, r8, E_s)` au vertex) : sa paroi est comprise entre l'apothème de
/// l'hexagone (`R0·cos 30°` ≈ 26 m) et le rayon circonscrit `R0` ; on percute dans toute cette couronne, élargie du rayon
/// de la sphère. La courbure et la respiration du shader ne sont pas suivies (elles déforment l'image, pas la route
/// logique, comme pour les immeubles). La bouche est ouverte : on n'y percute que la tranche de la paroi.
#[must_use]
pub fn hits_shell(plan: &DistrictPlan, at: bevy::math::DVec3, radius: f64) -> bool {
    let index = (-at.z / f64::from(CHUNK_LENGTH_M)).floor() as i64;
    if !zone_at(plan, index).is_tube() {
        return false;
    }
    let rho = at.x.hypot(at.y - f64::from(TUBE_CENTER_Y_M));
    let outer = f64::from(TUBE_RADIUS_M);
    let inner = outer * (std::f64::consts::PI / 6.0).cos();
    rho > inner - radius && rho < outer + radius
}

#[cfg(test)]
pub(crate) mod tests {
    use cf_show::district::DistrictId;

    use super::*;
    use crate::scenery::SceneryConfig;

    /// Un plan dont le quartier tunnel commence à la rangée 10 avec un dégradé de 6 rangées.
    pub(crate) fn tunnel_plan(next: Option<i64>) -> DistrictPlan {
        let mut config = SceneryConfig::default();
        let tunnel = DistrictId {
            kind: DistrictKind::Tunnel,
            variant: 0,
        };
        assert!(config.push_district(0, 10, tunnel, 6));
        if let Some(next) = next {
            let neon = DistrictId {
                kind: DistrictKind::Neon,
                variant: 0,
            };
            assert!(config.push_district(10, next, neon, 6));
        }
        config.districts().clone()
    }

    #[test]
    fn plaine_puis_tube_puis_plaine() {
        let plan = tunnel_plan(None);
        assert_eq!(zone_at(&plan, 5), Zone::Elsewhere);
        let lead = 10 + 6 + APPROACH_ROWS;
        assert_eq!(zone_at(&plan, lead - 1), Zone::Plain);
        assert_eq!(zone_at(&plan, lead), Zone::Tube { depth: 0 });
        assert_eq!(
            zone_at(&plan, lead + TUBE_ROWS / 2),
            Zone::Tube {
                depth: TUBE_ROWS / 2 - 1
            }
        );
        assert_eq!(zone_at(&plan, lead + TUBE_ROWS - 1), Zone::Tube { depth: 0 });
        assert_eq!(zone_at(&plan, lead + TUBE_ROWS), Zone::Plain);
        assert_eq!(zone_at(&plan, lead + PERIOD_ROWS), Zone::Tube { depth: 0 });
    }

    #[test]
    fn le_segment_suivant_ferme_le_tube_par_une_bouche() {
        let lead = 10 + 6 + APPROACH_ROWS;
        let plan = tunnel_plan(Some(lead + 20));
        assert_eq!(zone_at(&plan, lead + 19), Zone::Tube { depth: 0 });
        assert_eq!(zone_at(&plan, lead + 20), Zone::Elsewhere);
        let mouth = nearest_mouth_m(&plan, lead + 10, lead + 40, row_start_s(lead + 12));
        assert_eq!(mouth, Some(8.0 * f64::from(CHUNK_LENGTH_M)));
    }

    #[test]
    fn la_zone_d_une_rangee_ne_bouge_pas_quand_le_plan_s_elague() {
        let mut config = SceneryConfig::default();
        config.set_districts_active(true);
        let tunnel = DistrictId {
            kind: DistrictKind::Tunnel,
            variant: 0,
        };
        let neon = DistrictId {
            kind: DistrictKind::Neon,
            variant: 1,
        };
        assert!(config.push_district(0, 10, tunnel, 6));
        let before: Vec<Zone> = (0..300).map(|i| zone_at(config.districts(), i)).collect();
        // Le segment néon d'avant est retiré : le tunnel devient le premier segment.
        assert!(config.prune_districts(60));
        for (i, zone) in (60..).zip(before.iter().skip(60)) {
            assert_eq!(zone_at(config.districts(), i), *zone, "rangée {i}");
        }
        assert!(config.push_district(300, 400, neon, 4));
    }

    #[test]
    fn la_paroi_du_tube_arrete_un_astre_mais_pas_la_route() {
        use bevy::math::DVec3;
        let plan = tunnel_plan(None);
        let lead = 10 + 6 + APPROACH_ROWS;
        let z = -(row_start_s(lead + 30) + 13.0);
        let axis = f64::from(TUBE_CENTER_Y_M);
        // Un astre qui tombe à la verticale de la route : arrêté au plafond, jamais à l'intérieur.
        let hit = (0..200)
            .map(|k| 120.0 - f64::from(k))
            .find(|&y| hits_shell(&plan, DVec3::new(3.0, y, z), 2.0));
        let y = hit.expect("le plafond arrête l'astre");
        assert!(y > axis + 24.0 && y < axis + 33.0, "arrêté à {y} m");
        // L'intérieur est libre : route, étages de vol (jusqu'à 38,5 m), axe.
        for (x, y) in [(0.0, 1.0), (8.0, 4.0), (-8.0, 20.0), (0.0, 38.5), (12.0, 30.0)] {
            assert!(!hits_shell(&plan, DVec3::new(x, y, z), 1.5), "({x}, {y}) libre");
        }
        // Hors du tube (plaine, autre quartier), aucune paroi.
        let plain = -(row_start_s(lead - 2) + 13.0);
        assert!(!hits_shell(&plan, DVec3::new(0.0, axis + 28.0, plain), 2.0));
        assert!(!hits_shell(&plan, DVec3::new(0.0, axis + 28.0, -row_start_s(5)), 2.0));
    }
}

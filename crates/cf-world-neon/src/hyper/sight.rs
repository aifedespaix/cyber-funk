//! Le culling propre au tunnel (P2 §3.4) : portée de vue dans un tube courbe, ville coupée dans le tube, intérieur réduit
//! à une carte à la bouche vu du dehors. Pur et sans allocation : une décision par rangée vivante, que
//! `hyper::cull` applique à la racine du tronçon (toutes ses pièces) ou à une famille de pièces.

use super::layout::{TUBE_WIDTH_M, Zone, nearest_mouth_m, row_start_s, zone_at};
use crate::scenery::DistrictPlan;
use crate::world::CHUNK_LENGTH_M;

/// Courbure de départ `κ0` du « curved-world », en 1/m (P1 §1.1).
pub const KAPPA0: f64 = 2.0e-4;
/// Rangées du tube dont l'intérieur reste dessiné vu de dehors, depuis la bouche ; au-delà, la carte émissive.
pub const MOUTH_DEPTH_ROWS: i64 = 2;

/// Rayon de courbure équivalent `R_c` d'une déformation `Δ = κ·z²` : le cercle osculateur a `Δ ≈ z²/(2R)`. Infini pour
/// une courbure nulle ou invalide.
#[must_use]
pub fn bend_radius_m(kappa: f64) -> f64 {
    if kappa.is_finite() && kappa > 0.0 {
        1.0 / (2.0 * kappa)
    } else {
        f64::INFINITY
    }
}

/// Portée de vue dans un tube de rayon de courbure `R_c` et de largeur `w` (P2 §3.4) :
/// `d_max = √(R_c·w − w²/4) + √(2·R_c·w)`. Le premier terme est la corde qui frôle la paroi intérieure depuis l'axe, le
/// second la tangente qui file jusqu'à la paroi extérieure. Infinie pour un tube droit.
#[must_use]
pub fn tube_sight_m(bend_radius_m: f64, width_m: f64) -> f64 {
    if !bend_radius_m.is_finite() {
        return f64::INFINITY;
    }
    let (r, w) = (bend_radius_m.max(0.0), width_m.max(0.0));
    (r * w - w * w / 4.0).max(0.0).sqrt() + (2.0 * r * w).sqrt()
}

/// La portée de coupe du tube : la plus courte de la portée de vue (courbure `κ0·mul`, le plus petit `|κ|` de la mesure :
/// `κ = κ0·(sin 2πφ/4, cos 2πφ/8)` a une norme d'au moins `κ0`) et de la brume (`fog_reach_m`).
#[must_use]
pub fn cut_m(kappa_mul: f64, fog_reach_m: f64) -> f64 {
    tube_sight_m(bend_radius_m(KAPPA0 * kappa_mul), TUBE_WIDTH_M).min(fog_reach_m.max(0.0))
}

/// Ce qu'une rangée vivante montre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowShow {
    /// La rangée entière (racine du tronçon) : faux, rien n'est dessiné.
    pub visible: bool,
    /// Les nervures et l'intérieur du tube.
    pub interior: bool,
    /// La carte émissive de la bouche (vue de dehors).
    pub card: bool,
}

impl RowShow {
    const ALL: Self = Self {
        visible: true,
        interior: true,
        card: false,
    };
    const HIDDEN: Self = Self {
        visible: false,
        interior: false,
        card: false,
    };
}

/// Le point de vue de l'image : où est la caméra le long de la route et ce qu'elle peut voir.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TubeView {
    /// Position de la caméra le long de la route (m, `s = −z`).
    pub cam_s: f64,
    /// Zone de la rangée de la caméra.
    pub cam_zone: Zone,
    /// Portée de coupe ([`cut_m`]).
    pub cut_m: f64,
    /// Distance (m) de la bouche la plus proche dans la fenêtre vivante.
    pub mouth_m: Option<f64>,
}

impl TubeView {
    /// Le point de vue de la caméra en `cam_s`, la fenêtre vivante étant `[first, last]`.
    #[must_use]
    pub fn new(plan: &DistrictPlan, cam_s: f64, (first, last): (i64, i64), cut_m: f64) -> Self {
        let index = (cam_s / f64::from(CHUNK_LENGTH_M)).floor() as i64;
        Self {
            cam_s,
            cam_zone: zone_at(plan, index),
            cut_m,
            mouth_m: nearest_mouth_m(plan, first, last, cam_s),
        }
    }

    /// Une bouche est-elle en vue depuis l'intérieur ?
    #[must_use]
    pub fn mouth_in_sight(&self) -> bool {
        self.mouth_m.is_some_and(|d| d < self.cut_m)
    }

    /// Ce que montre la rangée `index`, de zone `zone`.
    ///
    /// - **Caméra dans le tube** : les rangées du tube au-delà de la portée de coupe sont coupées (la brume du tube a déjà
    ///   tout avalé, ou la courbure les cache) ; tout ce qui n'est pas le tube (ville, plaine) est coupé, sauf si une bouche
    ///   est en vue. Écart : le cône (œil, contour de la bouche) est réduit à la rangée entière, une rangée couvrant toute
    ///   la largeur de la ville.
    /// - **Caméra dehors** : le tube garde sa coque ; son intérieur ne reste que sur [`MOUTH_DEPTH_ROWS`] rangées depuis
    ///   la bouche, et la carte émissive se pose à cette profondeur.
    #[must_use]
    pub fn show(&self, index: i64, zone: Zone) -> RowShow {
        let row_mid = row_start_s(index) + f64::from(CHUNK_LENGTH_M) / 2.0;
        let distance = (row_mid - self.cam_s).abs();
        if self.cam_zone.is_tube() {
            return match zone {
                Zone::Tube { .. } if distance <= self.cut_m + f64::from(CHUNK_LENGTH_M) => RowShow::ALL,
                Zone::Tube { .. } => RowShow::HIDDEN,
                _ if self.mouth_in_sight() => RowShow::ALL,
                _ => RowShow::HIDDEN,
            };
        }
        match zone {
            Zone::Tube { depth } => RowShow {
                visible: true,
                interior: depth < MOUTH_DEPTH_ROWS,
                card: depth == MOUTH_DEPTH_ROWS,
            },
            _ => RowShow::ALL,
        }
    }
}

#[cfg(test)]
mod tests {
    use cf_show::district::{DistrictId, DistrictKind};

    use super::super::layout::{APPROACH_ROWS, TUBE_ROWS};
    use super::*;
    use crate::scenery::SceneryConfig;
    use crate::world::{AHEAD, BEHIND};

    /// Brume de la ville au repos (`FogReach` par défaut, ln 50 / 0,0037).
    const FOG: f64 = 1057.0;

    fn plan() -> DistrictPlan {
        let mut config = SceneryConfig::default();
        let tunnel = DistrictId {
            kind: DistrictKind::Tunnel,
            variant: 0,
        };
        assert!(config.push_district(0, 10, tunnel, 6));
        config.districts().clone()
    }

    const LEAD: i64 = 10 + 6 + APPROACH_ROWS;

    #[test]
    fn formule_de_la_portee_de_vue() {
        // Tube droit : portée infinie.
        assert!(tube_sight_m(bend_radius_m(0.0), 55.0).is_infinite());
        // R_c = 2 500 m (κ0 = 2e-4), w = 55,4 m : √(2500·55,4 − 55,4²/4) + √(2·2500·55,4) ≈ 371,1 + 526,4.
        let d = tube_sight_m(bend_radius_m(KAPPA0), TUBE_WIDTH_M);
        let expected = (2500.0 * TUBE_WIDTH_M - TUBE_WIDTH_M.powi(2) / 4.0).sqrt() + (5000.0 * TUBE_WIDTH_M).sqrt();
        assert!((d - expected).abs() < 1e-9 && (890.0..905.0).contains(&d), "{d}");
        // L'hyperdrive (κ0 ×3) raccourcit la vue, la brume aussi.
        assert!(cut_m(3.0, FOG) < cut_m(1.0, FOG));
        assert!((cut_m(1.0, 300.0) - 300.0).abs() < 1e-9);
        // Décroissante en κ.
        let mut last = f64::INFINITY;
        for k in 1..50 {
            let d = tube_sight_m(bend_radius_m(KAPPA0 * f64::from(k) / 4.0), TUBE_WIDTH_M);
            assert!(d < last);
            last = d;
        }
    }

    #[test]
    fn au_milieu_du_tube_aucune_entite_exterieure_n_est_active() {
        let plan = plan();
        let mid = LEAD + TUBE_ROWS / 2;
        let cam_s = row_start_s(mid);
        let window = (mid - i64::from(BEHIND), mid + i64::from(AHEAD));
        for kappa_mul in [1.0, 3.0] {
            let view = TubeView::new(&plan, cam_s, window, cut_m(kappa_mul, FOG));
            assert!(view.cam_zone.is_tube());
            assert!(!view.mouth_in_sight(), "bouche à {:?} m", view.mouth_m);
            for index in window.0..=window.1 {
                let zone = zone_at(&plan, index);
                let show = view.show(index, zone);
                if !zone.is_tube() {
                    assert!(!show.visible, "rangée extérieure {index} active au milieu du tube");
                }
                assert!(!show.card);
            }
        }
    }

    #[test]
    fn pres_d_une_bouche_la_plaine_reste_en_vue() {
        let plan = plan();
        let cam = LEAD + 4;
        let window = (cam - i64::from(BEHIND), cam + i64::from(AHEAD));
        let view = TubeView::new(&plan, row_start_s(cam) + 13.0, window, cut_m(1.0, FOG));
        assert!(view.mouth_in_sight());
        assert!(view.show(LEAD - 1, zone_at(&plan, LEAD - 1)).visible);
        // Le tube au-delà de la portée de coupe est coupé.
        let far = LEAD + 4 + 40;
        assert!(!view.show(far, zone_at(&plan, far)).visible);
    }

    #[test]
    fn vu_de_dehors_l_interieur_se_reduit_a_une_carte() {
        let plan = plan();
        let cam = LEAD - 3;
        let view = TubeView::new(&plan, row_start_s(cam), (cam - 38, cam + 46), cut_m(1.0, FOG));
        assert!(!view.cam_zone.is_tube());
        let entry = view.show(LEAD, zone_at(&plan, LEAD));
        assert!(entry.visible && entry.interior && !entry.card);
        let card = view.show(LEAD + MOUTH_DEPTH_ROWS, zone_at(&plan, LEAD + MOUTH_DEPTH_ROWS));
        assert!(card.visible && !card.interior && card.card);
        let deep = view.show(LEAD + 20, zone_at(&plan, LEAD + 20));
        assert!(
            deep.visible && !deep.interior && !deep.card,
            "la coque reste, pas l'intérieur"
        );
    }
}

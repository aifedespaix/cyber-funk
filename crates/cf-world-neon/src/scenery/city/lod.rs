//! LOD de la ville procédurale par **taille projetée** (P2 §3.4, `cf_render::culling::projected`) : les pièces qui
//! tombent sous [`THIN_OUT_PX`] sortent.
//!
//! Mesure (`tests::le_lod_retire_un_tiers_des_pieces_de_la_ruche`) : dans la Ruche, 35 % des pièces de la fenêtre
//! en deçà de la brume (2 421 sur 6 829 : câbles, antennes, conduites, panneaux, petits volumes lointains) font moins de
//! 2 px de large, à la distance minorée qu’utilise le système (51 % de toute la fenêtre à la distance vraie).
//! Ce sont des instances de plus dans le lot (extraction, tampon d'instances, sommets) qui ne dessinent qu'un scintillement de
//! pixels isolés. Les corps des tours, eux, restent jusqu'à la brume.
//!
//! Par rangée et non par pièce : la rangée garde une **coupure** `c` (une classe de taille) et cache les pièces de
//! classe inférieure. La classe `k` d'une pièce est la plus petite demi-largeur `r_k = 0,125·2^k` m qui couvre la
//! demi-dimension médiane de son pavé (un câble ou une antenne est fin, un panneau large : c'est la médiane qui reste
//! visible). La coupure monte quand `px(r_c)` passe 15 % sous 2 px et redescend quand `px(r_{c−1})` repasse 15 % au-dessus
//! (hystérésis de `projected`), jamais pendant un kick (`KICK_HOLD`). Sans fondu tramé : un objet de moins de 2 px qui
//! sort ne se voit pas, et les 32 bits du tag des pièces procédurales sont déjà pris. Les pièces ne sont réécrites que
//! quand la coupure d'une rangée change ou que la rangée est re-tirée.
//!
//! Distance : celle de la caméra à la tranche de la rangée le long de la route, sans l'écart latéral (minorée : une
//! pièce n'est jamais cachée plus tôt qu'elle ne devrait).

use cf_render::{
    culling::projected::HYSTERESIS, culling::projected::KICK_HOLD, culling::projected::THIN_OUT_PX,
    culling::projected::projected_px,
};

/// Classes de taille : `r_k = BASE_RADIUS_M·2^k`, de 0,125 m à 16 m.
pub const CLASSES: u8 = 8;
/// Demi-largeur de la classe 0, en m.
pub const BASE_RADIUS_M: f32 = 0.125;

/// Demi-largeur de la classe `k`, en m.
#[must_use]
pub fn class_radius_m(k: u8) -> f32 {
    BASE_RADIUS_M * f32::from(1u16 << k.min(15))
}

/// La classe d'une pièce de dimensions `size` (m) : la plus petite qui couvre sa demi-dimension médiane. Les pièces de
/// la dernière classe ne sortent jamais.
#[must_use]
pub fn class_of(size: [f32; 3]) -> u8 {
    let [a, b, c] = size;
    let median = a.max(b).min(a.min(b).max(c));
    (0..CLASSES)
        .find(|&k| class_radius_m(k) >= median / 2.0)
        .unwrap_or(CLASSES)
}

/// La coupure d'une rangée à `distance_m` en partant de `current`, pour un écran de `screen_h_px` et un champ vertical
/// `fov_y_rad` : les pièces de classe `< coupure` sont cachées.
#[must_use]
pub fn cutoff_with_hysteresis(current: u8, distance_m: f32, screen_h_px: f32, fov_y_rad: f32) -> u8 {
    let px = |k: u8| projected_px(class_radius_m(k), distance_m, screen_h_px, fov_y_rad);
    let mut cut = current.min(CLASSES);
    // Plus de détail : la classe juste sous la coupure doit dépasser le seuil de 15 %.
    while cut > 0 && px(cut - 1) > THIN_OUT_PX * (1.0 + HYSTERESIS) {
        cut -= 1;
    }
    // Moins de détail : la classe de la coupure doit passer 15 % sous le seuil.
    while cut < CLASSES && px(cut) < THIN_OUT_PX * (1.0 - HYSTERESIS) {
        cut += 1;
    }
    cut
}

/// Distance minorée (m) de la caméra aux pièces d'une rangée dont l'ancre est à `along_m` le long de la route : moins
/// la demi-rangée et la portée des bâtiments autour de leur site (`city_reach_m`), sans l'écart latéral.
#[must_use]
pub fn row_distance_m(along_m: f32, reach_m: f32) -> f32 {
    (along_m - 13.0 - reach_m).max(1.0)
}

/// La coupure d'une rangée, tenue d'image en image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RowCut {
    /// Classes cachées : `0..cut`.
    pub cut: u8,
}

impl RowCut {
    /// Coupure posée d'emblée (rangée qui entre ou re-tirée) : pas d'hystérésis à respecter.
    #[must_use]
    pub fn at(distance_m: f32, screen_h_px: f32, fov_y_rad: f32) -> Self {
        Self {
            cut: cutoff_with_hysteresis(0, distance_m, screen_h_px, fov_y_rad),
        }
    }

    /// Avance d'une image ; rend vrai si la coupure change. Aucun changement pendant un kick.
    pub fn update(&mut self, distance_m: f32, screen_h_px: f32, fov_y_rad: f32, kick: f32) -> bool {
        let want = cutoff_with_hysteresis(self.cut, distance_m, screen_h_px, fov_y_rad);
        if want == self.cut || kick >= KICK_HOLD {
            return false;
        }
        self.cut = want;
        true
    }

    /// Une pièce de classe `class` est-elle dessinée ?
    #[must_use]
    pub fn shows(self, class: u8) -> bool {
        class >= self.cut
    }
}

/// La coupure de chaque emplacement du streaming (et l'index du tronçon qu'elle concerne). Allouée au premier passage.
#[derive(Debug, Default)]
pub struct CityLod {
    cuts: Vec<Option<(i64, RowCut)>>,
}

/// `CfSet::Simulate`, après les tronçons : cache les pièces procédurales sous 2 px, rangée par rangée.
pub fn thin_city(
    world: bevy::prelude::Res<crate::world::NeonWorld>,
    stream: bevy::prelude::Res<cf_render::ChunkStream<crate::world::NeonWorld>>,
    assets: bevy::prelude::Res<crate::scenery::SceneryAssets>,
    pose: Option<bevy::prelude::Res<cf_render::CameraPose>>,
    signals: Option<bevy::prelude::Res<cf_runtime::audio::FilteredSignals>>,
    mut lod: bevy::prelude::Local<CityLod>,
    mut pieces: bevy::prelude::Query<(&bevy::prelude::Transform, &mut bevy::prelude::Visibility)>,
) {
    use bevy::prelude::{DetectChangesMut, Visibility};
    let slots = stream.layout().count() as usize;
    if lod.cuts.len() != slots {
        lod.cuts = vec![None; slots];
    }
    let cam = pose.as_deref().map_or(stream.focus(), |p| p.position);
    let fov = pose.as_deref().map_or(50.0, |p| p.fov_deg).to_radians();
    let kick = signals
        .as_deref()
        .map_or(0.0, cf_runtime::audio::FilteredSignals::kick_pulse);
    let reach = super::city_reach_m(world.scenery()) as f32;
    let screen = crate::hyper::cull::SCREEN_H_PX;
    for chunk in stream.live().iter() {
        let Some(slot) = stream.slot_of(chunk.index) else {
            continue;
        };
        let along = (cam.z - chunk.anchor.z).abs() as f32;
        let distance = row_distance_m(along, reach);
        let Some(state) = lod.cuts.get_mut(slot) else { continue };
        let refilled = stream.filled().any(|c| c.index == chunk.index);
        let changed = match state {
            Some((index, cut)) if *index == chunk.index && !refilled => cut.update(distance, screen, fov, kick),
            _ => {
                *state = Some((chunk.index, RowCut::at(distance, screen, fov)));
                true
            }
        };
        let (true, Some((_, cut))) = (changed, *state) else {
            continue;
        };
        for &entity in stream.pieces(slot, assets.city_pieces) {
            if let Ok((transform, mut visibility)) = pieces.get_mut(entity) {
                visibility.set_if_neq(if cut.shows(class_of(transform.scale.to_array())) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenery::city::city_reach_m;
    use crate::scenery::layout::Row;
    use cf_show::district::{DistrictId, DistrictKind};

    const H: f32 = 1080.0;
    const FOV: f32 = 0.872_664_6; // 50°

    #[test]
    fn la_classe_suit_la_dimension_mediane() {
        assert_eq!(class_of([0.15, 0.15, 12.0]), 0, "câble : fin");
        assert_eq!(class_of([0.3, 9.0, 0.3]), 1, "antenne : fine");
        assert_eq!(class_of([4.0, 2.0, 0.2]), 3, "panneau : sa largeur reste");
        assert_eq!(
            class_of([30.0, 120.0, 30.0]),
            CLASSES - 1,
            "corps de tour : la plus grande classe"
        );
        assert_eq!(class_of([80.0, 300.0, 80.0]), CLASSES, "au-delà : jamais coupé");
    }

    #[test]
    fn la_coupure_monte_avec_la_distance_et_tient_son_hysteresis() {
        let near = RowCut::at(20.0, H, FOV);
        let far = RowCut::at(900.0, H, FOV);
        assert_eq!(near.cut, 0, "tout près, tout est dessiné");
        assert!(far.cut >= 2, "à 900 m, câbles et antennes sortent ({})", far.cut);
        assert!(far.shows(class_of([30.0, 120.0, 30.0])), "les corps de tour restent");
        // Hystérésis : autour du seuil, un aller-retour de 5 % ne bascule pas.
        let mut cut = RowCut::at(300.0, H, FOV);
        let start = cut.cut;
        let edge = (250u16..2_000)
            .map(f32::from)
            .find(|&d| cutoff_with_hysteresis(start, d, H, FOV) != start)
            .unwrap_or(2_000.0);
        assert!(!cut.update(edge * 0.97, H, FOV, 0.0));
        assert!(cut.update(edge * 1.01, H, FOV, 0.0));
        assert!(!cut.update(edge * 0.95, H, FOV, 0.0), "15 % de marge avant de revenir");
        // Pendant un kick, rien ne bouge.
        let mut held = RowCut::at(20.0, H, FOV);
        assert!(!held.update(900.0, H, FOV, 1.0));
        assert!(held.update(900.0, H, FOV, 0.0));
    }

    /// Mesure du gain : la fenêtre du streaming dans la Ruche, caméra sur la route, distance minorée comme le système.
    #[test]
    fn le_lod_retire_un_tiers_des_pieces_de_la_ruche() {
        let mut config = crate::scenery::SceneryConfig::default();
        config.set_districts_active(true);
        let id = DistrictId {
            kind: DistrictKind::Hive,
            variant: 1,
        };
        assert!(config.push_district(-1_000_000, -999_000, id, 0));
        let (mut total, mut hidden, mut bodies_hidden) = (0, 0, 0);
        for index in -38i64..=46 {
            let along = (index as f32 * 26.0).abs();
            let distance = row_distance_m(along, city_reach_m(&config) as f32);
            // Au-delà de la brume (988 m), `VisibilityRange` coupe déjà : on ne compte pas ce gain-là.
            if along > 988.0 {
                continue;
            }
            let cut = RowCut::at(distance, H, FOV);
            for part in Row::generate(index, &config).city_parts() {
                total += 1;
                if !cut.shows(class_of(part.size)) {
                    hidden += 1;
                    bodies_hidden += usize::from(part.size[1] > 40.0 && part.size[0] > 8.0);
                }
            }
        }
        assert!(total > 5_000, "{total} pièces");
        // Mesuré : 2 421 sur 6 829 (35 %) en deçà de la brume, Ruche variante 1.
        assert!(hidden * 10 > total * 3, "{hidden} pièces sur {total} sous 2 px");
        assert_eq!(bodies_hidden, 0, "aucun grand volume ne sort");
    }
}

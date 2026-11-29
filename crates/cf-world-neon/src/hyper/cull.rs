//! Le culling du tunnel appliqué aux tronçons vivants (P2 §3.4), et le LOD des câbles de la plaine.
//!
//! Après les tronçons (`CfSet::Simulate`) : la décision de [`TubeView::show`] devient la `Visibility` de la racine du
//! tronçon (toutes ses pièces, ville comprise) et celle des nervures et de la carte de bouche. Le streaming remet la racine
//! à `Inherited` quand il re-tire un tronçon ; ce système repasse chaque image (`set_if_neq` : rien n'est écrit si rien ne
//! change). Aucune allocation en régime établi : l'état de LOD par emplacement est alloué au premier passage.
//!
//! LOD : les câbles sortent sous [`THIN_OUT_PX`] (P2 §3.4), avec l'hystérésis et le fondu tramé de
//! `cf_render::culling::projected` ; le tramage est écrit dans les bits 12..15 du tag des câbles du tronçon, et seulement
//! pendant un fondu.

use bevy::mesh::MeshTag;
use bevy::prelude::*;
use cf_render::audio::FilteredSignals;
use cf_render::culling::projected::{LOD_PX, LodState, THIN_OUT_PX, projected_px};
use cf_render::{CameraPose, ChunkStream};

use super::layout::{Zone, nearest_mouth_m, zone_at};
use super::plan::{CABLE_RADIUS_M, PYLON_H_M, PYLON_X_M};
use super::sight::{TubeView, cut_m};
use super::systems::HyperState;
use crate::atmosphere::FogReach;
use crate::world::{CHUNK_LENGTH_M, NeonWorld};

/// Hauteur d'écran de référence (px) : celle du projecteur.
pub const SCREEN_H_PX: f32 = 1080.0;

/// Les familles que le culling du tunnel touche, posées par `NeonWorld::setup`.
#[derive(Resource, Debug, Clone, Copy)]
pub struct HyperCullFamilies(pub super::plan::HyperFamilies);

/// Les deux fonds de tube (devant, derrière), créés à l'ouverture.
#[derive(Resource, Debug, Clone, Copy)]
pub struct TubeCaps(pub [Entity; 2]);

/// La coupe du tunnel rangée par rangée, pour ce qui n'est pas une pièce de tronçon : enseignes de route, trafic,
/// immeubles-repères (C7 les laissait dessinés au cœur du tube). Écrite par [`cull_tunnel`] ; leurs systèmes la lisent
/// et cachent ce qui tombe dans une rangée coupée, en restant seuls maîtres de leur `Visibility` (pas de bascule à
/// défaire). Un système qui tourne avant `cull_tunnel` lit la coupe de l'image précédente : une image de retard à la
/// portée de coupe, sous 95 % de brume.
#[derive(Resource, Debug, Default, Clone)]
pub struct TubeCut {
    /// Index de la première rangée de `hidden`.
    first: i64,
    /// Rangées coupées, de `first` à `first + len − 1` (alloué au premier passage, à la taille de la fenêtre).
    hidden: Vec<bool>,
    /// Hors de la fenêtre vivante : coupé (caméra au cœur du tube) ou non.
    beyond: bool,
}

impl TubeCut {
    /// Un objet à la position absolue `z` (m) tombe-t-il dans une rangée coupée ?
    #[must_use]
    pub fn hides(&self, z: f64) -> bool {
        let index = (-z / f64::from(CHUNK_LENGTH_M)).floor() as i64;
        usize::try_from(index - self.first)
            .ok()
            .and_then(|k| self.hidden.get(k).copied())
            .unwrap_or(self.beyond)
    }

    /// Rien n'est coupé (caméra hors du tube, ou bouche en vue).
    #[must_use]
    pub fn is_clear(&self) -> bool {
        !self.beyond && !self.hidden.contains(&true)
    }
}

/// L'état du LOD des câbles, un par emplacement du streaming.
#[derive(Debug, Default)]
pub struct CableLod {
    states: Vec<LodState>,
}

/// La taille projetée des câbles d'une rangée, ramenée à l'échelle des seuils de LOD : `THIN_OUT_PX` tombe sur le
/// dernier seuil (8 px), pour réutiliser l'hystérésis et le fondu communs.
fn cable_px(cam: Vec3, index: i64, fov_deg: f32) -> f32 {
    let z = -(index as f32 + 0.5) * CHUNK_LENGTH_M;
    let dx = (cam.x.abs() - PYLON_X_M).abs();
    let dy = cam.y - (PYLON_H_M - 8.0);
    let d = (dx * dx + dy * dy + (cam.z - z).powi(2)).sqrt();
    projected_px(CABLE_RADIUS_M, d, SCREEN_H_PX, fov_deg.to_radians()) * LOD_PX[2] / THIN_OUT_PX
}

/// Le tramage (0 : entier, 15 : effacé) d'un état de LOD des câbles.
fn cable_dither(lod: LodState) -> u32 {
    let gone = |level: u8| if level >= 3 { 1.0 } else { 0.0 };
    let (a, b) = (gone(lod.level), gone(lod.target));
    let amount = a + (b - a) * lod.fade;
    (amount * 15.0).round() as u32
}

/// `CfSet::Simulate`, après les tronçons et `update_hyper`.
#[allow(clippy::too_many_arguments)] // Les paramètres d'un système Bevy.
pub fn cull_tunnel(
    time: Res<Time<Real>>,
    world: Res<NeonWorld>,
    stream: Res<ChunkStream<NeonWorld>>,
    families: Res<HyperCullFamilies>,
    pose: Option<Res<CameraPose>>,
    fog: Option<Res<FogReach>>,
    signals: Option<Res<FilteredSignals>>,
    state: Res<HyperState>,
    arches: Option<Res<crate::scenery::arches::ArchPool>>,
    caps: Option<Res<TubeCaps>>,
    origin: Option<Res<cf_render::FloatingOrigin>>,
    mut transforms: Query<&mut Transform>,
    mut lod: Local<CableLod>,
    mut cut: ResMut<TubeCut>,
    mut visibility: Query<&mut Visibility>,
    mut tags: Query<&mut MeshTag>,
) {
    let families = families.0;
    let plan = world.scenery().districts();
    let cam = pose.as_deref().map_or(stream.focus(), |p| p.position);
    let fov = pose.as_deref().map_or(50.0, |p| p.fov_deg);
    let live = stream.live();
    let (Some(first), Some(last)) = (live.iter().map(|c| c.index).min(), live.iter().map(|c| c.index).max()) else {
        return;
    };
    let kappa_mul = 1.0 + 2.0 * f64::from(state.events.fx().hyper);
    let reach = fog
        .as_deref()
        .map_or(f64::from(cf_render::FOG_FULL_M), |f| f64::from(f.0));
    let view = TubeView::new(plan, -cam.z, (first, last), cut_m(kappa_mul, reach));
    let slots = stream.layout().count() as usize;
    if lod.states.len() != slots {
        lod.states = vec![LodState::default(); slots];
    }
    write_cut(&mut cut, &view, plan, (first, last));
    let kick = signals.as_deref().map_or(0.0, FilteredSignals::kick_pulse);
    let dt = time.delta_secs();
    let cam_f = cam.as_vec3();
    let mut set = |entity: Entity, on: bool| {
        if let Ok(mut v) = visibility.get_mut(entity) {
            v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        }
    };
    // Les arches de Sillage ne sont pas des pièces de tronçon : au cœur du tube elles seraient la seule chose dehors.
    if view.cam_zone.is_tube() && !view.mouth_in_sight() {
        for &arch in arches.as_deref().map_or(&[][..], |a| a.entities()) {
            set(arch, false);
        }
    }
    // Les fonds de tube : devant et derrière, à la portée de coupe, si aucune bouche n'est en vue de ce côté.
    if let Some(caps) = caps.as_deref() {
        let origin = origin
            .as_deref()
            .map_or(bevy::math::DVec3::ZERO, cf_render::FloatingOrigin::origin);
        let index = (-cam.z / f64::from(CHUNK_LENGTH_M)).floor() as i64;
        for (k, (from, to, sign)) in [(index, last, -1.0), (first, index, 1.0)].into_iter().enumerate() {
            let mouth = nearest_mouth_m(plan, from, to, -cam.z);
            let on = view.cam_zone.is_tube() && mouth.is_none_or(|d| d >= view.cut_m);
            set(caps.0[k], on);
            if on && let Ok(mut t) = transforms.get_mut(caps.0[k]) {
                let z = cam.z + sign * view.cut_m - origin.z;
                t.translation = Vec3::new(0.0, super::layout::TUBE_CENTER_Y_M - origin.y as f32, z as f32);
            }
        }
    }
    for chunk in live.iter() {
        let Some(slot) = stream.slot_of(chunk.index) else {
            continue;
        };
        let zone = zone_at(plan, chunk.index);
        let show = view.show(chunk.index, zone);
        if let Some(root) = stream.root(slot) {
            set(root, show.visible);
        }
        match zone {
            Zone::Tube { depth } => {
                for &rib in stream.pieces(slot, families.rib) {
                    set(rib, show.interior);
                }
                if depth == super::sight::MOUTH_DEPTH_ROWS
                    && let Some(&card) = stream.pieces(slot, families.card).first()
                {
                    set(card, show.card);
                }
            }
            Zone::Plain if chunk.index.rem_euclid(2) == 0 => {
                let px = cable_px(cam_f, chunk.index, fov);
                let refilled = stream.filled().any(|c| c.index == chunk.index);
                let Some(state) = lod.states.get_mut(slot) else {
                    continue;
                };
                let changed = if refilled {
                    *state = LodState::at(px);
                    true
                } else {
                    state.update(px, dt, kick)
                };
                if !changed {
                    continue;
                }
                let dither = cable_dither(*state);
                for &cable in stream.pieces(slot, families.cable) {
                    set(cable, dither < 15);
                    if let Ok(mut tag) = tags.get_mut(cable) {
                        let value = (tag.value & 0xfff) | dither << 12;
                        if tag.value != value {
                            tag.value = value;
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Recopie la décision de [`TubeView::show`] de chaque rangée vivante dans la coupe partagée (sans allocation une fois
/// la fenêtre connue ; `set_if_neq` à la ressource : ses lecteurs ne voient un changement que s'il y en a un).
fn write_cut(
    cut: &mut ResMut<TubeCut>,
    view: &TubeView,
    plan: &crate::scenery::DistrictPlan,
    (first, last): (i64, i64),
) {
    let len = usize::try_from(last - first + 1).unwrap_or(0);
    let beyond = view.cam_zone.is_tube() && !view.mouth_in_sight();
    let same = cut.first == first
        && cut.beyond == beyond
        && cut.hidden.len() == len
        && cut
            .hidden
            .iter()
            .zip(first..)
            .all(|(&h, index)| h != view.show(index, zone_at(plan, index)).visible);
    if same {
        return;
    }
    let cut = &mut **cut;
    cut.first = first;
    cut.beyond = beyond;
    cut.hidden.resize(len, false);
    for (h, index) in cut.hidden.iter_mut().zip(first..) {
        *h = !view.show(index, zone_at(plan, index)).visible;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_cables_sortent_vers_deux_cents_metres() {
        // Caméra au ras de la route, au milieu : le câble de 0,18 m tombe sous 2 px vers 180–210 m (champ de 50°).
        let near = cable_px(Vec3::new(0.0, 6.0, 0.0), -4, 50.0);
        let far = cable_px(Vec3::new(0.0, 6.0, 0.0), -12, 50.0);
        assert!(near > LOD_PX[2], "à ~110 m le câble reste : {near}");
        assert!(far < LOD_PX[2], "à ~320 m il sort : {far}");
        let fading = LodState {
            level: 2,
            target: 3,
            fade: 0.5,
        };
        assert_eq!(cable_dither(fading), 8);
        assert_eq!(cable_dither(LodState::at(1.0)), 15);
        assert_eq!(cable_dither(LodState::at(100.0)), 0);
    }
}

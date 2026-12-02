//! Ce que [`super::systems::render_signs`] écrit pour une unité : les paramètres du shader (`SignParams`) d'après
//! l'aspect du format, la palette et l'état de l'unité, et l'ajustement de la structure (pied, dalle) à son panneau.

use bevy::math::{Vec3, Vec4};
use bevy::prelude::*;
use cf_render::palette::LinearRgb;
use cf_render::{AbsolutePosition, SceneColor, ScenePalette, StreamFocus};
use cf_runtime::audio::FilteredSignals;
use cf_runtime::{CurrentShow, CurrentShowFx, WorldAudio};
use super::ads::AdKind;
use super::atlas::{FLAG_VERDICT, Secondary};
use super::audio::{SignAudio, SignListener};
use super::bake::SignAtlas;
use super::flash::SignFlash;
use super::formats::{Look, Mount};
use super::lookup::{cell_key, strip_key};
use super::material::{LOOK_CAMERA, LOOK_GHOST, LOOK_HOLO, LOOK_METAL, LOOK_NEON, SignMaterial, SignParams};
use super::rig::{Resolved, SignRig, SignUnitIndex};
use super::road::{CamShot, POOL, RoadFrame, SignRoad, Unit};
use super::show_signs::SignShow;
use super::structure::{self, PartKind, SLAB_FRONT};
use crate::feeds::{FeedDemand, FeedImages, FeedReady, SHOTS};
use crate::pilot::flight::Obstruction;
use crate::pilot::{CarAnimation, PilotBrain, to_kmh};
use crate::rng::hash;

/// Le rendu d'une unité pour cette image : tout ce que le shader lit.
#[derive(Debug, Clone, Copy)]
pub(super) struct Draw<'a> {
    unit: &'a Unit,
    view: &'a Resolved,
    audio: &'a SignAudio,
    pulse: f32,
    burst: f32,
    shown: f32,
    radar: bool,
    time_s: f32,
    page_size: Vec4,
    strip_page_h: f32,
    /// La caméra annexe de ce plan a déjà rendu une image.
    footage: bool,
}

pub(super) fn look_code(look: Look) -> f32 {
    match look {
        Look::Holo => LOOK_HOLO,
        Look::Metal => LOOK_METAL,
        Look::Ghost => LOOK_GHOST,
        Look::Neon => LOOK_NEON,
        Look::Camera => LOOK_CAMERA,
    }
}

/// Les uniformes d'une enseigne (hors couleurs, que la palette fournit).
pub(super) fn params(d: &Draw<'_>, palette: &ScenePalette) -> SignParams {
    let (Some(state), Some(cell), Some(look)) = (&d.unit.state, d.view.cell, d.view.look) else {
        return SignParams::default();
    };
    let accent = linear(palette, state.ad.accent());
    let second = match cell.secondary {
        Secondary::Role(role) => linear(palette, role),
        Secondary::Accent => accent,
        Secondary::None => Vec3::ZERO,
    };
    let verdict = cell.flags & FLAG_VERDICT != 0;
    let strip = d.view.strip;
    // Le flash de ce panneau : le niveau du limiteur d'événements, pour les panneaux concernés seulement.
    let flash = if verdict || (look == Look::Camera && d.radar) {
        d.burst
    } else {
        0.0
    };
    let pos = d.unit.ticker.position(d.audio, f64::from(state.seed));
    SignParams {
        cell: Vec4::new(f32::from(cell.x), f32::from(cell.y), d.page_size.x, d.page_size.y),
        strip: strip.map_or(Vec4::ZERO, |s| {
            Vec4::new(f32::from(s.y), super::atlas::PAGE_W as f32, s.period, pos)
        }),
        layout: Vec4::new(
            d.strip_page_h,
            f32::from(u8::from(strip.is_some())),
            f32::from(u8::from(matches!(look, Look::Ghost))),
            look_code(look),
        ),
        accent: accent.extend(d.unit.opacity * d.shown),
        ice: linear(palette, SceneColor::Ice).extend(1.0),
        second: second.extend(cell.flags as f32),
        ink: linear(palette, SceneColor::Ink).extend(1.0),
        velvet: linear(palette, SceneColor::Velvet).extend(state.seed),
        state: Vec4::new(d.pulse, flash, d.pulse, d.time_s),
        feed: Vec4::new(
            d.audio.kmh,
            10.0 + (hash(f64::from(state.seed), 9.0) * 90.0).floor() as f32,
            match state.shot {
                CamShot::Wide => 0.0,
                CamShot::Front => 1.0,
                CamShot::Side => 2.0,
            },
            f32::from(u8::from(state.live)),
        ),
        misc: Vec4::new(
            f32::from(u8::from(d.unit.format.is_some_and(|f| f.format().mount == Mount::None))),
            match (look, verdict) {
                (_, true) => 2.2,
                (Look::Camera, _) => 1.5,
                _ => 0.0,
            },
            f32::from(u8::from(d.audio.calm)),
            f32::from(u8::from(d.footage)),
        ),
    }
}

/// Réécrit `value` dans l'actif seulement s'il diffère : Bevy ne re-prépare pas un matériau qui n'a pas changé.
pub(super) fn set_color(materials: &mut Assets<StandardMaterial>, handle: &Handle<StandardMaterial>, rgb: Vec3) {
    let color = Color::linear_rgb(rgb.x, rgb.y, rgb.z);
    if materials.get(handle).is_some_and(|m| m.base_color != color)
        && let Some(mut m) = materials.get_mut(handle)
    {
        m.base_color = color;
    }
}

/// `CfSet::Present` : pose les entités et le matériau de chaque unité d'après la route.
#[allow(clippy::too_many_arguments)] // Les paramètres d'un système Bevy : ressources et requêtes.

/// Rang d'un plan de caméra dans les images de `feeds` (large, de face, de profil).
pub(super) const fn shot_index(shot: CamShot) -> usize {
    match shot {
        CamShot::Wide => 0,
        CamShot::Front => 1,
        CamShot::Side => 2,
    }
}

pub(super) fn look_of(format: super::formats::FormatId) -> Look {
    format.format().look
}

/// La structure du format actuel de l'unité (recalculée à la demande : une poignée de produits, sans allocation).
pub(super) fn fit_of(unit: &Unit) -> Option<structure::Fit> {
    let format = unit.format?;
    let f = format.format();
    Some(structure::fit(
        f.mount,
        unit.width,
        unit.height,
        unit.side,
        unit.layout.y,
        f.mount != Mount::None,
        f.look != Look::Neon,
        unit.round,
    ))
}

/// Pose les pièces de structure d'une unité qui vient de recevoir un panneau.
pub(super) fn fit_structure(
    rig: &super::rig::UnitRig,
    unit: &Unit,
    parts: &mut Query<(&mut Transform, &mut Visibility), Without<SignUnitIndex>>,
) {
    let Some(fit) = fit_of(unit) else { return };
    for kind in PartKind::ALL {
        let Ok((mut transform, _)) = parts.get_mut(rig.parts[kind.index()]) else {
            continue;
        };
        if let Some(part) = fit.parts[kind.index()] {
            transform.translation = part.pos;
            transform.scale = part.scale;
        }
    }
}

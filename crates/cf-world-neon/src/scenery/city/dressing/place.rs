//! L'habillage devenu pièces : panneaux des visuels, antennes (disque de Poisson), conduites de vapeur (chemin de
//! Manhattan), câbles en caténaire (segments). Tout est posé à la génération de la rangée, rien n'est réécrit par image.
//!
//! Écarts assumés (voir le journal de `CHANTIERS.md`) : la courbe des câbles est tirée en six segments à la génération
//! (le balancement au vertex de P2 §2.3 n'est pas fait) ; les faisceaux parallèles de la Ruche ne sont pas tirés.

#![allow(clippy::many_single_char_names)] // notations de P2 §3.3 (b, d, h, n, r, x, y, z)

use super::super::archetypes::SocketKind;
use super::super::catenary::Catenary;
use super::super::cells::Building;
use super::super::row::{ARCH_FLAG, CityPart};
use super::catalog::{CATALOG, VisualKind};
use super::{Dressed, Fill};
use crate::rng::label;
use crate::scenery::layout::{SPACING_M, Tier};
use cf_show::district::DistrictKind;

/// Segments d'un câble.
pub const CABLE_SEGMENTS: usize = 6;
/// Épaisseur d'un câble, en m.
pub const CABLE_WIDTH_M: f32 = 0.12;
/// Dégagement d'un câble au-dessus de la route, en m.
pub const ROAD_CLEARANCE_M: f64 = 7.0;
/// Portée d'un câble, en m.
pub const CABLE_SPAN_M: [f64; 2] = [8.0, 60.0];
/// Tronçons d'une conduite au plus.
pub const DUCT_SEGMENTS: usize = 5;
/// Antennes au plus par toit.
pub const MAX_ANTENNAS: usize = 4;
/// Code de visuel (bits 27..31 du tag) d'une antenne : sa pointe porte une balise (`vis_beacon`, `facade_visual_sign.wesl`).
/// Les panneaux portent le rang de leur visuel + 1 (1..30).
pub const BEACON_CODE: u8 = 31;

/// Le tag d'une pièce d'habillage.
fn tag(b: &Building, tier: Tier, temper: u8, accent: bool, visual: u8, k: u32) -> u32 {
    let seed = (b.seed.0 ^ k.wrapping_mul(0x2c1b)) & 0xFF;
    seed | u32::from(b.palette[usize::from(accent)] & 0xF) << 10
        | (tier as u32) << 14
        | ARCH_FLAG
        | (u32::from(temper) & 7) << 24
        | (u32::from(visual) & 0x1F) << 27
}

/// Une pièce posée en absolu, ramenée au repère de la rangée `index`.
fn part(index: i64, at: [f32; 3], size: [f32; 3], yaw: f32, tilt: f32, tag: u32) -> CityPart {
    let anchor = -(index as f64) * SPACING_M;
    CityPart {
        base: [at[0], at[1], (f64::from(at[2]) - anchor) as f32],
        size,
        yaw,
        tilt,
        tag,
    }
}

/// Tempérament de façade d'un visuel en attendant ses shaders propres : enseigne (5), écran (6), étage teinté (4).
fn visual_temper(kind: VisualKind) -> u8 {
    match kind {
        VisualKind::Sign => 5,
        VisualKind::Holo => 6,
        VisualKind::Graffiti => 4,
    }
}

/// Pose les pièces d'un socket habillé. `emit` rend faux quand la rangée est pleine.
pub fn place_item(b: &Building, item: &Dressed, index: i64, emit: &mut impl FnMut(CityPart) -> bool) {
    let s = &item.socket;
    let k = u32::from(item.index);
    let yaw = s.normal[0].atan2(s.normal[2]);
    match item.fill {
        Fill::Visual(v) => {
            let visual = CATALOG[usize::from(v)];
            let (l, h) = match s.kind {
                SocketKind::Face | SocketKind::Under => (s.extent[0].clamp(1.0, 24.0), s.extent[1].clamp(0.8, 16.0)),
                _ => (1.6, 2.4),
            };
            let (w, hh) = (l * 0.8, (h * 0.6).min(l * 0.8));
            let at = [
                s.pos[0] + s.normal[0] * 0.2,
                s.pos[1] - hh / 2.0,
                s.pos[2] + s.normal[2] * 0.2,
            ];
            let t = tag(b, Tier::Body, visual_temper(visual.kind), true, v + 1, k);
            let _ = emit(part(index, at, [w, hh, 0.25], yaw, 0.0, t));
        }
        Fill::Neon => {
            let len = s.extent[0].max(1.0);
            let mid = [
                s.pos[0] + s.span[0] / 2.0,
                s.pos[1] + s.span[1] / 2.0,
                s.pos[2] + s.span[2] / 2.0,
            ];
            let along = s.span[0].atan2(s.span[2]);
            let t = tag(b, Tier::Antenna, 5, true, 0, k);
            let _ = emit(part(index, mid, [0.18, 0.18, len], along, 0.0, t));
        }
        Fill::Antenna => antennas(b, item, index, emit),
        Fill::Duct => duct(b, item, index, emit),
        // Les câbles partent d'une paire d'ancres : voir [`cable`].
        Fill::Cable => {}
    }
}

/// Antennes d'un toit : `n = floor(λ_q + h)`, hauteur `H·(0,04 + 0,08·h²)`, positions par disque de Poisson (rejet,
/// 8 essais) dans le rayon du toit.
fn antennas(b: &Building, item: &Dressed, index: i64, emit: &mut impl FnMut(CityPart) -> bool) {
    let lambda = match b.district.kind {
        DistrictKind::Monolith => 1.2,
        DistrictKind::Foundry => 0.8,
        _ => 2.5,
    };
    let s = &item.socket;
    let n = ((lambda + item.seed.draw(label("antenna.n"))).floor() as usize).min(MAX_ANTENNAS);
    let radius = s.extent[0].max(0.5);
    let min_gap = radius / (n.max(1) as f32).sqrt();
    let mut placed: [[f32; 2]; MAX_ANTENNAS] = [[0.0; 2]; MAX_ANTENNAS];
    let mut count = 0;
    for a in 0..n {
        let seed = item.seed.child(label("antenna")).index(i64::from(a as u32));
        for attempt in 0..8u32 {
            let r = radius * (seed.draw(label("r") ^ attempt) as f32).sqrt();
            let t = std::f32::consts::TAU * seed.draw(label("t") ^ attempt) as f32;
            let p = [s.pos[0] + r * t.cos(), s.pos[2] + r * t.sin()];
            if placed[..count]
                .iter()
                .all(|q| (q[0] - p[0]).hypot(q[1] - p[1]) >= min_gap)
            {
                placed[count] = p;
                count += 1;
                let hd = seed.draw(label("h")) as f32;
                let height = b.height as f32 * (0.04 + 0.08 * hd * hd);
                let width = (height * 0.03).clamp(0.15, 1.5);
                let t = tag(b, Tier::Antenna, 0, true, BEACON_CODE, a as u32);
                if !emit(part(index, [p[0], s.pos[1], p[1]], [width, height, width], 0.0, 0.0, t)) {
                    return;
                }
                break;
            }
        }
    }
}

/// Conduite de vapeur : chemin de Manhattan du socket vers le toit, tronçons montants de `3 + 9·h` m, déport latéral de
/// `±(1 + 3·h)` m ramené vers l'axe de la face, rayon `0,12 + 0,2·h`.
fn duct(b: &Building, item: &Dressed, index: i64, emit: &mut impl FnMut(CityPart) -> bool) {
    let s = &item.socket;
    let seed = item.seed.child(label("duct"));
    let r = 0.12 + 0.2 * seed.draw(label("r")) as f32;
    // Tangente horizontale de la face.
    let (tx, tz) = (-s.normal[2], s.normal[0]);
    let out = r + 0.1;
    let (mut x, mut z) = (s.pos[0] + s.normal[0] * out, s.pos[2] + s.normal[2] * out);
    let top = (b.height as f32).max(s.pos[1] + 1.0);
    let mut y = (s.pos[1] - s.extent[1] / 2.0).max(0.0);
    let mut lateral = 0.0f32;
    let yaw = s.normal[0].atan2(s.normal[2]);
    for k in 0..DUCT_SEGMENTS as u32 {
        let rise = (3.0 + 9.0 * seed.draw(label("dy") ^ k) as f32).min(top - y);
        if rise <= 0.1 {
            break;
        }
        let t = tag(b, Tier::Antenna, 0, false, 0, k);
        if !emit(part(index, [x, y, z], [2.0 * r, rise, 2.0 * r], yaw, 0.0, t)) {
            return;
        }
        y += rise;
        // Coude : déport vers l'axe de la face (le signe ramène le décalage cumulé vers 0).
        let step = 1.0 + 3.0 * seed.draw(label("dx") ^ k) as f32;
        let sign = if lateral > 0.0 { -1.0 } else { 1.0 };
        let elbow = [x + tx * sign * step / 2.0, y - 2.0 * r, z + tz * sign * step / 2.0];
        if !emit(part(index, elbow, [step + 2.0 * r, 2.0 * r, 2.0 * r], yaw, 0.0, t)) {
            return;
        }
        lateral += sign * step;
        x += tx * sign * step;
        z += tz * sign * step;
    }
}

/// Un câble entre deux ancres (absolues) : six segments le long de la caténaire. Rend faux si le câble est refusé
/// (dégagement au-dessus de la route non tenu, portée hors de `[8, 60]` m, pas de solution).
pub fn cable(
    b: &Building,
    a: [f32; 3],
    c: [f32; 3],
    slack: f64,
    index: i64,
    k: u32,
    emit: &mut impl FnMut(CityPart) -> bool,
) -> bool {
    let p0 = a.map(f64::from);
    let p1 = c.map(f64::from);
    let span = (p1[0] - p0[0]).hypot(p1[2] - p0[2]);
    if !(CABLE_SPAN_M[0]..=CABLE_SPAN_M[1]).contains(&span) {
        return false;
    }
    let Some(cat) = Catenary::solve(p0, p1, slack) else {
        return false;
    };
    if crosses_road(&cat) && lowest_over_road(&cat) < ROAD_CLEARANCE_M {
        return false;
    }
    let t = tag(b, Tier::Antenna, 0, true, 0, k);
    for seg in 0..CABLE_SEGMENTS {
        let (u0, u1) = (
            seg as f64 / CABLE_SEGMENTS as f64,
            (seg + 1) as f64 / CABLE_SEGMENTS as f64,
        );
        let (q0, q1) = (cat.point(u0), cat.point(u1));
        let d = [q1[0] - q0[0], q1[1] - q0[1], q1[2] - q0[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f32;
        let yaw = d[0].atan2(d[2]) as f32;
        let tilt = -(d[1].atan2(d[0].hypot(d[2]))) as f32;
        let mid = [
            f64::midpoint(q0[0], q1[0]) as f32,
            f64::midpoint(q0[1], q1[1]) as f32 - CABLE_WIDTH_M / 2.0,
            f64::midpoint(q0[2], q1[2]) as f32,
        ];
        if !emit(part(index, mid, [CABLE_WIDTH_M, CABLE_WIDTH_M, len], yaw, tilt, t)) {
            break;
        }
    }
    true
}

/// La corde du câble passe-t-elle au-dessus de la route (|x| < demi-largeur) ?
fn crosses_road(cat: &Catenary) -> bool {
    let half = f64::from(crate::route::ROAD_HALF_WIDTH_M);
    cat.p0[0].signum() != cat.p1[0].signum() || cat.p0[0].abs() < half || cat.p1[0].abs() < half
}

/// Altitude la plus basse du câble au-dessus de la bande de la route.
#[must_use]
pub fn lowest_over_road(cat: &Catenary) -> f64 {
    let half = f64::from(crate::route::ROAD_HALF_WIDTH_M);
    let (x0, x1) = (cat.p0[0], cat.p1[0]);
    if (x1 - x0).abs() < 1e-9 {
        return cat.lowest(0.0, 1.0);
    }
    let t = |x: f64| ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
    cat.lowest(t(-half), t(half))
}

/// Habille les bâtiments d'une rangée (corps déjà posés) dans `city[*used..]` : chaque bâtiment reçoit une part égale de
/// la place restante, pour que le lointain ne soit pas dépouillé par le proche.
pub fn dress_row(
    buildings: &[Building],
    config: &crate::scenery::SceneryConfig,
    index: i64,
    city: &mut [CityPart],
    used: &mut usize,
) {
    use super::super::{archetypes::compose, row::frame_of};
    let mut neighbours = super::occlusion::Neighbours::new(config);
    for (k, b) in buildings.iter().enumerate() {
        let shape = compose(b.arch, &frame_of(b));
        let dressing = super::dress(b, &shape, config.sockets_per_building(), &mut neighbours);
        let limit = *used + city.len().saturating_sub(*used) / (buildings.len() - k);
        let mut emit = |part: CityPart| {
            *used < limit
                && city
                    .get_mut(*used)
                    .map(|slot| (*slot, *used) = (part, *used + 1))
                    .is_some()
        };
        for item in dressing.items() {
            place_item(b, item, index, &mut emit);
        }
        super::cables::cables_of(b, &dressing, &mut neighbours, index, &mut emit);
    }
}

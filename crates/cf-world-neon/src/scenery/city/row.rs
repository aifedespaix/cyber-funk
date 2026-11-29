//! Les bâtiments procéduraux d'une rangée : ceux dont le site tombe dans ses 26 m, devenus pièces et boîtes de collision.
//!
//! Une rangée `r` couvre `s ∈ [26·r − 13, 26·r + 13)`. Pour chaque quartier procédural que le plan de quartiers lui donne
//! (le courant, et le précédent dans une zone de dégradé), on parcourt les cellules dont le site peut y tomber ; une
//! cellule n'est gardée que si le tirage du dégradé, fait sur sa propre graine, lui donne ce quartier. Les bâtiments sont
//! rangés du plus proche de la route au plus lointain : quand la rangée est pleine, c'est le lointain qui part.

#![allow(clippy::many_single_char_names)] // notations de P2 §3.2 (t, q, c, i, j, s, x)

use bevy::math::{Quat, Vec3};

use super::archetypes::{self, Frame, Piece};
use super::cells::{Building, building};
use super::{PROCEDURAL, tuning};
use crate::scenery::SceneryConfig;
use crate::scenery::layout::{SPACING_M, Tier};

/// Bâtiments procéduraux au plus par rangée.
pub const MAX_CITY_BUILDINGS: usize = 32;
/// Pièces procédurales au plus par rangée (plafond par tronçon de la famille de pièces du streaming).
pub const MAX_CITY_PARTS: usize = 192;
/// Pièces procédurales préallouées pour toute la fenêtre du streaming (famille partagée, voir
/// `PieceRegistry::add_shared`). Mesuré sur 85 rangées consécutives (la fenêtre de `world.rs`), 6 000 rangées par
/// variante, les 6 variantes des trois quartiers : la pire fenêtre est dans la Ruche, 9 031 pièces (moyenne 85 à 92 par
/// rangée, 192 au plus) ; Fonderie 1 581, Monolithes 189. 9 600 = 50 rangées pleines, 6 % de marge. Avant : 85 × 192 =
/// 16 320 pièces réservées, cachées hors quartier procédural (test `le_reservoir_couvre_la_pire_fenetre`).
pub const CITY_POOL: u32 = 9_600;
/// Sites candidats examinés au plus par rangée et par quartier.
const MAX_CANDIDATES: usize = 64;

/// Bit du tag qui marque une pièce d'archétype (le bit haut de l'ancien champ « étage du projecteur », que la ville de
/// Sillage n'atteint jamais : ses tours ont moins de 128 étages de ceinture).
pub const ARCH_FLAG: u32 = 1 << 23;
/// Bit du tag qui fait d'une pièce d'archétype une façade égaliseur (A07, B02, B10).
pub const METER_FLAG: u32 = 1 << 22;

/// Une pièce procédurale : un pavé posé, tourné autour de la verticale, et son tag pour le shader.
///
/// Tag d'une pièce d'archétype (bit 23 levé) : graine des fenêtres (bits 0..7), déformation (8..9), teinte (10..13), type
/// (14..15), étage de la ceinture lumineuse + 1 (16..21), façade égaliseur (22), tempérament (24..26), graffiti (27..31).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CityPart {
    /// Centre de la base, x absolu, y absolu, z relatif à l'ancre de la rangée (`z = −26·r`), en m.
    pub base: [f32; 3],
    /// Largeur, hauteur, profondeur, en m.
    pub size: [f32; 3],
    /// Lacet total (bâtiment et pièce), en rad.
    pub yaw: f32,
    /// Inclinaison autour de l'axe x local, après le lacet, en rad (segments de câble) ; 0 pour un pavé droit.
    pub tilt: f32,
    /// Tag du shader.
    pub tag: u32,
}

impl CityPart {
    /// La rotation de la pièce.
    #[must_use]
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.tilt)
    }

    /// La translation de la pièce dans le repère du tronçon.
    #[must_use]
    pub fn translation(&self) -> Vec3 {
        Vec3::from_array(self.base)
    }
}

/// Le tag d'une pièce d'archétype.
#[must_use]
pub fn city_tag(b: &Building, piece: &Piece, k: usize) -> u32 {
    let seed = (b.seed.0 ^ (k as u32).wrapping_mul(0x9e37)) & 0xFF;
    let tint = u32::from(b.palette[usize::from(piece.accent)]) & 0xF;
    let meter = if b.arch.meter() && piece.tier == Tier::Body {
        METER_FLAG
    } else {
        0
    };
    seed | (piece.deform as u32) << 8
        | tint << 10
        | (piece.tier as u32) << 14
        | meter
        | ARCH_FLAG
        | (u32::from(b.temper) & 0x7) << 24
}

/// Le cadre de composition d'un bâtiment.
#[must_use]
pub fn frame_of(b: &Building) -> Frame {
    Frame {
        r: b.radius as f32,
        h: b.height as f32,
        prop: b.prop,
        n: b.n,
        draws: b.draws,
    }
}

/// Portée, le long de la route, d'un bâtiment procédural autour de son site (rayon d'emprise maximal des quartiers du
/// plan) : marge des requêtes de collision. 0 si le plan n'a aucun quartier procédural.
#[must_use]
pub fn city_reach_m(config: &SceneryConfig) -> f64 {
    if !config.districts_active() {
        return 0.0;
    }
    config
        .districts()
        .kinds()
        .filter_map(tuning)
        .map(|t| t.cell_m * (1.0 + t.jitter) / 2.0)
        .fold(0.0, f64::max)
}

/// Les bâtiments procéduraux de la rangée `index`, du plus proche de la route au plus lointain, dans `out`. Rend leur
/// nombre. Sans allocation.
pub fn buildings_of_row(index: i64, config: &SceneryConfig, out: &mut [Building; MAX_CITY_BUILDINGS]) -> usize {
    let mut count = 0;
    if !config.districts_active() || config.is_empty() {
        return 0;
    }
    let ids = config.districts().ids_near(index);
    let (lo, hi) = (
        index as f64 * SPACING_M - SPACING_M / 2.0,
        index as f64 * SPACING_M + SPACING_M / 2.0,
    );
    for id in ids.into_iter().flatten() {
        if !PROCEDURAL.contains(&id.kind) {
            continue;
        }
        let Some(t) = tuning(id.kind) else { continue };
        let mut found: [(f64, i64, i64); MAX_CANDIDATES] = [(0.0, 0, 0); MAX_CANDIDATES];
        let mut n = 0;
        let c = t.cell_m;
        let reach = t.reach_m;
        let q = super::cells::district_seed(id);
        for i in (lo / c).floor() as i64 - 1..=(hi / c).floor() as i64 + 1 {
            for j in (-reach / c).floor() as i64 - 1..=(reach / c).floor() as i64 {
                let (s, x) = super::cells::site(t, q, i, j);
                if s < lo || s >= hi || x.abs() > reach {
                    continue;
                }
                if let Some(slot) = found.get_mut(n) {
                    *slot = (x.abs(), i, j);
                    n += 1;
                }
            }
        }
        let found = &mut found[..n];
        found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        for &(_, i, j) in found.iter() {
            // Le dégradé tire « ancien ou nouveau » sur la graine de la cellule : même cellule, même quartier.
            let cell_seed = f64::from(q.cell(i, j).0 % 1_000_003);
            if config.districts().blend_at(index, cell_seed) != id {
                continue;
            }
            if let Some(b) = building(id, i, j, config)
                && let Some(slot) = out.get_mut(count)
            {
                *slot = b;
                count += 1;
            }
        }
    }
    // Deux quartiers dans une zone de dégradé : on remet l'ensemble dans l'ordre de la distance à la route (tri instable,
    // sans tampon, départagé par la cellule pour rester déterministe).
    out[..count].sort_unstable_by(|a, b| a.site.1.abs().total_cmp(&b.site.1.abs()).then(a.cell.cmp(&b.cell)));
    count
}

/// Pose les pièces du bâtiment `b` dans la rangée `index` : `emit(part)` pour chaque pièce, puis rend la boîte de
/// collision `(x min, x max, z min, z max, sommet)` en absolu (pièces au-dessus de la route seulement).
pub fn place(b: &Building, index: i64, emit: &mut impl FnMut(CityPart) -> bool) -> [f64; 5] {
    let shape = archetypes::compose(b.arch, &frame_of(b));
    let (sin, cos) = b.yaw.sin_cos();
    let anchor_z = -(index as f64) * SPACING_M;
    let mut bounds = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY, 0.0];
    for (k, piece) in shape.pieces().iter().enumerate() {
        let (lx, lz) = (f64::from(piece.base[0]), f64::from(piece.base[2]));
        let x = b.site.1 + lx * cos + lz * sin;
        let z = -b.site.0 + (-lx * sin + lz * cos);
        let part = CityPart {
            base: [x as f32, piece.base[1], (z - anchor_z) as f32],
            size: piece.size,
            yaw: (b.yaw + f64::from(piece.yaw)) as f32,
            tilt: 0.0,
            tag: city_tag(b, piece, k),
        };
        if !emit(part) {
            break;
        }
        if piece.top() > 0.0 && piece.tier == Tier::Body {
            for [cx, cz] in piece.corners() {
                let (cx, cz) = (f64::from(cx), f64::from(cz));
                let wx = b.site.1 + cx * cos + cz * sin;
                let wz = -b.site.0 + (-cx * sin + cz * cos);
                bounds = [
                    bounds[0].min(wx),
                    bounds[1].max(wx),
                    bounds[2].min(wz),
                    bounds[3].max(wz),
                    bounds[4],
                ];
            }
            bounds[4] = bounds[4].max(f64::from(piece.top()));
        }
    }
    bounds
}

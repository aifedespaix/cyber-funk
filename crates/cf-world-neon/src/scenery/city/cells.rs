//! La distribution des bâtiments (P2 §3.2) et leurs variations par instance (P2 §3.3).
//!
//! Repère : `s` est l'abscisse le long de la route (`s = −z`), `x` l'écart latéral signé. La cellule `(i, j)` du
//! quartier `q` a pour site `p_ij = c_q·((i, j) + 0,5 + jitter·(h2(i, j) − 0,5))`. Tout se déduit des graines de la
//! cellule et de ses voisines, jamais d'un état : [`building`] rend la même chose dans n'importe quel ordre d'appel.

#![allow(clippy::many_single_char_names)] // les notations de P2 §3.2 (t, q, i, j, s, x, c, h)

use std::f64::consts::{FRAC_PI_2, TAU};

use cf_show::district::DistrictId;

use super::archetypes::{Arch, Band, PER_DISTRICT};
use super::noise::fbm2;
use super::{
    CITY_WORLD_SEED, DRONE_ALTITUDE_M, DRONE_HALF_M, DRONE_PERIOD_M, DRONE_SWING_M, DistrictTuning, ROAD_CORRIDOR_M,
    tuning,
};
use crate::rng::{Seed, label};
use crate::scenery::SceneryConfig;
use crate::scenery::districts::weighted_temper;

/// Couleurs de la palette d'émissif parmi lesquelles un bâtiment en tire deux (P2 §3.3 : « 2 sur 5 »), rangs du cycle.
pub const PALETTE_CHOICES: u8 = 5;

/// Un bâtiment de la ville procédurale : tout ce qu'il faut pour le composer et l'habiller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Building {
    /// Quartier (type et variante).
    pub district: DistrictId,
    /// Cellule `(i, j)`.
    pub cell: (i64, i64),
    /// Graine de la cellule (`graine_cellule`).
    pub seed: Seed,
    /// Site : `(s, x)`, en m.
    pub site: (f64, f64),
    /// Rayon de l'emprise (cercle inscrit de la parcelle, rentré de la demi-rue, réduit par les canaux), en m.
    pub radius: f64,
    /// Hauteur au-dessus de la route, en m.
    pub height: f64,
    /// Archétype.
    pub arch: Arch,
    /// Lacet, en rad (la route est droite : `ψ_route = 0`).
    pub yaw: f64,
    /// Proportions `(sx, sy, sz)`.
    pub prop: [f32; 3],
    /// Paramètre de forme.
    pub n: u8,
    /// Deux rangs du cycle de teintes, distincts, parmi les [`PALETTE_CHOICES`] premiers.
    pub palette: [u8; 2],
    /// Teinte du béton `ρ_mur/ρ0` (0,8 à 1,2).
    pub tone: f32,
    /// Usure `h²`.
    pub wear: f32,
    /// Phase audio `φ_id`.
    pub phase: f32,
    /// Bande audio dominante (celle de l'archétype, 15 % de bascule vers la voisine).
    pub band: Band,
    /// Tempérament de façade.
    pub temper: u8,
    /// Tirages libres de l'archétype.
    pub draws: [f32; 8],
}

impl Building {
    /// Un bâtiment vide, pour initialiser les tableaux de taille fixe.
    pub const EMPTY: Self = Self {
        district: DistrictId {
            kind: cf_show::district::DistrictKind::Hive,
            variant: 0,
        },
        cell: (0, 0),
        seed: Seed(0),
        site: (0.0, 0.0),
        radius: 0.0,
        height: 0.0,
        arch: Arch(0),
        yaw: 0.0,
        prop: [1.0; 3],
        n: 1,
        palette: [0, 1],
        tone: 1.0,
        wear: 0.0,
        phase: 0.0,
        band: Band::Mid,
        temper: 0,
        draws: [0.0; 8],
    };
}

/// La graine d'un quartier : `graine_monde → graine_quartier(q)`, la variante comprise (deux Ruches de variantes
/// différentes n'ont pas la même ville).
#[must_use]
pub fn district_seed(id: DistrictId) -> Seed {
    Seed(CITY_WORLD_SEED)
        .child(label(id.kind.slug()))
        .index(i64::from(id.variant))
}

/// Le site de la cellule `(i, j)`.
#[must_use]
pub fn site(t: &DistrictTuning, q: Seed, i: i64, j: i64) -> (f64, f64) {
    let cell = q.cell(i, j);
    let c = t.cell_m;
    (
        c * (i as f64 + 0.5 + t.jitter * (cell.draw(label("site.s")) - 0.5)),
        c * (j as f64 + 0.5 + t.jitter * (cell.draw(label("site.x")) - 0.5)),
    )
}

/// Rayon du cercle inscrit de la parcelle : la moitié de la distance au site voisin le plus proche (voisinage 5×5 : avec
/// un jitter de 0,8, un voisin à deux mailles peut être plus près qu'un voisin direct).
#[must_use]
pub fn inscribed(t: &DistrictTuning, q: Seed, i: i64, j: i64) -> f64 {
    let p = site(t, q, i, j);
    let mut best = f64::INFINITY;
    for di in -2..=2 {
        for dj in -2..=2 {
            if di != 0 || dj != 0 {
                let o = site(t, q, i + di, j + dj);
                best = best.min((o.0 - p.0).hypot(o.1 - p.1));
            }
        }
    }
    best / 2.0
}

/// Avenues transversales : longueur `L_av = 8·c_q`, largeur `max(2·w_rue, 12 m)` (écart : P2 ne donne pas `w_av`).
#[must_use]
pub fn avenue(t: &DistrictTuning) -> (f64, f64) {
    (8.0 * t.cell_m, (2.0 * t.street_m).max(12.0))
}

/// Distance de `s` à l'avenue la plus proche (0 dedans). Bande `k` : `s ∈ [(k − h_q)·L_av, (k − h_q)·L_av + w_av)`.
#[must_use]
pub fn avenue_gap(t: &DistrictTuning, q: Seed, s: f64) -> f64 {
    let (len, width) = avenue(t);
    let offset = q.draw(label("avenue")) * len;
    let u = (s + offset).rem_euclid(len);
    if u < width { 0.0 } else { (u - width).min(len - u) }
}

/// Le couloir de drones `x_d(s)`.
#[must_use]
pub fn drone_x(s: f64) -> f64 {
    DRONE_SWING_M * (TAU * s / DRONE_PERIOD_M).sin()
}

/// Hauteur brute de la cellule (sans la règle de contraste) : `H_min + ΔH·sat(fbm)^1,8·g(x)·(0,75 + 0,5·h)`.
fn raw_height(t: &DistrictTuning, q: Seed, i: i64, j: i64) -> f64 {
    let (s, x) = site(t, q, i, j);
    let c = t.cell_m;
    let f = fbm2(q.child(label("height")), s / (4.0 * c), x / (4.0 * c)).clamp(0.0, 1.0);
    // Écart : `x1 = 12·c_q` (P2) dépasse la portée des Monolithes (2 880 m) et y aplatirait l'amphithéâtre ; on borne
    // `x1` à la portée du quartier.
    let x1 = (12.0 * c).min(t.reach_m);
    let g = smoothstep(20.0, x1, x.abs());
    let h = q.cell(i, j).draw(label("height"));
    t.height_m[0] + (t.height_m[1] - t.height_m[0]) * f.powf(1.8) * g * (0.75 + 0.5 * h)
}

/// Hauteur avec la règle de contraste : si le voisin `(i − 1, j)` (recalculé depuis sa graine) a presque la même
/// hauteur, `H ← H·(1 ± 0,22)`.
#[must_use]
pub fn height(t: &DistrictTuning, q: Seed, i: i64, j: i64) -> f64 {
    let h = raw_height(t, q, i, j);
    let neighbour = raw_height(t, q, i - 1, j);
    if (h - neighbour).abs() < 0.15 * h {
        let up = q.cell(i, j).draw(label("contrast")) < 0.5;
        h * if up { 1.22 } else { 0.78 }
    } else {
        h
    }
}

/// L'archétype de la cellule : `π_q[(i + 3j + o_q) mod 10]`. Pour tout décalage d'au plus 2 cellules, `Δi + 3Δj` n'est
/// jamais multiple de 10 : aucun archétype ne se répète dans un voisinage 5×5.
#[must_use]
pub fn archetype(id: DistrictId, q: Seed, i: i64, j: i64) -> Arch {
    let mut perm = [0u8; PER_DISTRICT];
    for (k, slot) in perm.iter_mut().enumerate() {
        *slot = k as u8;
    }
    // Fisher-Yates tiré de la graine du quartier.
    for k in (1..PER_DISTRICT).rev() {
        let pick = q.below(label("perm") ^ k as u32, k as u32 + 1) as usize;
        perm.swap(k, pick);
    }
    let offset = i64::from(q.below(label("offset"), PER_DISTRICT as u32));
    let k = (i + 3 * j + offset).rem_euclid(10) as usize;
    Arch::of(id.kind, usize::from(perm[k]))
}

/// Le bâtiment de la cellule `(i, j)` du quartier `id`, ou `None` pour un vide (place, parking), un site hors de portée,
/// coupé par un canal de circulation ou dans une zone dégagée.
#[must_use]
pub fn building(id: DistrictId, i: i64, j: i64, config: &SceneryConfig) -> Option<Building> {
    let t = tuning(id.kind)?;
    let q = district_seed(id);
    let cell = q.cell(i, j);
    let (s, x) = site(t, q, i, j);
    if x.abs() > t.reach_m * config.city_reach_scale() {
        return None;
    }
    // Emprise : cercle inscrit rentré de la demi-rue, puis réduit par les canaux (testés avant tout le reste).
    let mut radius = inscribed(t, q, i, j) - t.street_m / 2.0;
    radius = radius.min(x.abs() - ROAD_CORRIDOR_M);
    radius = radius.min(avenue_gap(t, q, s));
    if radius < t.min_radius_m {
        return None;
    }
    // Cônes de vue et zones dégagées (enseigne du DJ, repères) : le site s'efface si son emprise y touche.
    let side = if x < 0.0 { -1 } else { 1 };
    if config.cleared_span(-s - radius, -s + radius, side) {
        return None;
    }
    // Présence : `h < ρ_q·(0,6 + 0,4·fbm(p/(6·c_q)))`.
    let presence =
        t.density * (0.6 + 0.4 * fbm2(q.child(label("presence")), s / (6.0 * t.cell_m), x / (6.0 * t.cell_m)));
    if cell.draw(label("presence")) >= presence {
        return None;
    }
    let mut h = height(t, q, i, j);
    // Couloirs de drones : plafond sous le couloir quand l'emprise le touche.
    if (x - drone_x(s)).abs() < DRONE_HALF_M + radius {
        h = h.min(DRONE_ALTITUDE_M - 10.0);
    }
    let arch = archetype(id, q, i, j);
    let quarter = (4.0 * cell.draw(label("yaw"))).floor();
    let yaw = FRAC_PI_2 * quarter + t.yaw_jitter * (cell.draw(label("yaw.jitter")) - 0.5);
    let d = |tag: &str| cell.draw(label(tag)) as f32;
    let prop = [
        1.0 + 0.15 * (d("prop.x") - 0.5),
        1.0 + 0.25 * (d("prop.y") - 0.5),
        1.0 + 0.15 * (d("prop.z") - 0.5),
    ];
    let first = cell.below(label("palette.0"), u32::from(PALETTE_CHOICES)) as u8;
    let second = (first + 1 + cell.below(label("palette.1"), u32::from(PALETTE_CHOICES) - 1) as u8) % PALETTE_CHOICES;
    let band = if d("band") < 0.15 {
        neighbour_band(arch.band(), d("band.dir"))
    } else {
        arch.band()
    };
    let wear = d("wear");
    Some(Building {
        district: id,
        cell: (i, j),
        seed: cell,
        site: (s, x),
        radius,
        height: h,
        arch,
        yaw,
        prop,
        n: arch.shape_count(cell.draw(label("shape"))),
        palette: [first, second],
        tone: 0.8 + 0.4 * d("tone"),
        wear: wear * wear,
        phase: d("phase"),
        band,
        temper: weighted_temper(&t.tempers, cell.draw(label("temper"))),
        draws: std::array::from_fn(|k| cell.child(label("draw")).draw(k as u32) as f32),
    })
}

/// La bande voisine (bascule de 15 % des bâtiments) : les basses et les aigus n'ont qu'une voisine, le médium deux.
fn neighbour_band(band: Band, dir: f32) -> Band {
    match band {
        Band::Bass | Band::High => Band::Mid,
        Band::Mid if dir < 0.5 => Band::Bass,
        Band::Mid => Band::High,
    }
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

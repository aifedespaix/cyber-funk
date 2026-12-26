//! Un lot : ce qu'une cellule `(i, j)` d'un quartier annexe porte (P2 §3.2 et §3.3, « variation par instance »).
//!
//! Tout est fonction de `(graine du monde, quartier, i, j)` et de rien d'autre : une cellule se régénère seule, à
//! l'identique, quel que soit l'ordre où le streaming les rencontre. Aucune allocation.

use super::channels::{drone_ceiling, touches_avenue, touches_road};
use super::noise::{fbm, fbm_spread, smoothstep};
use super::params::Annex;
use crate::rng::Seed;

/// Étiquettes des tirages d'une cellule (`H(graine_cellule, étiquette)`).
mod label {
    pub const SITE_S: u32 = 1;
    pub const SITE_X: u32 = 2;
    pub const PRESENCE: u32 = 3;
    pub const HEIGHT: u32 = 4;
    pub const CONTRAST: u32 = 5;
    pub const YAW_QUARTER: u32 = 6;
    pub const YAW_JITTER: u32 = 7;
    pub const PROPORTION: u32 = 8;
    pub const SHAPE_N: u32 = 11;
    pub const PALETTE_A: u32 = 12;
    pub const PALETTE_B: u32 = 13;
    pub const WEAR: u32 = 14;
    pub const PHASE: u32 = 15;
    pub const BAND_FLIP: u32 = 16;
    /// Graine d'étiquette fixe d'un quartier (hors cellule).
    pub const DISTRICT_BASE: u32 = 100;
    pub const PERMUTATION: u32 = 0x9E4;
    pub const OFFSET: u32 = 0x0FF;
    pub const NOISE: u32 = 0x501;
}

/// Archétypes par quartier.
pub const ARCHETYPES_PER_DISTRICT: usize = 10;
/// Couleurs de la palette d'un look (P2 : « 2 couleurs sur 5, sans remise »).
pub const PALETTE_SIZE: u8 = 5;

/// La bande audio dominante d'un archétype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// Basses (`Bass`).
    Bass,
    /// Médiums.
    Mid,
    /// Aigus.
    High,
}

impl Band {
    /// La bande voisine (15 % de chances de bascule, P2 §3.3) : basses ↔ médiums ↔ aigus.
    #[must_use]
    pub const fn neighbour(self, up: bool) -> Self {
        match (self, up) {
            (Self::Bass, _) => Self::Mid,
            (Self::Mid, true) => Self::High,
            (Self::Mid, false) => Self::Bass,
            (Self::High, _) => Self::Mid,
        }
    }
}

/// Un lot construit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lot {
    /// Quartier.
    pub annex: Annex,
    /// Cellule le long de la route.
    pub i: i32,
    /// Cellule en travers de la route.
    pub j: i32,
    /// Centre le long de la route (`s = −z`), en m.
    pub s: f64,
    /// Centre latéral (`x`, signé), en m.
    pub x: f64,
    /// Rayon du cercle inscrit de l'emprise, en m : tout le bâtiment tient dedans.
    pub radius: f64,
    /// Hauteur, en m, au-dessus de la route.
    pub height: f64,
    /// Rang de l'archétype dans le quartier (0..10).
    pub archetype: u8,
    /// Lacet, en rad.
    pub yaw: f32,
    /// Proportions de l'emprise `(sx, sz)`, ≤ 1 : le bâtiment reste dans le cercle inscrit. La hauteur porte déjà `sy`.
    pub scale: [f32; 2],
    /// Paramètre de forme `N` (terrasses, lames, empilements…), `N0 + floor((ΔN + 1)·h)` selon l'archétype.
    pub shape_n: u8,
    /// Deux couleurs de la palette du look, distinctes (`0..PALETTE_SIZE`).
    pub palette: [u8; 2],
    /// Usure du béton, `h²` (0..1).
    pub wear: f32,
    /// Phase audio `φ_id` (0..1) : déphase ondes, colonnes de vu-mètre, motifs d'enseigne.
    pub phase: f32,
    /// Bande dominante.
    pub band: Band,
    /// Graine de la cellule, d'où se dérivent sockets et détails.
    pub seed: Seed,
}

impl Lot {
    /// L'identifiant global de l'archétype, 0..30 (A01 = 0, B01 = 10, C01 = 20).
    #[must_use]
    pub const fn archetype_id(&self) -> u8 {
        self.annex.index() * ARCHETYPES_PER_DISTRICT as u8 + self.archetype
    }
}

/// Graine du quartier `annex` dans le monde `world`.
#[must_use]
pub fn district_seed(world: Seed, annex: Annex) -> Seed {
    world.child(label::DISTRICT_BASE + u32::from(annex.index()))
}

/// Centre `(s, x)` du site de la cellule `(i, j)` : `c_q·((i, j) + ½ + jitter·(h2 − ½))`.
#[must_use]
pub fn site(world: Seed, annex: Annex, i: i32, j: i32) -> (f64, f64) {
    let p = annex.params();
    let cell = district_seed(world, annex).cell(i, j);
    let s = p.cell_m * (f64::from(i) + 0.5 + p.jitter * (cell.draw(label::SITE_S) - 0.5));
    let x = p.cell_m * (f64::from(j) + 0.5 + p.jitter * (cell.draw(label::SITE_X) - 0.5));
    (s, x)
}

/// Rayon du cercle inscrit de l'emprise : la demi-distance au site voisin le plus proche (3×3), moins la demi-largeur de
/// rue (`(F2 − F1)/2` au site, rentré de `w_rue/2`).
#[must_use]
pub fn inscribed_radius(world: Seed, annex: Annex, i: i32, j: i32) -> f64 {
    let (s0, x0) = site(world, annex, i, j);
    let mut nearest = f64::INFINITY;
    for di in -1..=1 {
        for dj in -1..=1 {
            if di == 0 && dj == 0 {
                continue;
            }
            let (s1, x1) = site(world, annex, i + di, j + dj);
            nearest = nearest.min((s1 - s0).hypot(x1 - x0));
        }
    }
    (nearest / 2.0 - annex.params().street_m / 2.0).max(0.0)
}

/// La permutation `π_q` des dix archétypes d'un quartier, tirée de sa graine (mélange de Fisher-Yates).
#[must_use]
pub fn permutation(world: Seed, annex: Annex) -> [u8; ARCHETYPES_PER_DISTRICT] {
    let seed = district_seed(world, annex).child(label::PERMUTATION);
    let mut pi = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    for k in (1..ARCHETYPES_PER_DISTRICT).rev() {
        let swap = (seed.draw(k as u32) * (k + 1) as f64) as usize;
        pi.swap(k, swap.min(k));
    }
    pi
}

/// L'archétype de la cellule `(i, j)` : `π_q[(i + 3j + o_q) mod 10]`.
///
/// Pour tout décalage `(Δi, Δj)` avec `max(|Δi|, |Δj|) ≤ 2`, `Δi + 3Δj` est dans [−8, 8] et ne s'annule qu'à `(0, 0)` :
/// aucun archétype ne se répète dans le voisinage 5×5. O(1), sans voisin.
#[must_use]
pub fn archetype_of(world: Seed, annex: Annex, i: i32, j: i32) -> u8 {
    let o = (district_seed(world, annex).child(label::OFFSET).unit() * ARCHETYPES_PER_DISTRICT as f64) as i32;
    let rank = (i + 3 * j + o).rem_euclid(ARCHETYPES_PER_DISTRICT as i32);
    permutation(world, annex)[rank as usize]
}

/// Hauteur brute (avant la règle de contraste) : `H_min + (H_max − H_min)·sat(fbm)^1.8·g(x)·(0.75 + 0.5·h)`.
fn raw_height(world: Seed, annex: Annex, i: i32, j: i32) -> f64 {
    let p = annex.params();
    let (s, x) = site(world, annex, i, j);
    let dseed = district_seed(world, annex);
    let n = fbm_spread(dseed.child(label::NOISE), s / (4.0 * p.cell_m), x / (4.0 * p.cell_m));
    let g = smoothstep(20.0, 12.0 * p.cell_m, x.abs());
    let h = dseed.cell(i, j).draw(label::HEIGHT);
    p.h_min + (p.h_max - p.h_min) * n.powf(1.8) * g * (0.75 + 0.5 * h)
}

/// Le lot de la cellule `(i, j)`, `None` pour un vide (place, parking, cuve basse) : site trop près de la route, sur une
/// avenue, emprise trop petite, ou tirage de présence perdant.
#[must_use]
pub fn lot(world: Seed, annex: Annex, i: i32, j: i32) -> Option<Lot> {
    let p = annex.params();
    let dseed = district_seed(world, annex);
    let cell = dseed.cell(i, j);
    let (s, x) = site(world, annex, i, j);
    let radius = inscribed_radius(world, annex, i, j);

    // Canaux de circulation, avant tout le reste.
    if radius < p.min_radius_m || touches_road(x, radius) || touches_avenue(dseed, annex, s, radius) {
        return None;
    }
    // Présence : `h < ρ_q·(0.6 + 0.4·fbm(p/(6 c_q)))`.
    let density = p.density * (0.6 + 0.4 * fbm(dseed.child(label::NOISE), s / (6.0 * p.cell_m), x / (6.0 * p.cell_m)));
    if cell.draw(label::PRESENCE) >= density {
        return None;
    }

    // Hauteur, règle de contraste avec le voisin (i−1, j) recalculé depuis sa graine.
    let mut height = raw_height(world, annex, i, j);
    let neighbour = raw_height(world, annex, i - 1, j);
    if (height - neighbour).abs() < 0.15 * height {
        let sign = if cell.draw(label::CONTRAST) < 0.5 { -1.0 } else { 1.0 };
        height *= 1.0 + 0.22 * sign;
    }
    // Proportions : `sy` multiplie la hauteur, bornée au plafond du quartier ; `sx`, `sz` se ramènent à ≤ 1.
    let proportions = cell.child(label::PROPORTION);
    let sx = 1.0 + 0.15 * (proportions.draw(1) - 0.5);
    let sy = 1.0 + 0.25 * (proportions.draw(2) - 0.5);
    let sz = 1.0 + 0.15 * (proportions.draw(3) - 0.5);
    let fit = sx.max(sz);
    height = (height * sy).clamp(p.h_min * 0.8, p.h_max * 1.3);
    if let Some(ceiling) = drone_ceiling(s, x, radius) {
        height = height.min(ceiling);
    }

    let yaw = std::f64::consts::FRAC_PI_2 * (4.0 * cell.draw(label::YAW_QUARTER)).floor()
        + p.yaw_spread * (cell.draw(label::YAW_JITTER) - 0.5);

    let archetype = archetype_of(world, annex, i, j);
    // Deux couleurs distinctes sur cinq, sans remise.
    let first = (cell.draw(label::PALETTE_A) * f64::from(PALETTE_SIZE)) as u8;
    let second = (cell.draw(label::PALETTE_B) * f64::from(PALETTE_SIZE - 1)) as u8;
    let second = if second >= first { second + 1 } else { second };

    let band = base_band(annex, archetype);
    let band = if cell.draw(label::BAND_FLIP) < 0.15 { band.neighbour(cell.draw(label::BAND_FLIP + 100) < 0.5) } else { band };
    let wear = cell.draw(label::WEAR).powi(2);

    Some(Lot {
        annex,
        i,
        j,
        s,
        x,
        radius,
        height,
        archetype,
        yaw: yaw as f32,
        scale: [(sx / fit) as f32, (sz / fit) as f32],
        shape_n: shape_param(annex, archetype, cell.draw(label::SHAPE_N)),
        palette: [first, second.min(PALETTE_SIZE - 1)],
        wear: wear as f32,
        phase: cell.draw(label::PHASE) as f32,
        band,
        seed: cell,
    })
}

/// Bande de l'archétype (colonne « Impact audio » de P1 §2).
#[must_use]
pub const fn base_band(annex: Annex, archetype: u8) -> Band {
    use Band::{Bass as B, High as H, Mid as M};
    const A: [Band; 10] = [B, B, B, M, B, M, M, M, B, B];
    const HIVE: [Band; 10] = [M, H, H, H, M, H, M, M, B, H];
    const FOUNDRY: [Band; 10] = [B, H, M, B, B, M, B, M, H, M];
    let table = match annex {
        Annex::Monoliths => &A,
        Annex::Hive => &HIVE,
        Annex::Foundry => &FOUNDRY,
    };
    table[archetype as usize % ARCHETYPES_PER_DISTRICT]
}

/// Paramètre de forme `N = N0 + floor((ΔN + 1)·h)`, selon l'archétype (voir `compose`).
fn shape_param(annex: Annex, archetype: u8, h: f64) -> u8 {
    let (n0, dn) = super::archetypes::shape_range(annex, archetype);
    n0 + ((f64::from(dn) + 1.0) * h).floor() as u8
}

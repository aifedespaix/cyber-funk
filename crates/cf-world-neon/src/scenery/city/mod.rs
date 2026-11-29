//! La ville procédurale des quartiers A (Monolithes), B (Ruche) et C (Fonderie) : C5 de `CHANTIERS.md`, P2 §3.1 à §3.3.
//!
//! Elle prolonge le moteur de quartiers (`scenery/districts.rs`) : quand le plan de quartiers donne un type procédural à
//! une rangée, les couronnes de Sillage s'effacent et la rangée reçoit les bâtiments dont le site tombe dans ses 26 m.
//!
//! - [`cells`] : la distribution (Voronoï sur grille perturbée, canaux de circulation, présence, hauteur en amphithéâtre,
//!   règle de contraste, choix d'archétype sans répétition, orientation, variations par instance) ;
//! - [`archetypes`] : les 30 archétypes, composés du pavé unité, et leurs sockets ;
//! - [`row`] : les bâtiments d'une rangée devenus pièces (`CityPart`) et boîtes de collision.
//!
//! Tout est une fonction pure de `(quartier, i, j)` : une cellule régénérée seule est identique (streaming dans
//! n'importe quel ordre), rien n'est alloué, rien n'est créé en régime établi (les pièces vont dans une famille de pièces
//! préallouée du streaming, avec un `Aabb` élargi des déformations au vertex, jamais de `NoFrustumCulling`).

pub mod archetypes;
pub mod catenary;
pub mod cells;
pub mod dressing;
pub mod hits;
pub mod lod;
mod noise;
pub mod row;
#[cfg(test)]
mod tests;

use cf_show::district::DistrictKind;

pub use archetypes::{Arch, Band, Deform, Shape, Socket, SocketKind};
pub use cells::{Building, building};
pub use row::{CITY_POOL, CityPart, MAX_CITY_BUILDINGS, MAX_CITY_PARTS, city_reach_m};

/// Graine du monde de la ville procédurale (`graine_monde` de P2 §3.1). Constante : comme pour la ville de Sillage, ce sont
/// les événements qui changent d'un monde à l'autre ; les quartiers changent par leur variante.
pub const CITY_WORLD_SEED: u32 = 0x5111_a6e5;

/// Demi-largeur du couloir de la route interdit aux emprises : `w_route/2 + 12 m` (P2 §3.2).
pub const ROAD_CORRIDOR_M: f64 = crate::route::ROAD_HALF_WIDTH_M as f64 + 12.0;
/// Couloirs de drones : amplitude (m) et période (m) de `x_d(s) = 80·sin(2π·s/900)`.
pub const DRONE_SWING_M: f64 = 80.0;
/// Période des couloirs de drones le long de la route, en m.
pub const DRONE_PERIOD_M: f64 = 900.0;
/// Demi-largeur d'un couloir de drones, en m.
pub const DRONE_HALF_M: f64 = 15.0;
/// Altitude des couloirs de drones (`y_couloir`), en m : sous eux, le plafond est `y_couloir − 10 m`. Écart : P2 ne
/// donne pas la valeur ; 160 m laisse passer la Ruche et la Fonderie basse, et creuse un canyon sinueux dans les
/// Monolithes.
pub const DRONE_ALTITUDE_M: f64 = 160.0;

/// Les réglages de distribution d'un quartier procédural (P2 §3.2, table des quartiers).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistrictTuning {
    /// Maille `c_q`, en m.
    pub cell_m: f64,
    /// Hauteur `[H_min, H_max]`, en m.
    pub height_m: [f64; 2],
    /// Densité `ρ_q`.
    pub density: f64,
    /// Largeur de rue `w_rue`, en m.
    pub street_m: f64,
    /// Perturbation des sites (jitter).
    pub jitter: f64,
    /// Portée latérale de la ville, en m (au-delà, la brume et la pousse des tours l'avalent). Écart : P2 ne borne pas
    /// `x` ; la portée tient le budget de bâtiments de P2 §3.4.
    pub reach_m: f64,
    /// Écart d'orientation autour des quatre lacets francs (rad, plage totale) : 0,14 (8°), 0,26 (15°) en Ruche.
    pub yaw_jitter: f64,
    /// Rayon d'emprise au-dessous duquel le site devient un vide (place, parking), en m.
    pub min_radius_m: f64,
    /// Poids du tirage des tempéraments de façade (somme 1).
    pub tempers: [f64; crate::facade::TEMPER_COUNT],
}

/// Monolithes : béton, peu d'émissif, tempéraments calmes (fenêtres, bandes, colonnes).
const MONOLITH: DistrictTuning = DistrictTuning {
    cell_m: 240.0,
    height_m: [200.0, 600.0],
    density: 0.55,
    street_m: 60.0,
    jitter: 0.35,
    reach_m: 480.0,
    yaw_jitter: 0.14,
    min_radius_m: 30.0,
    tempers: [0.35, 0.2, 0.25, 0.15, 0.05, 0.0, 0.0, 0.0],
};

/// Ruche : enseignes, écrans, étages teintés, rafales.
const HIVE: DistrictTuning = DistrictTuning {
    cell_m: 28.0,
    height_m: [10.0, 60.0],
    density: 0.92,
    street_m: 4.0,
    jitter: 0.8,
    reach_m: 180.0,
    yaw_jitter: 0.26,
    min_radius_m: 4.0,
    tempers: [0.1, 0.1, 0.05, 0.05, 0.2, 0.25, 0.2, 0.05],
};

/// Fonderie : bandes, colonnes, vagues descendantes (la pulsation mécanique).
const FOUNDRY: DistrictTuning = DistrictTuning {
    cell_m: 90.0,
    height_m: [30.0, 180.0],
    density: 0.7,
    street_m: 18.0,
    jitter: 0.5,
    reach_m: 360.0,
    yaw_jitter: 0.14,
    min_radius_m: 12.0,
    tempers: [0.15, 0.05, 0.25, 0.2, 0.1, 0.05, 0.0, 0.2],
};

/// Les réglages d'un quartier procédural ; `None` pour les quartiers de Sillage (centre néon, banlieue, résidentiel).
#[must_use]
pub fn tuning(kind: DistrictKind) -> Option<&'static DistrictTuning> {
    match kind {
        DistrictKind::Monolith => Some(&MONOLITH),
        DistrictKind::Hive => Some(&HIVE),
        DistrictKind::Foundry => Some(&FOUNDRY),
        // Hyper-Transit (C7) n'a pas d'immeubles : son décor est celui de `crate::hyper`.
        DistrictKind::Neon | DistrictKind::Suburb | DistrictKind::Residential | DistrictKind::Tunnel => None,
    }
}

/// Les trois quartiers procéduraux.
pub const PROCEDURAL: [DistrictKind; 3] = [DistrictKind::Monolith, DistrictKind::Hive, DistrictKind::Foundry];

/// Part de la portée latérale gardée selon le niveau de qualité (0 = tout) : la ville lointaine part la première.
pub const REACH_BY_QUALITY: [f64; 4] = [1.0, 1.0, 0.8, 0.6];

/// Sockets gardés au plus par bâtiment selon le niveau de qualité (`K_max`, P2 §3.3 : 16 / 8 / 4).
pub const SOCKETS_BY_QUALITY: [usize; 4] = [16, 16, 8, 4];

/// Torsion au vertex d'une pièce (`Deform::Twist`) : `±TWIST_HALF_RAD·(0,5 + M)` du pied au sommet de la pièce, le
/// médium `M` dans [0, 1] (P1, maths de structure 3).
pub const TWIST_HALF_RAD: f32 = 0.13;
/// Onde de kick (`Deform::KickWave`) : gonflement horizontal `a` au passage du front (maths de structure 2).
pub const KICK_SWELL: f32 = 0.06;
/// Levée `b` de l'onde de kick, en m ; seulement sur les pièces d'au moins [`KICK_LIFT_MIN_M`] de haut.
pub const KICK_LIFT_M: f32 = 0.3;
/// Hauteur au-dessous de laquelle une pièce n'est pas levée par l'onde (la levée resterait sous 15 % de sa hauteur).
pub const KICK_LIFT_MIN_M: f32 = 2.0;
/// Célérité de l'onde de kick, en m par temps : elle monte de 120 m pendant un temps.
pub const KICK_WAVE_M_PER_BEAT: f32 = 120.0;
/// Amplitude du bruit au vertex (`Deform::Noise`), en part de la plus petite largeur de la pièce (`A ≤ 0,02·H` de P1 sur
/// un silo ou une tour de refroidissement, dont la largeur vaut 0,2 à 0,5 fois la hauteur).
pub const NOISE_AMP: f32 = 0.04;

/// Demi-étendue de l'`Aabb` local du pavé unité, élargie des déformations au vertex : en x et z, le coin d'un carré tourné
/// (√2/2), gonflé par l'onde (1 + a) puis déplacé par le bruit ; en y, la levée de l'onde (au plus `b / 2 m` en unités
/// locales).
pub const DEFORM_HALF_EXTENTS: [f32; 3] = [
    std::f32::consts::FRAC_1_SQRT_2 * (1.0 + KICK_SWELL) + NOISE_AMP,
    0.5 + KICK_LIFT_M / KICK_LIFT_MIN_M,
    std::f32::consts::FRAC_1_SQRT_2 * (1.0 + KICK_SWELL) + NOISE_AMP,
];

/// L'`Aabb` des pièces procédurales : celui du pavé unité (base à y = 0) élargi de [`DEFORM_HALF_EXTENTS`]. Aucun
/// `NoFrustumCulling` n'est nécessaire.
#[must_use]
pub fn deform_aabb() -> bevy::camera::primitives::Aabb {
    bevy::camera::primitives::Aabb {
        center: bevy::math::Vec3A::new(0.0, 0.5, 0.0),
        half_extents: bevy::math::Vec3A::from_array(DEFORM_HALF_EXTENTS),
    }
}

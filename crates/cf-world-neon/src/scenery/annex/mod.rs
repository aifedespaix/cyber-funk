//! Les trois quartiers annexes de la ville procédurale (chantier C5) : A Monolithes, B Ruche, C Fonderie.
//!
//! Ils étendent le moteur de quartiers de `scenery` (une rangée de 26 m est une fonction pure de son index) : quand le plan
//! de quartiers donne à une rangée l'un de ces trois types, `Row::generate` en demande les lots ici, au lieu des six
//! couronnes de la ville historique.
//!
//! - [`params`] : la table de P2 §3.2 (maille, hauteurs, densité, rue, jitter) ;
//! - [`channels`] : les canaux de circulation (route, avenues, couloir des drones), testés avant tout ;
//! - [`lot`] : une cellule `(i, j)` → site de Voronoï, emprise, présence, hauteur, archétype, orientation, variations ;
//! - [`archetypes`] : les 30 archétypes composés de pavés ;
//! - [`sockets`] : les points d'accroche (face, arête, toit, coin, dessous) que C6 habille ;
//! - [`row`] : les lots d'une rangée et leurs pièces.
//!
//! Tout est dérivé de la hiérarchie de graines [`Seed`](crate::rng::Seed) : une cellule se régénère seule, à l'identique.

pub mod archetypes;
pub mod channels;
pub mod lot;
mod noise;
pub mod params;
pub mod row;
pub mod sockets;
#[cfg(test)]
mod tests;

pub use lot::{ARCHETYPES_PER_DISTRICT, Band, Lot, archetype_of, inscribed_radius, lot, permutation, site};
pub use params::{Annex, Params};
pub use row::{MAX_LOTS, RowLots, push_parts, row_lots, row_span};

/// Graine du monde de la ville procédurale : les quartiers annexes ne la reçoivent pas de l'extérieur (la ville historique
/// non plus : voir `layout`). Un autre monde, une autre ville : c'est ce nombre qu'il faudrait changer.
pub const CITY_SEED: u32 = 0x00C1_7E25;

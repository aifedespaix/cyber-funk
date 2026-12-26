//! Noms et paramètres de forme des 30 archétypes (P1 §2).

use super::super::params::Annex;

/// `ID Nom` des 30 archétypes, dans l'ordre A01..A10, B01..B10, C01..C10.
pub const NAMES: [&str; 30] = [
    "A01 Stèle Zéro",
    "A02 Ziggourat Kessler",
    "A03 Arche Tectonique",
    "A04 Peigne",
    "A05 Bloc Porte-à-Faux",
    "A06 Silo des Archives",
    "A07 Brise-Soleil",
    "A08 Tour Vrillée",
    "A09 Pyramide Inverse",
    "A10 Mur-Barrage",
    "B01 Pile de Conteneurs",
    "B02 Capsule-Hôtel",
    "B03 Échoppe Bâchée",
    "B04 Tour Parasite",
    "B05 Passerelle Marché",
    "B06 Nid de Câbles",
    "B07 Bloc Clim",
    "B08 Escalier-Rue",
    "B09 Citerne Squat",
    "B10 Façade Patchwork",
    "C01 Tour de Refroidissement",
    "C02 Torchère",
    "C03 Colonne de Distillation",
    "C04 Cuves Jumelles",
    "C05 Halle Fonderie",
    "C06 Pipe-Rack",
    "C07 Réacteur Tokamak",
    "C08 Portique-Grue",
    "C09 Transfo-Ruche",
    "C10 Cheminée Triple",
];

/// Le nom de l'archétype `archetype` (0..10) du quartier `annex`.
#[must_use]
pub fn name(annex: Annex, archetype: u8) -> &'static str {
    NAMES[usize::from(annex.index()) * 10 + usize::from(archetype % 10)]
}

/// `(N0, ΔN)` du paramètre de forme d'un archétype : `N` va de `N0` à `N0 + ΔN` (terrasses, lames, empilements).
/// `(0, 0)` : l'archétype n'a pas de paramètre.
#[must_use]
pub fn shape_range(annex: Annex, archetype: u8) -> (u8, u8) {
    const A: [(u8, u8); 10] = [(0, 0), (6, 2), (0, 0), (5, 2), (0, 0), (0, 0), (0, 0), (5, 3), (4, 2), (4, 2)];
    const B: [(u8, u8); 10] = [(5, 4), (0, 0), (0, 0), (5, 3), (0, 0), (0, 0), (4, 3), (6, 3), (3, 2), (5, 3)];
    const C: [(u8, u8); 10] = [(0, 0), (0, 0), (3, 2), (0, 0), (5, 3), (0, 0), (0, 0), (0, 0), (0, 0), (0, 0)];
    let table = match annex {
        Annex::Monoliths => &A,
        Annex::Hive => &B,
        Annex::Foundry => &C,
    };
    table[usize::from(archetype % 10)]
}

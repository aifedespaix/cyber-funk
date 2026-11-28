//! Le catalogue des 30 visuels (P1 §3) : dix hologrammes (H01–H10), dix enseignes à motif de 16 pas (N01–N10), dix
//! graffitis UV (G01–G10). Indexé `0..30` dans cet ordre (P2 §3.3).

/// Famille d'un visuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VisualKind {
    /// Billboard holographique 3D.
    Holo,
    /// Enseigne néo-synthwave.
    Sign,
    /// Graffiti procédural.
    Graffiti,
}

/// Classe de taille d'un socket ou d'un visuel (P2 §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Size {
    /// Petit.
    S,
    /// Moyen.
    M,
    /// Grand.
    L,
    /// Très grand.
    XL,
}

impl Size {
    /// La classe d'une face de `l × h` m.
    #[must_use]
    pub fn of_face(l: f32, h: f32) -> Self {
        match l * h {
            a if a < 12.0 => Self::S,
            a if a < 80.0 => Self::M,
            a if a < 400.0 => Self::L,
            _ => Self::XL,
        }
    }
}

/// Un visuel du catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visual {
    /// Code du catalogue (`H01`…`G10`).
    pub code: &'static str,
    /// Nom (marque fictive, texte d'enseigne ou nom du motif).
    pub name: &'static str,
    /// Famille.
    pub kind: VisualKind,
    /// Taille minimale du socket qui l'accueille.
    pub size: Size,
    /// Motif de 16 pas d'une enseigne (bit 15 = premier pas) ; `0xFFFF` pour une enseigne toujours allumée ; 0 hors
    /// enseignes. N10 (allumage lettre par lettre) est porté par son motif propre dans le shader : `0xFFFF` ici.
    pub motif: u16,
}

const fn v(code: &'static str, name: &'static str, kind: VisualKind, size: Size, motif: u16) -> Visual {
    Visual {
        code,
        name,
        kind,
        size,
        motif,
    }
}

use Size::{L, M, S};
use VisualKind::{Graffiti, Holo, Sign};

/// Le catalogue, dans l'ordre de P2 §3.3 (`0..10` hologrammes, `10..20` enseignes, `20..30` graffitis).
pub const CATALOG: [Visual; 30] = [
    v("H01", "NEUROVA", Holo, L, 0),
    v("H02", "KIRIN-9", Holo, M, 0),
    v("H03", "AXIOM Motors", Holo, L, 0),
    v("H04", "LUXE//VOID", Holo, L, 0),
    v("H05", "ORBITAL Bank", Holo, L, 0),
    v("H06", "SYNTHÉA", Holo, M, 0),
    v("H07", "HOSHI Air", Holo, M, 0),
    v("H08", "MIRAGE VR", Holo, L, 0),
    v("H09", "TITAN Cement", Holo, L, 0),
    v("H10", "ZÉNITH Énergie", Holo, L, 0),
    v("N01", "電脳", Sign, S, 0b1111_1111_1111_1101),
    v("N02", "拉麺", Sign, S, 0b1000_1000_1000_1000),
    v("N03", "夜行", Sign, S, 0b1100_1100_1100_1100),
    v("N04", "薬", Sign, S, 0b1111_0000_1111_0000),
    v("N05", "質屋", Sign, S, 0b1010_1010_1111_1111),
    v("N06", "闇市", Sign, S, 0b1001_0010_0010_0100),
    v("N07", "改造", Sign, S, 0b1111_1111_0000_0000),
    v("N08", "無限", Sign, S, 0xFFFF),
    v("N09", "酒場", Sign, S, 0b1110_1110_1110_1110),
    v("N10", "眠らない街", Sign, M, 0xFFFF),
    v("G01", "Truchet néon", Graffiti, S, 0),
    v("G02", "Laser-tag Lissajous", Graffiti, S, 0),
    v("G03", "Fissures Voronoï", Graffiti, S, 0),
    v("G04", "Rosace polaire", Graffiti, S, 0),
    v("G05", "Moiré bi-centre", Graffiti, S, 0),
    v("G06", "Glitch en bandes", Graffiti, S, 0),
    v("G07", "Pochoir à coulures", Graffiti, S, 0),
    v("G08", "Circuit hexagonal", Graffiti, S, 0),
    v("G09", "Spirale logarithmique", Graffiti, S, 0),
    v("G10", "Tag oscilloscope", Graffiti, S, 0),
];

/// Le pas d'une enseigne à la phase de mesure `phase_bar` (0..1) : `step_idx = floor(16·φ_bar)`, 1 si le pas est allumé.
#[must_use]
pub fn motif_step(motif: u16, phase_bar: f32) -> bool {
    let step = ((phase_bar.rem_euclid(1.0) * 16.0) as u32).min(15);
    motif >> (15 - step) & 1 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trente_visuels_dix_par_famille() {
        for (k, visual) in CATALOG.iter().enumerate() {
            let kind = [Holo, Sign, Graffiti][k / 10];
            assert_eq!(visual.kind, kind, "{}", visual.code);
            assert_eq!(visual.motif != 0, kind == Sign, "{}", visual.code);
        }
    }

    #[test]
    fn les_motifs_se_lisent_comme_p1() {
        // N02 : un pas allumé sur quatre ; N07 : la première demi-mesure.
        let lit = |motif, k: u32| motif_step(motif, (k as f32 + 0.5) / 16.0);
        assert_eq!((0..16).filter(|&k| lit(CATALOG[11].motif, k)).count(), 4);
        assert!((0..8).all(|k| lit(CATALOG[16].motif, k)) && (8..16).all(|k| !lit(CATALOG[16].motif, k)));
        // N01 : la micro-coupure du tube fatigué au 15e pas.
        assert!(!lit(CATALOG[10].motif, 14) && lit(CATALOG[10].motif, 15));
    }
}

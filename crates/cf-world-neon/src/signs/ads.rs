//! Le catalogue des enseignes (`signs/ads.ts`) : publicités d'un futur où la consommation est brutale, coupable et
//! envahissante. Les corporations parlent au joueur avec mépris ou fausse bienveillance, et ne mentent jamais tout à
//! fait : le système se dénonce par ses propres aveux, sur un ton de communiqué. Chaque entrée associe un visuel (cuit
//! par `paint`, animé par le matériau) à ses slogans.
//!
//! Les textes sont en majuscules, surtout en français : le monde est une ville d'affichage, quelques slogans restent en
//! anglais comme sur de vraies enseignes. Les slogans de cinq mots ou moins (voir `show_signs`) passent en priorité sur
//! les panneaux proches de la route en mode spectacle ; les longs restent au fond et dans les bandeaux.
//!
//! Deux visuels lisent la parité du slogan tiré : « estate » affiche le texte aux rangs pairs et une affiche de concert
//! aux rangs impairs ; « brute » affiche « ACHÈTE MOI » aux rangs pairs et l'enseigne aux rangs impairs. Leurs autres
//! slogans ne défilent que dans le bandeau.

use cf_render::SceneColor;

mod catalogue;

pub use catalogue::CATALOGUE;

/// Le visuel d'une publicité (`AdKind`). `Watch` : le portique-caméra ; `Neon` : les enseignes en tubes. Ni l'un ni
/// l'autre n'a de visuel de produit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdKind {
    /// Viande : un pavé qui tourne.
    Food,
    /// Mode : un t-shirt.
    Fashion,
    /// Cerveau scanné et électrocardiogramme.
    Mind,
    /// Casque VR et « GAME OVER ».
    Escape,
    /// Propagande : un sourire.
    Politics,
    /// Immobilier et concert.
    Estate,
    /// Matraquage : « ACHÈTE MOI ».
    Brute,
    /// Écran-caméra.
    Watch,
    /// Tubes de néon.
    Neon,
}

impl AdKind {
    /// Nom du visuel dans Sillage (`AdKind` de `types.ts`) et dans les données de référence.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Food => "food",
            Self::Fashion => "fashion",
            Self::Mind => "mind",
            Self::Escape => "escape",
            Self::Politics => "politics",
            Self::Estate => "estate",
            Self::Brute => "brute",
            Self::Watch => "watch",
            Self::Neon => "neon",
        }
    }
}

/// Une publicité : son visuel, ses slogans (un par rotation) et sa couleur dominante.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ad {
    /// Le visuel.
    pub kind: AdKind,
    /// Couleur dominante (un rôle de la palette de la scène).
    pub accent: SceneColor,
    /// Les slogans, un par rotation ; le bandeau les enchaîne.
    pub slogans: &'static [&'static str],
}

/// Rang d'une publicité dans [`CATALOGUE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AdId(pub u8);

impl AdId {
    /// La publicité de ce rang.
    ///
    /// Un rang hors du catalogue ne peut pas être construit hors de ce module ; le repli (la première publicité) évite
    /// une panique si une donnée corrompue en fabriquait un.
    #[must_use]
    pub fn ad(self) -> &'static Ad {
        CATALOGUE.get(usize::from(self.0)).unwrap_or(&CATALOGUE[0])
    }
}

/// Nombre de publicités « produit » (`ADS`), en tête du catalogue.
pub const PRODUCT_ADS: usize = 7;
/// Rang du portique-caméra (`WATCH_AD`) : il filme la voiture et lui adresse un procès-verbal.
pub const WATCH_AD: AdId = AdId(7);
/// Plan de face, caméra basse devant le capot : le ton d'une publicité de voiture, la chute en moins.
pub const CAR_FRONT_AD: AdId = AdId(8);
/// Plan de profil, caméra qui suit la voiture à sa hauteur.
pub const CAR_SIDE_AD: AdId = AdId(9);
/// Rang de la première enseigne en tubes (`NEON_ADS`).
pub const NEON_FIRST: usize = 10;
/// Nombre d'enseignes en tubes de néon : peu de mots, grosses lettres.
pub const NEON_COUNT: usize = 22;
/// Taille du catalogue.
pub const CATALOGUE_LEN: usize = NEON_FIRST + NEON_COUNT;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_catalogue_a_la_forme_attendue() {
        assert_eq!(CATALOGUE.len(), CATALOGUE_LEN);
        assert!(
            CATALOGUE[..PRODUCT_ADS]
                .iter()
                .all(|a| !matches!(a.kind, AdKind::Watch | AdKind::Neon))
        );
        assert!(CATALOGUE[NEON_FIRST..].iter().all(|a| a.kind == AdKind::Neon));
        for id in [WATCH_AD, CAR_FRONT_AD, CAR_SIDE_AD] {
            assert_eq!(id.ad().kind, AdKind::Watch);
        }
        assert!(CATALOGUE.iter().all(|a| !a.slogans.is_empty()));
    }
}

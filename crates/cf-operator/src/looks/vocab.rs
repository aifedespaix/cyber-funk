//! Le vocabulaire du formulaire de looks : les valeurs connues des listes blanches, les thèmes livrés, et quelques
//! conversions de couleurs. Un identifiant écrit dans un fichier mais absent d'ici reste affiché et décochable (le
//! formulaire l'ajoute à la liste).

use cf_show::model::{
    CustomTheme, DJ_PALETTES, EventName, HexColor, PresetTheme, ShotId, ShotTier, StuntKind, StuntTier, Theme,
};

/// Rangs de cascades.
pub(crate) const STUNT_TIERS: [&str; 3] = ["common", "uncommon", "rare"];
/// Rangs de plans.
pub(crate) const SHOT_TIERS: [&str; 4] = ["common", "uncommon", "rare", "epic"];
/// Cascades (l'Ascension a sa propre porte).
pub(crate) const STUNT_KINDS: [&str; 11] = [
    "off-road",
    "slalom",
    "near-miss",
    "head-on",
    "threading",
    "wall-ride",
    "sign-hop",
    "loop",
    "inverted",
    "rooftop",
    "big-jump",
];
/// Événements du trafic (ceux du niveau 5 de Sillage, qui les ouvre tous).
pub(crate) const EVENTS: [&str; 23] = [
    "chase",
    "convoy",
    "crossroad",
    "tower",
    "airship",
    "swarm",
    "escort",
    "landmark",
    "bikes",
    "adship",
    "storm",
    "aurora",
    "fireworks",
    "race",
    "lanterns",
    "dancer",
    "blackout",
    "fish",
    "toll",
    "refuel",
    "tunnel",
    "city-pulse",
    "holo-title",
];

/// Les six thèmes livrés et leur libellé.
pub(crate) const PRESETS: [(PresetTheme, &str); 6] = [
    (PresetTheme::Velvet, "Velours"),
    (PresetTheme::Synthwave, "Synthwave"),
    (PresetTheme::Terminal, "Terminal"),
    (PresetTheme::Aurora, "Aurore"),
    (PresetTheme::Gold, "Or"),
    (PresetTheme::Frost, "Givre"),
];

pub(crate) fn preset_label(preset: PresetTheme) -> &'static str {
    PRESETS
        .iter()
        .find(|(p, _)| *p == preset)
        .map_or("?", |(_, label)| label)
}

/// Un thème personnalisé de départ : la première palette de DJ, que l'opérateur retouche ensuite (les couleurs exactes
/// des thèmes livrés vivent dans le monde, pas dans le modèle). `None` seulement si la table de `cf-show` était
/// invalide, ce qu'un de ses tests interdit.
pub(crate) fn starter_custom() -> Option<CustomTheme> {
    match DJ_PALETTES.first()?.theme()? {
        Theme::Custom(custom) => Some(custom),
        Theme::Preset(_) => None,
    }
}

/// Les trois octets d'une couleur `#rrggbb` (noir si elle est illisible, ce que la validation interdit).
pub(crate) fn rgb_of(color: &HexColor) -> [u8; 3] {
    let text = color.as_str().trim_start_matches('#');
    let byte = |i: usize| {
        text.get(i..i + 2)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .unwrap_or(0)
    };
    [byte(0), byte(2), byte(4)]
}

/// Un identifiant de liste blanche, lisible et constructible depuis son texte.
pub(crate) trait Slug: Sized {
    fn slug(&self) -> &str;
    fn from_slug(text: &str) -> Option<Self>;
}

macro_rules! slug {
    ($($t:ty),*) => {$(
        impl Slug for $t {
            fn slug(&self) -> &str {
                self.as_str()
            }
            fn from_slug(text: &str) -> Option<Self> {
                Self::new(text).ok()
            }
        }
    )*};
}

slug!(StuntTier, StuntKind, ShotTier, ShotId, EventName);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_couleurs_se_lisent() {
        let color = HexColor::new("#ff8000").expect("couleur");
        assert_eq!(rgb_of(&color), [255, 128, 0]);
    }

    #[test]
    fn le_vocabulaire_est_fait_de_slugs_valides() {
        for name in STUNT_TIERS.iter().chain(&SHOT_TIERS).chain(&STUNT_KINDS).chain(&EVENTS) {
            assert!(StuntKind::from_slug(name).is_some(), "{name}");
        }
        for id in crate::tabs::debug::shot_names::shot_ids() {
            assert!(ShotId::from_slug(id).is_some(), "{id}");
        }
    }
}

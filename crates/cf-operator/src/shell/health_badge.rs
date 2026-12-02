//! Le voyant de santé, dans la barre d'onglets à côté de « Image mesurée » : une vue d'ensemble (images/s, audio,
//! MIDI, watchdog, sauvegarde, verrou final, enregistrement des entrées) en une couleur, et les causes en infobulle.
//! L'agrégation est faite hors de l'interface (`cf_runtime::health`, logique pure et testée) : ici on dessine.

use std::fmt::Write as _;

use bevy_egui::egui::{self, Color32, RichText};
use cf_runtime::{health::Health, health::Light};

const GREEN: Color32 = Color32::from_rgb(90, 200, 120);
const RED: Color32 = Color32::from_rgb(235, 80, 80);
const ORANGE: Color32 = Color32::from_rgb(240, 160, 60);

/// Texte, couleur et infobulle du voyant.
pub(crate) fn describe(health: &Health) -> (String, Color32, String) {
    let (text, color) = match health.light {
        Light::Green => ("● Santé", GREEN),
        Light::Orange => ("⚠ Santé", ORANGE),
        Light::Red => ("⛔ Santé", RED),
    };
    let mut hover = match health.light {
        Light::Green => "Tout va bien.".to_owned(),
        Light::Orange => "À surveiller : le show continue, quelque chose se dégrade.".to_owned(),
        Light::Red => "Agir : le show est atteint.".to_owned(),
    };
    for cause in &health.causes {
        let mark = match cause.light {
            Light::Green => "·",
            Light::Orange => "⚠",
            Light::Red => "⛔",
        };
        let _ = write!(hover, "\n{mark} {} : {}", cause.domain, cause.text);
    }
    (text.to_owned(), color, hover)
}

/// Dessine le voyant (rien si le système de santé est absent).
pub(crate) fn draw(ui: &mut egui::Ui, health: Option<&Health>) {
    let Some(health) = health else { return };
    let (text, color, hover) = describe(health);
    ui.label(RichText::new(text).color(color).strong()).on_hover_text(hover);
}

#[cfg(test)]
mod tests {
    use cf_runtime::health::Cause;

    use super::*;

    #[test]
    fn the_tooltip_lists_every_cause() {
        let health = Health {
            light: Light::Orange,
            causes: vec![
                Cause {
                    light: Light::Orange,
                    domain: "verrou",
                    text: "plafond engagé".to_owned(),
                },
                Cause {
                    light: Light::Green,
                    domain: "midi",
                    text: "clavier seul".to_owned(),
                },
            ],
        };
        let (text, color, hover) = describe(&health);
        assert!(text.contains("Santé"));
        assert_eq!(color, ORANGE);
        assert!(hover.contains("verrou : plafond engagé"));
        assert!(hover.contains("midi : clavier seul"));
    }
}

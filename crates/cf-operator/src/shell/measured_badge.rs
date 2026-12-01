//! Le voyant « image mesurée », dans la barre d'onglets : ce que le verrou final (mesure GPU de l'image composée,
//! `cf_render::postfx::FinalLock`) voit de l'écran, toujours visible quel que soit l'onglet.
//!
//! - vert : image mesurée, flashs/s mesurés sur la dernière seconde ;
//! - rouge : plafonnement actif (l'image est lissée, les départs de flashs refusés) ;
//! - orange : mesure en retard (plafond engagé par prudence) ;
//! - gris : aucune mesure (rendu pas encore prêt, ou pas de carte graphique).

use bevy_egui::egui::{self, Color32, RichText};
use cf_render::postfx::MeasuredStatus;

const GREEN: Color32 = Color32::from_rgb(90, 200, 120);
const RED: Color32 = Color32::from_rgb(235, 80, 80);
const ORANGE: Color32 = Color32::from_rgb(240, 160, 60);

/// Le texte, la couleur et l'aide du voyant.
pub(crate) fn describe(status: &MeasuredStatus) -> (String, Color32, &'static str) {
    if status.blind {
        (
            "⚠ Image : mesure en retard".to_owned(),
            ORANGE,
            "La mesure GPU de l'image arrive avec plus de 0,2 s de retard : le plafond lisse l'image par prudence.",
        )
    } else if !status.measuring {
        (
            "○ Image non mesurée".to_owned(),
            Color32::GRAY,
            "Aucune mesure GPU de l'image pour l'instant (rendu pas encore prêt).",
        )
    } else if status.level > 0.0 {
        (
            format!("⚠ Image plafonnée · {} flash/s", status.flashes),
            RED,
            "L'image finale s'approche de 3 flashs/s (WCAG 2.3.1) : elle est lissée et les flashs sont refusés \
             jusqu'au retour au calme. Rien à faire : le verrou se relâche seul en fondu.",
        )
    } else {
        (
            format!("● Image mesurée · {} flash/s", status.flashes),
            GREEN,
            "Flashs mesurés sur l'image projetée (dernière seconde glissante). Plafonnement au-delà de 2,5 flashs/s.",
        )
    }
}

/// Dessine le voyant (rien si le post-process est absent).
pub(crate) fn draw(ui: &mut egui::Ui, status: Option<&MeasuredStatus>) {
    let Some(status) = status else { return };
    let (text, color, hover) = describe(status);
    ui.label(RichText::new(text).color(color).strong()).on_hover_text(hover);
}

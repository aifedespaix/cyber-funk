//! Les cascades au catalogue des événements lançables : une puce « Lancer » par cascade dans l'onglet Debug de
//! l'opérateur, et un identifiant que les pads MIDI peuvent viser (`Action::Trigger("stunt:loop")`).
//!
//! L'identifiant est celui de la fraîcheur (`stunt:<slug>`), le même que celui du registre des événements en cours : la
//! puce et la ligne « En cours » de la cascade sont dans la même colonne, celle des voitures.

use cf_runtime::{EventCategory, WorldEvent};

use super::kind::StuntKind;

/// Famille du catalogue.
pub const FAMILY: &str = "Cascades";

/// Les cascades, à inscrire au catalogue.
#[must_use]
pub fn world_events() -> Vec<WorldEvent> {
    StuntKind::ALL
        .into_iter()
        .map(|kind| WorldEvent {
            id: kind.freshness_id(),
            label: kind.label(),
            family: FAMILY,
            note: "Part tout de suite si la route est libre, sans attendre un temps fort. Le show doit tourner.",
            category: Some(EventCategory::Car),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_cascade_est_au_catalogue_sous_son_identifiant_de_fraicheur() {
        let events = world_events();
        assert_eq!(events.len(), StuntKind::ALL.len());
        for kind in StuntKind::ALL {
            let event = events
                .iter()
                .find(|e| e.id == kind.freshness_id())
                .expect("cascade absente");
            assert_ne!(event.label, "");
            assert_eq!(event.category, Some(EventCategory::Car));
            // Le déclencheur se relit comme la cascade : c'est ce que fait le système des cascades.
            assert_eq!(
                event.id.strip_prefix("stunt:").and_then(StuntKind::from_slug),
                Some(kind)
            );
        }
    }
}

//! La proposition de reprise : au lancement manuel, si un set de cet événement a été interrompu il y a moins de
//! 15 min, une fenêtre propose de le reprendre au DJ et au cue sauvegardés (un clic), ou de l'écarter. Après une
//! relance du superviseur, la reprise est jouée d'office et cette fenêtre ne s'affiche pas.

use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use bevy_egui::{EguiContext, PrimaryEguiContext, egui};
use cf_runtime::{ResumeDecline, ResumeOffer, ResumeRequest, ShowSheet};

use crate::run_state::{ShowRun, ShowRunState};

/// Ce que l'opérateur a choisi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Resume,
    Decline,
}

/// Le texte de la proposition : DJ, cue et âge de la sauvegarde (pur, testé).
fn describe(offer: &ResumeOffer, sheet: Option<&ShowSheet>, wall_now_s: f64) -> String {
    let save = &offer.save;
    let slot = sheet.and_then(|sheet| sheet.slots.get(save.slot));
    let dj = slot.map_or_else(|| format!("DJ {}", save.slot + 1), |slot| slot.dj.clone());
    let cue = slot.and_then(|slot| slot.cues.get(save.cue)).map_or_else(
        || format!("cue {}", save.cue + 1),
        |cue| format!("cue {} « {} »", save.cue + 1, cue.name),
    );
    let age_s = (wall_now_s - save.saved_at_s).max(0.0) as u64;
    format!(
        "Un set a été interrompu il y a {} min {:02} s : {dj}, {cue}.",
        age_s / 60,
        age_s % 60
    )
}

/// `EguiPrimaryContextPass` : affiche la proposition tant qu'elle tient (show à l'attente, reprise non automatique).
pub(crate) fn resume_prompt(
    mut context: Single<&mut EguiContext, With<PrimaryEguiContext>>,
    offer: Option<Res<ResumeOffer>>,
    sheet: Option<Res<ShowSheet>>,
    run: Res<ShowRunState>,
    mut requests: MessageWriter<ResumeRequest>,
    mut declines: MessageWriter<ResumeDecline>,
) {
    let Some(offer) = offer.filter(|offer| !offer.auto) else {
        return;
    };
    if run.run != ShowRun::Waiting {
        return;
    }
    let wall_now_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let text = describe(&offer, sheet.as_deref(), wall_now_s);
    let mut choice = None;
    egui::Window::new("Reprendre le set ?")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 48.0))
        .show(context.get_mut(), |ui| {
            ui.label(text);
            ui.label("Reprendre joue le show tout de suite, sans la séquence d'ouverture.");
            ui.horizontal(|ui| {
                if ui.button("Reprendre").clicked() {
                    choice = Some(Choice::Resume);
                }
                if ui.button("Repartir du début").clicked() {
                    choice = Some(Choice::Decline);
                }
            });
        });
    match choice {
        Some(Choice::Resume) => {
            requests.write(ResumeRequest);
        }
        Some(Choice::Decline) => {
            declines.write(ResumeDecline);
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use cf_runtime::SheetSlot;
    use cf_show::persist::{SAVE_VERSION, ShowSave};

    use super::*;

    #[test]
    fn the_prompt_names_the_dj_the_cue_and_the_age() {
        let offer = ResumeOffer {
            save: ShowSave {
                version: SAVE_VERSION,
                event_name: "Soirée".into(),
                saved_at_s: 1000.0,
                seed: 1,
                slot: 0,
                cue: 3,
                cue_elapsed_s: 0.0,
                elapsed_s: 0.0,
                armed_slot: None,
                macros: Vec::new(),
            },
            auto: false,
        };
        let sheet = ShowSheet {
            event_name: "Soirée".into(),
            dj_sign: false,
            slots: vec![SheetSlot {
                dj: "Aya".into(),
                theme: None,
                logo: None,
                schedule: None,
                cues: Vec::new(),
            }],
        };
        assert_eq!(
            describe(&offer, Some(&sheet), 1125.0),
            "Un set a été interrompu il y a 2 min 05 s : Aya, cue 4."
        );
        assert!(describe(&offer, None, 1000.0).contains("DJ 1"));
    }
}

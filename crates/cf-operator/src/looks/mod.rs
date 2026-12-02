//! L'éditeur de looks (J8-03) : l'onglet Looks, et le fil qui rend chaque changement valide au show en cours.
//!
//! ```text
//! Startup  init_editor      PrepConfig.assets_dir/looks ─▶ LookEditor (fichiers, brouillon)
//! Update   follow           Préparation seulement :
//!            relevé du disque (toutes les 0,5 s) ─▶ fichier modifié dehors = relu, validé, suivi
//!            boîte de départ ─▶ copie du show chargé, looks remplacés ─▶ ShowReload (cf-render)
//!          ShowReload ─▶ ShowDirector::reload_looks : le cue en cours reste, ses portes sautent à la nouvelle valeur (cf-show)
//! Egui     draw             liste des looks · formulaire (couches, palette, portes, effets, macros) · enregistrer
//! ```
//!
//! Un look invalide n'atteint jamais le show : le formulaire montre le champ fautif, sa plage permise, et le show
//! garde la dernière version valide. En Live l'édition est verrouillée et le rechargement à chaud suspendu : ce qui
//! a changé entre-temps est appliqué au retour en Préparation (règle 8 : on ne touche pas au show qui joue).

mod editor;
mod form;
mod vocab;

use bevy::prelude::*;
use bevy_egui::egui;
use cf_runtime::{RunPhase, RunSequenced, ShowReload, ShowRuntime, show_retouchable};

use crate::mode::OperatorMode;
use crate::prepare::{PrepConfig, Status};
use crate::run_state::ShowRunState;
pub(crate) use editor::LookEditor;

/// Branche l'éditeur : création au démarrage, suivi du disque et envoi au show à chaque image.
pub(crate) fn build(app: &mut App) {
    // Le plugin du show enregistre le même message (idempotent) ; sans show, il reste sans lecteur.
    app.add_message::<ShowReload>()
        .add_systems(Startup, init_editor)
        .add_systems(Update, follow);
}

fn init_editor(config: Res<PrepConfig>, mut commands: Commands) {
    commands.insert_resource(LookEditor::open(&config.assets_dir.join("looks")));
}

/// Suit le disque et rend au show les looks valides. Rien en Live.
///
/// Le mode est lu dans l'état du show (`ShowRunState`) et la phase du monde, pas dans `OperatorMode` : celui-ci est
/// recopié pendant la passe egui, après `Update`, et dirait encore « Préparation » à la première image du show. Ce
/// qui attend reste dans la boîte de départ jusqu'au retour en Préparation.
fn follow(
    run: Res<ShowRunState>,
    phase: Option<Res<RunPhase>>,
    sequenced: Option<Res<RunSequenced>>,
    time: Res<Time<Real>>,
    editor: Option<ResMut<LookEditor>>,
    runtime: Option<Res<ShowRuntime>>,
    mut reloads: MessageWriter<ShowReload>,
) {
    let Some(mut editor) = editor else { return };
    if !may_follow(&run, phase.as_deref(), sequenced.is_some()) {
        return;
    }
    editor.poll_disk(time.elapsed_secs_f64());
    let looks = editor.take_outbox();
    if looks.is_empty() {
        return;
    }
    let Some(runtime) = runtime else { return };
    let mut show = runtime.loaded_show().clone();
    let mut applied = 0;
    for look in looks {
        // Un look que le show ne connaît pas (fichier ajouté, non référencé par un cue) n'a rien à changer à l'image.
        if show.look(&look.id).is_none() {
            continue;
        }
        let id = look.id.clone();
        match show.replace_look(look) {
            Ok(()) => applied += 1,
            Err(issues) => {
                let first = issues.first().map_or_default(ToString::to_string);
                editor.status = Status::Error(format!("« {id} » refusé par le show : {first}"));
            }
        }
    }
    if applied > 0 {
        reloads.write(ShowReload(Box::new(show)));
    }
}

/// L'éditeur peut-il relever le disque et parler au show ? L'opérateur est en Préparation et, quand un monde pilote la
/// séquence, celui-ci est à l'attente (aucune ouverture déjà lancée).
fn may_follow(run: &ShowRunState, phase: Option<&RunPhase>, sequenced: bool) -> bool {
    OperatorMode::of(run) == OperatorMode::Preparation && show_retouchable(phase, sequenced)
}

/// Dessine l'onglet Looks.
pub(crate) fn draw(ui: &mut egui::Ui, editor: &mut LookEditor, mode: OperatorMode) {
    let locked = mode == OperatorMode::Live;
    ui.horizontal_wrapped(|ui| {
        ui.heading("Looks");
        if editor.is_dirty() {
            ui.colored_label(egui::Color32::YELLOW, "● modifié");
        }
    });
    if locked {
        ui.colored_label(
            egui::Color32::YELLOW,
            "Le show joue : l'édition est verrouillée. Arrêtez-le pour retoucher un look.",
        );
    } else {
        ui.weak(
            "Un changement valide est appliqué tout de suite au show ; « Enregistrer » l'écrit dans assets/looks. \
             Un fichier modifié par un autre outil est rechargé tout seul.",
        );
    }
    match &editor.status {
        Status::Quiet => {}
        Status::Info(text) => {
            ui.weak(text);
        }
        Status::Error(text) => {
            ui.colored_label(egui::Color32::LIGHT_RED, text);
        }
    }
    if !locked {
        // Enregistrer écrit sur le disque et choisir rend un look au show : rien de cela pendant que le show joue.
        pending_choice(ui, editor);
    }
    ui.separator();

    egui::Panel::left("look_list")
        .default_size(220.0)
        .resizable(true)
        .show(ui, |ui| list(ui, editor, locked));
    egui::CentralPanel::default().show(ui, |ui| {
        if editor.draft().is_some() {
            toolbar(ui, editor, locked);
            if !locked {
                conflict_choice(ui, editor);
            }
            summary_of_issues(ui, editor);
        }
        let Some(original) = editor.draft().cloned() else {
            ui.weak("Choisissez un look dans la liste.");
            return;
        };
        let mut draft = original.clone();
        ui.add_enabled_ui(!locked, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| form::draw(ui, &mut draft, editor.issues()));
        });
        if draft != original {
            editor.set_draft(draft);
        }
    });
}

fn list(ui: &mut egui::Ui, editor: &mut LookEditor, locked: bool) {
    ui.strong("Bibliothèque");
    let ids: Vec<_> = editor.ids().cloned().collect();
    if ids.is_empty() {
        ui.weak("Aucun look dans assets/looks.");
    }
    for id in ids {
        let selected = editor.selected() == Some(&id);
        let marker = if selected && editor.is_dirty() { " ●" } else { "" };
        if ui.selectable_label(selected, format!("{id}{marker}")).clicked() && !selected {
            // En Live, un brouillon modifié reste ouvert : le choix (enregistrer, abandonner) attend la Préparation.
            if !editor.is_dirty() {
                editor.select(&id);
            } else if !locked {
                editor.pending = Some(id);
            }
        }
    }
}

fn toolbar(ui: &mut egui::Ui, editor: &mut LookEditor, locked: bool) {
    ui.horizontal(|ui| {
        let can_save = !locked && editor.is_dirty() && editor.issues().is_empty();
        if ui.add_enabled(can_save, egui::Button::new("Enregistrer")).clicked() {
            editor.save();
        }
        if ui
            .add_enabled(
                !locked && editor.is_dirty(),
                egui::Button::new("Annuler les modifications"),
            )
            .clicked()
        {
            editor.revert();
        }
    });
}

/// Le changement de look demandé alors que le brouillon est modifié : enregistrer, abandonner, ou rester.
fn pending_choice(ui: &mut egui::Ui, editor: &mut LookEditor) {
    let Some(target) = editor.pending.clone() else { return };
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(
            egui::Color32::YELLOW,
            format!("Modifications non enregistrées. Ouvrir « {target} » ?"),
        );
        if ui.button("Enregistrer et ouvrir").clicked() {
            editor.save();
            if editor.issues().is_empty() {
                editor.select(&target);
            }
            editor.pending = None;
        }
        if ui.button("Abandonner et ouvrir").clicked() {
            editor.select(&target);
            editor.pending = None;
        }
        if ui.button("Rester").clicked() {
            editor.pending = None;
        }
    });
}

/// Le fichier a changé sur le disque pendant que le brouillon était modifié.
fn conflict_choice(ui: &mut egui::Ui, editor: &mut LookEditor) {
    if editor.conflict().is_none() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(egui::Color32::YELLOW, "Le fichier a changé sur le disque.");
        if ui.button("Adopter la version du disque").clicked() {
            editor.take_disk();
        }
        if ui.button("Garder ma version").clicked() {
            editor.keep_mine();
        }
    });
}

/// Les problèmes en clair, en tête du formulaire : de quoi comprendre pourquoi le projecteur ne bouge plus.
fn summary_of_issues(ui: &mut egui::Ui, editor: &LookEditor) {
    if editor.issues().is_empty() {
        return;
    }
    ui.colored_label(
        egui::Color32::LIGHT_RED,
        "Valeur refusée : le projecteur garde la dernière version valide.",
    );
    for issue in editor.issues() {
        ui.colored_label(egui::Color32::LIGHT_RED, format!("  {issue}"));
    }
}

#[cfg(test)]
mod tests {
    use cf_runtime::Phase;

    use super::*;

    fn at(phase: Phase) -> RunPhase {
        RunPhase { phase, progress: 0.0 }
    }

    #[test]
    fn l_editeur_ne_parle_au_show_qu_en_preparation_et_monde_a_l_attente() {
        let mut run = ShowRunState::default();
        assert!(may_follow(&run, None, false), "sans monde, à l'arrêt");
        // Sans monde : l'appui bascule l'état tout de suite, l'image suivante ne suit déjà plus le disque.
        run.press(0.0);
        assert!(!may_follow(&run, None, false));
        // Avec un monde : l'ouverture vient de partir mais l'état de l'opérateur ne l'a pas encore vue.
        let waiting = ShowRunState::default();
        assert!(may_follow(&waiting, Some(&at(Phase::Waiting)), true));
        assert!(!may_follow(&waiting, Some(&at(Phase::Starting)), true));
        assert!(!may_follow(&waiting, Some(&at(Phase::Handover)), true));
    }
}

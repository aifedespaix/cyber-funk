//! Sauvegarde continue du set et reprise directe après un plantage (`cf_show::persist`, skill `live-safety`).
//!
//! ```text
//! CfSet::Input   apply_resume : ResumeOffer (+ ResumeRequest de l'opérateur, ou relance du superviseur)
//!                               ─▶ ShowDirector::resume_from ─▶ RunOrder::Resume (le monde saute l'ouverture)
//! CfSet::Show    run_show ─▶ autosave_show : toutes les SAVE_EVERY_S d'un show armé, ShowSave::capture (pur)
//!                                            ─▶ SaveJob::Write ─▶ fil « cf-autosave » : write_save (atomique)
//!                              arrêt volontaire (Stopping) ─▶ SaveJob::Clear
//! Last           AppExit::Success ─▶ SaveJob::Clear ; le fil est attendu quand l'application se ferme
//! ```
//!
//! Le fil d'image ne touche jamais le disque : il photographie l'état (une petite allocation toutes les 5 s) et
//! poste la photo sur un canal borné, sans attendre. Un canal plein (disque très lent) fait sauter une sauvegarde,
//! jamais une image.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use cf_debuglog::Level;
use cf_show::persist::{SavePacer, ShowSave};
use serde_json::json;

pub use super::save_writer::{SaveJob, SaveWriter, WRITER_THREAD};
use super::{CurrentShow, ShowRuntime};
use crate::CfSet;
use crate::audio::AudioCommand;
use crate::debuglog::DebugLog;
use crate::run::{Phase, RunOrder, RunPhase, RunSequenced};

/// Une sauvegarde reprenable trouvée au lancement. Insérée par le binaire, retirée dès qu'elle est jouée ou écartée.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ResumeOffer {
    /// L'état sauvegardé (même événement, dans la fenêtre de reprise : vérifié par le binaire).
    pub save: ShowSave,
    /// Vrai après une relance du superviseur : la reprise est jouée d'office, sans attendre l'opérateur. Faux à un
    /// lancement manuel : elle est seulement proposée (un clic, [`ResumeRequest`]).
    pub auto: bool,
}

/// L'opérateur accepte la reprise proposée.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumeRequest;

/// L'opérateur écarte la reprise proposée : le set repartira du début avec `Démarrer`.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumeDecline;

/// Compte à rebours des sauvegardes.
#[derive(Resource, Debug, Default)]
struct Autosave {
    pacer: SavePacer,
}

/// Ce que le voyant de santé lit de la sauvegarde continue.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct AutosaveStatus {
    /// Le show est armé (en cours ou en passation) : il doit se sauvegarder.
    pub armed: bool,
    /// Instant (s, temps réel de l'application) de la dernière sauvegarde postée depuis l'armement.
    pub last_posted_s: Option<f64>,
    /// Sauvegardes sautées (canal plein) depuis le lancement.
    pub skipped: u64,
    /// Écritures en échec depuis le lancement.
    pub write_errors: u64,
}

/// Sauvegarde continue et reprise. À ajouter après `ShowPlugin` (sans show chargé, il ne fait rien).
#[derive(Debug)]
pub struct AutosavePlugin {
    /// Fichier de la sauvegarde d'état.
    pub path: PathBuf,
    /// La reprise trouvée au lancement, s'il y en a une.
    pub offer: Option<ResumeOffer>,
}

impl Plugin for AutosavePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ResumeRequest>()
            .add_message::<ResumeDecline>()
            .add_message::<AudioCommand>();
        if !app.world().contains_resource::<ShowRuntime>() {
            tracing::warn!("sauvegarde continue : aucun show chargé, rien à sauvegarder");
            return;
        }
        let writer = match SaveWriter::spawn(self.path.clone()) {
            Ok(writer) => writer,
            Err(error) => {
                tracing::error!(%error, "fil de sauvegarde impossible : pas de reprise après plantage");
                return;
            }
        };
        install(app, writer, self.offer.clone());
    }
}

/// Branche les systèmes sur un fil d'écriture donné (le plugin, ou un test avec un fil observé).
pub fn install(app: &mut App, writer: SaveWriter, offer: Option<ResumeOffer>) {
    app.add_message::<ResumeRequest>()
        .add_message::<ResumeDecline>()
        .add_message::<AudioCommand>()
        .insert_resource(writer)
        .init_resource::<Autosave>()
        .init_resource::<AutosaveStatus>();
    if let Some(offer) = offer {
        app.insert_resource(offer);
    }
    app.add_systems(
        Update,
        apply_resume
            .in_set(CfSet::Input)
            .after(super::reset_show)
            .run_if(crate::state::show_may_run),
    )
    .add_systems(
        Update,
        autosave_show
            .in_set(CfSet::Show)
            .after(super::run_show)
            .run_if(crate::state::show_may_run),
    )
    .add_systems(Last, clear_on_exit);
}

/// Heure murale en secondes Unix (pas une I/O : une lecture d'horloge).
fn wall_now_s() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn log_point(log: Option<&DebugLog>, level: Level, ev: &str, label: &str, data: serde_json::Value) {
    if let Some(log) = log {
        log.0.point(level, ev, None, Some(label), data);
    }
}

/// `CfSet::Show` : photographie le show armé toutes les `SAVE_EVERY_S`, efface la sauvegarde à l'arrêt volontaire.
#[allow(
    clippy::too_many_arguments,
    reason = "système Bevy : chaque paramètre est une ressource lue"
)]
fn autosave_show(
    time: Res<Time<Real>>,
    phase: Option<Res<RunPhase>>,
    runtime: Res<ShowRuntime>,
    current: Res<CurrentShow>,
    writer: Res<SaveWriter>,
    mut autosave: ResMut<Autosave>,
    log: Option<Res<DebugLog>>,
    mut previous: Local<Option<Phase>>,
    mut status: ResMut<AutosaveStatus>,
) {
    status.write_errors = writer.failures();
    // Sans séquenceur, le show joue dès l'ouverture : il se sauvegarde comme un show en cours.
    let now = phase.map_or(Phase::Running, |p| p.phase);
    let was = previous.replace(now);
    if now == Phase::Stopping && was != Some(Phase::Stopping) {
        // Arrêt voulu par l'opérateur : un plantage pendant la clôture ne doit pas ressusciter le set.
        writer.post(SaveJob::Clear);
        autosave.pacer.reset();
        log_point(
            log.as_deref(),
            Level::Info,
            "show.save.clear",
            "arrêt du show",
            serde_json::Value::Null,
        );
        return;
    }
    let armed = matches!(now, Phase::Running | Phase::Handover);
    if armed && !status.armed {
        // L'âge se compte depuis l'armement : la première sauvegarde part 5 s après.
        status.last_posted_s = Some(time.elapsed_secs_f64());
    }
    status.armed = armed;
    if !armed {
        autosave.pacer.reset();
        status.last_posted_s = None;
        return;
    }
    if !autosave.pacer.tick(time.delta_secs()) {
        return;
    }
    let save = ShowSave::capture(
        &runtime.source.show.event().settings.name,
        &current.0,
        runtime.director.seed(),
        wall_now_s(),
    );
    if writer.post(SaveJob::Write(save)) {
        status.last_posted_s = Some(time.elapsed_secs_f64());
    } else {
        status.skipped += 1;
    }
}

/// `Last` : une fermeture propre efface la sauvegarde (le prochain lancement repart à neuf, sans proposition).
/// Une sortie en erreur la garde : le superviseur relance, et la relance doit pouvoir reprendre.
fn clear_on_exit(mut exits: MessageReader<AppExit>, writer: Res<SaveWriter>) {
    if exits.read().any(AppExit::is_success) {
        writer.post(SaveJob::Clear);
    }
}

/// Ce que `apply_resume` lit des demandes de l'opérateur.
#[derive(bevy::ecs::system::SystemParam)]
struct ResumeInputs<'w, 's> {
    offer: Option<Res<'w, ResumeOffer>>,
    requests: MessageReader<'w, 's, ResumeRequest>,
    declines: MessageReader<'w, 's, ResumeDecline>,
    phase: Option<Res<'w, RunPhase>>,
    sequenced: Option<Res<'w, RunSequenced>>,
}

/// `CfSet::Input` : joue la reprise (d'office après une relance, sur un clic sinon), ou l'écarte.
fn apply_resume(
    mut commands: Commands,
    mut inputs: ResumeInputs,
    mut runtime: ResMut<ShowRuntime>,
    mut current: ResMut<CurrentShow>,
    mut autosave: ResMut<Autosave>,
    mut runs: MessageWriter<RunOrder>,
    mut audio: MessageWriter<AudioCommand>,
    log: Option<Res<DebugLog>>,
) {
    let requested = inputs.requests.read().count() > 0;
    let declined = inputs.declines.read().count() > 0;
    let Some(offer) = inputs.offer.as_deref() else {
        return;
    };
    let log = log.as_deref();
    if declined {
        commands.remove_resource::<ResumeOffer>();
        log_point(
            log,
            Level::Info,
            "show.resume",
            "reprise écartée par l'opérateur",
            refusal("écartée par l'opérateur"),
        );
        return;
    }
    // Avec un monde qui joue la séquence, la reprise part de l'attente ; si l'opérateur a démarré le show autrement,
    // la proposition est caduque (le show repart du début, comme il l'a voulu).
    let waiting = inputs.sequenced.is_none() || inputs.phase.as_deref().is_some_and(|p| p.phase == Phase::Waiting);
    if !waiting {
        commands.remove_resource::<ResumeOffer>();
        log_point(
            log,
            Level::Info,
            "show.resume",
            "reprise caduque",
            refusal("show démarré sans reprise"),
        );
        return;
    }
    if !(offer.auto || requested) {
        return;
    }
    commands.remove_resource::<ResumeOffer>();
    let save = &offer.save;
    let source = &runtime.source;
    match cf_show::director::ShowDirector::resume_from(&source.show, source.titles.clone(), save) {
        Ok(director) => {
            current.0.clone_from(director.state());
            let runtime = &mut *runtime;
            runtime.director = director;
            runtime.guard.reset();
            runtime.actions.clear();
            runtime.segment = Some(cf_show::replay::SegmentStart::Resume(Box::new(save.clone())));
            autosave.pacer.reset();
            runs.write(RunOrder::Resume);
            // La démo reprend avec le show (sans effet sur une source micro ou ligne).
            audio.write(AudioCommand::DemoPlay);
            let age_s = wall_now_s() - save.saved_at_s;
            tracing::info!(slot = save.slot, cue = save.cue, age_s, auto = offer.auto, "set repris");
            let label = if offer.auto {
                "reprise après relance"
            } else {
                "reprise demandée par l'opérateur"
            };
            log_point(
                log,
                Level::Warn,
                "show.resume",
                label,
                json!({
                    "resumed": true,
                    "auto": offer.auto,
                    "slot": save.slot,
                    "cue": save.cue,
                    "cue_elapsed_s": save.cue_elapsed_s,
                    "age_s": age_s,
                }),
            );
        }
        Err(error) => {
            tracing::warn!(%error, "reprise du set refusée");
            log_point(
                log,
                Level::Warn,
                "show.resume",
                "reprise refusée",
                refusal(&error.to_string()),
            );
        }
    }
}

/// Données d'un `show.resume` refusé.
#[must_use]
pub fn refusal(reason: &str) -> serde_json::Value {
    json!({ "resumed": false, "reason": reason })
}

#[cfg(test)]
#[path = "autosave_tests.rs"]
mod tests;

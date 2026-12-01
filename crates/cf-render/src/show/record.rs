//! L'enregistreur des entrées du show (`cf_show::replay`), branché sur le chef du spectacle.
//!
//! ```text
//! CfSet::Show  run_show ─▶ InputRecording (fil d'image : encode, sans allocation) ─▶ fil « cf-replay » : écrit
//! Update       watch_record : blocs sautés ─▶ journal (au plus un fait toutes les 10 s)
//! Last         AppExit ─▶ marque de fin, dernier bloc ; journal `replay.recorded` (fin : taille, images, blocs sautés)
//! ```
//!
//! Le fichier `inputs.cfrec` vit à côté du journal de session (`logs/session-*/`). Rejouer :
//! `cargo run -p cyber-funk -- --replay logs/session-…` (voir le skill `debug-logs`).

use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use cf_debuglog::{Level, Span};
use cf_show::replay::{InputRecorder, RecordSnapshot, RecordStats, RecordWriter, RecordingHeader};
use serde_json::json;

use super::ShowRuntime;
use crate::debuglog::DebugLog;

/// Pas minimal (s) entre deux faits « blocs sautés » au journal.
const SKIP_LOG_EVERY_S: f64 = 10.0;

/// L'enregistreur en cours. Les champs se lâchent dans l'ordre : l'enregistreur (canal fermé) avant le fil d'écriture
/// (attendu), jamais l'inverse.
#[derive(Resource, Debug)]
pub struct InputRecording {
    pub(crate) recorder: InputRecorder,
    _writer: Option<RecordWriter>,
    span: Option<Span>,
    finished: bool,
}

/// Ce que l'interface lit de l'enregistrement : compteurs et chemin du fichier.
#[derive(Resource, Debug, Clone)]
pub struct RecordStatus {
    /// Compteurs partagés avec les fils.
    pub stats: Arc<RecordStats>,
    /// Fichier écrit.
    pub path: PathBuf,
}

impl RecordStatus {
    /// Copie des compteurs.
    #[must_use]
    pub fn snapshot(&self) -> RecordSnapshot {
        self.stats.snapshot()
    }
}

/// Enregistre les entrées du show dans `path`. À ajouter après `ShowPlugin` (sans show chargé, il ne fait rien).
#[derive(Debug)]
pub struct InputRecordPlugin {
    /// Fichier à écrire (`<session>/inputs.cfrec`).
    pub path: PathBuf,
    /// En-tête : graine, show et son empreinte.
    pub header: RecordingHeader,
}

impl Plugin for InputRecordPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<ShowRuntime>() {
            tracing::info!("enregistrement des entrées : aucun show chargé, rien à enregistrer");
            return;
        }
        let (recorder, writer) = match RecordWriter::spawn(&self.path, &self.header) {
            Ok(pair) => pair,
            Err(error) => {
                tracing::error!(%error, "enregistrement des entrées impossible : pas de rejeu pour cette session");
                return;
            }
        };
        app.insert_resource(RecordStatus {
            stats: Arc::clone(recorder.stats()),
            path: self.path.clone(),
        })
        .insert_resource(InputRecording {
            recorder,
            _writer: Some(writer),
            span: None,
            finished: false,
        });
        add_systems(app);
    }
}

/// Branche un enregistreur donné (tests : canal observé ou bouché), sans fil d'écriture.
#[cfg(test)]
pub(crate) fn install_recorder(app: &mut App, recorder: InputRecorder) {
    app.insert_resource(RecordStatus {
        stats: Arc::clone(recorder.stats()),
        path: PathBuf::new(),
    })
    .insert_resource(InputRecording {
        recorder,
        _writer: None,
        span: None,
        finished: false,
    });
    add_systems(app);
}

fn add_systems(app: &mut App) {
    app.add_systems(Startup, log_start)
        .add_systems(Update, watch_record)
        .add_systems(Last, finish_on_exit);
}

fn log_start(mut recording: ResMut<InputRecording>, status: Res<RecordStatus>, log: Option<Res<DebugLog>>) {
    let Some(log) = log else { return };
    recording.span = Some(log.0.begin(
        "replay.recorded",
        Some("inputs.cfrec"),
        Some("enregistrement des entrées du show"),
        json!({ "path": status.path.display().to_string() }),
    ));
}

/// Signale au journal les blocs sautés (disque trop lent), au plus une fois toutes les 10 s.
fn watch_record(
    status: Res<RecordStatus>,
    time: Res<Time<Real>>,
    log: Option<Res<DebugLog>>,
    mut last: Local<(u64, f64)>,
) {
    let skipped = status.stats.blocks_skipped.load(std::sync::atomic::Ordering::Relaxed);
    let now = time.elapsed_secs_f64();
    if skipped <= last.0 || now - last.1 < SKIP_LOG_EVERY_S {
        return;
    }
    tracing::warn!(
        skipped,
        "enregistrement des entrées : blocs sautés, le disque ne suit pas"
    );
    if let Some(log) = log {
        let snap = status.snapshot();
        log.0.point(
            Level::Warn,
            "replay.recorded",
            Some("inputs.cfrec"),
            Some("blocs sautés : le rejeu s'arrêtera à ce trou"),
            json!({ "blocks_skipped": snap.blocks_skipped, "frames": snap.frames, "bytes": snap.bytes }),
        );
    }
    *last = (skipped, now);
}

/// Fermeture : marque de fin et dernier bloc, puis le fait de fin au journal.
fn finish_on_exit(
    mut exits: MessageReader<AppExit>,
    mut recording: ResMut<InputRecording>,
    status: Res<RecordStatus>,
    log: Option<Res<DebugLog>>,
) {
    if exits.read().count() == 0 || recording.finished {
        return;
    }
    recording.recorder.finish();
    recording.finished = true;
    let snap = status.snapshot();
    let data = json!({
        "frames": snap.frames,
        "bytes": snap.bytes,
        "blocks_written": snap.blocks_written,
        "blocks_skipped": snap.blocks_skipped,
        "write_errors": snap.write_errors,
    });
    tracing::info!(
        frames = snap.frames,
        bytes = snap.bytes,
        skipped = snap.blocks_skipped,
        "entrées enregistrées"
    );
    if let (Some(log), Some(span)) = (log, recording.span.take()) {
        log.0.end(&span, data);
    }
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;

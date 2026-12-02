//! Le fil d'écriture de la sauvegarde continue (`cf-autosave`) : le seul à toucher le disque. Le fil d'image lui poste
//! des [`SaveJob`] sur un canal borné, sans jamais attendre (voir [`super::autosave`]).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::JoinHandle;

use bevy::prelude::*;
use cf_show::persist::{ShowSave, clear_save, write_save};

/// Nom du fil d'écriture (visible dans un débogueur, vérifié par les tests).
pub const WRITER_THREAD: &str = "cf-autosave";
/// Profondeur du canal : une écriture et un effacement peuvent attendre ensemble ; au-delà, le disque ne suit plus.
const QUEUE: usize = 4;

/// Ce que le fil d'écriture doit faire.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveJob {
    /// Écrire cette photo, atomiquement.
    Write(ShowSave),
    /// Effacer la sauvegarde (arrêt volontaire, fermeture propre).
    Clear,
}

/// Le canal vers le fil d'écriture. Fermé et attendu à la destruction : le dernier ordre (souvent `Clear` à la
/// fermeture) est exécuté avant que le processus ne sorte.
#[derive(Resource, Debug)]
pub struct SaveWriter {
    tx: Option<SyncSender<SaveJob>>,
    thread: Option<JoinHandle<()>>,
    /// Écritures en échec (compté par le fil d'écriture, lu par le voyant de santé).
    failures: Arc<AtomicU64>,
}

impl SaveWriter {
    /// Fil d'écriture vers `path` (son dossier est créé au besoin, sur ce fil-là).
    ///
    /// # Errors
    ///
    /// Le système refuse de créer le fil.
    pub fn spawn(path: PathBuf) -> std::io::Result<Self> {
        let failures = Arc::new(AtomicU64::new(0));
        let counted = Arc::clone(&failures);
        let mut writer = Self::with_sink(move |job| {
            if !run_job(&path, job) {
                counted.fetch_add(1, Ordering::Relaxed);
            }
        })?;
        writer.failures = failures;
        Ok(writer)
    }

    /// Écritures en échec depuis l'ouverture.
    #[must_use]
    pub fn failures(&self) -> u64 {
        self.failures.load(Ordering::Relaxed)
    }

    /// Fil d'écriture qui confie chaque ordre à `sink` (les tests y observent le fil qui exécute l'I/O).
    ///
    /// # Errors
    ///
    /// Le système refuse de créer le fil.
    pub fn with_sink(mut sink: impl FnMut(SaveJob) + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx): (SyncSender<SaveJob>, Receiver<SaveJob>) = mpsc::sync_channel(QUEUE);
        let thread = std::thread::Builder::new()
            .name(WRITER_THREAD.to_owned())
            .spawn(move || {
                for job in rx {
                    sink(job);
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            thread: Some(thread),
            failures: Arc::new(AtomicU64::new(0)),
        })
    }

    /// Poste un ordre sans jamais attendre. Faux si l'ordre est perdu (canal plein ou fil arrêté), journalisé.
    pub fn post(&self, job: SaveJob) -> bool {
        let Some(tx) = &self.tx else {
            return false;
        };
        match tx.try_send(job) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                tracing::warn!("sauvegarde du set sautée : le disque ne suit pas");
                false
            }
            Err(TrySendError::Disconnected(_)) => {
                tracing::error!("fil de sauvegarde arrêté : plus de reprise possible pour ce set");
                false
            }
        }
    }
}

impl Drop for SaveWriter {
    fn drop(&mut self) {
        // Fermer le canal termine la boucle du fil une fois les ordres en attente exécutés.
        drop(self.tx.take());
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("le fil de sauvegarde a paniqué");
        }
    }
}

/// L'I/O, sur le fil d'écriture seulement. Un échec est journalisé (et rendu faux) : le set continue, sans reprise tant
/// que ça dure.
fn run_job(path: &std::path::Path, job: SaveJob) -> bool {
    let result = match job {
        SaveJob::Write(save) => {
            if let Some(dir) = path.parent()
                && let Err(error) = std::fs::create_dir_all(dir)
            {
                tracing::warn!(%error, dir = %dir.display(), "dossier de sauvegarde impossible à créer");
            }
            write_save(path, &save)
        }
        SaveJob::Clear => clear_save(path),
    };
    if let Err(error) = &result {
        tracing::warn!(%error, "sauvegarde du set impossible");
    }
    result.is_ok()
}

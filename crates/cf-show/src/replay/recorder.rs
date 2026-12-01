//! L'enregistreur des entrées du show : encode chaque image dans un bloc en mémoire (fil d'image, sans allocation en
//! régime établi) et confie les blocs pleins au fil d'écriture `cf-replay` (même modèle que `cf-autosave` et
//! `cf-debuglog`).
//!
//! ```text
//! fil d'image : segment / begin_frame (entrées) / end_frame (empreinte) ─▶ bloc (8 Kio)
//!               bloc plein ─▶ try_send ─▶ fil « cf-replay » : encadre, écrit ─▶ rend le tampon (canal de retour)
//!               canal plein ou aucun tampon libre ─▶ bloc sauté (compté), jamais une image
//! ```
//!
//! Les tampons circulent entre les deux fils (`POOL` en tout, alloués à l'ouverture) : aucune allocation ensuite.

use crossbeam_channel::{Receiver, Sender, TrySendError};
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;

use super::ReplayError;
use super::file::{RecordingHeader, block_bytes};
use super::fingerprint::Fingerprint;
use super::record::{FrameInput, SegmentStart, write_end, write_frame_input, write_frame_output, write_segment};

/// Nom du fil d'écriture.
pub const WRITER_THREAD: &str = "cf-replay";
/// Taille visée d'un bloc (octets) : ~2 s d'images à 60 i/s. Un plantage perd au plus le bloc en cours.
pub const BLOCK_BYTES: usize = 8 * 1024;
/// Marge du tampon au-delà de `BLOCK_BYTES` : une image (même chargée d'actions) y tient sans réallocation.
const BLOCK_SLACK: usize = 8 * 1024;
/// Blocs en attente d'écriture au plus.
const QUEUE: usize = 4;
/// Tampons en circulation : un en remplissage, `QUEUE` en attente, un en écriture.
const POOL: usize = QUEUE + 2;

/// Un bloc plein : son numéro (continu ; un numéro sauté est un bloc perdu) et sa charge.
#[derive(Debug)]
pub struct Block {
    /// Numéro du bloc.
    pub seq: u32,
    /// Enregistrements.
    pub payload: Vec<u8>,
}

/// Compteurs partagés entre le fil d'image, le fil d'écriture et l'interface (voyant de santé).
#[derive(Debug, Default)]
pub struct RecordStats {
    /// Images enregistrées.
    pub frames: AtomicU64,
    /// Blocs écrits sur le disque.
    pub blocks_written: AtomicU64,
    /// Blocs sautés (canal plein ou aucun tampon libre : disque trop lent).
    pub blocks_skipped: AtomicU64,
    /// Octets écrits (en-tête compris).
    pub bytes: AtomicU64,
    /// Écritures qui ont échoué (disque plein, fichier retiré).
    pub write_errors: AtomicU64,
    /// Le fil d'écriture a cessé (fichier impossible à créer, ou fermé).
    pub stopped: AtomicBool,
}

impl RecordStats {
    /// Lecture des compteurs.
    #[must_use]
    pub fn snapshot(&self) -> RecordSnapshot {
        RecordSnapshot {
            frames: self.frames.load(Ordering::Relaxed),
            blocks_written: self.blocks_written.load(Ordering::Relaxed),
            blocks_skipped: self.blocks_skipped.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            write_errors: self.write_errors.load(Ordering::Relaxed),
            stopped: self.stopped.load(Ordering::Relaxed),
        }
    }
}

/// Copie des compteurs à un instant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordSnapshot {
    /// Images enregistrées.
    pub frames: u64,
    /// Blocs écrits.
    pub blocks_written: u64,
    /// Blocs sautés.
    pub blocks_skipped: u64,
    /// Octets écrits.
    pub bytes: u64,
    /// Écritures échouées.
    pub write_errors: u64,
    /// Fil d'écriture arrêté.
    pub stopped: bool,
}

/// L'enregistreur, côté fil d'image.
#[derive(Debug)]
pub struct InputRecorder {
    block: Vec<u8>,
    seq: u32,
    spare: Vec<Vec<u8>>,
    tx: Option<Sender<Block>>,
    back: Receiver<Vec<u8>>,
    stats: Arc<RecordStats>,
    frames: u64,
}

impl InputRecorder {
    /// Un enregistreur relié à un canal (`tx` : blocs pleins, `back` : tampons rendus). Alloue ses tampons ici.
    #[must_use]
    pub fn new(tx: Sender<Block>, back: Receiver<Vec<u8>>, stats: Arc<RecordStats>) -> Self {
        let buffer = || Vec::with_capacity(BLOCK_BYTES + BLOCK_SLACK);
        Self {
            block: buffer(),
            seq: 0,
            spare: {
                // Capacité du parc entier : rendre un tampon ne réalloue jamais la liste.
                let mut spare = Vec::with_capacity(POOL);
                spare.extend((1..POOL).map(|_| buffer()));
                spare
            },
            tx: Some(tx),
            back,
            stats,
            frames: 0,
        }
    }

    /// Les compteurs partagés.
    #[must_use]
    pub fn stats(&self) -> &Arc<RecordStats> {
        &self.stats
    }

    /// Un chef du spectacle neuf commence (ouverture, reset, reprise, rechargement des looks).
    pub fn segment(&mut self, start: &SegmentStart) {
        write_segment(&mut self.block, start);
    }

    /// Les entrées d'une image, juste avant `update`.
    pub fn begin_frame(&mut self, input: &FrameInput<'_>) {
        write_frame_input(&mut self.block, input);
    }

    /// La sortie de l'image, juste après : réponse du guichet de flashs et empreinte. Expédie le bloc s'il est plein.
    pub fn end_frame(&mut self, gate: Option<bool>, fingerprint: &Fingerprint) {
        write_frame_output(&mut self.block, gate, fingerprint);
        self.frames += 1;
        self.stats.frames.store(self.frames, Ordering::Relaxed);
        if self.block.len() >= BLOCK_BYTES {
            self.ship();
        }
    }

    /// Expédie le bloc en cours (même partiel). Sans tampon de rechange ou canal plein : le bloc est sauté.
    pub fn ship(&mut self) {
        if self.block.is_empty() {
            return;
        }
        while let Ok(buffer) = self.back.try_recv() {
            if self.spare.len() < POOL {
                self.spare.push(buffer);
            }
        }
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        let (Some(tx), Some(mut next)) = (&self.tx, self.spare.pop()) else {
            self.skip();
            return;
        };
        next.clear();
        let payload = std::mem::replace(&mut self.block, next);
        match tx.try_send(Block { seq, payload }) {
            Ok(()) => {}
            Err(TrySendError::Full(block) | TrySendError::Disconnected(block)) => {
                // Le tampon revient en rechange ; le bloc est perdu.
                self.spare.push(block.payload);
                self.stats.blocks_skipped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn skip(&mut self) {
        self.block.clear();
        self.stats.blocks_skipped.fetch_add(1, Ordering::Relaxed);
    }

    /// Fin propre : marque de fin, dernier bloc expédié, canal fermé (le fil d'écriture termine).
    pub fn finish(&mut self) {
        if self.tx.is_none() {
            return;
        }
        write_end(&mut self.block, self.frames);
        self.ship();
        self.tx = None;
    }
}

/// Le fil d'écriture. Le lâcher attend la fin de l'écriture des blocs reçus : à lâcher **après** l'enregistreur (ou
/// après `InputRecorder::finish`), sinon le canal reste ouvert et l'attente ne finit pas.
#[derive(Debug)]
pub struct RecordWriter {
    thread: Option<JoinHandle<()>>,
    path: PathBuf,
}

impl RecordWriter {
    /// Ouvre `path` sur un fil dédié, y écrit l'en-tête puis chaque bloc reçu. Rend l'enregistreur du fil d'image.
    ///
    /// # Errors
    ///
    /// L'en-tête ne se sérialise pas, ou le système refuse de créer le fil.
    pub fn spawn(path: &Path, header: &RecordingHeader) -> Result<(InputRecorder, Self), ReplayError> {
        let head = header.to_bytes()?;
        let stats = Arc::new(RecordStats::default());
        let (tx, rx) = crossbeam_channel::bounded::<Block>(QUEUE);
        let (back_tx, back) = crossbeam_channel::bounded::<Vec<u8>>(POOL);
        let recorder = InputRecorder::new(tx, back, Arc::clone(&stats));
        let file_path = path.to_path_buf();
        let thread = std::thread::Builder::new()
            .name(WRITER_THREAD.to_owned())
            .spawn(move || write_loop(&file_path, &head, &rx, &back_tx, &stats))
            .map_err(|e| ReplayError::Io(e.to_string()))?;
        Ok((
            recorder,
            Self {
                thread: Some(thread),
                path: path.to_path_buf(),
            },
        ))
    }

    /// Le fichier écrit.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for RecordWriter {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            // Le fil ne se termine qu'une fois l'enregistreur fini ou lâché (canal fermé). Une panique du fil (aucune
            // n'est attendue) n'a rien à défaire ici : `RecordStats::stopped` reste faux, l'interface le signale.
            let _joined = thread.join();
        }
    }
}

/// La boucle du fil d'écriture (I/O ici seulement). Un échec d'écriture est compté ; on continue (le disque peut
/// revenir), le rejeu signalera le trou.
fn write_loop(path: &Path, head: &[u8], rx: &Receiver<Block>, back: &Sender<Vec<u8>>, stats: &RecordStats) {
    let file = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| File::create(path))
        .and_then(|mut f| f.write_all(head).map(|()| f));
    let mut file = file.ok();
    if file.is_some() {
        stats.bytes.fetch_add(head.len() as u64, Ordering::Relaxed);
    } else {
        stats.write_errors.fetch_add(1, Ordering::Relaxed);
    }
    for Block { seq, mut payload } in rx {
        let bytes = block_bytes(seq, &payload);
        match file.as_mut().map(|f| f.write_all(&bytes).and_then(|()| f.flush())) {
            Some(Ok(())) => {
                stats.blocks_written.fetch_add(1, Ordering::Relaxed);
                stats.bytes.fetch_add(bytes.len() as u64, Ordering::Relaxed);
            }
            _ => {
                stats.write_errors.fetch_add(1, Ordering::Relaxed);
            }
        }
        payload.clear();
        // Canal de retour plein (impossible : il a la taille du parc) ou fermé : le tampon est simplement libéré.
        let _returned = back.try_send(payload);
    }
    stats.stopped.store(true, Ordering::Relaxed);
}

//! Enregistrement des entrées du show et rejeu déterministe (étape « prêt pour le live » n° 5).
//!
//! Le journal de session dit **quoi** (cue entré, flash refusé) ; l'enregistrement dit **pourquoi**, en permettant de
//! rejouer exactement le chef du spectacle d'une soirée et de trouver la première image où il a fait autre chose.
//!
//! # Ce qui est enregistré (par image où le chef tourne)
//!
//! | Entrée | Forme |
//! | --- | --- |
//! | `dt` (s), horloge du show `now` (s) | `f32`, `f64` exacts |
//! | heure locale (avancées `At`) | ms depuis minuit, `u32` (le chef reçoit cette valeur quantifiée) |
//! | audio lu par le chef ([`ShowAudio`]) | `live`, `kick`, `count`, `beat`, `bpm` exacts, `section`, `intensity` sur 16 bits |
//! | drop réel | 1 bit |
//! | actions (clavier, MIDI, OSC, interface, potards compris) | codage binaire par variante ([`codec`]) |
//! | gestes du monde entre deux images ([`crate::director::External`], fraîcheur) | ordres pris, déclencheurs, ralentis, marques |
//! | réponse du guichet de flashs au creux d'avant-drop | 2 bits |
//! | **empreinte** de l'état publié et des faits ([`Fingerprint`]) | 64 bits + 18 × 8 bits |
//!
//! Et une fois : l'en-tête ([`RecordingHeader`] : graine, chemin et empreinte du RON, empreinte des looks et titres,
//! version), puis un marqueur à chaque chef neuf ([`SegmentStart`] : ouverture ou reset avec son créneau, reprise avec
//! sa sauvegarde, rechargement des looks).
//!
//! # Budget
//!
//! ~70 octets par image sans action : **~15 Mo/h à 60 i/s** (~36 Mo/h à 144 i/s), en blocs de 8 Kio. Une action ajoute
//! 1 à 20 octets. Le coût CPU sur le fil d'image est l'empreinte (formatage `Debug` de l'état dans un hacheur) et
//! l'encodage : mesuré dans le message du commit qui l'introduit.
//!
//! # Ce qui n'est pas déterministe, et donc hors comparaison
//!
//! Le rendu, le GPU (verrou final mesuré compris : sa seule trace dans le chef est la réponse du guichet, enregistrée),
//! l'audio réel (seule sa forme compactée entre dans le chef), l'heure murale, le monde (voiture, trafic, caméra :
//! seuls ses gestes sur le chef sont enregistrés). Le rejeu compare le chef du spectacle, pas l'image.
//!
//! # Format
//!
//! Fichier `inputs.cfrec` à côté du journal (`logs/session-*/`) : voir [`file`] (en-tête, blocs) et [`record`]
//! (enregistrements). Version [`FORMAT_VERSION`] ; une version plus récente que celle du lecteur est refusée
//! ([`ReplayError::FutureVersion`]), jamais devinée. Écriture : [`recorder`] (fil `cf-replay`). Rejeu : [`run`].

pub mod audio;
pub mod codec;
pub mod file;
pub mod fingerprint;
pub mod record;
pub mod recorder;
pub mod run;

pub use audio::ShowAudio;
pub use codec::fnv64;
pub use file::{Gap, Item, Recording, RecordingHeader};
pub use fingerprint::{FIELD_COUNT, FIELD_NAMES, Fingerprint};
pub use record::{FrameInput, FrameRecord, Record, SegmentStart};
pub use recorder::{BLOCK_BYTES, Block, InputRecorder, RecordSnapshot, RecordStats, RecordWriter, WRITER_THREAD};
pub use run::{
    Divergence, Mismatch, Outcome, ReplayReport, Replayer, SegmentReport, open_director, replay, step_frame,
};

/// Marque de début de fichier.
pub const MAGIC: [u8; 8] = *b"CFREPLAY";
/// Version du format écrite par cette application.
pub const FORMAT_VERSION: u16 = 1;
/// Nom du fichier d'enregistrement dans le dossier de session.
pub const FILE_NAME: &str = "inputs.cfrec";

/// Ce qui empêche de lire un enregistrement.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReplayError {
    /// Le fichier ne commence pas par la marque `CFREPLAY`.
    #[error("ce fichier n'est pas un enregistrement d'entrées cyber-funk")]
    NotARecording,
    /// Enregistré par une version plus récente de l'application.
    #[error(
        "enregistrement au format {found}, plus récent que celui que cette version sait relire ({supported}) : \
         rejouer avec l'application qui l'a enregistré"
    )]
    FutureVersion {
        /// Version du fichier.
        found: u16,
        /// Version la plus récente comprise.
        supported: u16,
    },
    /// En-tête RON invalide.
    #[error("en-tête de l'enregistrement invalide : {0}")]
    Header(String),
    /// Le contenu s'arrête trop tôt.
    #[error("enregistrement tronqué")]
    Truncated,
    /// Contenu incohérent.
    #[error("enregistrement corrompu : {0}")]
    Corrupt(&'static str),
    /// Lecture ou écriture impossible.
    #[error("enregistrement : {0}")]
    Io(String),
}

/// L'heure locale telle que le chef la reçoit : quantifiée à la milliseconde (ms depuis minuit).
#[must_use]
pub fn local_ms(local_time_s: f64) -> u32 {
    if local_time_s.is_finite() {
        (local_time_s.rem_euclid(86_400.0) * 1000.0).round().min(86_399_999.0) as u32
    } else {
        0
    }
}

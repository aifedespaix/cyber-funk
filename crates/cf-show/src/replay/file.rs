//! Le fichier `inputs.cfrec` : en-tête versionné, puis des blocs numérotés et contrôlés.
//!
//! ```text
//! "CFREPLAY"  version u16  longueur u32  en-tête RON (RecordingHeader)
//! "BK" n° u32  longueur u32  somme u32 (FNV-1a 64 tronquée)  charge : enregistrements (record.rs)
//! "BK" …
//! ```
//!
//! Un numéro qui saute est un bloc sauté (canal plein : disque trop lent), une somme fausse un bloc corrompu, un bloc
//! coupé la trace d'un plantage : dans les trois cas la relecture continue, mais le segment en cours s'arrête là et
//! les images suivantes, jusqu'au prochain début de segment, ne sont pas rejouables ([`SegmentStart::AfterGap`]).

use serde::{Deserialize, Serialize};

use super::codec::{Reader, fnv64};
use super::record::{Record, read_record};
use super::{FORMAT_VERSION, MAGIC, ReplayError};

/// Marque de début de bloc.
pub(crate) const BLOCK_MAGIC: [u8; 2] = *b"BK";

/// L'en-tête d'un enregistrement : de quoi reconstruire le show et vérifier que c'est bien le même.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordingHeader {
    /// Version du format (la même que celle écrite en binaire devant l'en-tête).
    pub version: u16,
    /// Version de l'application qui a enregistré.
    pub app_version: String,
    /// Début de l'enregistrement (UTC, ISO 8601).
    pub started_utc: String,
    /// Chemin du fichier de show, tel que donné au lancement.
    pub show_path: Option<String>,
    /// Nom de l'événement.
    pub event_name: String,
    /// Empreinte FNV-1a 64 du texte RON du show.
    pub event_hash: u64,
    /// Empreinte des looks et des cartons-titres chargés avec lui (dossier `assets/`).
    pub assets_hash: u64,
    /// Graine de tout l'aléatoire du spectacle.
    pub seed: u64,
}

impl RecordingHeader {
    /// Les octets du début de fichier : marque, version, en-tête.
    ///
    /// # Errors
    ///
    /// L'en-tête ne se sérialise pas (impossible avec ces types).
    pub fn to_bytes(&self) -> Result<Vec<u8>, ReplayError> {
        let text = ron::to_string(self).map_err(|e| ReplayError::Header(e.to_string()))?;
        let mut out = Vec::with_capacity(MAGIC.len() + 6 + text.len());
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&(text.len() as u32).to_le_bytes());
        out.extend_from_slice(text.as_bytes());
        Ok(out)
    }
}

/// Encadre la charge d'un bloc (fil d'écriture).
#[must_use]
pub fn block_bytes(seq: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.extend_from_slice(&BLOCK_MAGIC);
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&(fnv64(payload) as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Pourquoi la suite d'images s'interrompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gap {
    /// Des blocs manquent (sautés pendant le show : disque trop lent).
    Skipped {
        /// Blocs manquants.
        blocks: u32,
    },
    /// Un bloc ne correspond pas à sa somme de contrôle.
    Corrupt,
    /// Le fichier s'arrête au milieu d'un bloc (plantage, disque plein).
    Truncated,
}

/// Ce que la relecture d'un fichier produit, dans l'ordre.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Un enregistrement.
    Record(Record),
    /// Un trou : les images qui suivent, jusqu'au prochain segment, ne sont pas rejouables.
    Gap(Gap),
}

/// Un enregistrement ouvert : l'en-tête et les octets des blocs, relus à la demande (une soirée de 6 h tient en
/// ~90 Mo ; ses images décodées d'un coup en pèseraient plusieurs fois plus).
#[derive(Debug, Clone)]
pub struct Recording {
    /// L'en-tête.
    pub header: RecordingHeader,
    bytes: Vec<u8>,
    body: usize,
}

impl Recording {
    /// Lit un fichier.
    ///
    /// # Errors
    ///
    /// Fichier illisible, pas un enregistrement, version future, en-tête invalide.
    pub fn open(path: &std::path::Path) -> Result<Self, ReplayError> {
        let bytes = std::fs::read(path).map_err(|e| ReplayError::Io(e.to_string()))?;
        Self::from_bytes(bytes)
    }

    /// Lit un enregistrement en mémoire.
    ///
    /// # Errors
    ///
    /// Pas un enregistrement, version future, en-tête invalide.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, ReplayError> {
        let mut r = Reader::new(&bytes);
        if r.take(MAGIC.len()).ok() != Some(&MAGIC[..]) {
            return Err(ReplayError::NotARecording);
        }
        let version = r.u16()?;
        if version > FORMAT_VERSION {
            return Err(ReplayError::FutureVersion {
                found: version,
                supported: FORMAT_VERSION,
            });
        }
        if version == 0 {
            return Err(ReplayError::Corrupt("version 0"));
        }
        let n = r.u32()? as usize;
        let text = std::str::from_utf8(r.take(n)?).map_err(|_| ReplayError::Corrupt("en-tête non UTF-8"))?;
        let header: RecordingHeader = ron::from_str(text).map_err(|e| ReplayError::Header(e.to_string()))?;
        let body = MAGIC.len() + 2 + 4 + n;
        Ok(Self { header, bytes, body })
    }

    /// Taille du fichier (octets).
    #[must_use]
    pub fn len_bytes(&self) -> usize {
        self.bytes.len()
    }

    /// Les enregistrements et les trous, dans l'ordre.
    #[must_use]
    pub fn items(&self) -> Items<'_> {
        Items {
            reader: Reader::new(&self.bytes[self.body..]),
            block: None,
            next_seq: 0,
            stopped: false,
        }
    }
}

/// Itérateur des enregistrements d'un fichier.
#[derive(Debug)]
pub struct Items<'a> {
    reader: Reader<'a>,
    block: Option<Reader<'a>>,
    next_seq: u32,
    stopped: bool,
}

impl Items<'_> {
    /// Ouvre le bloc suivant ; `Some(trou)` si quelque chose cloche avant lui.
    fn next_block(&mut self) -> Option<Gap> {
        let r = &mut self.reader;
        let header = (|| {
            let magic = r.take(2)?;
            Ok::<_, ReplayError>((magic == BLOCK_MAGIC, r.u32()?, r.u32()? as usize, r.u32()?))
        })();
        let Ok((magic_ok, seq, len, sum)) = header else {
            self.stopped = true;
            return (!self.reader.done()).then_some(Gap::Truncated);
        };
        if !magic_ok {
            self.stopped = true;
            return Some(Gap::Corrupt);
        }
        let Ok(payload) = self.reader.take(len) else {
            self.stopped = true;
            return Some(Gap::Truncated);
        };
        let skipped = seq.wrapping_sub(self.next_seq);
        self.next_seq = seq.wrapping_add(1);
        if fnv64(payload) as u32 != sum {
            return Some(Gap::Corrupt);
        }
        self.block = Some(Reader::new(payload));
        (skipped != 0).then_some(Gap::Skipped { blocks: skipped })
    }
}

impl Iterator for Items<'_> {
    type Item = Item;

    fn next(&mut self) -> Option<Item> {
        loop {
            if let Some(block) = &mut self.block {
                if block.done() {
                    self.block = None;
                    continue;
                }
                if let Ok(record) = read_record(block) {
                    return Some(Item::Record(record));
                }
                self.block = None;
                return Some(Item::Gap(Gap::Corrupt));
            }
            if self.stopped || self.reader.done() {
                return None;
            }
            if let Some(gap) = self.next_block() {
                return Some(Item::Gap(gap));
            }
        }
    }
}

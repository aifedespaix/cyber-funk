//! Codage binaire petit-boutiste des enregistrements : écriture dans un tampon réutilisé (aucune allocation tant qu'il
//! a la place), lecture qui refuse proprement un fichier tronqué ou corrompu.
//!
//! Les actions ont un codage écrit à la main (une étiquette par variante, jamais réordonnée) : un format versionné
//! qui ne dépend pas de l'ordre des variantes de l'enum ni d'une bibliothèque de sérialisation.

use std::sync::Arc;

use cf_control::{Action, CueIndex, DjIndex, Layer, Level, MacroIndex, Switch, TitleId, TriggerId};

use super::ReplayError;

/// Écrit dans un tampon d'octets (déjà dimensionné : `push` sans réallocation tant qu'il reste de la place).
pub(crate) struct Writer<'a>(pub &'a mut Vec<u8>);

impl Writer<'_> {
    pub(crate) fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub(crate) fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }
    pub(crate) fn f64(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
    /// Chaîne courte (≤ 255 octets ; au-delà, tronquée à une frontière de caractère).
    pub(crate) fn str(&mut self, s: &str) {
        let mut end = s.len().min(255);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.u8(end as u8);
        self.0.extend_from_slice(&s.as_bytes()[..end]);
    }
}

/// Lit un tampon d'octets ; toute lecture hors des bornes est une erreur `Truncated`.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    pub(crate) fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], ReplayError> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&e| e <= self.bytes.len())
            .ok_or(ReplayError::Truncated)?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], ReplayError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }
    pub(crate) fn u8(&mut self) -> Result<u8, ReplayError> {
        Ok(self.array::<1>()?[0])
    }
    pub(crate) fn u16(&mut self) -> Result<u16, ReplayError> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    pub(crate) fn u32(&mut self) -> Result<u32, ReplayError> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    pub(crate) fn u64(&mut self) -> Result<u64, ReplayError> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    pub(crate) fn f32(&mut self) -> Result<f32, ReplayError> {
        Ok(f32::from_bits(self.u32()?))
    }
    pub(crate) fn f64(&mut self) -> Result<f64, ReplayError> {
        Ok(f64::from_bits(self.u64()?))
    }
    pub(crate) fn str(&mut self) -> Result<Arc<str>, ReplayError> {
        let n = usize::from(self.u8()?);
        let bytes = self.take(n)?;
        std::str::from_utf8(bytes)
            .map(Arc::from)
            .map_err(|_| ReplayError::Corrupt("texte non UTF-8"))
    }
}

fn switch_code(s: Switch) -> u8 {
    match s {
        Switch::On => 0,
        Switch::Off => 1,
        Switch::Toggle => 2,
    }
}

fn switch_of(r: &mut Reader<'_>) -> Result<Switch, ReplayError> {
    match r.u8()? {
        0 => Ok(Switch::On),
        1 => Ok(Switch::Off),
        2 => Ok(Switch::Toggle),
        _ => Err(ReplayError::Corrupt("bascule inconnue")),
    }
}

fn level(w: &mut Writer<'_>, l: Level) {
    match l {
        Level::Set(v) => {
            w.u8(0);
            w.f32(v);
        }
        Level::Shift(v) => {
            w.u8(1);
            w.f32(v);
        }
    }
}

fn level_of(r: &mut Reader<'_>) -> Result<Level, ReplayError> {
    match r.u8()? {
        0 => Ok(Level::Set(r.f32()?)),
        1 => Ok(Level::Shift(r.f32()?)),
        _ => Err(ReplayError::Corrupt("niveau inconnu")),
    }
}

fn layer_code(l: Layer) -> u8 {
    match l {
        Layer::Background => 0,
        Layer::World => 1,
        Layer::Foreground => 2,
        Layer::Overlay => 3,
    }
}

fn layer_of(r: &mut Reader<'_>) -> Result<Layer, ReplayError> {
    match r.u8()? {
        0 => Ok(Layer::Background),
        1 => Ok(Layer::World),
        2 => Ok(Layer::Foreground),
        3 => Ok(Layer::Overlay),
        _ => Err(ReplayError::Corrupt("couche inconnue")),
    }
}

/// Écrit une action : étiquette (stable, jamais réutilisée), puis sa charge.
pub(crate) fn write_action(w: &mut Writer<'_>, action: &Action) {
    match action {
        Action::Go => w.u8(0),
        Action::Back => w.u8(1),
        Action::GotoCue(CueIndex(i)) => {
            w.u8(2);
            w.u16(*i);
        }
        Action::Hold(s) => {
            w.u8(3);
            w.u8(switch_code(*s));
        }
        Action::NextDj => w.u8(4),
        Action::PrevDj => w.u8(5),
        Action::ArmDj(DjIndex(i)) => {
            w.u8(6);
            w.u16(*i);
        }
        Action::ForceDrop => w.u8(7),
        Action::SkipShot => w.u8(8),
        Action::ShowDj => w.u8(9),
        Action::Title(TitleId(id)) => {
            w.u8(10);
            w.str(id);
        }
        Action::Trigger(TriggerId(id)) => {
            w.u8(11);
            w.str(id);
        }
        Action::RandomEvent => w.u8(12),
        Action::Ascension => w.u8(13),
        Action::Macro {
            index: MacroIndex(i),
            value,
        } => {
            w.u8(14);
            w.u8(*i);
            level(w, *value);
        }
        Action::Master(value) => {
            w.u8(15);
            level(w, *value);
        }
        Action::LayerFade { layer, value } => {
            w.u8(16);
            w.u8(layer_code(*layer));
            level(w, *value);
        }
        Action::Blackout(s) => {
            w.u8(17);
            w.u8(switch_code(*s));
        }
        Action::SafeLook => w.u8(18),
        Action::FlashKill(s) => {
            w.u8(19);
            w.u8(switch_code(*s));
        }
        Action::Breathing(s) => {
            w.u8(20);
            w.u8(switch_code(*s));
        }
        Action::TapTempo => w.u8(21),
        Action::Resync => w.u8(22),
        Action::NudgePhase { beats } => {
            w.u8(23);
            w.f32(*beats);
        }
        Action::Playback(s) => {
            w.u8(24);
            w.u8(switch_code(*s));
        }
        Action::OperatorOverlay(s) => {
            w.u8(25);
            w.u8(switch_code(*s));
        }
    }
}

/// Relit une action écrite par [`write_action`].
pub(crate) fn read_action(r: &mut Reader<'_>) -> Result<Action, ReplayError> {
    Ok(match r.u8()? {
        0 => Action::Go,
        1 => Action::Back,
        2 => Action::GotoCue(CueIndex(r.u16()?)),
        3 => Action::Hold(switch_of(r)?),
        4 => Action::NextDj,
        5 => Action::PrevDj,
        6 => Action::ArmDj(DjIndex(r.u16()?)),
        7 => Action::ForceDrop,
        8 => Action::SkipShot,
        9 => Action::ShowDj,
        10 => Action::Title(TitleId(r.str()?)),
        11 => Action::Trigger(TriggerId(r.str()?)),
        12 => Action::RandomEvent,
        13 => Action::Ascension,
        14 => Action::Macro {
            index: MacroIndex(r.u8()?),
            value: level_of(r)?,
        },
        15 => Action::Master(level_of(r)?),
        16 => Action::LayerFade {
            layer: layer_of(r)?,
            value: level_of(r)?,
        },
        17 => Action::Blackout(switch_of(r)?),
        18 => Action::SafeLook,
        19 => Action::FlashKill(switch_of(r)?),
        20 => Action::Breathing(switch_of(r)?),
        21 => Action::TapTempo,
        22 => Action::Resync,
        23 => Action::NudgePhase { beats: r.f32()? },
        24 => Action::Playback(switch_of(r)?),
        25 => Action::OperatorOverlay(switch_of(r)?),
        _ => return Err(ReplayError::Corrupt("action inconnue")),
    })
}

/// FNV-1a 64 bits : empreinte stable d'une version à l'autre (contrairement au `Hasher` de la bibliothèque standard).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fnv(pub u64);

impl Fnv {
    pub(crate) const NEW: Self = Self(0xcbf2_9ce4_8422_2325);

    pub(crate) fn bytes(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

impl std::fmt::Write for Fnv {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.bytes(s.as_bytes());
        Ok(())
    }
}

/// Empreinte FNV-1a 64 d'un contenu (fichier de show, sommes de contrôle des blocs).
#[must_use]
pub fn fnv64(bytes: &[u8]) -> u64 {
    let mut h = Fnv::NEW;
    h.bytes(bytes);
    h.0
}

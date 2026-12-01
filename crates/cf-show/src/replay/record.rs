//! Les enregistrements d'un bloc : image, début de segment, fin. Écriture sans allocation, relecture en valeurs.

use std::sync::Arc;

use cf_control::{Action, TriggerId};

use super::ReplayError;
use super::audio::ShowAudio;
use super::codec::{Reader, Writer, read_action, write_action};
use super::fingerprint::{FIELD_COUNT, Fingerprint};
use crate::director::{External, Order, TapeView};
use crate::persist::ShowSave;

const TAG_FRAME: u8 = 1;
const TAG_SEGMENT: u8 = 2;
const TAG_END: u8 = 3;

const FLAG_LIVE: u8 = 1;
const FLAG_KICK: u8 = 1 << 1;
const FLAG_REAL_DROP: u8 = 1 << 2;
const FLAG_BPM: u8 = 1 << 3;
const FLAG_LOST: u8 = 1 << 4;

/// D'où part un segment : un chef du spectacle neuf, construit comme pendant le show.
#[derive(Debug, Clone, PartialEq)]
pub enum SegmentStart {
    /// `ShowDirector::new_at(show, titres, graine, slot)` : ouverture, reset ou démarrage de l'opérateur.
    Open {
        /// Créneau d'entrée.
        slot: u16,
    },
    /// `ShowDirector::resume_from(show, titres, sauvegarde)` : reprise après plantage.
    Resume(Box<ShowSave>),
    /// Les looks ont été rechargés à chaud par l'éditeur : le show joué n'est plus celui du fichier, ce segment n'est
    /// pas rejouable.
    Reloaded,
    /// Après un trou dans l'enregistrement (bloc sauté par un disque lent, bloc corrompu) : l'état de départ est
    /// inconnu, ce segment n'est pas rejouable.
    AfterGap,
}

/// Les entrées d'une image, en vue (aucune copie) : ce que l'enregistreur écrit avant `update`.
#[derive(Debug, Clone, Copy)]
pub struct FrameInput<'a> {
    /// Durée de l'image (s).
    pub dt: f32,
    /// Horloge du show (s).
    pub now: f64,
    /// Heure locale en millisecondes depuis minuit (quantifiée : c'est elle que le chef reçoit).
    pub local_ms: u32,
    /// Audio compacté.
    pub audio: ShowAudio,
    /// Drop réel.
    pub real_drop: bool,
    /// Actions de l'image.
    pub actions: &'a [Action],
    /// Gestes du monde depuis l'image précédente.
    pub tape: TapeView<'a>,
}

/// Une image relue.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameRecord {
    /// Durée de l'image (s).
    pub dt: f32,
    /// Horloge du show (s).
    pub now: f64,
    /// Heure locale (ms depuis minuit).
    pub local_ms: u32,
    /// Audio compacté.
    pub audio: ShowAudio,
    /// Drop réel.
    pub real_drop: bool,
    /// Actions de l'image.
    pub actions: Vec<Action>,
    /// Gestes du monde, à rejouer avant l'image.
    pub ops: Vec<External>,
    /// Marques de fraîcheur, à rejouer avant l'image.
    pub marks: Vec<(Arc<str>, f64)>,
    /// La bande ou le journal de fraîcheur a débordé : l'image n'est pas rejouable exactement.
    pub lost: bool,
    /// Réponse du guichet de flashs au creux d'avant-drop.
    pub gate: Option<bool>,
    /// Empreinte de l'état publié après l'image.
    pub fingerprint: Fingerprint,
}

impl FrameRecord {
    /// Heure locale en secondes depuis minuit (ce que le chef a reçu).
    #[must_use]
    pub fn local_time_s(&self) -> f64 {
        f64::from(self.local_ms) / 1000.0
    }
}

/// Un enregistrement relu.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// Début d'un segment.
    Segment(SegmentStart),
    /// Une image.
    Frame(Box<FrameRecord>),
    /// Fin propre de l'enregistrement (nombre d'images écrites).
    End {
        /// Images enregistrées.
        frames: u64,
    },
}

fn order_code(order: Order) -> u8 {
    match order {
        Order::SkipShot => 0,
        Order::ShowDj => 1,
        Order::Ascension => 2,
        Order::RandomEvent => 3,
    }
}

fn order_of(code: u8) -> Result<Order, ReplayError> {
    Order::ALL
        .get(usize::from(code))
        .copied()
        .ok_or(ReplayError::Corrupt("ordre inconnu"))
}

/// Écrit le début d'un segment (une reprise sérialise sa sauvegarde : petite allocation, une fois par segment).
pub(crate) fn write_segment(buf: &mut Vec<u8>, start: &SegmentStart) {
    let mut w = Writer(buf);
    w.u8(TAG_SEGMENT);
    match start {
        SegmentStart::Open { slot } => {
            w.u8(0);
            w.u16(*slot);
        }
        SegmentStart::Resume(save) => {
            w.u8(1);
            let text = save.to_ron().unwrap_or_default();
            w.u32(text.len() as u32);
            w.0.extend_from_slice(text.as_bytes());
        }
        SegmentStart::Reloaded => w.u8(2),
        SegmentStart::AfterGap => w.u8(3),
    }
}

/// Écrit la première moitié d'une image : ses entrées (avant `update`). Sans allocation si `buf` a la place.
pub(crate) fn write_frame_input(buf: &mut Vec<u8>, input: &FrameInput<'_>) {
    let mut w = Writer(buf);
    w.u8(TAG_FRAME);
    w.f32(input.dt);
    w.f64(input.now);
    w.u32(input.local_ms);
    let a = &input.audio;
    let lost = input.tape.ops_lost > 0
        || input.tape.marks_lost > 0
        || input.actions.len() > usize::from(u16::MAX)
        || input.tape.ops.len() > 255
        || input.tape.marks.len() > 255;
    let flags = [
        (a.live, FLAG_LIVE),
        (a.kick, FLAG_KICK),
        (input.real_drop, FLAG_REAL_DROP),
        (a.bpm.is_some(), FLAG_BPM),
        (lost, FLAG_LOST),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .fold(0, |acc, (_, bit)| acc | bit);
    w.u8(flags);
    w.u8(a.section_code());
    w.u32(a.count);
    w.f64(a.beat);
    if let Some(bpm) = a.bpm {
        w.f32(bpm);
    }
    w.u16(a.intensity_q);
    let actions = &input.actions[..input.actions.len().min(usize::from(u16::MAX))];
    w.u16(actions.len() as u16);
    for action in actions {
        write_action(&mut w, action);
    }
    let ops = &input.tape.ops[..input.tape.ops.len().min(255)];
    w.u8(ops.len() as u8);
    for op in ops {
        match op {
            External::Take(order) => {
                w.u8(0);
                w.u8(order_code(*order));
            }
            External::Trigger(TriggerId(id)) => {
                w.u8(1);
                w.str(id);
            }
            External::TimeScale { scale, seconds } => {
                w.u8(2);
                w.f32(*scale);
                w.f32(*seconds);
            }
        }
    }
    let marks = &input.tape.marks[..input.tape.marks.len().min(255)];
    w.u8(marks.len() as u8);
    for (id, at) in marks {
        w.str(id);
        w.f64(*at);
    }
}

/// Écrit la seconde moitié d'une image : réponse du guichet et empreinte (après `update`).
pub(crate) fn write_frame_output(buf: &mut Vec<u8>, gate: Option<bool>, fingerprint: &Fingerprint) {
    let mut w = Writer(buf);
    w.u8(match gate {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    });
    w.u64(fingerprint.total);
    w.0.extend_from_slice(&fingerprint.fields);
}

/// Écrit la fin propre.
pub(crate) fn write_end(buf: &mut Vec<u8>, frames: u64) {
    let mut w = Writer(buf);
    w.u8(TAG_END);
    w.u64(frames);
}

/// Relit l'enregistrement suivant d'un bloc.
pub(crate) fn read_record(r: &mut Reader<'_>) -> Result<Record, ReplayError> {
    match r.u8()? {
        TAG_FRAME => read_frame(r).map(|f| Record::Frame(Box::new(f))),
        TAG_SEGMENT => Ok(Record::Segment(match r.u8()? {
            0 => SegmentStart::Open { slot: r.u16()? },
            1 => {
                let n = r.u32()? as usize;
                let text = std::str::from_utf8(r.take(n)?).map_err(|_| ReplayError::Corrupt("reprise non UTF-8"))?;
                let save = ShowSave::from_ron(text, "enregistrement")
                    .map_err(|_| ReplayError::Corrupt("reprise illisible"))?;
                SegmentStart::Resume(Box::new(save))
            }
            2 => SegmentStart::Reloaded,
            3 => SegmentStart::AfterGap,
            _ => return Err(ReplayError::Corrupt("segment inconnu")),
        })),
        TAG_END => Ok(Record::End { frames: r.u64()? }),
        _ => Err(ReplayError::Corrupt("enregistrement inconnu")),
    }
}

fn read_frame(r: &mut Reader<'_>) -> Result<FrameRecord, ReplayError> {
    let dt = r.f32()?;
    let now = r.f64()?;
    let local_ms = r.u32()?;
    let flags = r.u8()?;
    let section = ShowAudio::section_of(r.u8()?).ok_or(ReplayError::Corrupt("section inconnue"))?;
    let count = r.u32()?;
    let beat = r.f64()?;
    let bpm = if flags & FLAG_BPM == 0 { None } else { Some(r.f32()?) };
    let intensity_q = r.u16()?;
    let audio = ShowAudio {
        live: flags & FLAG_LIVE != 0,
        kick: flags & FLAG_KICK != 0,
        count,
        beat,
        bpm,
        section,
        intensity_q,
    };
    let actions = (0..r.u16()?).map(|_| read_action(r)).collect::<Result<Vec<_>, _>>()?;
    let ops = (0..r.u8()?)
        .map(|_| {
            Ok(match r.u8()? {
                0 => External::Take(order_of(r.u8()?)?),
                1 => External::Trigger(TriggerId(r.str()?)),
                2 => External::TimeScale {
                    scale: r.f32()?,
                    seconds: r.f32()?,
                },
                _ => return Err(ReplayError::Corrupt("geste inconnu")),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let marks = (0..r.u8()?)
        .map(|_| Ok((r.str()?, r.f64()?)))
        .collect::<Result<Vec<_>, ReplayError>>()?;
    let gate = match r.u8()? {
        0 => None,
        1 => Some(false),
        2 => Some(true),
        _ => return Err(ReplayError::Corrupt("réponse du guichet inconnue")),
    };
    let total = r.u64()?;
    let mut fields = [0u8; FIELD_COUNT];
    fields.copy_from_slice(r.take(FIELD_COUNT)?);
    Ok(FrameRecord {
        dt,
        now,
        local_ms,
        audio,
        real_drop: flags & FLAG_REAL_DROP != 0,
        actions,
        ops,
        marks,
        lost: flags & FLAG_LOST != 0,
        gate,
        fingerprint: Fingerprint { total, fields },
    })
}

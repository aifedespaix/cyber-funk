//! Le rejeu logique : les entrées enregistrées repassent dans un chef du spectacle neuf, image par image, et chaque
//! empreinte est comparée à celle du show. Pur, sans Bevy ni GPU : une heure de show se rejoue en quelques secondes.
//!
//! ```text
//! Segment(Open | Resume) ─▶ ShowDirector::new_at / resume_from (même show, mêmes titres, même graine)
//! Frame : apply_external(gestes du monde) ─▶ guichet de flashs = réponse enregistrée ─▶ update(entrées)
//!         ─▶ empreinte(état, faits) == empreinte enregistrée ?  sinon : premier écart (image, instant, champ)
//! ```

use std::fmt::Write as _;
use std::sync::Arc;

use cf_analysis::AudioFeatures;
use rand_core::{Rng, SeedableRng};

use super::file::{Gap, Item, Recording};
use super::fingerprint::{Fingerprint, describe};
use super::record::{FrameRecord, Record, SegmentStart};
use crate::director::{ShowDirector, ShowEvent, ShowInput};
use crate::drop::DropTitles;
use crate::limiter::FlashGate;
use crate::load::LoadedShow;

/// Le premier écart entre le rejeu et l'enregistrement.
#[derive(Debug, Clone, PartialEq)]
pub struct Divergence {
    /// Image du segment (à partir de 0).
    pub frame: u64,
    /// Image de l'enregistrement (toutes images confondues, à partir de 0).
    pub global_frame: u64,
    /// Horloge du show (s) à cette image.
    pub now: f64,
    /// Groupes de champs qui diffèrent (vide : différence hors des groupes connus, ou collision des empreintes de
    /// groupe).
    pub fields: Vec<&'static str>,
    /// Ce qui diffère, en clair : valeur du rejeu pour chaque groupe, geste refusé, réponse du guichet.
    pub detail: String,
}

/// Comment un segment s'est rejoué.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Chaque image a la même empreinte.
    Identical,
    /// Premier écart.
    Diverged(Divergence),
    /// Le segment ne peut pas être rejoué (raison).
    NotReplayable(String),
}

/// Le rejeu d'un segment.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentReport {
    /// Comment le segment commence.
    pub start: SegmentStart,
    /// Images enregistrées dans le segment.
    pub frames: u64,
    /// Images rejouées (jusqu'au premier écart compris).
    pub replayed: u64,
    /// Horloge du show au début et à la fin du segment (s).
    pub span_s: (f64, f64),
    /// Trou qui interrompt le segment, s'il y en a un.
    pub gap: Option<Gap>,
    /// Verdict.
    pub outcome: Outcome,
}

/// Le rejeu d'un enregistrement.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReplayReport {
    /// Un rapport par segment, dans l'ordre.
    pub segments: Vec<SegmentReport>,
    /// Images enregistrées en tout.
    pub frames: u64,
    /// L'enregistrement s'est fermé proprement (marque de fin présente).
    pub complete: bool,
}

impl ReplayReport {
    /// Vrai si aucun segment n'a divergé (les segments non rejouables ne comptent pas comme un écart).
    #[must_use]
    pub fn identical(&self) -> bool {
        !self.segments.iter().any(|s| matches!(s.outcome, Outcome::Diverged(_)))
    }

    /// Le premier écart, s'il y en a un.
    #[must_use]
    pub fn first_divergence(&self) -> Option<&Divergence> {
        self.segments.iter().find_map(|s| match &s.outcome {
            Outcome::Diverged(d) => Some(d),
            _ => None,
        })
    }
}

/// Un segment en cours de rejeu.
struct Running<R> {
    director: Option<ShowDirector<R>>,
    report: SegmentReport,
    events: Vec<ShowEvent>,
    done: bool,
}

/// Le moteur de rejeu, image par image (le mode rendu de `cf-render` le pilote aussi).
pub struct Replayer<R> {
    show: LoadedShow,
    titles: DropTitles,
    seed: u64,
    gate: Arc<FlashGate>,
    current: Option<Running<R>>,
    report: ReplayReport,
}

impl<R> std::fmt::Debug for Replayer<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Replayer")
            .field("seed", &self.seed)
            .field("report", &self.report)
            .finish_non_exhaustive()
    }
}

impl<R: Rng + SeedableRng + Send + Sync + 'static> Replayer<R> {
    /// Un moteur pour le show chargé (le même que pendant l'enregistrement), ses titres et sa graine.
    #[must_use]
    pub fn new(show: LoadedShow, titles: DropTitles, seed: u64) -> Self {
        Self {
            show,
            titles,
            seed,
            gate: Arc::new(FlashGate::new()),
            current: None,
            report: ReplayReport::default(),
        }
    }

    /// Le chef du spectacle du segment en cours (`None` hors segment rejouable).
    #[must_use]
    pub fn director(&self) -> Option<&ShowDirector<R>> {
        self.current.as_ref().and_then(|c| c.director.as_ref())
    }

    /// Le chef du spectacle du segment en cours, en écriture (mode rendu : scellement).
    pub fn director_mut(&mut self) -> Option<&mut ShowDirector<R>> {
        self.current.as_mut().and_then(|c| c.director.as_mut())
    }

    /// Les faits publiés par la dernière image rejouée.
    #[must_use]
    pub fn last_events(&self) -> &[ShowEvent] {
        self.current.as_ref().map_or(&[], |c| &c.events)
    }

    /// Le segment en cours a-t-il déjà divergé (ou n'est-il pas rejouable) ?
    #[must_use]
    pub fn halted(&self) -> bool {
        self.current.as_ref().is_none_or(|c| c.done)
    }

    /// Avance d'un élément de l'enregistrement.
    pub fn feed(&mut self, item: &Item) {
        match item {
            Item::Record(Record::Segment(start)) => self.start(start.clone()),
            Item::Record(Record::Frame(frame)) => self.frame(frame),
            Item::Record(Record::End { .. }) => {
                self.close();
                self.report.complete = true;
            }
            Item::Gap(gap) => {
                if let Some(running) = &mut self.current {
                    running.report.gap = Some(gap.clone());
                }
                self.start(SegmentStart::AfterGap);
            }
        }
    }

    /// Termine et rend le rapport.
    #[must_use]
    pub fn finish(mut self) -> ReplayReport {
        self.close();
        self.report
    }

    fn close(&mut self) {
        if let Some(running) = self.current.take() {
            self.report.segments.push(running.report);
        }
    }

    fn start(&mut self, start: SegmentStart) {
        self.close();
        let director = open_director(&self.show, &self.titles, self.seed, &start);
        let (director, outcome, done) = match director {
            Ok(mut d) => {
                d.link_flashes(&self.gate);
                (Some(d), Outcome::Identical, false)
            }
            Err(reason) => (None, Outcome::NotReplayable(reason), true),
        };
        self.current = Some(Running {
            director,
            report: SegmentReport {
                start,
                frames: 0,
                replayed: 0,
                span_s: (f64::NAN, f64::NAN),
                gap: None,
                outcome,
            },
            events: Vec::with_capacity(64),
            done,
        });
    }

    fn frame(&mut self, frame: &FrameRecord) {
        let global = self.report.frames;
        self.report.frames += 1;
        if self.current.is_none() {
            // Images sans début de segment (fichier commencé au milieu) : rien pour les rejouer.
            self.start(SegmentStart::AfterGap);
        }
        let Some(running) = &mut self.current else { return };
        let index = running.report.frames;
        running.report.frames += 1;
        if running.report.span_s.0.is_nan() {
            running.report.span_s.0 = frame.now;
        }
        running.report.span_s.1 = frame.now;
        if running.done {
            return;
        }
        let Some(director) = &mut running.director else { return };
        running.report.replayed += 1;
        if let Err(mismatch) = step_frame(director, &self.gate, frame, &mut running.events) {
            running.report.outcome = match mismatch {
                Mismatch::Lost => Outcome::NotReplayable(format!(
                    "image {index} : gestes du monde perdus à l'enregistrement (bande pleine)"
                )),
                Mismatch::Diverged { fields, detail } => Outcome::Diverged(Divergence {
                    frame: index,
                    global_frame: global,
                    now: frame.now,
                    fields,
                    detail,
                }),
            };
            running.done = true;
        }
    }
}

/// Le chef du spectacle neuf d'un segment, construit comme pendant le show.
///
/// # Errors
///
/// La raison pour laquelle le segment n'est pas rejouable : segment après un trou ou un rechargement des looks, ou chef
/// impossible à ouvrir (show différent).
pub fn open_director<R: Rng + SeedableRng + Send + Sync + 'static>(
    show: &LoadedShow,
    titles: &DropTitles,
    seed: u64,
    start: &SegmentStart,
) -> Result<ShowDirector<R>, String> {
    match start {
        SegmentStart::Open { slot } => {
            ShowDirector::new_at(show, titles.clone(), seed, usize::from(*slot)).map_err(|e| e.to_string())
        }
        SegmentStart::Resume(save) => ShowDirector::resume_from(show, titles.clone(), save).map_err(|e| e.to_string()),
        SegmentStart::Reloaded => {
            Err("looks rechargés à chaud par l'éditeur : le show joué n'est plus celui du fichier".to_owned())
        }
        SegmentStart::AfterGap => Err("trou dans l'enregistrement : état de départ inconnu".to_owned()),
    }
}

/// Pourquoi une image rejouée ne correspond pas.
#[derive(Debug, Clone, PartialEq)]
pub enum Mismatch {
    /// L'image a perdu des gestes du monde à l'enregistrement : pas rejouable exactement.
    Lost,
    /// L'état ou la réponse du guichet diffère.
    Diverged {
        /// Groupes qui diffèrent.
        fields: Vec<&'static str>,
        /// En clair.
        detail: String,
    },
}

/// Rejoue une image sur `director` (relié à `gate`) : gestes du monde, guichet, entrées, puis comparaison de
/// l'empreinte. Les faits de l'image sont laissés dans `events`.
///
/// # Errors
///
/// [`Mismatch`] au premier écart (l'image est tout de même jouée, sauf geste du monde impossible).
pub fn step_frame<R: Rng>(
    director: &mut ShowDirector<R>,
    gate: &FlashGate,
    frame: &FrameRecord,
    events: &mut Vec<ShowEvent>,
) -> Result<(), Mismatch> {
    if frame.lost {
        return Err(Mismatch::Lost);
    }
    if let Err(mismatch) = director.apply_external(&frame.ops, &frame.marks) {
        return Err(Mismatch::Diverged {
            fields: vec!["orders"],
            detail: format!("geste du monde enregistré impossible à rejouer : {:?}", mismatch.0),
        });
    }
    gate.set_open(frame.gate == Some(true));
    let audio = frame.audio.apply_to(&AudioFeatures::NEUTRAL);
    let input = ShowInput {
        dt: frame.dt,
        now: frame.now,
        local_time_s: frame.local_time_s(),
        audio: &audio,
        real_drop: frame.real_drop,
        actions: &frame.actions,
    };
    director.update(&input);
    events.clear();
    events.extend(director.drain_events());
    let got = Fingerprint::of(director.state(), events);
    let gate_answer = director.density_gate();
    if got == frame.fingerprint && gate_answer == frame.gate {
        return Ok(());
    }
    let mut fields: Vec<&'static str> = got.differing(&frame.fingerprint).collect();
    let mut detail = String::new();
    for name in &fields {
        if let Some(text) = describe(director.state(), events, name) {
            let _ = writeln!(detail, "{name} — rejeu : {text}");
        }
    }
    if gate_answer != frame.gate {
        fields.push("density_gate (guichet de flashs)");
        let _ = writeln!(
            detail,
            "guichet de flashs du creux : enregistré {:?}, rejeu {gate_answer:?}",
            frame.gate
        );
    }
    if detail.is_empty() {
        detail.push_str("empreinte totale différente, groupe indéterminé");
    }
    Err(Mismatch::Diverged { fields, detail })
}

/// Rejoue tout un enregistrement (mode logique).
#[must_use]
pub fn replay<R: Rng + SeedableRng + Send + Sync + 'static>(
    recording: &Recording,
    show: LoadedShow,
    titles: DropTitles,
) -> ReplayReport {
    let mut replayer = Replayer::<R>::new(show, titles, recording.header.seed);
    for item in recording.items() {
        replayer.feed(&item);
    }
    replayer.finish()
}

//! Rejeu rendu : l'application entière tourne (monde, caméra, post-process), mais le chef du spectacle reçoit les
//! entrées **enregistrées** au lieu des contrôles et de l'analyse, une image enregistrée par image affichée.
//!
//! ```text
//! inputs.cfrec ─▶ ReplayDrive (CfSet::Show, à la place des entrées de run_show)
//!                   Segment ─▶ chef neuf (même show, titres, graine)        Trou ─▶ segment non rejouable
//!                   Image   ─▶ step_frame (gestes du monde enregistrés, guichet, entrées) ─▶ empreinte comparée
//!                           ─▶ chef **scellé** avec la bande de l'image suivante : le monde voit les mêmes ordres,
//!                              mais ses gestes ne changent plus l'état (c'est la bande qui le fait)
//! Last           fin de l'enregistrement ─▶ verdict au journal, AppExit (0 identique, 1 écart)
//! ```
//!
//! Le monde, la caméra et l'image ne sont pas déterministes (temps réel de Bevy, GPU) : seul le chef est comparé. Le
//! mode logique (`cf_show::replay::replay`, sans fenêtre) donne le même verdict en quelques secondes.

use std::iter::Peekable;
use std::sync::Arc;
use std::vec::IntoIter;

use bevy::prelude::*;
use cf_debuglog::Level;
use cf_show::director::ShowState;
use cf_show::limiter::FlashGate;
use cf_show::replay::{Divergence, Gap, Item, Mismatch, Record, Recording, open_director, step_frame};
use rand_pcg::Pcg32;
use serde_json::json;

use super::ShowRuntime;
use crate::debuglog::DebugLog;

/// Le rejeu rendu en cours.
#[derive(Resource)]
pub struct ReplayDrive {
    items: Peekable<IntoIter<Item>>,
    gate: Arc<FlashGate>,
    /// Le segment en cours se rejoue (faux : avant le premier segment, après un trou ou un rechargement, après écart).
    playing: bool,
    /// Images enregistrées vues.
    pub frames: u64,
    /// Images rejouées sur le chef.
    pub replayed: u64,
    /// Premier écart.
    pub divergence: Option<Divergence>,
    /// Segments non rejouables (raisons).
    pub skipped: Vec<String>,
    /// L'enregistrement est épuisé.
    pub finished: bool,
    reported: bool,
}

impl std::fmt::Debug for ReplayDrive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplayDrive")
            .field("frames", &self.frames)
            .field("replayed", &self.replayed)
            .field("divergence", &self.divergence)
            .finish_non_exhaustive()
    }
}

impl ReplayDrive {
    /// Le rejeu d'un enregistrement relu.
    #[must_use]
    pub fn new(recording: &Recording) -> Self {
        Self {
            items: recording.items().collect::<Vec<_>>().into_iter().peekable(),
            gate: Arc::new(FlashGate::new()),
            playing: false,
            frames: 0,
            replayed: 0,
            divergence: None,
            skipped: Vec::new(),
            finished: false,
            reported: false,
        }
    }

    /// Une image : avance jusqu'à la prochaine image enregistrée et la rejoue sur le chef de `runtime`.
    pub(crate) fn frame(&mut self, runtime: &mut ShowRuntime, current: &mut ShowState) {
        runtime.events.clear();
        while let Some(item) = self.items.next() {
            match item {
                Item::Record(Record::Segment(start)) => {
                    let (titles, seed) = runtime.titles_and_seed();
                    match open_director::<Pcg32>(runtime.loaded_show(), titles, seed, &start) {
                        Ok(mut director) => {
                            director.link_flashes(&self.gate);
                            runtime.director = director;
                            runtime.guard.reset();
                            self.playing = true;
                        }
                        Err(reason) => {
                            self.skipped.push(reason);
                            self.playing = false;
                        }
                    }
                }
                Item::Gap(gap) => {
                    let reason = match gap {
                        Gap::Skipped { blocks } => format!("{blocks} bloc(s) sauté(s) à l'enregistrement"),
                        Gap::Corrupt => "bloc corrompu".to_owned(),
                        Gap::Truncated => "fin tronquée".to_owned(),
                    };
                    self.skipped.push(reason);
                    self.playing = false;
                }
                Item::Record(Record::End { .. }) => {}
                Item::Record(Record::Frame(frame)) => {
                    let index = self.frames;
                    self.frames += 1;
                    if !self.playing {
                        return;
                    }
                    self.replayed += 1;
                    let director = &mut runtime.director;
                    if let Err(mismatch) = step_frame(director, &self.gate, &frame, &mut runtime.events) {
                        self.playing = false;
                        match mismatch {
                            Mismatch::Lost => self.skipped.push(format!("image {index} : gestes du monde perdus")),
                            Mismatch::Diverged { fields, detail } => {
                                self.divergence.get_or_insert(Divergence {
                                    frame: index,
                                    global_frame: index,
                                    now: frame.now,
                                    fields,
                                    detail,
                                });
                            }
                        }
                    }
                    // Le monde de cette image répond d'après la bande de l'image suivante.
                    let next = match self.items.peek() {
                        Some(Item::Record(Record::Frame(next))) => &next.ops[..],
                        _ => &[],
                    };
                    director.seal(Some(next));
                    current.clone_from(director.state());
                    return;
                }
            }
        }
        self.finished = true;
    }

    /// Vrai si aucun écart n'a été trouvé.
    #[must_use]
    pub fn identical(&self) -> bool {
        self.divergence.is_none()
    }
}

/// Rejoue l'enregistrement dans l'application. À ajouter après `ShowPlugin`.
#[derive(Debug)]
pub struct ReplayDrivePlugin {
    /// L'enregistrement relu.
    pub recording: Recording,
}

impl Plugin for ReplayDrivePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<ShowRuntime>() {
            tracing::error!("rejeu rendu : aucun show chargé");
            return;
        }
        app.insert_resource(ReplayDrive::new(&self.recording))
            .add_systems(Last, conclude);
    }
}

/// Fin de l'enregistrement : verdict au journal et à la console, puis sortie (code 1 sur un écart).
fn conclude(mut drive: ResMut<ReplayDrive>, log: Option<Res<DebugLog>>, mut exits: MessageWriter<AppExit>) {
    if !drive.finished || drive.reported {
        return;
    }
    drive.reported = true;
    let data = json!({
        "frames": drive.frames,
        "replayed": drive.replayed,
        "identical": drive.identical(),
        "skipped": drive.skipped,
        "divergence": drive.divergence.as_ref().map(|d| json!({
            "frame": d.frame, "now_s": d.now, "fields": d.fields, "detail": d.detail,
        })),
    });
    match &drive.divergence {
        None => tracing::info!(
            frames = drive.frames,
            replayed = drive.replayed,
            "rejeu rendu : trace identique"
        ),
        Some(d) => tracing::error!(frame = d.frame, now_s = d.now, fields = ?d.fields, detail = %d.detail,
            "rejeu rendu : premier écart"),
    }
    if let Some(log) = log {
        let level = if drive.identical() { Level::Info } else { Level::Error };
        log.0
            .point(level, "replay.result", Some("inputs.cfrec"), Some("rejeu rendu"), data);
    }
    exits.write(if drive.identical() {
        AppExit::Success
    } else {
        AppExit::from_code(1)
    });
}

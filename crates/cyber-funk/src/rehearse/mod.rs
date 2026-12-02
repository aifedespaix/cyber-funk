//! Mode `--rehearse <dossier>` : la répétition filmée. L'application joue seule la vraie séquence à pas de temps fixe,
//! écrit une capture du projecteur à intervalle régulier dans le dossier, puis se ferme d'elle-même (code 0 ; 3 si une
//! étape reste bloquée). Avec la fenêtre opérateur (séquenceur installé) : attente, `Démarrer`, ouverture, show,
//! `Arrêter`, clôture, retour à l'attente. Sans (`--no-operator`) : départ direct, le show joue d'emblée, puis
//! fermeture. Le déroulé est une machine à états pure, testée sans GPU (`script.rs`).
//!
//! C'est l'outil pour juger l'ouverture et la fin à l'image (mise en scène, raccords de caméra) sur une machine sans
//! écran : sous `Xvfb` et rendu logiciel la cadence réelle est de quelques images par seconde, d'où le pas fixe, qui
//! donne la même séquence quelle que soit la vitesse de la machine.
//!
//! Réglages par variables d'environnement (outil de développement, pas une interface d'opérateur) :
//! `CF_REHEARSE_RUN_S` (secondes de show entre la fin du démarrage et `Arrêter` ou la fermeture, 12 par défaut),
//! `CF_REHEARSE_EVERY_S` (période des captures, 0,5 s), `CF_REHEARSE_STEP_S` (pas de temps d'une image, 0,05 s).
//!
//! Calibration du contenu sous le verrou final : `luma.csv` dans le dossier reçoit chaque grille 16 × 9 mesurée
//! (`L,image,t,` puis 144 luminances) et, par image, l'accent du kick (`K,image,t,impulsion,accent lumineux,kick,drop`),
//! de quoi relier ce qui pulse à l'écran au kick qui l'a causé (`tools/flashcal/analyze.py`). La musique y avance au pas
//! de l'image (sortie audio cadencée, voir `audio_setup::audio_config`).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use cf_render::postfx::FinalLock;
use cf_runtime::audio::FilteredSignals;
use cf_runtime::{AppState, CurrentShowFx, RunOrder, RunPhase, RunSequenced};

mod script;

use script::{Command, Exit, Script, Step};

/// Code de sortie d'une répétition dont une étape n'a jamais avancé (séquence bloquée).
const EXIT_STUCK: u8 = 3;
/// Images d'attente au plus, à la fermeture, pour recevoir la dernière capture (sa lecture GPU a quelques images de
/// retard).
const MAX_EXIT_WAIT_FRAMES: u32 = 30;

/// Branche la répétition filmée.
#[derive(Debug, Clone)]
pub struct RehearsePlugin {
    /// Dossier où écrire les captures.
    pub dir: PathBuf,
}

fn env_f32(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(default)
}

impl Plugin for RehearsePlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = std::fs::create_dir_all(&self.dir) {
            tracing::error!(%error, dir = %self.dir.display(), "répétition filmée désactivée");
            return;
        }
        let step_s = env_f32("CF_REHEARSE_STEP_S", 0.05);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(step_s)))
            .insert_resource(Rehearsal {
                dir: self.dir.clone(),
                every_s: env_f32("CF_REHEARSE_EVERY_S", 0.5),
                script: Script::new(env_f32("CF_REHEARSE_RUN_S", 12.0)),
                clock_s: 0.0,
                next_shot_s: 0.0,
                shots: 0,
                pending_exit: None,
            })
            .add_systems(Update, rehearse.run_if(in_state(AppState::Ready)));
        match File::create(self.dir.join("luma.csv")) {
            Ok(file) => {
                app.insert_resource(LumaDump(BufWriter::new(file)))
                    .add_systems(Last, dump_luma);
            }
            Err(error) => tracing::warn!(%error, "répétition : luma.csv impossible, pas de vidage des mesures"),
        }
    }
}

/// Le fichier des mesures de la répétition.
#[derive(Resource, Debug)]
struct LumaDump(BufWriter<File>);

/// Écrit les grilles mesurées relevées à cette image et l'accent du kick (outil de calibration, hors show).
fn dump_luma(
    mut dump: ResMut<LumaDump>,
    lock: Option<Res<FinalLock>>,
    signals: Option<Res<FilteredSignals>>,
    show: Option<Res<CurrentShowFx>>,
    time: Res<Time<Real>>,
) {
    let Some(lock) = lock else { return };
    let out = &mut dump.0;
    let mut result = Ok(());
    for frame in lock.observed() {
        result = result.and_then(|()| write!(out, "L,{},{:.3}", frame.frame, frame.t));
        for l in &frame.luma {
            result = result.and_then(|()| write!(out, ",{l:.4}"));
        }
        result = result.and_then(|()| writeln!(out));
    }
    let (pulse, glow, kick) = signals
        .as_deref()
        .map_or((0.0, 0.0, false), |s| (s.kick_pulse(), s.kick_glow(), s.kick_now));
    let drop = show.is_some_and(|s| s.0.drop.is_some());
    result = result.and_then(|()| {
        writeln!(
            out,
            "K,{},{:.3},{pulse:.4},{glow:.4},{},{}",
            lock.frame(),
            time.elapsed_secs_f64(),
            u8::from(kick),
            u8::from(drop)
        )
    });
    if let Err(error) = result {
        tracing::warn!(%error, "répétition : écriture de luma.csv impossible");
    }
}

#[derive(Resource, Debug)]
struct Rehearsal {
    dir: PathBuf,
    every_s: f32,
    script: Script,
    clock_s: f32,
    next_shot_s: f32,
    shots: u32,
    /// Fermeture demandée, différée tant qu'une capture est en vol (sa lecture GPU prend quelques images), et le nombre
    /// d'images attendues.
    pending_exit: Option<(AppExit, u32)>,
}

/// Déroule la répétition : suit la phase publiée par le monde, envoie les ordres, écrit les captures, ferme
/// l'application à la fin (toujours par `AppExit` : l'enregistrement des entrées et le bilan du verrou se ferment en
/// `Last` de la même image), une fois la dernière capture reçue (au plus [`MAX_EXIT_WAIT_FRAMES`] images d'attente).
#[allow(clippy::too_many_arguments)] // Paramètres de système Bevy : chacun est une ressource distincte.
fn rehearse(
    time: Res<Time>,
    phase: Res<RunPhase>,
    sequenced: Option<Res<RunSequenced>>,
    mut state: ResMut<Rehearsal>,
    mut orders: MessageWriter<RunOrder>,
    mut exit: MessageWriter<AppExit>,
    mut commands: Commands,
    in_flight: Query<(), With<Screenshot>>,
) {
    let dt = time.delta_secs();
    state.clock_s += dt;
    let before = state.script.step();
    match state.script.update(dt, phase.phase, sequenced.is_some()) {
        Some(Command::Start) => {
            orders.write(RunOrder::Start);
        }
        Some(Command::Stop) => {
            orders.write(RunOrder::Stop);
        }
        Some(Command::Exit(Exit::Done)) => {
            tracing::info!(
                shots = state.shots,
                direct = state.script.direct(),
                "répétition filmée terminée"
            );
            state.pending_exit = Some((AppExit::Success, 0));
        }
        Some(Command::Exit(Exit::Stuck(step))) => {
            tracing::error!(?step, phase = ?phase.phase, "répétition filmée bloquée : fermeture en erreur");
            state.pending_exit = Some((AppExit::from_code(EXIT_STUCK), 0));
        }
        None => {}
    }
    if state.script.step() != before && before == Step::Boot {
        tracing::info!(
            direct = state.script.direct(),
            "répétition filmée : départ {}",
            if state.script.direct() {
                "direct"
            } else {
                "depuis l'attente"
            }
        );
    }
    // Une capture encore en vol à la sortie serait perdue (« closed channel » au journal) : on attend qu'elle arrive.
    let release = state.pending_exit.as_mut().and_then(|(code, waited)| {
        *waited += 1;
        (in_flight.is_empty() || *waited > MAX_EXIT_WAIT_FRAMES).then(|| code.clone())
    });
    if let Some(code) = release {
        exit.write(code);
        state.pending_exit = None;
    }
    // Pas de nouvelle capture une fois la répétition finie.
    if state.script.step() != Step::Done && state.clock_s >= state.next_shot_s {
        state.next_shot_s += state.every_s;
        let path = state.dir.join(format!(
            "{:04}-{}-{:05.1}.png",
            state.shots,
            state.script.step().label(),
            state.script.in_step_s()
        ));
        state.shots += 1;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
}

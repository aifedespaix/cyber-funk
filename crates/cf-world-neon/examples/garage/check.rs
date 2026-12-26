//! Le mode `CF_CHECK=1` du garage : des scènes réglées par les mêmes boutons que les touches, une capture et un relevé
//! ([`Facts`]) par scène, puis les verdicts ([`crate::verdicts`]).
//!
//! L'horloge avance de [`STEP_S`] par image, quelle que soit la vitesse de la machine : le rendu logiciel est lent,
//! mais la scène, elle, se joue à son allure. Le temps réel ne compte que pour laisser les pipelines se compiler.

use std::collections::HashMap;
use std::time::Instant;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use cf_runtime::ManualDrive;
use cf_world_neon::car::CarVariant;

use crate::bench::{Bench, Decor, toggle_flight};
use crate::camera::{Rig, view};
use crate::facts::{Facts, Probe};
use crate::shots::Shot;
use crate::verdicts::evaluate;

/// Taille de la fenêtre et des captures.
pub(crate) const SIZE: (u32, u32) = (960, 540);
/// Pas de l'horloge, s.
pub(crate) const STEP_S: f32 = 1.0 / 30.0;
/// Temps réel laissé aux pipelines : au démarrage, puis à chaque scène.
const WARMUP_S: f64 = 20.0;
const SCENE_REAL_S: f64 = 1.5;
/// Images laissées à une scène avant de guetter sa condition. La moitié suffit à l'éclat du dernier kick pour s'éteindre ;
/// l'autre moitié contient au moins un temps à 128 BPM (14 images).
const SETTLE_FRAMES: u32 = 36;
/// Images au bout desquelles une condition jamais atteinte est un échec (60 s de scène).
const TIMEOUT_FRAMES: u32 = 1800;

/// Ce qu'on attend avant de capturer.
type Ready = fn(&Facts) -> bool;

/// Une scène : son nom (celui de la capture), sa vue, ses boutons, et ce qu'on y attend.
struct Scene {
    name: &'static str,
    view: usize,
    set: fn(&mut Bench),
    /// La scène décolle (ou se pose) en commençant.
    flight: bool,
    ready: Ready,
}

const fn scene(name: &'static str, view: usize, set: fn(&mut Bench), ready: Ready) -> Scene {
    Scene {
        name,
        view,
        set,
        flight: false,
        ready,
    }
}

const fn flight(name: &'static str, view: usize, set: fn(&mut Bench), ready: Ready) -> Scene {
    Scene {
        name,
        view,
        set,
        flight: true,
        ready,
    }
}

const ANY: Ready = |_| true;

/// Les scènes. Chacune part des boutons de départ (sans kick, ni aide), que `set` modifie.
const SCENES: [Scene; 25] = [
    scene("01-avant", view::FRONT, |_| (), ANY),
    scene("02-arriere", view::REAR, |_| (), ANY),
    scene("03-profil", view::SIDE, |_| (), ANY),
    scene("04-avant-sans-lampe", view::FRONT, |b| b.lamp = false, ANY),
    scene("05-au-volant", view::DRIVER, |_| (), ANY),
    scene(
        "06-au-volant-a-droite",
        view::DRIVER,
        |b| b.steer = 1.0,
        |f| f.wheel_rad < -1.5,
    ),
    scene("07-passager", view::PASSENGER, |_| (), |f| f.wheel_rad.abs() < 0.05),
    scene(
        "08-passager-sans-conducteur",
        view::PASSENGER,
        |b| b.driver = false,
        |f| !f.driver_shown,
    ),
    scene("09-mains-au-volant", view::HANDS, |_| (), |f| f.hand_on_lever < 0.01),
    // Freiner jusqu'au pas fait rétrograder : on attend la main sur le levier.
    scene(
        "10-main-au-levier",
        view::HANDS,
        |b| b.speed = 1,
        |f| f.hand_on_lever > 0.99,
    ),
    scene(
        "11-arret",
        view::REAR,
        |b| b.speed = 0,
        |f| f.speed_mps < 0.5 && f.brake < 0.05,
    ),
    scene("12-frein", view::REAR, |b| b.brake = true, |f| f.brake > 0.99),
    scene("13-clignotant", view::REAR, |b| b.steer = 1.0, |f| f.blink > 0.8),
    scene("14-kick", view::REAR, |b| b.kick = true, |f| f.pulse > 0.8),
    scene(
        "15-flashs-coupes",
        view::REAR,
        |b| {
            b.kick = true;
            b.flashes = false;
        },
        ANY,
    ),
    scene("16-palette-or", view::FRONT, |b| b.theme = 4, |f| !f.fading),
    flight("17-vol", view::FRONT, |_| (), |f| f.hover > 0.99 && f.altitude_m > 2.0),
    flight(
        "18-vol-pose",
        view::FRONT,
        |_| (),
        |f| f.hover < 0.01 && f.altitude_m < 0.01,
    ),
    scene("19-pluie-au-volant", view::DRIVER, |b| b.rain = true, |f| f.rain > 0.95),
    scene("20-pluie-avant", view::FRONT, |b| b.rain = true, |f| f.wet > 0.95),
    scene(
        "21-route",
        view::REAR,
        |b| b.decor = Decor::Road,
        |f| f.rain < 0.01 && f.wet < 0.05,
    ),
    scene("22-ville", view::CHASE, |b| b.decor = Decor::City, ANY),
    scene("23-ville-au-volant", view::DRIVER, |b| b.decor = Decor::City, ANY),
    scene(
        "24-cybercar",
        view::FRONT,
        |b| b.variant = CarVariant::Cyber,
        |f| f.variant == CarVariant::Cyber,
    ),
    scene(
        "25-aide",
        view::FRONT,
        |b| {
            b.help = true;
            b.kick = true;
        },
        |f| f.variant == CarVariant::Dirty,
    ),
];

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Enter,
    Settle(u32),
    Await,
}

/// Une scène jouée : son image, ce que faisait la voiture, et si la condition est venue à temps.
pub(crate) struct Taken {
    pub(crate) facts: Facts,
    /// Plus haut niveau accordé au kick pendant la scène, une fois éteint celui de la scène d'avant.
    pub(crate) peak_pulse: f32,
    pub(crate) in_time: bool,
    pub(crate) shot: Option<Shot>,
}

/// L'avancement de la vérification.
#[derive(Resource, Default)]
pub(crate) struct Check {
    start: Option<Instant>,
    entered: Option<Instant>,
    index: usize,
    stage: Stage,
    peak_pulse: f32,
    pub(crate) taken: HashMap<&'static str, Taken>,
}

/// Les scènes demandées par `CF_SCENES` (morceaux de noms séparés par des virgules), toutes par défaut.
fn wanted(name: &str) -> bool {
    std::env::var("CF_SCENES").map_or(true, |list| list.split(',').any(|part| name.contains(part.trim())))
}

/// `CfSet::Input` : la machine à états de la vérification.
pub(crate) fn run_check(
    mut commands: Commands,
    mut check: ResMut<Check>,
    mut bench: ResMut<Bench>,
    mut rig: ResMut<Rig>,
    mut manual: ResMut<ManualDrive>,
    probe: Probe,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(facts) = probe.read().filter(|f| f.both_ready) else {
        // Les modèles se décodent : ce temps ne compte pas.
        check.start = None;
        return;
    };
    let start = *check.start.get_or_insert_with(Instant::now);
    if start.elapsed().as_secs_f64() < WARMUP_S {
        return;
    }
    let Some(scene) = SCENES.get(check.index) else {
        exit.write(evaluate(&check));
        return;
    };
    match check.stage {
        Stage::Enter if !wanted(scene.name) => check.index += 1,
        Stage::Enter => {
            let mut next = Bench {
                kick: false,
                help: false,
                ..Bench::default()
            };
            (scene.set)(&mut next);
            *bench = next;
            rig.select(scene.view);
            if scene.flight {
                toggle_flight(&mut manual);
            }
            check.entered = Some(Instant::now());
            check.peak_pulse = 0.0;
            check.stage = Stage::Settle(0);
        }
        Stage::Settle(frames) => {
            if frames >= SETTLE_FRAMES / 2 {
                check.peak_pulse = check.peak_pulse.max(facts.pulse);
            }
            let settled =
                frames >= SETTLE_FRAMES && check.entered.is_some_and(|t| t.elapsed().as_secs_f64() >= SCENE_REAL_S);
            let in_time = (scene.ready)(&facts);
            if (settled && in_time) || frames >= TIMEOUT_FRAMES {
                info!("scène {} : {facts:?}", scene.name);
                let peak_pulse = check.peak_pulse;
                check.taken.insert(
                    scene.name,
                    Taken {
                        facts,
                        peak_pulse,
                        in_time,
                        shot: None,
                    },
                );
                capture(&mut commands, scene.name);
                check.stage = Stage::Await;
            } else {
                check.stage = Stage::Settle(frames + 1);
            }
        }
        Stage::Await => {}
    }
}

/// Capture la fenêtre, garde l'image pour les verdicts et l'écrit dans `CF_SNAPSHOT_DIR` si demandé.
fn capture(commands: &mut Commands, name: &'static str) {
    let mut shot = commands.spawn(Screenshot::primary_window());
    shot.observe(move |captured: On<ScreenshotCaptured>, mut check: ResMut<Check>| {
        if let Ok(image) = captured.image.clone().try_into_dynamic() {
            let rgba = image.to_rgba8();
            if let Some(taken) = check.taken.get_mut(name) {
                taken.shot = Some(Shot {
                    width: rgba.width(),
                    rgba: rgba.into_raw(),
                });
            }
        }
        check.index += 1;
        check.stage = Stage::Enter;
    });
    if let Some(dir) = std::env::var_os("CF_SNAPSHOT_DIR") {
        let dir = std::path::PathBuf::from(dir);
        if let Err(error) = std::fs::create_dir_all(&dir) {
            warn!(%error, "dossier des captures impossible à créer");
        }
        shot.observe(save_to_disk(dir.join(format!("{name}.png"))));
    }
}

//! Les systèmes de la voiture : création à l'arrivée du modèle, mouvement de la caisse et des roues, lumière.

use bevy::asset::{Assets, Handle};
use bevy::color::{LinearRgba, Mix};
use bevy::light::{PointLight, SpotLight};
use bevy::math::{DVec3, Quat, Vec3, Vec4};
use bevy::pbr::StandardMaterial;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use cf_render::warmup::StepId;
use cf_render::{AbsolutePosition, LoadTracker, SceneColor, ScenePalette};
use cf_runtime::CurrentShowFx;
use cf_runtime::audio::FilteredSignals;

use super::effects;
use super::glb::CarModelError;
use super::glow::{
    CarPalette, HEADLIGHT_LEVEL, HIGH_BEAMS_LEVEL, HIGH_BEAMS_RATIO, LightInputs, LightLevels, NEON_INTENSITY, Tinted,
};
use super::materials::{CarLightMaterial, CarPaintMaterial};
use super::model::{CarModelAsset, NEON_GRAD_COUNT, Side};
use super::motion::{MotionInput, MotionPose};
use super::paint::paint_scales;
use super::rig::{Car, CarRig, CarState, Emissive, Look};

/// Butée du volant, rad : 100° de chaque côté.
const WHEEL_LOCK_RAD: f32 = 1.75;
use super::settings::{CRUISE_SPEED_MPS, CarControls, CarSettings, CarVariant, ModelQuality};
use super::spawn::{CarAssets, spawn_car};
use super::switch::{ActiveCar, CarModels};
use crate::RoadLook;
use crate::chase::Runner;

/// Où lire les deux modèles : posé par le plugin. Celui de la voiture de départ est décodé d'abord, l'autre juste
/// derrière : les deux sont prêts à l'ouverture (règle 8), le changement de voiture ne charge rien.
#[derive(Resource, Debug, Clone)]
pub(super) struct CarModelSource {
    pub(super) active: (CarVariant, std::path::PathBuf),
    pub(super) standby: (CarVariant, std::path::PathBuf),
}

/// Le décodage en cours, dans une tâche de fond : retiré quand la voiture est construite (ou que le modèle est refusé).
#[derive(Resource)]
pub(super) struct CarModelTask {
    task: Task<Result<CarModelAsset, CarModelError>>,
    /// Étape du carnet de chargement (J4-07) : close quand la voiture est posée, ou en échec si le modèle est refusé.
    step: Option<StepId>,
}

/// Le décodage de l'autre voiture, en tâche de fond lui aussi.
#[derive(Resource)]
pub(super) struct CarStandbyTask {
    variant: CarVariant,
    task: Task<Result<CarModelAsset, CarModelError>>,
    step: Option<StepId>,
}

fn decode_in_background(path: std::path::PathBuf) -> Task<Result<CarModelAsset, CarModelError>> {
    AsyncComputeTaskPool::get().spawn(async move {
        let bytes = std::fs::read(&path).map_err(|source| CarModelError::Read {
            path: path.display().to_string(),
            source,
        })?;
        CarModelAsset::from_glb(&bytes)
    })
}

/// `Startup` : lance la lecture et le décodage des deux modèles (hors du fil principal).
pub(super) fn load_model(mut commands: Commands, source: Res<CarModelSource>, tracker: Option<ResMut<LoadTracker>>) {
    let mut tracker = tracker;
    let task = decode_in_background(source.active.1.clone());
    let step = tracker.as_mut().map(|tracker| tracker.register("Voiture (modèle GLB)"));
    commands.insert_resource(CarModelTask { task, step });
    let standby = decode_in_background(source.standby.1.clone());
    let standby_step = tracker
        .as_mut()
        .map(|tracker| tracker.register("Voiture (seconde voiture)"));
    commands.insert_resource(CarStandbyTask {
        variant: source.standby.0,
        task: standby,
        step: standby_step,
    });
}

/// `CfSet::Simulate` : quand la seconde voiture est décodée, la range à côté de la première. Un modèle refusé ne gêne
/// pas l'autre : on le dit au carnet de chargement et le choix de cette voiture reste sans effet.
pub(super) fn receive_standby(
    mut commands: Commands,
    task: Option<ResMut<CarStandbyTask>>,
    mut models: ResMut<CarModels>,
    tracker: Option<ResMut<LoadTracker>>,
) {
    let Some(mut task) = task else { return };
    let Some(result) = future::block_on(future::poll_once(&mut task.task)) else {
        return;
    };
    let (variant, step) = (task.variant, task.step);
    commands.remove_resource::<CarStandbyTask>();
    let mut tracker = tracker;
    match result {
        Ok(model) => {
            models.store(variant, model);
            if let (Some(step), Some(tracker)) = (step, tracker.as_mut()) {
                tracker.finish(step);
            }
        }
        Err(error) => {
            if let (Some(step), Some(tracker)) = (step, tracker.as_mut()) {
                tracker.fail(step, format!("voiture ({}) : {error}", variant.label()));
            }
            tracing::error!(%error, voiture = variant.label(), "voiture : seconde voiture illisible, elle ne sera pas proposée");
        }
    }
}

fn color(c: cf_render::palette::LinearRgb) -> LinearRgba {
    LinearRgba::rgb(c.r, c.g, c.b)
}

/// Les couleurs de la scène que lit la voiture.
pub(super) fn car_palette(scene: &ScenePalette) -> CarPalette {
    CarPalette {
        violet: color(scene.get(SceneColor::Violet)),
        rose: color(scene.get(SceneColor::Rose)),
        ice: color(scene.get(SceneColor::Ice)),
        alarm: color(scene.get(SceneColor::Alarm)),
        amber: color(scene.get(SceneColor::Amber)),
    }
}

/// `CfSet::Simulate` : quand le modèle est décodé, pose la voiture sur le point suivi provisoire (`Runner`) ou sur
/// l'entité `Car` que le pilote a créée, et lance la traînée et la fumée.
///
/// La voiture ne crée jamais sa propre racine : un seul `StreamFocus` doit exister, c'est au pilote (ou au point suivi
/// provisoire) de le porter.
#[allow(clippy::too_many_arguments)] // Les paramètres d'un système Bevy : ressources, requêtes et collections d'assets.
pub(super) fn build_car(
    mut commands: Commands,
    task: Option<ResMut<CarModelTask>>,
    mut assets: CarAssets,
    scene: Res<ScenePalette>,
    targets: Query<Entity, (With<Car>, Without<CarRig>)>,
    runner: Query<Entity, (With<Runner>, Without<Car>)>,
    mut positions: Query<&mut AbsolutePosition>,
    tracker: Option<ResMut<LoadTracker>>,
    active: Res<ActiveCar>,
    mut models: ResMut<CarModels>,
) {
    let Some(mut task) = task else { return };
    let Some(result) = future::block_on(future::poll_once(&mut task.task)) else {
        return;
    };
    let target = targets.iter().next().or_else(|| runner.iter().next());
    let Some(root) = target else { return };
    commands.remove_resource::<CarModelTask>();
    let (step, mut tracker) = (task.step, tracker);
    let model = match result {
        Ok(model) => model,
        Err(error) => {
            if let (Some(step), Some(tracker)) = (step, tracker.as_mut()) {
                tracker.fail(step, format!("voiture : {error}"));
            }
            // Pas de voiture : le point suivi provisoire reste à l'écran, le show continue (replis de `live-safety`).
            tracing::error!(%error, "voiture : modèle illisible, le point suivi provisoire reste");
            return;
        }
    };

    // Un exemplaire intact reste de côté : changer de voiture puis revenir repose celle-ci sans la relire.
    models.store(active.0, model.clone());
    let palette = car_palette(&scene);
    let rig = spawn_car(&mut commands, root, model, &mut assets, &palette, palette.violet);
    // Le point suivi provisoire est un pavé : la voiture le remplace. Elle pose ses pneus à y = 0 (le pavé était posé
    // sur le sol par son centre, à 0,65 m).
    commands
        .entity(root)
        .remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>()
        .insert((Car, CarState::new(palette.violet), rig));
    if let Ok(mut position) = positions.get_mut(root) {
        position.0.y = 0.0;
    }
    effects::spawn_effects(&mut commands, &mut assets.meshes, &mut assets.lights);
    if let (Some(step), Some(tracker)) = (step, tracker.as_mut()) {
        tracker.finish(step);
    }
}

fn set_if_different<A: Asset>(
    assets: &mut Assets<A>,
    handle: &Handle<A>,
    differs: impl Fn(&A) -> bool,
    set: impl FnOnce(&mut A),
) {
    if assets.get(handle).is_some_and(differs)
        && let Some(mut asset) = assets.get_mut(handle)
    {
        set(&mut asset);
    }
}

/// `CfSet::Simulate` : mesure ce que fait la voiture (sa position absolue), avance suspension et roues, pose les
/// transformations.
pub(super) fn drive_car(
    time: Res<Time>,
    controls: Res<CarControls>,
    mut cars: Query<(&AbsolutePosition, &CarRig, &mut CarState, &mut Transform), With<Car>>,
    mut transforms: Query<&mut Transform, Without<Car>>,
) {
    let dt = time.delta_secs();
    for (position, rig, mut state, mut root) in &mut cars {
        measure(&mut state, position.0, dt);
        let speed_ratio = (state.speed_mps / CRUISE_SPEED_MPS).max(0.0);
        let input = MotionInput {
            dt_s: dt,
            speed_mps: state.speed_mps,
            speed_ratio,
            lateral_mps: state.lateral_mps,
            accel_mps2: state.accel_mps2,
            steer: controls.steer,
        };
        let pose = state.motion.update(&input);
        apply_pose(&pose, controls.bounce_m, rig, &mut root, &mut transforms);
    }
}

/// Vitesse, vitesse latérale et accélération, mesurées sur le déplacement de la position absolue.
pub(super) fn measure(state: &mut CarState, position: DVec3, dt: f32) {
    if let Some(previous) = state.previous
        && dt > 0.0
    {
        let delta = position - previous;
        let step = f64::from(dt);
        // La route va vers −z.
        let speed = (-delta.z / step) as f32;
        state.lateral_mps = (delta.x / step) as f32;
        if state.warm {
            // Accélération lissée : un déplacement ne donne la vitesse qu'à l'image près, sa dérivée est bruitée.
            let raw = ((speed - state.speed_mps) / dt).clamp(-40.0, 40.0);
            state.accel_mps2 += (raw - state.accel_mps2) * (1.0 - (-dt * 8.0).exp());
        }
        state.speed_mps = speed;
        state.warm = true;
    }
    state.previous = Some(position);
}

pub(super) fn apply_pose<F: bevy::ecs::query::QueryFilter>(
    pose: &MotionPose,
    bounce_m: f32,
    rig: &CarRig,
    root: &mut Transform,
    transforms: &mut Query<&mut Transform, F>,
) {
    root.rotation = Quat::from_rotation_y(pose.yaw_rad);
    if let Ok(mut chassis) = transforms.get_mut(rig.chassis) {
        chassis.rotation = pose.chassis_rotation;
        chassis.translation = pose.chassis_translation + Vec3::Y * bounce_m;
    }
    for &entity in &rig.spin {
        if let Ok(mut wheel) = transforms.get_mut(entity) {
            wheel.rotation = Quat::from_rotation_x(pose.wheel_spin_rad);
        }
    }
    for &entity in &rig.steer {
        if let Ok(mut wheel) = transforms.get_mut(entity) {
            wheel.rotation = Quat::from_rotation_y(pose.wheel_steer_rad);
        }
    }
    // Le volant tourne bien plus que les roues (démultiplication) : à fond, un peu plus d'un demi-tour. Le pivot est dans
    // l'axe de la colonne (repère local du pivot : Y), vers le conducteur : un angle positif tourne vers la gauche.
    if let Some(wheel) = rig.steering.and_then(|e| transforms.get_mut(e).ok()) {
        let mut wheel = wheel;
        wheel.rotation = Quat::from_rotation_y(pose.wheel_steer_rad / super::motion::MAX_WHEEL_STEER * WHEEL_LOCK_RAD);
    }
}

pub(super) fn advance_look(
    time: Res<Time>,
    signals: Option<Res<FilteredSignals>>,
    show: Option<Res<CurrentShowFx>>,
    scene: Res<ScenePalette>,
    controls: Res<CarControls>,
    mut look: ResMut<RoadLook>,
    mut cars: Query<(&mut CarState, Option<&super::double::PaletteOverride>)>,
    flash: Option<Res<cf_runtime::FlashBudget>>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs_f64();
    let scene_palette = car_palette(&scene);
    let raw_pulse = signals.as_deref().map_or(0.0, FilteredSignals::kick_pulse);
    // Même politique que le post-process (`ShowFx::update`) : permis par le spectacle, hors respiration ; sans
    // spectacle, rien ne flashe.
    let policy = show.map(|s| (s.0.flashes, s.0.breathing));
    for (mut state, own_palette) in &mut cars {
        // Le double de l'ancienne voiture garde les couleurs de son DJ pendant que la scène change de thème.
        let palette = own_palette.map_or(scene_palette, |o| o.0);
        let speed_ratio = (state.speed_mps / CRUISE_SPEED_MPS).max(0.0);
        let brake = state.brake.toward(controls.brake.clamp(0.0, 1.0), dt, 1.0);
        state.glow.set_target(controls.lit.unwrap_or(palette.violet));
        let glow = state.glow.update(dt);
        state.blinker.update(dt, controls.steer);
        // Règle 7 : kicks et clignotants ne montrent que ce que leurs limiteurs accordent.
        let lit = state.blinker.lit();
        if let Some(flash) = flash.as_deref() {
            state.flash.link(flash.gate());
        }
        state.flash.update(dt, now, policy, raw_pulse, lit);
        let (pulse, blink) = (state.flash.kick(), state.flash.blink());
        let animated = state.flash.permitted();
        state.logo.update(dt, pulse, animated);
        let lateral = state.lateral_mps;
        state.cabin.update(dt, pulse, brake, lateral, animated);
        let high_beams = speed_ratio > HIGH_BEAMS_RATIO;
        let target = if high_beams { HIGH_BEAMS_LEVEL } else { HEADLIGHT_LEVEL };
        // `light_scale` multiplie le niveau après la rampe : la pré-intro règle les phares, la rampe suit la vitesse.
        // La présence (`sync.rs`) allume les phares en dernier, voiture par voiture.
        let level = state.level.toward(target, dt, HIGH_BEAMS_LEVEL - HEADLIGHT_LEVEL)
            * controls.light_scale.clamp(0.0, 1.0)
            * state.sync.lights;
        let inputs = LightInputs {
            glow,
            pulse,
            brake,
            speed_ratio,
            level,
        };
        state.look = Some(Look {
            glow,
            secondary: glow.mix(&palette.rose, 0.7),
            palette,
            levels: LightLevels::compute(&palette, &inputs),
            high_beams,
            pulse,
            blink,
            brake,
        });
        // La route reflète la lueur de la voiture réelle et ses feux stop, pas celle de son double.
        if own_palette.is_some() {
            continue;
        }
        if look.glow != glow {
            look.glow = glow;
        }
        if (look.brake - brake).abs() > f32::EPSILON {
            look.brake = brake;
        }
    }
}

/// `CfSet::Simulate` : applique la lumière de l'image aux matériaux du modèle : néons, optiques, clignotants, logo
/// arrière, peinture.

//! La planche des dix tenues (chantier C8) : dix motards, un par tenue, qui roulent en formation à 15 m/s sous un kick
//! à 128 BPM ; le plus proche de la caméra porte la cape Verlet si sa tenue en a une.
//!
//! ```text
//! cargo run -p cf-world-neon --example outfit_demo --features demo                         # interactif
//! CF_CHECK=1 CF_SNAPSHOT_DIR=docs/captures/C8 cargo run -p cf-world-neon --example outfit_demo --features demo
//! ```
//!
//! Avec `CF_CHECK=1` : temps fixe (1/60 s), trois captures (planche de profil, planche de dos, gros plan sur la cape),
//! puis sortie. Le spectacle est simulé avec flashs permis : le kick des coutures passe par le limiteur.
//!
//! Sans écran : `xvfb-run -a` et le rendu logiciel de Mesa (`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`).

use std::path::PathBuf;
use std::time::Duration;

use bevy::camera::visibility::RenderLayers;
use bevy::color::LinearRgba;
use bevy::light::GlobalAmbientLight;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PresentMode, WindowResolution};
use cf_render::{CameraPose, FloatingOrigin, WorldLayer};
use cf_runtime::ShowFxInput;
use cf_runtime::audio::FilteredSignals;
use cf_runtime::{AudioFeatures, CurrentShowFx};
use cf_world_neon::car::model::CarModelAsset;
use cf_world_neon::rider::RiderTintPlugin;
use cf_world_neon::rider::moto::{BODY_MATERIALS, MOTO_COUNT, MOTO_FILES};
use cf_world_neon::rider::outfit::measure_model;
use cf_world_neon::rider::outfit::style::{STYLE_COUNT, style};
use cf_world_neon::rider::outfit::systems::OutfitRig;
use cf_world_neon::rider::spawn::{ModelAssets, Tint, spawn_model};

const SIZE: (u32, u32) = (960, 540);
const BPM: f64 = 128.0;
const SPEED_MPS: f32 = 15.0;
/// Écart entre deux motards (m) : de côté, et entre les deux rangées.
const SPACING: (f32, f32) = (2.6, 3.2);

#[derive(Component)]
struct Convoy;

#[derive(Component)]
struct Eye;

#[derive(Resource, Default)]
struct Run {
    frame: u32,
}

fn main() {
    let check = std::env::var_os("CF_CHECK").is_some();
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "cyber-funk · tenues".into(),
            resolution: WindowResolution::new(SIZE.0, SIZE.1),
            present_mode: PresentMode::AutoNoVsync,
            resizable: false,
            ..default()
        }),
        ..default()
    }))
    .add_plugins(RiderTintPlugin)
    .insert_resource(ClearColor(Color::srgb(0.02, 0.015, 0.04)))
    .insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.55, 0.5, 0.75),
        brightness: 120.0,
        ..default()
    })
    .insert_resource(FilteredSignals::default())
    .insert_resource(FloatingOrigin::default())
    .insert_resource(CameraPose::default())
    .insert_resource(CurrentShowFx(ShowFxInput {
        flashes: true,
        breathing: false,
        heat: 0.5,
        time_scale: 1.0,
        cue_seq: 0,
        fx_rgb_split: 0.0,
        fx_flash: 1.0,
        drop: None,
    }))
    .insert_resource(AudioFeatures(cf_analysis::AudioFeatures::NEUTRAL))
    .init_resource::<Run>()
    .init_resource::<Framing>()
    .add_systems(Startup, setup)
    .add_systems(Update, (beat, drive).chain());
    if check {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .add_systems(Update, script.after(drive));
    }
    app.run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut tinted: ResMut<Assets<cf_world_neon::rider::RiderPaintMaterial>>,
) {
    let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/models/motos"));
    let models: Vec<CarModelAsset> = MOTO_FILES
        .iter()
        .filter_map(|f| std::fs::read(dir.join(f)).ok())
        .filter_map(|bytes| CarModelAsset::from_glb(&bytes).ok())
        .collect();
    if models.len() != MOTO_COUNT {
        error!("motos introuvables dans {}", dir.display());
        return;
    }
    let convoy = commands
        .spawn((
            Name::new("convoi"),
            Convoy,
            Transform::IDENTITY,
            Visibility::default(),
            WorldLayer,
        ))
        .id();
    let mut refs = ModelAssets {
        meshes: &mut meshes,
        images: &mut images,
        standard: &mut standard,
        tinted: &mut tinted,
    };
    for i in 0..STYLE_COUNT {
        let which = i % MOTO_COUNT;
        let (row, col) = (i / 5, i % 5);
        let slot = commands
            .spawn((
                Name::new(format!("motard {i} : {}", style(i).name)),
                Transform::from_xyz((col as f32 - 2.0) * SPACING.0, 0.0, -(row as f32) * SPACING.1),
                Visibility::default(),
                WorldLayer,
                ChildOf(convoy),
            ))
            .id();
        let frame = measure_model(&models[which]);
        let tint = Tint {
            color: LinearRgba::rgb(0.12, 0.12, 0.16),
            body_materials: BODY_MATERIALS[which],
        };
        let (_, spawned) = spawn_model(&mut commands, slot, models[which].clone(), &mut refs, Some(tint));
        if let (Some(paint), Some((body, rest)), Some(frame)) = (spawned.paint, spawned.driver.body, frame) {
            let mut rig = OutfitRig::new(i as u32, paint, (body, rest.scale.x), frame, true);
            rig.style = i;
            commands.entity(slot).insert(rig);
        }
    }
    // Sol sombre et lumière de rue : de quoi lire les silhouettes.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(200.0, 200.0))),
        MeshMaterial3d(standard.add(StandardMaterial {
            base_color: Color::srgb(0.03, 0.03, 0.05),
            perceptual_roughness: 0.4,
            ..default()
        })),
        Transform::IDENTITY,
        WorldLayer,
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 6_000.0,
            color: Color::srgb(0.9, 0.75, 1.0),
            ..default()
        },
        Transform::from_xyz(-4.0, 8.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
        RenderLayers::from_layers(&[0, cf_render::layers::WORLD_INDEX]),
    ));
    commands.spawn((
        Eye,
        Camera3d::default(),
        Projection::from(PerspectiveProjection {
            fov: 40f32.to_radians(),
            ..default()
        }),
        RenderLayers::from_layers(&[0, cf_render::layers::WORLD_INDEX]),
        Transform::IDENTITY,
    ));
}

/// Un kick à 128 BPM, un spectre qui ondule, des phases de temps et de mesure.
fn beat(
    time: Res<Time>,
    mut signals: ResMut<FilteredSignals>,
    mut features: ResMut<AudioFeatures>,
    mut last: Local<i64>,
) {
    let t = time.elapsed_secs_f64();
    let beat = t * BPM / 60.0;
    signals.begin_frame();
    signals.kick_wave.age(time.delta_secs());
    if beat.floor() as i64 > *last {
        *last = beat.floor() as i64;
        signals.register_kick();
    }
    signals.beat_phase = beat.fract() as f32;
    signals.bar_phase = (beat / 4.0).fract() as f32;
    signals.grid_trust = 1.0;
    signals.dance = beat;
    for (k, band) in signals.spectrum.iter_mut().enumerate() {
        let x = k as f32 / 31.0;
        *band = (0.55 + 0.45 * (6.0 * x - 3.0 * t as f32).sin()) * (1.0 - 0.5 * x);
    }
    let pulse = (-(beat.fract() * 60.0 / BPM) as f32 / 0.11).exp();
    features.0.bpm = Some(BPM as f32);
    features.0.bass = 0.3 + 0.6 * pulse;
    features.0.mid = 0.6;
    features.0.high = 0.5 + 0.3 * (t as f32 * 0.7).sin();
    features.0.loud = 0.7;
}

/// Le convoi avance ; la caméra le suit selon son cadrage (le vent de la course fait flotter la cape).
fn drive(
    time: Res<Time>,
    framing: Res<Framing>,
    mut convoy: Query<&mut Transform, (With<Convoy>, Without<Eye>)>,
    mut eye: Query<&mut Transform, (With<Eye>, Without<Convoy>)>,
    mut pose: ResMut<CameraPose>,
) {
    let z = Vec3::Z * time.elapsed_secs() * SPEED_MPS;
    for mut t in &mut convoy {
        t.translation = z;
    }
    for mut t in &mut eye {
        *t = Transform::from_translation(framing.from + z).looking_at(framing.at + z, Vec3::Y);
        pose.position = t.translation.as_dvec3();
    }
}

/// Les trois cadrages et leurs captures, puis la sortie.
fn script(
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut framing: ResMut<Framing>,
    mut exit: MessageWriter<AppExit>,
) {
    run.frame += 1;
    let dir = std::env::var("CF_SNAPSHOT_DIR").unwrap_or_else(|_| "docs/captures/C8".into());
    let shots: [(u32, &str, Vec3, Vec3); 3] = [
        (
            150,
            "01-planche-profil",
            Vec3::new(13.0, 3.5, 6.0),
            Vec3::new(0.0, 0.8, -1.6),
        ),
        (
            240,
            "02-planche-dos",
            Vec3::new(-3.0, 3.2, -14.0),
            Vec3::new(0.0, 0.9, -1.0),
        ),
        (330, "03-cape", Vec3::new(6.0, 2.3, -1.8), Vec3::new(2.6, 1.0, 0.2)),
    ];
    if let Some(&(_, _, from, at)) = shots.iter().find(|s| run.frame <= s.0) {
        *framing = Framing { from, at };
    }
    for (frame, name, _, _) in shots {
        if run.frame == frame {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(format!("{dir}/{name}.png")));
        }
    }
    if run.frame > 360 {
        exit.write(AppExit::Success);
    }
}

/// Le cadrage de la caméra, relatif au convoi.
#[derive(Resource)]
struct Framing {
    from: Vec3,
    at: Vec3,
}

impl Default for Framing {
    fn default() -> Self {
        Self {
            from: Vec3::new(13.0, 3.5, 6.0),
            at: Vec3::new(0.0, 0.8, -1.6),
        }
    }
}

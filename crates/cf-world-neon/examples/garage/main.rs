//! Le garage : la voiture et son conducteur, seuls, pour les juger à l'œil.
//!
//! ```text
//! cargo run -p cf-world-neon --example garage --features demo                  # interactif
//! CF_CHECK=1 CF_SNAPSHOT_DIR=/tmp/garage cargo run ... --example garage --features demo   # scènes et verdicts
//! CF_CHECK=1 CF_SCENES=vol,pluie ...                                           # certaines scènes seulement
//! ```
//!
//! C'est un outil d'observation : la voiture, le conducteur, le pilote, la pluie, les palettes, la route et la ville sont
//! ceux du show (mêmes plugins). Le garage ne fait que tourner les boutons que le spectacle et l'opérateur tournent
//! d'habitude ([`bench`]). Les touches et l'état s'affichent à l'écran ([`hud`]) ; `F1` les cache.
//!
//! # Ce qui diffère du show
//!
//! - Le studio ([`studio`]) : un sol et un fond gris, et une lampe neutre. Aucun des trois n'existe dans le show ; la
//!   lampe s'éteint (`B`) pour voir la voiture telle que ses seules lumières la montrent.
//! - Le plateau tournant fait tourner la caméra autour de la voiture, pas la voiture.
//! - Le kick est simulé (pas de musique) et les effets plein écran du look (flash, séparation RVB) sont à zéro : on
//!   juge la voiture, pas le post-process.
//!
//! # Règle 7
//!
//! Le garage pose un `CurrentShowFx` : c'est lui qui permet les flashs. Kicks et clignotants passent ensuite par les
//! limiteurs de la voiture, le budget de l'écran et le verrou final, comme dans le show.
//!
//! Sans écran : `xvfb-run -a` et le rendu logiciel de Mesa (`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`).

mod bench;
mod camera;
mod check;
mod facts;
mod hud;
mod keys;
#[path = "../car_demo/shots.rs"]
mod shots;
mod studio;
mod verdicts;

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PresentMode, WindowResolution};
use cf_render::{CullingPlugin, LayersPlugin, PalettePlugin, PostFxPlugin, WorldSet};
use cf_runtime::{CfSet, CorePlugin};
use cf_world_neon::car::{CarPlugin, ModelQuality};
use cf_world_neon::pilot::PilotSet;
use cf_world_neon::{NeonWorldPlugin, PilotPlugin};

/// Le dossier `assets/` du dépôt : le garage se lance de n'importe où.
const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
/// Taille de la fenêtre au départ.
const WINDOW: (u32, u32) = (1280, 720);

fn main() -> AppExit {
    let check = std::env::var_os("CF_CHECK").is_some();
    let quality = if std::env::var_os("CF_LOW").is_some() {
        ModelQuality::Low
    } else {
        ModelQuality::High
    };
    let (width, height) = if check { check::SIZE } else { WINDOW };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "cyber-funk · garage".into(),
                    resolution: WindowResolution::new(width, height),
                    present_mode: PresentMode::AutoVsync,
                    resizable: !check,
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: ASSETS.into(),
                ..default()
            }),
    )
    .add_plugins((
        CorePlugin,
        cf_runtime::audio::DemoRhythmPlugin,
        LayersPlugin::default(),
        CullingPlugin::default(),
        PostFxPlugin,
        PalettePlugin,
        NeonWorldPlugin::embedded(),
        PilotPlugin::default(),
        CarPlugin {
            quality,
            assets_dir: ASSETS.into(),
            ..default()
        },
    ));
    bench::build(&mut app);
    app.init_resource::<camera::Rig>()
        .add_systems(Startup, (studio::spawn_studio, hud::spawn_hud))
        .add_systems(
            Update,
            (bench::beat, bench::apply_settings).chain().in_set(CfSet::Input),
        )
        .add_systems(
            Update,
            // Après le pilote, qui réécrit les commandes à chaque image ; avant la voiture, qui les lit.
            bench::hold_controls
                .in_set(CfSet::Simulate)
                .after(PilotSet)
                .before(WorldSet::Gates),
        )
        .add_systems(Update, bench::show_driver.in_set(CfSet::Simulate))
        .add_systems(Update, camera::place_camera.after(CfSet::Direct).before(CfSet::Present))
        .add_systems(
            Update,
            (studio::tag_car, studio::apply_decor, hud::place_hud, hud::update_hud).in_set(CfSet::Present),
        );
    if check {
        app.init_resource::<check::Check>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(f64::from(
                check::STEP_S,
            ))))
            .add_systems(Update, check::run_check.in_set(CfSet::Input).before(bench::beat));
    } else {
        app.add_systems(
            Update,
            (keys::keyboard, keys::mouse).in_set(CfSet::Input).before(bench::beat),
        );
    }
    app.run()
}

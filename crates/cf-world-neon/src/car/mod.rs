//! La voiture de Neon City (J5-05) : la `CyberCar` de Sillage, ses lumières, sa traînée, la fumée de ses pneus.
//!
//! # Contenu
//!
//! - [`glb`], [`model`], [`frame`] : lecture du GLB (meshopt + WebP, que `bevy_gltf` ne sait pas lire), arbre de nœuds,
//!   repère de la voiture, position des optiques (pur, sans GPU) ;
//! - [`motion`], [`glow`], [`trail`], [`smoke`], [`paint`] : le mouvement de la caisse, la lumière, la traînée, la fumée
//!   et la teinte de la peinture (logique pure, testable seule) ;
//! - [`materials`], [`shapes`], [`spawn`], [`rig`], [`systems`], [`effects`] : leur mise en scène dans Bevy.
//!
//! # Branchement
//!
//! [`CarPlugin`] charge le modèle, puis pose la voiture sur le point suivi provisoire (`Runner`, J5-01) ou sur
//! l'entité [`Car`] que le pilote crée (J5-06). Le pilote écrit [`CarControls`] (volant, freinage, faisceau traversé) ;
//! la vitesse, la vitesse latérale et l'accélération sont mesurées sur la position absolue de la voiture. La voiture
//! écrit en retour la lueur et le freinage que lit la route ([`RoadLook`](crate::RoadLook)).
//!
//! # Licence du modèle
//!
//! La licence de la `CyberCar` est **inconnue** : ne pas redistribuer `assets/models/car/` hors du dépôt.

pub mod cabin;
mod doc;
pub mod double;
pub mod effects;
pub mod fold;
pub mod frame;
pub mod glass;
pub mod glb;
pub mod glow;
pub mod handover_motion;
pub mod hover;
pub mod materials;
pub mod model;
pub mod motion;
pub mod paint;
pub mod plate;
pub mod rig;
pub mod safety;
pub mod screens;
pub mod shapes;
pub mod smoke;
pub mod spawn;
mod spawn_lights;
pub mod switch;
pub mod sync;
pub mod systems;
pub mod trail;

use bevy::pbr::PbrPlugin;
use bevy::prelude::*;
use bevy::shader::Shader;
use bevy::transform::TransformSystems;
use cf_render::{CfSet, ScenePalette, ThemeLibrary, WarmupAppExt, WorldSet};

pub use glb::{CarModelError, Gltf};
pub use materials::{CarLightMaterial, CarPaintMaterial};
pub use model::CarModelAsset;
pub use rig::{Car, CarRig, CarState};
pub use switch::{ActiveCar, CarChoiceRequest, CarModels};
pub use systems::{CarControls, CarSettings, CarVariant, ModelQuality};

/// Installe la voiture. À ajouter après les plugins de rendu de Bevy, `CorePlugin` et le monde.
///
/// Sans `AssetPlugin` (tests de pure logique) le plugin ne fait rien.
///
/// Le modèle est lu dans `assets_dir` comme la musique (`assets/music`) : par un chemin relatif au dossier de travail,
/// pas par l'`AssetServer` (dont la racine, le dossier du binaire ou `CARGO_MANIFEST_DIR`, n'est pas celle du dépôt),
/// dans une tâche de fond : le décodage de ~85 000 triangles et de quatre textures de 2 048² ne bloque pas l'image.
#[derive(Debug, Clone)]
pub struct CarPlugin {
    /// Version du modèle à charger.
    pub quality: ModelQuality,
    /// Voiture à poser au départ.
    pub variant: CarVariant,
    /// Dossier `assets/` du dépôt.
    pub assets_dir: std::path::PathBuf,
}

impl Default for CarPlugin {
    fn default() -> Self {
        Self {
            quality: ModelQuality::default(),
            variant: CarVariant::default(),
            assets_dir: "assets".into(),
        }
    }
}

impl Plugin for CarPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AssetPlugin>() {
            return;
        }
        // Les flux des caméras annexes : le rétroviseur lit l'image du flux arrière (`spawn`).
        if !app.is_plugin_added::<crate::feeds::FeedsPlugin>() {
            app.add_plugins(crate::feeds::FeedsPlugin);
        }
        let other = match self.variant {
            CarVariant::Dirty => CarVariant::Cyber,
            CarVariant::Cyber => CarVariant::Dirty,
        };
        app.insert_resource(systems::CarModelSource {
            active: (self.variant, self.assets_dir.join(self.variant.path(self.quality))),
            standby: (other, self.assets_dir.join(other.path(self.quality))),
        })
        .insert_resource(ActiveCar(self.variant))
        .insert_resource(CarChoiceRequest(self.variant))
        .init_resource::<CarModels>()
        .insert_resource(cf_render::CarSelection {
            options: CarVariant::ALL
                .into_iter()
                .map(|variant| cf_render::CarOption {
                    key: variant.key(),
                    label: variant.label(),
                    ready: false,
                })
                .collect(),
            active: self.variant.key(),
            requested: self.variant.key(),
        })
        .init_resource::<CarControls>()
        .init_resource::<CarSettings>()
        .init_resource::<crate::rider::driver::DriverView>()
        .init_resource::<crate::RoadLook>();
        if app.is_plugin_added::<PbrPlugin>() {
            app.add_plugins((
                MaterialPlugin::<CarLightMaterial>::default(),
                MaterialPlugin::<CarPaintMaterial>::default(),
                MaterialPlugin::<glass::CarGlassMaterial>::default(),
            ))
            // Les `StandardMaterial` de la carrosserie sont couverts par la préchauffe générale de `cf-render`.
            .warm_material::<CarLightMaterial>("voiture : lumières, fumée, traînée")
            .warm_material::<CarPaintMaterial>("voiture : peinture")
            .warm_material::<glass::CarGlassMaterial>("voiture : vitres");
            if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
                materials::embed_shaders(&mut shaders);
                glass::embed_shader(&mut shaders);
            }
        } else {
            app.init_asset::<CarLightMaterial>()
                .init_asset::<CarPaintMaterial>()
                .init_asset::<glass::CarGlassMaterial>();
        }
        // Sans `PalettePlugin`, le thème de départ de Sillage (« Void Velvet ») : la voiture a besoin de ses couleurs.
        if !app.world().contains_resource::<ScenePalette>() {
            let velvet =
                ThemeLibrary::builtin().map_or_default(|library| *library.preset(cf_show::model::PresetTheme::Velvet));
            app.insert_resource(velvet);
        }
        // Le conducteur de la dirty car (X-10) : lu avec la voiture, posé sur sa caisse (`rider::driver`).
        if !app.is_plugin_added::<crate::rider::RiderTintPlugin>() {
            app.add_plugins(crate::rider::RiderTintPlugin);
        }
        app.insert_resource(crate::rider::driver::DriverSource(
            self.assets_dir.join("models/characters/driver-car.glb"),
        ))
        .add_systems(Startup, crate::rider::driver::load_driver);
        app.init_resource::<double::HandoverCars>()
            .add_systems(Startup, systems::load_model)
            .add_systems(
                Update,
                (
                    systems::build_car,
                    systems::receive_standby,
                    switch::sync_selection,
                    switch::switch_car,
                    crate::rider::driver::attach_driver,
                    systems::drive_car,
                    double::drive_double_pose.run_if(resource_exists::<crate::run::RunStatus>),
                    sync::apply_sync,
                    hover::animate_hover,
                    crate::rider::driver::animate_driver,
                    systems::advance_look,
                    glass::update_glass,
                    systems::apply_model_lights,
                    systems::apply_rig_lights,
                )
                    .chain()
                    .in_set(CfSet::Simulate)
                    .after(WorldSet::Gates),
            )
            .add_systems(
                Update,
                double::build_double.in_set(CfSet::Simulate).after(WorldSet::Gates),
            )
            .add_systems(
                Update,
                double::drive_handover
                    .in_set(CfSet::Simulate)
                    .after(crate::pilot::PilotSet)
                    .before(WorldSet::Gates)
                    .run_if(resource_exists::<crate::run::RunStatus>)
                    .run_if(resource_exists::<crate::pilot::PilotBrain>),
            )
            .add_systems(
                Update,
                (effects::update_trail, effects::update_smoke, screens::update_screens).in_set(CfSet::Present),
            )
            // Pli du monde (C9) : la caisse est posée sur la route pliée, d'après la position rendue de la racine.
            .add_systems(
                PostUpdate,
                fold::fold_car_bodies
                    .after(WorldSet::Sync)
                    .before(TransformSystems::Propagate),
            );
    }
}

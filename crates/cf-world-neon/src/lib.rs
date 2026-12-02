//! Neon City, le monde repris de Sillage : route infinie, immeubles néon, ciel et planètes, voiture en pilote
//! automatique, trafic, cascades, enseignes et événements. Implémente le trait `World` de `cf-render`.
//!
//! Contenu actuel (J5-01, J5-02, J5-03, J5-04, J5-05, J5-06, J5-07) :
//!
//! - [`road`] : la route (plan unique, shader WESL, réaction au pouls et aux basses, teinte d'ambiance) ;
//! - [`route`] : le plan de route (ponts, planificateur du pilote), pur et déterministe ;
//! - [`scenery`] : la ville (immeubles par tronçon, arches, collisions) ;
//! - [`sky`] : le ciel (voûte, étoiles, aurores, astres, géante à anneau, étoiles filantes), couche arrière-plan ;
//! - [`meteors`] (J7-10) : les astres qui tombent, leurs explosions contre la ville et leurs anneaux dans la brume ;
//! - [`signs`] (J7-01) : les enseignes de la route (textures 2D cuites à l'ouverture, bandeaux, néons, caméras) ;
//! - [`facade`] : le matériau de façade (fenêtres, néons, pulsation sur les temps) et son shader ;
//! - [`weather`] (J5-04) : l'atmosphère (brume sous la route, pluie, météo, éclairs d'orage derrière le limiteur) ;
//! - [`world`] : [`NeonWorld`], l'implémentation du trait `World` (streaming) ;
//! - [`chase`] : caméra de poursuite provisoire, en attendant le réalisateur (J6), et point suivi provisoire pour les
//!   exemples sans pilote ;
//! - [`cinema`] (J6-01) : le branchement sur le réalisateur (collisions, `CinemaWorld` de chaque image) ;
//! - [`pilot`] (J5-06) : le pilote automatique (allure, chorégraphie, vol, esquives) et [`CarAnimation`] ;
//! - [`stunts`] (J7-06) : le directeur des cascades (portes, tirage, pose fondue sur le pilote) et le registre qui
//!   attend les scripts de J7-07 ;
//! - [`landmarks`] (J7-08) : les immeubles-vitrines (mur de code, lave, ERROR, arcade, carte mère, arche, mecha), le champ de
//!   lumières qu'ils partagent avec les façades et la route, et l'événement `landmark` du trafic ;
//! - [`traffic`] (J7-03) : le trafic (véhicules volants, voitures au sol, registre d'événements pour J7-04 et J7-05) ;
//! - [`beams`] (J5-07) : les projecteurs du décor (balayeurs des façades, projecteurs épinglés par les événements) ;
//! - [`dropfx`] (J5-07) : le paquet du drop (ondes de choc et gerbe, sur l'image du `drop_now`) ;
//! - [`intro`] (J7-11) : la pré-intro du niveau 0 (la ville se construit avant le départ) ;
//! - [`districts`] (X-11) : le moteur de quartiers (gouverneur, plan de la ville, étalonnage, état pour F4) ;
//! - [`car`] (J5-05) : la voiture (`CyberCar` de Sillage), ses lumières, sa traînée, la fumée de ses pneus. Elle prend la
//!   place du pavé du point suivi provisoire.
//!
//! # Couches de rendu
//!
//! Toute entité du monde porte [`WorldLayer`](cf_render::WorldLayer) (couche 1), les lumières leurs `RenderLayers`
//! (`Layer::World.render_layers()`) : Bevy ne propage pas ces marqueurs aux enfants, et une entité sans marqueur est
//! invisible pour la caméra du monde. Les pièces que les tronçons créent (J5-02) en héritent par le bundle qu'on
//! déclare à `PieceRegistry::add` : y mettre `WorldLayer`.

// Les tests lisent des maillages neufs, jamais extraits vers le monde de rendu (voir clippy.toml).
#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub mod atmosphere;
pub mod automation;
#[cfg(test)]
mod automation_tests;
pub mod beams;
mod calibration;
pub mod car;
pub mod chase;
pub mod cinema;
pub mod districts;
pub mod djsign;
pub mod dropfx;
pub mod facade;
pub mod feeds;
pub mod gantry;
pub mod graffiti;
pub mod hyper;
pub mod intro;
pub mod landmarks;
pub mod meteors;
pub mod pilot;
pub mod rider;
pub mod rng;
pub mod road;
pub mod route;
pub mod run;
pub mod sandbox;
pub mod scenery;
pub mod signs;
pub mod sky;
pub mod stunts;
pub mod traffic;
pub mod weather;
pub mod world;

use bevy::prelude::*;
use cf_render::WorldPlugin;

pub use atmosphere::{AtmosphereLook, AtmospherePlugin, AtmosphereTuning, FogReach};
pub use beams::{BeamField, BeamMaterial, Beams, BeamsPlugin};
pub use car::{Car, CarControls, CarPlugin};
pub use chase::{ChaseCameraPlugin, ChasePlugin, Runner, RunnerConfig, chase_pose};
pub use cinema::{CinemaInput, NeonCinemaPlugin, fill_cinema_world};
pub use districts::{DistrictBrain, DistrictsPlugin};
pub use djsign::{DjSignPlugin, DjSignSettings};
pub use dropfx::{DropFx, DropFxPlugin};
pub use facade::{FacadeLook, FacadeMaterial, FacadePlugin};
pub use landmarks::{CityField, LandmarkHandle, LandmarkKind, LandmarksPlugin, StageLandmark};
pub use meteors::{MeteorSet, Meteors, MeteorsPlugin};
pub use pilot::{CarAnimation, Pilot, PilotPlugin, PilotSettings, PilotTraffic};
pub use road::{Road, RoadLook, RoadMaterial, RoadPalette, RoadPlugin};
pub use route::{RoutePlan, RoutePlanner};
pub use scenery::{Clearing, SceneryConfig, SpotAnchor};
pub use signs::SignsPlugin;
pub use sky::{RingPlanet, ShootingStarRequest, SkyLook, SkyPlugin};
pub use stunts::{StuntDirector, StuntKind, StuntOrders, StuntRegistry, StuntSet, StuntsPlugin};
pub use traffic::{TrafficAppExt, TrafficEvent, TrafficPlugin, TrafficSettings, TrafficStats};
pub use weather::{Thunder, WeatherPlugin, WeatherSettings, WeatherState};
pub use world::NeonWorld;

/// Plugin du monde Neon City : le monde streamé, la route et le plan de route.
///
/// Par défaut il ajoute aussi la caméra de poursuite provisoire, la voiture et son pilote automatique ([`PilotPlugin`]) :
/// de quoi voir le monde seul. Quand le réalisateur existe, [`NeonWorldPlugin::embedded`] retire la caméra, la voiture
/// et le pilote : l'application les ajoute (le pilote crée la voiture).
///
/// À ajouter après `CorePlugin` et les plugins de rendu de Bevy.
#[derive(Debug, Clone, Copy)]
pub struct NeonWorldPlugin {
    /// Ajoute la caméra de poursuite provisoire, la voiture et son pilote ([`ChaseCameraPlugin`], [`PilotPlugin`]).
    pub standalone: bool,
    /// Affiche la ville (immeubles et arches). Faux : la route seule ([`NeonWorld::without_city`]).
    pub city: bool,
}

impl Default for NeonWorldPlugin {
    fn default() -> Self {
        Self {
            standalone: true,
            city: true,
        }
    }
}

impl NeonWorldPlugin {
    /// Le monde seul : ni point suivi ni caméra, c'est l'application (voiture, réalisateur) qui les fournit.
    #[must_use]
    pub fn embedded() -> Self {
        Self {
            standalone: false,
            city: true,
        }
    }

    /// Sans ville : la route seule (captures de référence de la route, `road_demo`).
    #[must_use]
    pub fn without_city(mut self) -> Self {
        self.city = false;
        self
    }
}

impl Plugin for NeonWorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            WorldPlugin::new(if self.city {
                NeonWorld::default()
            } else {
                NeonWorld::default().without_city()
            }),
            RoadPlugin,
            FacadePlugin,
            SkyPlugin,
            MeteorsPlugin,
            SignsPlugin::default(),
            graffiti::HoloPlugin,
            DjSignPlugin::default(),
            gantry::GantryPlugin,
            LandmarksPlugin::default(),
            WeatherPlugin,
            BeamsPlugin,
            DropFxPlugin,
            intro::IntroPlugin,
            hyper::HyperPlugin,
        ))
        // Après les plugins du monde : l'atmosphère recopie son bloc dans leurs matériaux.
        .add_plugins((AtmospherePlugin, calibration::plugin))
        .init_resource::<RoutePlan>()
        .init_resource::<RoutePlanner>()
        .init_resource::<graffiti::projector::ProjectorState>()
        .init_resource::<graffiti::GraffitiQuality>()
        .init_resource::<cf_runtime::GraffitiTuning>()
        .init_resource::<cf_runtime::GraffitiWords>()
        .add_message::<cf_render::QualityChanged>()
        .add_systems(
            Update,
            apply_quality
                .in_set(cf_runtime::CfSet::Simulate)
                .before(cf_render::WorldSet::Chunks),
        )
        .add_systems(
            Update,
            route::update_route_plan
                .in_set(cf_runtime::CfSet::Simulate)
                .after(cf_render::WorldSet::Chunks),
        )
        .add_systems(
            Update,
            scenery::arches::update_arches
                .in_set(cf_runtime::CfSet::Simulate)
                .after(route::update_route_plan)
                .run_if(resource_exists::<scenery::arches::ArchPool>),
        )
        .add_systems(
            Update,
            // Les pièces procédurales sous 2 px sortent (C5, LOD par taille projetée).
            scenery::city::lod::thin_city
                .in_set(cf_runtime::CfSet::Simulate)
                .after(cf_render::WorldSet::Chunks)
                .run_if(resource_exists::<scenery::SceneryAssets>)
                .run_if(resource_exists::<cf_render::ChunkStream<NeonWorld>>),
        )
        .add_systems(
            Update,
            apply_graffiti_tuning
                .in_set(cf_runtime::CfSet::Simulate)
                .before(cf_render::WorldSet::Chunks)
                .run_if(resource_changed::<cf_runtime::GraffitiTuning>),
        )
        .add_systems(
            Update,
            (
                sandbox::apply_car_speed.run_if(resource_exists::<PilotSettings>),
                sandbox::apply_empty
                    .before(cf_render::WorldSet::Chunks)
                    .run_if(resource_exists_and_changed::<cf_runtime::DebugSandbox>),
                // « Avant le trafic » (sa doc) : sans cette arête, l'ordre dépendait du hasard de l'exécuteur et un rejeu
                // lancé dans la même image pouvait être aussitôt nettoyé (test `replaying_…` instable, vu en C9).
                sandbox::apply_clear.before(traffic::TrafficSet::Step),
            )
                .in_set(cf_runtime::CfSet::Simulate)
                .run_if(resource_exists::<cf_runtime::DebugSandbox>),
        )
        .add_systems(
            Update,
            sandbox::apply_idle
                .in_set(cf_runtime::CfSet::Simulate)
                .before(traffic::TrafficSet::Step),
        )
        .add_systems(
            Update,
            graffiti::projector::place_projectors
                .in_set(cf_runtime::CfSet::Simulate)
                .after(cf_render::WorldSet::Chunks)
                .run_if(resource_exists::<graffiti::projector::ProjectorPool>),
        );
        // Cuisson des graffitis (X-12) ; les tests d'intégration peuvent y mettre leur propre `GraffitiPlugin`.
        if !app.is_plugin_added::<graffiti::GraffitiPlugin>() {
            app.add_plugins(graffiti::GraffitiPlugin::default());
        }
        // Moteur de quartiers (X-11) : gouverneur, plan de la ville et étalonnage.
        if !app.is_plugin_added::<DistrictsPlugin>() {
            app.add_plugins(DistrictsPlugin);
        }
        // Teinte des carrosseries de moto et des pilotes (X-10) : le matériau et son shader, prêts avant le premier show.
        if !app.is_plugin_added::<rider::RiderTintPlugin>() {
            app.add_plugins(rider::RiderTintPlugin);
        }
        if self.standalone {
            // Le pilote crée la voiture (elle porte `StreamFocus`) : pas de point suivi provisoire avec lui.
            app.add_plugins((ChaseCameraPlugin, PilotPlugin::default(), CarPlugin::default()));
        }
    }
}

/// `CfSet::Simulate`, avant les tronçons : un nouveau niveau de qualité retire (ou rend) les couronnes lointaines de la
/// ville, puis les tronçons vivants sont re-tirés. Les tronçons à venir entrent de toute façon au loin, dans la brume.
fn apply_quality(
    mut changes: MessageReader<cf_render::QualityChanged>,
    mut world: ResMut<NeonWorld>,
    mut stream: ResMut<cf_render::ChunkStream<NeonWorld>>,
    mut graffiti: ResMut<graffiti::GraffitiQuality>,
) {
    // Seul le dernier niveau compte si plusieurs changements tombent dans la même image.
    let Some(last) = changes.read().last() else { return };
    // Graffitis et projecteurs : un cran de plus ne re-tire rien, il cache des emplacements et raccourcit la portée des murs.
    graffiti.set_if_neq(graffiti::GraffitiQuality::for_level(last.to));
    if world.set_quality(last.to) {
        stream.replan_all();
    }
}

/// `CfSet::Simulate`, avant les tronçons : les densités de graffitis réglées dans le panneau Debug (F4) re-tirent les
/// tronçons vivants. Ne tourne que quand le réglage change (le monde n'est écrit qu'alors).
fn apply_graffiti_tuning(
    tuning: Res<cf_runtime::GraffitiTuning>,
    mut world: ResMut<NeonWorld>,
    mut stream: ResMut<cf_render::ChunkStream<NeonWorld>>,
) {
    if world.set_graffiti_scale(tuning.wall_factor(), tuning.holo_factor()) {
        stream.replan_all();
    }
}

//! Le quartier signature « Hyper-Transit » (C7 de `CHANTIERS.md`, P1 §1, P2 §3.4) : une plaine synthwave que la route
//! traverse en tube polygonal d'anneaux néon.
//!
//! C'est un type du moteur de quartiers existant (`DistrictKind::Tunnel`) : le gouverneur le choisit comme les autres,
//! ses rangées n'ont ni couronnes ni bâtiments procéduraux, et ce module les habille.
//!
//! - [`layout`] : où est le tube (fonction pure de la rangée et du plan de quartiers) ;
//! - [`sight`] : la portée de vue dans un tube courbe et le culling du tunnel ;
//! - [`trigger`], [`events`] : les cinq événements EV1–EV5 (Schmitt, quantification, cooldown, limiteur) ;
//! - [`speed`] : la vitesse des anneaux verrouillée au tempo ;
//! - [`spectrogram`] : la ville-spectrogramme de l'horizon (DA §5, idée n° 2) ;
//! - [`plan`], [`meshes`], [`material`] : les pièces d'une rangée, leurs maillages et le matériau (`hyper.wesl`) ;
//! - [`systems`], [`cull`] : les uniformes de l'image, le culling du tunnel et le LOD des câbles ;
//! - [`colossus`], [`colossus_sys`] : le colosse holographique (DA §5, idée n° 5, C9), partout dans la ville.
//!
//! # Culling et coût
//!
//! Aucun `NoFrustumCulling` : les pièces déformées au vertex (tube, nervures, carte, tore, arcs) portent un `Aabb` posé à
//! la main, élargi des déformations maximales, avec `NoAutoAabb`. Les pièces viennent de familles préallouées du
//! streaming (rien n'est créé en show) ; l'horizon est une entité unique de la couche de fond, créée à l'ouverture. Le
//! matériau est préchauffé (`warm_material`) : ses deux modes (opaque, additif) existent dès l'ouverture.

pub mod colossus;
pub mod colossus_sys;
pub mod cull;
pub mod events;
pub mod input;
pub mod layout;
pub mod material;
pub mod meshes;
pub mod plan;
pub mod setup;
pub mod sight;
pub mod spectrogram;
pub mod speed;
pub mod systems;
pub mod trigger;

use bevy::prelude::*;
use bevy::shader::Shader;
use cf_render::{WarmupAppExt, WorldSet};
use cf_runtime::{EventCategory, WorldEvent, WorldEventAppExt};
use cf_runtime::CfSet;

pub use events::{EventTuning, HyperEvents, HyperFx, HyperInput};
pub use layout::{TUBE_RADIUS_M, Zone, zone_at};
pub use sight::{RowShow, TubeView, cut_m, tube_sight_m};
pub use spectrogram::Spectrogram;
pub use speed::{SpeedTuning, TempoSpeed};

/// Famille du catalogue d'événements.
pub const FAMILY: &str = "Hyper-Transit";

/// Les cinq événements, à inscrire au catalogue (onglet « Debug monde », MIDI).
#[must_use]
pub fn world_events() -> Vec<WorldEvent> {
    let labels = [
        ("EV1 Cascade d'anneaux", "onde sur les anneaux, par le limiteur"),
        (
            "EV2 Hyperdrive",
            "anneaux ×2, courbure ×3, étirement ; éclair et stroboscope limités",
        ),
        (
            "EV3 Orage d'arcs",
            "arcs entre les pylônes, une salve par temps, limitée",
        ),
        (
            "EV4 Apnée",
            "extinction en rampe (bascule) ; plasma et horizon restent à 20 %",
        ),
        ("EV5 Surcharge plasma", "charge pleine : anneau de choc limité"),
    ];
    systems::TRIGGERS
        .iter()
        .zip(labels)
        .map(|(id, (label, note))| WorldEvent {
            id,
            label,
            family: FAMILY,
            note,
            category: Some(EventCategory::District),
        })
        .collect()
}

/// Le quartier Hyper-Transit : matériau, shader, état, systèmes. Ajouté par `NeonWorldPlugin`.
#[derive(Debug, Default, Clone, Copy)]
pub struct HyperPlugin;

impl Plugin for HyperPlugin {
    fn build(&self, app: &mut App) {
        if app.is_plugin_added::<bevy::pbr::PbrPlugin>() {
            app.add_plugins(MaterialPlugin::<material::HyperMaterial>::default())
                .warm_material::<material::HyperMaterial>("Hyper-Transit");
            if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
                material::embed_shader(&mut shaders);
            }
        } else {
            app.init_asset::<material::HyperMaterial>();
        }
        app.init_resource::<systems::HyperState>()
            .init_resource::<cull::TubeCut>()
            .register_world_events(world_events())
            .add_systems(
                Update,
                (
                    colossus_sys::update_colossus,
                    systems::update_hyper,
                    cull::cull_tunnel.run_if(resource_exists::<cull::HyperCullFamilies>),
                )
                    .chain()
                    .in_set(CfSet::Simulate)
                    .after(WorldSet::Chunks)
                    .after(crate::scenery::arches::update_arches)
                    .run_if(resource_exists::<cf_render::ChunkStream<crate::world::NeonWorld>>),
            );
    }
}

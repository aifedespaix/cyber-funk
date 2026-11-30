//! Les tenues des pilotes (chantier C8, P2 §4) : dix styles, des coutures lumineuses et des tissus au rythme.
//!
//! **Concept retenu** (le lecteur de GLB est statique, il n'y a ni foule ni squelette) : une tenue est une variante du
//! matériau de peinture des pilotes des motos et du conducteur ([`style`], tirée par graine), dessinée par
//! `rider_tint.wesl` dans le masque de peinture ; les coutures sont des bandes procédurales dans le repère du corps
//! ([`seam`], [`frame`]) ; les tissus sont des rubans procéduraux posés une fois sur le nœud `rider_mesh`, qui ondulent au
//! vertex ([`wave`]) ; le pilote de moto le plus proche de la caméra porte, si sa tenue en a une, l'unique cape Verlet
//! ([`verlet`]).
//!
//! - [`style`] : la table des dix tenues et le tirage ;
//! - [`seam`], [`wave`], [`verlet`] : les formules, sans Bevy, miroirs des shaders ;
//! - [`frame`] : le repère du pilote, mesuré sur son maillage à l'ouverture.

pub mod cape;
pub mod cloth;
pub mod frame;
pub mod input;
pub mod seam;
pub mod signals;
pub mod style;
pub mod systems;
pub mod table;
pub mod verlet;
pub mod wave;

use bevy::app::{App, PostUpdate, Startup, Update};
use bevy::asset::Assets;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::schedule::common_conditions::resource_exists;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::Mesh;
use bevy::transform::TransformSystems;

pub use frame::RiderFrame;
pub use style::{STYLE_COUNT, STYLES, Style};

use crate::car::model::{CarModelAsset, MaterialRole};

/// Le nom du nœud du corps du pilote dans les GLB (`tools/char/bake_rider.py`).
pub const BODY_NODE: &str = "rider_mesh";

/// Mesure le repère du pilote d'un modèle : les pièces peintes du nœud [`BODY_NODE`]. `None` si le modèle n'en a pas.
#[must_use]
pub fn measure_model(model: &CarModelAsset) -> Option<RiderFrame> {
    let node = model.nodes.iter().find(|n| n.name == BODY_NODE)?;
    let mut points: Vec<[f32; 3]> = Vec::new();
    for &(mesh, material) in &node.pieces {
        if model
            .materials
            .get(material)
            .is_none_or(|m| m.role != MaterialRole::BodyPaint)
        {
            continue;
        }
        if let Some(VertexAttributeValues::Float32x3(p)) = model
            .meshes
            .get(mesh)
            .and_then(|m| m.try_attribute_option(Mesh::ATTRIBUTE_POSITION).ok().flatten())
        {
            points.extend_from_slice(p);
        }
    }
    RiderFrame::measure(&points, node.transform.scale.x)
}

/// Installe les tenues (appelé par `RiderTintPlugin`, que toutes les voies des pilotes ajoutent).
pub(crate) fn install(app: &mut App) {
    app.init_resource::<systems::OutfitTuning>()
        .init_resource::<systems::OutfitState>()
        .add_systems(Startup, systems::setup_outfits.run_if(resource_exists::<Assets<Mesh>>))
        .add_systems(
            Update,
            systems::dress_riders.run_if(resource_exists::<systems::OutfitMeshes>),
        )
        .add_systems(
            PostUpdate,
            systems::update_outfits
                .after(TransformSystems::Propagate)
                .run_if(resource_exists::<systems::OutfitMeshes>)
                .run_if(resource_exists::<cape::CapeState>),
        );
}

//! Le pli du monde côté monde (C9, DA §5 idée n° 3) : l'uniforme du bloc `SceneLight` et le vertex plié des matériaux
//! qui n'ont pas de vertex à eux (route, enseignes). La formule et le culling sont dans `cf_render::culling::fold`.

use bevy::asset::{Assets, Handle, uuid_handle};
use bevy::math::Vec4;
use bevy::shader::Shader;
use cf_render::culling::{FoldTuning, WorldFold};

use super::light::ATMOSPHERE_WESL;

/// Le vertex standard plié (`fold_vertex.wesl` + `atmosphere.wesl`).
pub const FOLD_VERTEX_SHADER: Handle<Shader> = uuid_handle!("3f7c2e19-8a54-4d0b-b6e1-0c9a5d7f2b83");
const FOLD_VERTEX_PATH: &str = "cf-world-neon/fold_vertex.wesl";
const FOLD_VERTEX_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/cf-world-neon/fold_vertex.wesl"),
    "\n",
    include_str!("../../../../assets/shaders/cf-world-neon/atmosphere.wesl")
);

/// Enregistre le vertex plié (à l'ouverture).
pub(super) fn embed_shader(shaders: &mut Assets<Shader>) {
    debug_assert!(FOLD_VERTEX_SOURCE.ends_with(ATMOSPHERE_WESL));
    if let Err(error) = shaders.insert(
        FOLD_VERTEX_SHADER.id(),
        Shader::from_wesl(FOLD_VERTEX_SOURCE, FOLD_VERTEX_PATH),
    ) {
        // Impossible avec un identifiant UUID ; au pire la route et les enseignes ne s'affichent pas, le show continue.
        tracing::error!(%error, "vertex plié non enregistré");
    }
}

/// Le champ `fold` du bloc `SceneLight` : `κ`, `1/R`, `z_max`, `T`.
#[must_use]
pub fn fold_uniform(fold: &WorldFold) -> Vec4 {
    let tuning = FoldTuning::default();
    Vec4::new(fold.kappa, fold.inv_radius, tuning.z_max, tuning.lateral)
}

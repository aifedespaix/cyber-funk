//! La pluie : trois rideaux de gouttes autour de la caméra, les éclaboussures au sol et les embruns des roues, animés
//! entièrement par le vertex shader (`assets/shaders/cf-world-neon/weather_rain.wesl`). Une seule entité, un seul maillage
//! statique, un seul matériau : un draw call, aucune mise à jour du maillage, aucune allocation par image.
//!
//! # Maillage
//!
//! [`QUADS`] quads de quatre sommets, tous à l'origine : la position vient du shader. `UV_0` porte le coin du quad et sa sorte
//! (rideau 0 à 2, éclaboussure, embruns), `COLOR` la graine (position, vitesse, seuil de densité).
//!
//! # Lumière
//!
//! La pluie n'a presque pas de lumière à elle : elle prend celle des lampes et des façades que la route reflète déjà
//! (`RoadLamps`, `StreetParams`, recopiées par [`drive`]). Le calcul est fait au sommet, pas au fragment.
//!
//! # Culling (règle 6 de `CLAUDE.md`)
//!
//! Pas de `NoFrustumCulling`. Les sommets étant tous nuls, l'`Aabb` calculé par Bevy serait un point : on pose un `Aabb`
//! explicite, celui du plus grand rideau où que la caméra regarde, protégé par `NoAutoAabb`. L'entité suit la caméra par son `AbsolutePosition`.
//! Pluie nulle : l'entité est cachée, le GPU ne la voit pas.
//!
//! # Densité
//!
//! Intensité de l'averse × densité de la qualité adaptative (`QualityLevers::rain_density`). Une goutte dont la graine dépasse
//! la densité envoie ses sommets derrière le plan lointain : zéro fragment (voir [`cost`]).

use bevy::asset::{Asset, Assets, Handle, RenderAssetUsages, uuid_handle};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::material::AlphaMode;
use bevy::math::{Vec3, Vec4};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::{Shader, ShaderRef};
use cf_render::{AbsolutePosition, WorldLayer};
use rand_core::{Rng, SeedableRng};
use rand_pcg::Pcg32;

use crate::landmarks::field::FieldParams;
use crate::road::{RoadLamps, StreetParams};

pub mod cost;
pub mod drive;

/// Un rideau de pluie : des gouttes recyclées dans une boîte autour de la caméra.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curtain {
    /// Nombre de gouttes.
    pub drops: usize,
    /// La boîte, m.
    pub box_m: Vec3,
    /// Demi-largeur d'une goutte, m. Au loin, une traînée figure un paquet de gouttes : elle est plus large.
    pub half_width_m: f32,
}

/// Les rideaux, du plus proche au plus lointain.
pub const CURTAINS: [Curtain; 3] = [
    Curtain {
        drops: 900,
        box_m: Vec3::new(13.0, 10.0, 16.0),
        half_width_m: 0.0022,
    },
    Curtain {
        drops: 3200,
        box_m: Vec3::new(34.0, 24.0, 42.0),
        half_width_m: 0.004,
    },
    Curtain {
        drops: 3400,
        box_m: Vec3::new(90.0, 50.0, 110.0),
        half_width_m: 0.008,
    },
];
/// Nombre de gouttes qui tombent.
pub const DROPS: usize = CURTAINS[0].drops + CURTAINS[1].drops + CURTAINS[2].drops;
/// Éclaboussures sur la chaussée.
pub const SPLASHES: usize = 900;
/// Bouffées d'embruns derrière les roues.
pub const SPRAYS: usize = 44;
/// Quads du maillage.
pub const QUADS: usize = DROPS + SPLASHES + SPRAYS;
/// Part de la boîte dont le centre s'avance devant la caméra (`0.36` dans le shader).
pub const AHEAD_FRACTION: f32 = 0.36;
/// Temps de pose (s) : ce que parcourt une goutte pendant ce temps fait sa traînée.
pub const EXPOSURE_S: f32 = 1.0 / 50.0;
/// Marge de l'`Aabb` (m) : la plus longue traînée.
pub const AABB_MARGIN_M: f32 = 3.0;
/// Au-delà de cette période (s), le temps du shader repart de zéro : `temps × vitesse` reste petit, donc précis au
/// centimètre même après six heures. Le saut décale la phase de toutes les gouttes, ce qu'une pluie tirée au hasard ne
/// montre pas.
pub const TIME_WRAP_S: f64 = 600.0;

const RAIN_SHADER: Handle<Shader> = uuid_handle!("9c4e2f17-3a8b-4d65-b1e0-5f7a2c9d8e13");
const RAIN_SOURCE: &str = concat!(
    include_str!("../../../../../assets/shaders/cf-world-neon/weather_rain.wesl"),
    "\n",
    include_str!("../../../../../assets/shaders/cf-world-neon/field.wesl"),
    "\n",
    include_str!("../../../../../assets/shaders/cf-world-neon/atmosphere.wesl")
);
const RAIN_PATH: &str = "cf-world-neon/weather_rain.wesl";

/// Enregistre le shader de la pluie dans `Assets<Shader>`.
pub(super) fn embed_shader(shaders: &mut Assets<Shader>) {
    if let Err(error) = shaders.insert(RAIN_SHADER.id(), Shader::from_wesl(RAIN_SOURCE, RAIN_PATH)) {
        // Impossible avec un identifiant UUID ; si cela arrivait, la pluie resterait invisible plutôt que de couper le show.
        tracing::error!(%error, "shader de la pluie non enregistré");
    }
}

/// Uniformes de la pluie. Même ordre que la structure `Rain` de `weather_rain.wesl`.
#[derive(Debug, Clone, Copy, PartialEq, Default, ShaderType)]
pub struct RainParams {
    /// `xyz` : la voiture en repère rendu, `w` : densité de gouttes affichées, 0 → 1.
    pub car: Vec4,
    /// `x` : temps (s, replié sur [`TIME_WRAP_S`]), `yz` : vent (m/s, x et z), `w` : vitesse rapportée à la croisière.
    pub frame: Vec4,
    /// `xyz` : vitesse de la caméra (m/s), `w` : temps de pose (s).
    pub cam: Vec4,
    /// `xy` : sinus et cosinus du lacet de la voiture, `z` : sa présence, `w` : gain des embruns.
    pub heading: Vec4,
    /// Glace.
    pub ice: Vec4,
    /// Teinte d'ambiance.
    pub mood: Vec4,
    /// Les rideaux. `xyz` : boîte (m), `w` : demi-largeur d'une goutte (m).
    pub layers: [Vec4; 3],
}

/// Matériau de la pluie : additif, sans lumière, sans écriture de profondeur.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, PartialEq, Default)]
pub struct RainMaterial {
    /// Uniformes envoyés au shader.
    #[uniform(0)]
    pub params: RainParams,
    /// Le champ de la ville : les enseignes et les immeubles-vitrines éclairent les gouttes.
    #[uniform(1)]
    pub field: FieldParams,
    /// Les lampes de la route : phares, feux, gyrophares, panneaux.
    #[uniform(2)]
    pub lamps: RoadLamps,
    /// Les façades du premier rang : leurs néons teintent la pluie qui les frôle.
    #[uniform(3)]
    pub street: StreetParams,
    /// Le bloc `SceneLight` (`atmosphere.wesl`) : le pli du monde (C9). Recopié par l'atmosphère.
    #[uniform(9)]
    pub scene: crate::atmosphere::SceneLightParams,
}

crate::atmosphere::systems::scene_lit!(RainMaterial);

impl Material for RainMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(RAIN_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(RAIN_SHADER)
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Le ruban est tourné vers la caméra, mais son enroulement dépend de la vue : on ne cull rien. `depthWrite: false`
        // de Sillage : une goutte additive ne masque rien derrière elle.
        descriptor.primitive.cull_mode = None;
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = false.into();
        }
        Ok(())
    }
}

/// Marqueur de l'entité de la pluie.
#[derive(Component, Debug, Default, Clone, Copy)]
#[require(WorldLayer, AbsolutePosition)]
pub struct Rain;

/// Les graines des gouttes (`Math.random` de Sillage, ici un RNG à graine) : `xy` position dans la boîte, `z` vitesse et
/// phase de chute, `w` seuil de densité.
#[must_use]
pub fn rain_seeds(seed: u64) -> Vec<[f32; 4]> {
    let mut rng = Pcg32::seed_from_u64(seed);
    let mut unit = || (rng.next_u32() >> 8) as f32 / (1u32 << 24) as f32;
    (0..QUADS).map(|_| [unit(), unit(), unit(), unit()]).collect()
}

/// La sorte du quad `index` : rideau (0 à 2), éclaboussure (3) ou embruns (4). Même numérotation que `KIND_*` du shader.
fn kind(index: usize) -> u8 {
    let mut end = 0;
    for (kind, count) in [CURTAINS[0].drops, CURTAINS[1].drops, CURTAINS[2].drops, SPLASHES]
        .into_iter()
        .enumerate()
    {
        end += count;
        if index < end {
            return kind as u8;
        }
    }
    4
}

/// Le maillage de la pluie : un quad par pièce, sommets nuls, coin et sorte en `UV_0`, graine en `COLOR`.
#[must_use]
pub fn rain_mesh(seeds: &[[f32; 4]]) -> Mesh {
    let corners = [[-1.0_f32, 0.0], [1.0, 0.0], [1.0, 1.0], [-1.0, 1.0]];
    let mut uv = Vec::with_capacity(seeds.len() * 4);
    let mut color = Vec::with_capacity(seeds.len() * 4);
    let mut indices = Vec::with_capacity(seeds.len() * 6);
    for (i, seed) in seeds.iter().enumerate() {
        let shift = 2.0 * f32::from(kind(i));
        uv.extend(corners.map(|[x, y]| [x, y + shift]));
        color.extend([*seed; 4]);
        let base = (i * 4) as u32;
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0_f32; 3]; seeds.len() * 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, color)
        .with_inserted_indices(Indices::U32(indices))
}

/// L'`Aabb` de la pluie, en repère de l'entité (posée sur la caméra) : le plus grand rideau, avancé dans toutes les directions.
#[must_use]
pub fn rain_aabb() -> Aabb {
    let widest = CURTAINS.iter().fold(Vec3::ZERO, |m, c| m.max(c.box_m));
    let half = widest * (0.5 + AHEAD_FRACTION) + Vec3::splat(AABB_MARGIN_M);
    Aabb {
        center: Vec3::ZERO.into(),
        half_extents: half.into(),
    }
}

/// Poignée du matériau de la pluie, pour le réécrire sans rien créer.
#[derive(Resource, Debug)]
pub struct RainRig {
    pub(super) material: Handle<RainMaterial>,
}

/// Crée l'entité de la pluie, une fois, au démarrage. Cachée au repos.
pub(super) fn spawn_rain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RainMaterial>>,
) {
    let material = materials.add(RainMaterial::default());
    commands.spawn((
        Name::new("pluie"),
        Rain,
        Mesh3d(meshes.add(rain_mesh(&rain_seeds(0x5a1_11a6e)))),
        MeshMaterial3d(material.clone()),
        rain_aabb(),
        // Sans lui, Bevy recalcule l'`Aabb` au chargement du maillage : un point, et la pluie n'est jamais dessinée.
        NoAutoAabb,
        Visibility::Hidden,
    ));
    commands.insert_resource(RainRig { material });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_pluie_se_plie_avec_le_monde() {
        // C9 : le bloc `SceneLight` est ajouté au bout du shader, et chaque goutte passe par `atmo_fold`.
        assert!(RAIN_SOURCE.ends_with(crate::atmosphere::ATMOSPHERE_WESL));
        assert!(RAIN_SOURCE.contains("position_world_to_clip(atmo_fold("));
    }

    #[test]
    fn le_shader_lit_les_memes_constantes() {
        assert!(RAIN_SOURCE.contains(&format!("const STREET_CELLS: i32 = {};", crate::road::STREET_CELLS)));
        assert!(RAIN_SOURCE.contains(&format!("const STREET_CELL_M: f32 = {:?};", crate::road::STREET_CELL_M)));
        assert!(RAIN_SOURCE.contains(&format!("array<vec4<f32>, {}>", crate::road::STREET_CELLS * 2)));
        assert!(RAIN_SOURCE.contains(&format!("array<vec4<f32>, {}>", crate::road::MAX_LAMPS)));
        assert!(RAIN_SOURCE.contains(&format!("box_size.xz * {AHEAD_FRACTION:?}")));
    }

    #[test]
    fn le_maillage_a_un_quad_par_piece_et_chaque_sorte_a_son_compte() {
        let mesh = rain_mesh(&rain_seeds(1));
        assert_eq!(mesh.count_vertices(), QUADS * 4);
        assert_eq!(mesh.indices().map(Indices::len), Some(QUADS * 6));
        let count = |k: u8| (0..QUADS).filter(|&i| kind(i) == k).count();
        let counts = [0, 1, 2, 3, 4].map(count);
        let drops = CURTAINS.map(|c| c.drops);
        assert_eq!(counts, [drops[0], drops[1], drops[2], SPLASHES, SPRAYS]);
    }

    #[test]
    fn les_graines_sont_deterministes_et_dans_zero_un() {
        let (a, b) = (rain_seeds(9), rain_seeds(9));
        assert_eq!(a, b);
        assert!(a.iter().flatten().all(|v| (0.0..1.0).contains(v)));
        assert_ne!(a, rain_seeds(10));
    }

    #[test]
    fn l_aabb_contient_l_oeil_et_chaque_rideau() {
        let half = Vec3::from(rain_aabb().half_extents);
        assert_eq!(Vec3::from(rain_aabb().center), Vec3::ZERO);
        for c in CURTAINS {
            let reach = c.box_m * (0.5 + AHEAD_FRACTION);
            assert!(half.cmpge(reach + 2.5).all(), "{half} {reach}");
        }
    }
}

//! Le matériau des tissus (`rider_cloth.wesl`) et leurs maillages, construits une fois à l'ouverture.
//!
//! Deux modes dans le même shader : un **ruban** ondule au vertex ([`super::wave`], sa longueur et sa phase dans le
//! `MeshTag`) ; la **cape** lit ses 64 points Verlet dans l'uniforme (le maillage n'est jamais réécrit : seul le bloc
//! d'uniformes change, par l'indice du sommet). Le tissu est éclairé par le bloc de scène de C3 (`atmosphere.wesl`) et
//! prend la brume ; son bord émissif, s'il varie avec la musique, arrive lissé par une pente bornée (règle 7).

use bevy::asset::{Asset, Assets, Handle, RenderAssetUsages, uuid_handle};
use bevy::camera::primitives::Aabb;
use bevy::math::{Vec3, Vec3A, Vec4};
use bevy::mesh::{Indices, Mesh, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::{Shader, ShaderRef};

use super::verlet::MAX_POINTS;

const SHADER: Handle<Shader> = uuid_handle!("5d0c7e93-1a4b-4f62-8e3d-b7a9c2f01e64");
const SOURCE: &str = concat!(
    include_str!("../../../../../assets/shaders/cf-world-neon/rider_cloth.wesl"),
    "\n",
    include_str!("../../../../../assets/shaders/cf-world-neon/atmosphere.wesl")
);
const PATH: &str = "cf-world-neon/rider_cloth.wesl";

/// Mode ruban (onde au vertex).
pub const MODE_RIBBON: f32 = 0.0;
/// Mode cape (points Verlet).
pub const MODE_CAPE: f32 = 1.0;
/// Sommets d'un ruban : en travers et le long.
pub const RIBBON_GRID: (usize, usize) = (3, 12);

/// Les uniformes d'un tissu. Même ordre que la structure `Cloth` de `rider_cloth.wesl`.
#[derive(Debug, Clone, Copy, PartialEq, ShaderType)]
pub struct ClothParams {
    /// x : `A` (m), y : phase (rad), z : `a2`, w : temps du bruit.
    pub wave: Vec4,
    /// x : `κ_u`, y : `κ_v` (tours par m), z : mode, w : colonnes de la cape.
    pub kappa: Vec4,
    /// xyz : accélération du personnage (repère rendu, m/s²), w : rangées de la cape.
    pub accel: Vec4,
    /// rgb : couleur du tissu.
    pub base: Vec4,
    /// rgb : bord émissif (intensité comprise), w : largeur du bord (part de la largeur).
    pub edge: Vec4,
    /// Points de la cape (repère du tissu).
    pub points: [Vec4; MAX_POINTS],
}

impl Default for ClothParams {
    fn default() -> Self {
        Self {
            wave: Vec4::ZERO,
            kappa: Vec4::ZERO,
            accel: Vec4::ZERO,
            base: Vec4::new(0.05, 0.05, 0.05, 1.0),
            edge: Vec4::ZERO,
            points: [Vec4::ZERO; MAX_POINTS],
        }
    }
}

/// Le matériau d'un tissu : un par pilote (ses rubans le partagent), un pour la cape.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, PartialEq, Default)]
pub struct ClothMaterial {
    /// Les uniformes de l'image.
    #[uniform(0)]
    pub params: ClothParams,
    /// L'éclairage de scène et la brume (C3).
    #[uniform(9)]
    pub scene: crate::atmosphere::SceneLightParams,
}

crate::atmosphere::systems::scene_lit!(ClothMaterial);

impl Material for ClothMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }

    /// Le passage de profondeur de Bevy ne voit pas l'onde : coupé, comme pour Hyper-Transit. Pas d'ombre (le monde
    /// n'est pas éclairé par des lumières qui en portent).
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
        // Un tissu se voit des deux côtés.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Enregistre le shader dans `Assets<Shader>`.
pub(crate) fn embed_shader(shaders: &mut Assets<Shader>) {
    if let Err(error) = shaders.insert(SHADER.id(), Shader::from_wesl(SOURCE, PATH)) {
        // Impossible avec un identifiant UUID ; les tissus resteraient invisibles plutôt que de couper le show.
        tracing::error!(%error, "shader des tissus non enregistré");
    }
}

/// Une grille `columns × rows` de sommets, `position(i, j)` ; UV `(i/(n−1), j/(m−1))`, normale +Z.
fn grid(columns: usize, rows: usize, position: impl Fn(f32, f32) -> Vec3) -> Mesh {
    let mut positions = Vec::with_capacity(columns * rows);
    let mut uvs = Vec::with_capacity(columns * rows);
    for j in 0..rows {
        for i in 0..columns {
            let (u, v) = (i as f32 / (columns - 1) as f32, j as f32 / (rows - 1) as f32);
            positions.push(position(u, v).to_array());
            uvs.push([u, v]);
        }
    }
    let mut indices = Vec::with_capacity((columns - 1) * (rows - 1) * 6);
    for j in 0..rows - 1 {
        for i in 0..columns - 1 {
            let a = (j * columns + i) as u32;
            let b = a + 1;
            let c = a + columns as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// Un ruban à plat dans son repère : `x` en travers (centré), `−y` le long, de 0 à `length_m`.
#[must_use]
pub fn ribbon_mesh(length_m: f32, width_m: f32) -> Mesh {
    grid(RIBBON_GRID.0, RIBBON_GRID.1, |u, v| {
        Vec3::new((u - 0.5) * width_m, -v * length_m, 0.0)
    })
}

/// La grille d'une cape `columns × rows` : les positions viennent des uniformes, celles du maillage ne servent qu'au
/// nombre et à l'ordre des sommets (l'`Aabb` est posée à part, [`cape_aabb`]).
#[must_use]
pub fn cape_mesh(columns: usize, rows: usize) -> Mesh {
    grid(columns, rows, |u, v| Vec3::new(u - 0.5, -v, 0.0))
}

/// L'`Aabb` d'un ruban : sa pose de repos élargie de la portée de l'onde (`wave::reach`).
#[must_use]
pub fn ribbon_aabb(length_m: f32, width_m: f32, reach_m: f32) -> Aabb {
    Aabb {
        center: Vec3A::new(0.0, -0.5 * length_m, 0.0),
        half_extents: Vec3A::new(0.5 * width_m + reach_m, 0.5 * length_m + reach_m, reach_m),
    }
}

/// L'`Aabb` de la cape : une boule de la longueur de la cape autour du milieu des épaules (aucun point ne s'en éloigne
/// de plus, `verlet::Cape::reach`), plus la demi-largeur des épaules.
#[must_use]
pub fn cape_aabb(shoulder_mid: Vec3, length_m: f32, half_width_m: f32) -> Aabb {
    let r = length_m + half_width_m + 0.05;
    Aabb {
        center: Vec3A::from(shoulder_mid),
        half_extents: Vec3A::splat(r),
    }
}

/// Le `MeshTag` d'un ruban : phase `h` (8 bits) et longueur en mm (16 bits).
#[must_use]
pub fn ribbon_tag(length_m: f32, phase: f32) -> u32 {
    let h = (phase.fract() * 256.0) as u32 & 0xff;
    let mm = ((length_m * 1000.0).round() as u32).min(0xffff);
    h | mm << 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_tag_garde_phase_et_longueur() {
        let t = ribbon_tag(0.45, 0.25);
        assert_eq!(t & 0xff, 64);
        assert_eq!(t >> 8, 450);
    }

    #[test]
    fn la_grille_de_cape_a_un_sommet_par_point() {
        let m = cape_mesh(6, 10);
        assert_eq!(m.count_vertices(), 60);
        assert_eq!(m.indices().map(Indices::len), Some(5 * 9 * 6));
    }

    #[test]
    fn l_aabb_du_ruban_contient_toute_l_onde() {
        let a = ribbon_aabb(0.6, 0.2, 0.1);
        assert!((a.half_extents.z - 0.1).abs() < 1e-6 && a.half_extents.y >= 0.4);
    }
}

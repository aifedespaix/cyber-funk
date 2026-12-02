//! Le pli du monde côté monde (C9, DA §5 idée n° 3) : l'uniforme du bloc `SceneLight`, le vertex plié des matériaux
//! qui n'ont pas de vertex à eux (route, enseignes, brumes) et le passage de profondeur plié de la route. La formule et
//! le culling sont dans `cf_render::culling::fold`.

use bevy::asset::{Assets, Handle, uuid_handle};
use bevy::math::Vec4;
use bevy::shader::Shader;
use cf_render::{culling::FoldTuning, culling::WorldFold};

use super::light::ATMOSPHERE_WESL;

/// Le vertex standard plié (`fold_vertex.wesl` + `atmosphere.wesl`).
pub const FOLD_VERTEX_SHADER: Handle<Shader> = uuid_handle!("3f7c2e19-8a54-4d0b-b6e1-0c9a5d7f2b83");
const FOLD_VERTEX_PATH: &str = "cf-world-neon/fold_vertex.wesl";
pub(super) const FOLD_VERTEX_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/cf-world-neon/fold_vertex.wesl"),
    "\n",
    include_str!("../../../../assets/shaders/cf-world-neon/atmosphere.wesl")
);

/// Le passage de profondeur standard plié (`fold_prepass.wesl` + `atmosphere.wesl`) : la profondeur que la route écrit
/// pour l'occlusion est celle de la route pliée.
pub const FOLD_PREPASS_SHADER: Handle<Shader> = uuid_handle!("3f7c2e1a-8a54-4d0b-b6e1-0c9a5d7f2b84");
const FOLD_PREPASS_PATH: &str = "cf-world-neon/fold_prepass.wesl";
pub(super) const FOLD_PREPASS_SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/cf-world-neon/fold_prepass.wesl"),
    "\n",
    include_str!("../../../../assets/shaders/cf-world-neon/atmosphere.wesl")
);

/// Enregistre le vertex plié et le passage de profondeur plié (à l'ouverture).
pub(super) fn embed_shader(shaders: &mut Assets<Shader>) {
    debug_assert!(FOLD_VERTEX_SOURCE.ends_with(ATMOSPHERE_WESL));
    debug_assert!(FOLD_PREPASS_SOURCE.ends_with(ATMOSPHERE_WESL));
    for (handle, source, path) in [
        (&FOLD_VERTEX_SHADER, FOLD_VERTEX_SOURCE, FOLD_VERTEX_PATH),
        (&FOLD_PREPASS_SHADER, FOLD_PREPASS_SOURCE, FOLD_PREPASS_PATH),
    ] {
        if let Err(error) = shaders.insert(handle.id(), Shader::from_wesl(source, path)) {
            // Impossible avec un identifiant UUID ; au pire les matériaux pliés ne s'affichent pas, le show continue.
            tracing::error!(%error, path, "shader plié non enregistré");
        }
    }
}

/// Longueur maximale d'une arête de grand plan plié (m). Le pli est appliqué aux **sommets** : un plan de quatre coins
/// devient une corde droite au-dessus de la parabole de la route (à `κ_max`, 400 m de flèche au bout d'une nappe de
/// 1 500 m) et la recouvre. Une arête de longueur `L` s'écarte de la courbe d'au plus `κ_max·L²/8` : 1,1 cm à 15 m, sous
/// la hauteur des taches des projecteurs au-dessus de la chaussée (6 cm), qui sinon passeraient sous la corde de la route.
pub const FOLD_SEGMENT_M: f32 = 15.0;

/// Subdivisions d'un plan de côté `size_m` pour que ses arêtes restent sous [`FOLD_SEGMENT_M`] (`PlaneMeshBuilder`).
#[must_use]
pub fn fold_subdivisions(size_m: f32) -> u32 {
    // Côtés de quelques kilomètres au plus : la conversion ne déborde pas.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let segments = (size_m.max(0.0) / FOLD_SEGMENT_M).ceil() as u32;
    segments.saturating_sub(1)
}

/// Le champ `fold` du bloc `SceneLight` : `κ`, `1/R`, `z_max`, `T`.
#[must_use]
pub fn fold_uniform(fold: &WorldFold) -> Vec4 {
    let tuning = FoldTuning::default();
    Vec4::new(fold.kappa, fold.inv_radius, tuning.z_max, tuning.lateral)
}

/// Le carré unité du plan XY de `Rectangle::new(1.0, 1.0)` (normale +Z, `u` vers +x, `v` vers −y), découpé en
/// `cells × cells` cases : pour les quads qu'une échelle agrandit (ondes, lumières des astres), que le pli, appliqué aux
/// sommets, doit pouvoir courber. Mêmes UV aux coins que `Rectangle` : les motifs ne changent pas.
#[must_use]
#[allow(clippy::many_single_char_names)] // a, b, c, d : coins d'une case, comme `Rectangle`.
pub fn fold_quad(cells: u32) -> bevy::mesh::Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
    let n = cells.max(1);
    let side = n as usize + 1;
    let mut positions = Vec::with_capacity(side * side);
    let mut uvs = Vec::with_capacity(side * side);
    for row in 0..=n {
        for col in 0..=n {
            let (u, v) = (col as f32 / n as f32, row as f32 / n as f32);
            positions.push([u - 0.5, 0.5 - v, 0.0]);
            uvs.push([u, v]);
        }
    }
    let mut indices = Vec::with_capacity(6 * (n * n) as usize);
    let side = n + 1;
    for row in 0..n {
        for col in 0..n {
            let a = row * side + col;
            let (b, c, d) = (a + 1, a + side, a + side + 1);
            // Sens trigonométrique vu de +Z, comme `Rectangle`.
            indices.extend([a, c, b, b, c, d]);
        }
    }
    let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

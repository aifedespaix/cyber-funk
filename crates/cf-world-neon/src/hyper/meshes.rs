//! Les maillages du quartier, créés une fois au démarrage : le tube unité (paroi, nervures, horizon) et le ruban d'arc.
//! Le pavé unité, le disque et le tore viennent des primitives de Bevy.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};

/// Segments du tour du tube : multiple de 6 et de 8 (la section morphe de l'hexagone à l'octogone).
pub const TUBE_AROUND: u32 = 48;
/// Segments le long du tube.
pub const TUBE_ALONG: u32 = 8;
/// Segments le long d'un arc.
pub const ARC_SEGMENTS: u32 = 32;
/// Demi-largeur du ruban d'arc (m).
pub const ARC_HALF_WIDTH_M: f32 = 0.35;

/// Le tube unité : cercle de rayon 1 en xy, z de −0,5 à 0,5, normales vers l'extérieur, enroulement direct vu du
/// dehors. `uv.x` : le tour (0..1), `uv.y` : la longueur (0..1).
#[must_use]
pub fn tube() -> Mesh {
    let (around, along) = (TUBE_AROUND, TUBE_ALONG);
    let mut positions = Vec::with_capacity(((around + 1) * (along + 1)) as usize);
    let mut normals = Vec::with_capacity(positions.capacity());
    let mut uvs = Vec::with_capacity(positions.capacity());
    for j in 0..=along {
        let v = j as f32 / along as f32;
        for i in 0..=around {
            let u = i as f32 / around as f32;
            let (s, c) = (u * std::f32::consts::TAU).sin_cos();
            positions.push([c, s, v - 0.5]);
            normals.push([c, s, 0.0]);
            uvs.push([u, v]);
        }
    }
    let mut indices = Vec::with_capacity((around * along * 6) as usize);
    let at = |i: u32, j: u32| j * (around + 1) + i;
    for j in 0..along {
        for i in 0..around {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// Le ruban d'un arc : x de 0 à 1 (de P0 à P1), y de ±[`ARC_HALF_WIDTH_M`], normale +z.
#[must_use]
pub fn arc_strip() -> Mesh {
    let segments = ARC_SEGMENTS;
    let mut positions = Vec::with_capacity(((segments + 1) * 2) as usize);
    let mut uvs = Vec::with_capacity(positions.capacity());
    for i in 0..=segments {
        let u = i as f32 / segments as f32;
        for (k, y) in [-ARC_HALF_WIDTH_M, ARC_HALF_WIDTH_M].into_iter().enumerate() {
            positions.push([u, y, 0.0]);
            uvs.push([u, k as f32]);
        }
    }
    let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
    let mut indices = Vec::with_capacity((segments * 6) as usize);
    for i in 0..segments {
        let (a, b, c, d) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        indices.extend_from_slice(&[a, c, b, b, c, d]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// Triangles du tube unité (budgets).
pub const TUBE_TRIANGLES: u32 = TUBE_AROUND * TUBE_ALONG * 2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::panic, reason = "un test : maillage mal formé")]
    fn le_tube_a_ses_normales_vers_l_exterieur_et_son_enroulement_direct() {
        let mesh = tube();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("positions absentes");
        };
        let Some(Indices::U32(idx)) = mesh.indices() else {
            panic!("indices absents")
        };
        assert_eq!(idx.len() as u32, TUBE_TRIANGLES * 3);
        for tri in idx.chunks(3) {
            let [a, b, c] = [p[tri[0] as usize], p[tri[1] as usize], p[tri[2] as usize]].map(bevy::math::Vec3::from);
            let normal = (b - a).cross(c - a);
            let center = (a + b + c) / 3.0;
            assert!(
                normal.dot(bevy::math::Vec3::new(center.x, center.y, 0.0)) > 0.0,
                "triangle retourné"
            );
        }
        assert_eq!(arc_strip().count_vertices(), (ARC_SEGMENTS as usize + 1) * 2);
    }
}

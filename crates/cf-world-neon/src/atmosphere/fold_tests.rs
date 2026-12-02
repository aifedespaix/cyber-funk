//! Pli du monde, éléments restants (C9, suite) : les grands plans prennent le vertex plié, et leur maillage est assez fin
//! pour que le pli, appliqué aux seuls sommets, suive la courbe ; le ciel, lui, ne se plie pas.

use bevy::math::{Vec2, Vec3};
use bevy::mesh::{Mesh, MeshBuilder, Meshable, VertexAttributeValues};
use bevy::pbr::Material;
use bevy::prelude::Plane3d;
use bevy::shader::ShaderRef;
use cf_render::culling::fold::fold_view;
use cf_render::{culling::FoldTuning, culling::WorldFold};

use super::fold::{
    FOLD_PREPASS_SHADER, FOLD_PREPASS_SOURCE, FOLD_VERTEX_SHADER, FOLD_VERTEX_SOURCE, fold_subdivisions,
};
use super::light::ATMOSPHERE_WESL;
use crate::road::{LENGTH_M, RoadMaterial, road_mesh};
use crate::weather::{HazeMaterial, MistMaterial};

fn is(shader: &ShaderRef, handle: &bevy::asset::Handle<bevy::shader::Shader>) -> bool {
    matches!(shader, ShaderRef::Handle(h) if h == handle)
}

#[test]
fn la_route_et_les_brumes_prennent_le_vertex_plie() {
    assert!(is(&RoadMaterial::vertex_shader(), &FOLD_VERTEX_SHADER));
    assert!(is(&MistMaterial::vertex_shader(), &FOLD_VERTEX_SHADER));
    assert!(is(&HazeMaterial::vertex_shader(), &FOLD_VERTEX_SHADER));
    // Pli du monde, fin : les matériaux sans vertex à eux prennent aussi le vertex plié.
    assert!(is(
        &crate::dropfx::DropRingMaterial::vertex_shader(),
        &FOLD_VERTEX_SHADER
    ));
    assert!(is(
        &crate::meteors::material::MeteorFxMaterial::vertex_shader(),
        &FOLD_VERTEX_SHADER
    ));
    assert!(is(
        &crate::graffiti::holo_material::HoloMaterial::vertex_shader(),
        &FOLD_VERTEX_SHADER
    ));
    // Le passage de profondeur de la route se plie aussi : l'occlusion GPU voit la route où elle est dessinée.
    assert!(is(&RoadMaterial::prepass_vertex_shader(), &FOLD_PREPASS_SHADER));
    assert!(FOLD_VERTEX_SOURCE.ends_with(ATMOSPHERE_WESL));
    assert!(FOLD_PREPASS_SOURCE.ends_with(ATMOSPHERE_WESL));
}

#[test]
fn le_ciel_ne_se_plie_pas() {
    // Le ciel est dans la couche de fond, à l'infini, sous sa propre caméra : le pli (une flèche bornée à `z_max`, en
    // repère de la caméra du monde) n'a pas de sens pour lui. La route monte **vers** un ciel immobile.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/shaders/cf-world-neon/");
    for file in [
        "sky_dome.wesl",
        "sky_stars.wesl",
        "sky_aurora.wesl",
        "sky_planet.wesl",
        "sky_ring.wesl",
        "sky_streak.wesl",
    ] {
        let text = std::fs::read_to_string(format!("{dir}{file}")).unwrap_or_default();
        assert!(!text.is_empty(), "{file} introuvable");
        assert!(!text.contains("atmo_fold"), "{file} se plie");
    }
}

/// Le plus grand écart vertical (m) entre le maillage plié aux sommets (ce que dessine le GPU) et le pli exact, sur les
/// milieux des arêtes et les centres des triangles, au pli maximal. Le maillage est posé en repère caméra, à `offset` ;
/// les triangles qui passent au-delà de la profondeur `reach` sont ignorés.
fn worst_gap(mesh: &Mesh, offset: Vec3, reach: f32) -> f32 {
    let tuning = FoldTuning::default();
    let fold = WorldFold::at(1.0, &tuning);
    let points: Vec<Vec3> = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(positions)) => {
            positions.iter().map(|p| Vec3::from_array(*p) + offset).collect()
        }
        _ => Vec::new(),
    };
    let indices: Vec<usize> = mesh.indices().map_or_default(|i| i.iter().collect());
    assert_ne!(indices.len(), 0, "maillage sans triangles");
    assert_ne!(points.len(), 0, "maillage sans positions");
    let mut worst = 0.0f32;
    for tri in indices.as_chunks::<3>().0 {
        let [a, b, c] = [points[tri[0]], points[tri[1]], points[tri[2]]];
        if [a, b, c].iter().any(|p| -p.z > reach) {
            continue;
        }
        let folded = [a, b, c].map(|p| fold_view(p, &fold, &tuning));
        for (p, q, fp, fq) in [
            (a, b, folded[0], folded[1]),
            (b, c, folded[1], folded[2]),
            (c, a, folded[2], folded[0]),
        ] {
            let exact = fold_view((p + q) / 2.0, &fold, &tuning);
            worst = worst.max((((fp + fq) / 2.0) - exact).length());
        }
        let exact = fold_view((a + b + c) / 3.0, &fold, &tuning);
        worst = worst.max(((folded[0] + folded[1] + folded[2]) / 3.0 - exact).length());
    }
    worst
}

/// Le repère du plan de la route vu de la caméra de poursuite : objectif 7 m au-dessus et 14 m derrière la voiture,
/// plan centré `AHEAD_M` devant elle (`road::systems::follow_focus`).
fn road_offset() -> Vec3 {
    Vec3::new(0.0, -7.0, -14.0 - crate::road::AHEAD_M as f32)
}

#[test]
fn la_route_pliee_suit_la_courbe_a_un_centimetre_pres() {
    let gap = worst_gap(&road_mesh(), road_offset(), f32::INFINITY);
    // Sous la moitié de la hauteur des taches des projecteurs : elles restent au-dessus de la chaussée.
    assert!(gap < crate::beams::field::TARGET_Y_M as f32 / 2.0, "écart {gap} m");
    // Le contre-exemple : le plan de quatre coins d'avant, dont la corde passait au-dessus de la caméra.
    let flat = Plane3d::new(Vec3::Y, Vec2::new(crate::route::ROAD_HALF_WIDTH_M, LENGTH_M / 2.0))
        .mesh()
        .build();
    assert!(worst_gap(&flat, road_offset(), f32::INFINITY) > 50.0);
}

#[test]
fn les_nappes_de_brume_pliees_restent_sous_et_sur_la_route() {
    use crate::weather::{haze, mist};
    let plane = |size: f32| {
        Plane3d::new(Vec3::Y, Vec2::splat(size / 2.0))
            .mesh()
            .subdivisions(fold_subdivisions(size))
            .build()
    };
    // Nappe du dessous, 50 m sous la route, centrée à 0,3 côté devant la voiture. Elle dépasse `z_max` (1 000 m), où la
    // flèche cesse de croître : la pente y casse (de `2·κ·z_max` à 0) et une arête à cheval s'écarte de 2 m. C'est
    // au-delà de la portée de la brume (`FoldTuning::z_max`), donc invisible : on mesure en deçà.
    let mist_offset = Vec3::new(0.0, -57.0, -14.0 - mist::SIZE_M * mist::AHEAD_FRACTION as f32);
    let reach = FoldTuning::default().z_max - super::fold::FOLD_SEGMENT_M;
    let gap = worst_gap(&plane(mist::SIZE_M), mist_offset, reach);
    assert!(gap < 0.05, "nappe : {gap} m");
    // Voiles bas : le plus bas est à 35 cm de la chaussée, il ne doit ni la traverser ni s'en décoller.
    let haze_offset = Vec3::new(0.0, -7.0 + 0.35, -14.0 - haze::SIZE_M * haze::AHEAD_FRACTION as f32);
    let gap = worst_gap(&plane(haze::SIZE_M), haze_offset, f32::INFINITY);
    assert!(gap < 0.05, "voiles : {gap} m");
}

#[test]
fn les_subdivisions_gardent_des_aretes_sous_le_pas() {
    for size in [18.0, 900.0, 1200.0, 1500.0] {
        let segments = fold_subdivisions(size) + 1;
        assert!(size / segments as f32 <= super::fold::FOLD_SEGMENT_M + 1e-3, "{size}");
    }
    assert_eq!(fold_subdivisions(0.0), 0);
}

#[test]
fn l_onde_du_drop_pliee_reste_sur_la_route() {
    use bevy::prelude::{Quat, Transform};
    // L'onde est posée sur la route au point du drop (la voiture, 14 m devant la caméra), carré de 32 m couché.
    let lay = Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(
        crate::dropfx::material::RING_HALF_M * 2.0,
        crate::dropfx::material::RING_HALF_M * 2.0,
        1.0,
    ));
    let at = Vec3::new(0.0, -7.0, -14.0);
    let gap = worst_gap(&crate::dropfx::rig::ring_mesh().transformed_by(lay), at, f32::INFINITY);
    assert!(gap < 0.01, "onde subdivisée : {gap} m");
    // Le carré de quatre coins d'avant : sa corde passait sous la route pliée.
    let flat = bevy::prelude::Rectangle::new(1.0, 1.0)
        .mesh()
        .build()
        .transformed_by(lay);
    assert!(worst_gap(&flat, at, f32::INFINITY) > 0.03);
}

#[test]
fn la_flaque_des_phares_pliee_reste_sur_la_route() {
    use crate::car::shapes::{POOL_DEPTH_M, POOL_WIDTH_M, pool};
    // Flaque posée à 4 cm de la chaussée, devant la voiture (elle-même à 14 m de la caméra).
    let at = Vec3::new(0.0, -7.0 + 0.04, -14.0 - 3.5);
    let gap = worst_gap(&pool(POOL_WIDTH_M, POOL_DEPTH_M, -1.0), at, f32::INFINITY);
    assert!(gap < 0.01, "flaque : {gap} m");
}

#[test]
fn le_quad_decoupe_garde_les_uv_et_le_sens_du_rectangle() {
    use bevy::prelude::Rectangle;
    let uv_at = |mesh: &Mesh, p: [f32; 3]| -> Option<[f32; 2]> {
        let (Some(VertexAttributeValues::Float32x3(pos)), Some(VertexAttributeValues::Float32x2(uv))) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_UV_0),
        ) else {
            return None;
        };
        pos.iter()
            .position(|q| Vec3::from_array(*q).distance(Vec3::from_array(p)) < 1e-5)
            .map(|i| uv[i])
    };
    let rect = Rectangle::new(1.0, 1.0).mesh().build();
    let quad = super::fold::fold_quad(6);
    for corner in [[0.5, 0.5, 0.0], [-0.5, 0.5, 0.0], [-0.5, -0.5, 0.0], [0.5, -0.5, 0.0]] {
        assert_eq!(uv_at(&quad, corner), uv_at(&rect, corner), "coin {corner:?}");
        assert!(uv_at(&quad, corner).is_some());
    }
    // Chaque triangle regarde vers +Z, comme ceux du rectangle.
    let pos: Vec<Vec3> = match quad.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(p)) => p.iter().map(|p| Vec3::from_array(*p)).collect(),
        _ => Vec::new(),
    };
    let indices: Vec<usize> = quad.indices().map_or_default(|i| i.iter().collect());
    assert_eq!(indices.len(), 6 * 36);
    for t in indices.as_chunks::<3>().0 {
        assert!((pos[t[1]] - pos[t[0]]).cross(pos[t[2]] - pos[t[0]]).z > 0.0);
    }
}

#[test]
fn un_faisceau_long_tranche_suit_le_pli() {
    use bevy::prelude::{Quat, Transform};
    // Faisceau de 60 m, d'un mât à 10 m de haut vers la route 60 m plus loin (presque dans l'axe de visée : c'est le
    // long de la profondeur que la flèche courbe).
    let dir = Vec3::new(0.0, -10.0, -59.0).normalize();
    let pose = Transform::from_rotation(Quat::from_rotation_arc(Vec3::Y, dir)).with_scale(Vec3::new(1.0, 60.0, 1.0));
    let mesh = crate::beams::rig::cone_mesh().transformed_by(pose);
    let gap = worst_gap(&mesh, Vec3::new(4.0, 3.0, -40.0), f32::INFINITY);
    assert!(gap < 0.01, "faisceau : {gap} m");
    // Deux anneaux (l'ancien cône) : la corde s'écartait de κ·L²/8 ≈ 18 cm au milieu.
    let kappa = FoldTuning::default().kappa_max;
    assert!(kappa * 60.0 * 60.0 / 8.0 > 0.15);
    assert!(kappa * (60.0 / crate::beams::rig::CONE_SLICES as f32).powi(2) / 8.0 < 0.005);
}

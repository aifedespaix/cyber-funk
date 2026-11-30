// Le passage de profondeur standard de Bevy (`bevy_pbr::prepass`, sans morphes ni peau), plus le pli du monde (C9, DA §5
// idée n° 3) : pour les matériaux du monde plié par `fold_vertex.wesl` qui écrivent leur profondeur (la route). Sans lui,
// la profondeur écrite par le passage de préparation serait celle de la route à plat, pas celle du dessin : l'occlusion
// GPU de la caméra du monde et le test de profondeur verraient une route fantôme sous la route pliée. `atmosphere.wesl`
// est ajouté au bout (bloc `SceneLight`, `atmo_fold`). Le pli ne change pas la profondeur d'un sommet, il le déplace
// en hauteur et sur le côté : c'est bien la position projetée, donc ce passage, qui doit le suivre.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    out.position = position_world_to_clip(atmo_fold(out.world_position.xyz, view.world_from_view));

@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;

@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex_in.instance_index);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, vertex_in.instance_index);

@if(VERTEX_COLORS)
    out.color = vertex.color;

    // Vecteurs de mouvement : la route ne bouge pas d'une image à l'autre dans son repère (seule l'origine flottante
    // la recale) ; même choix que `facade_prepass.wesl`.
@if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = out.world_position;

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;

@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index, world_from_local[3]);

    return out;
}

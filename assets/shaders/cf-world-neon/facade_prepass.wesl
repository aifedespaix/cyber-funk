// Passage de profondeur des façades (occlusion GPU de la caméra du monde).
//
// Même déplacement que le vertex shader de `facade.wesl` (les tours « poussent » du sol entre 300 et 440 m) : sans lui, la
// profondeur écrite ne serait pas celle du dessin, et les tours encore à demi enfoncées s'occulteraient à tort.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::{get_world_from_local, get_tag};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};

// Début du bloc d'uniformes de `facade.wesl` (mêmes champs, même ordre) jusqu'à `weather`, `motion` compris : on y lit la
// chute des tours (`weather.w`), le temps (`frame.x`) et le drapeau de qualité basse (`motion.w`).
struct FacadePrefix {
    ink: vec4<f32>,
    ice: vec4<f32>,
    amber: vec4<f32>,
    haze: vec4<f32>,
    mist: vec4<f32>,
    scan: vec4<f32>,
    cycle: array<vec4<f32>, 16>,
    frame: vec4<f32>,
    audio: vec4<f32>,
    weather: vec4<f32>,
    power: vec4<f32>,
    texture: vec4<f32>,
    tempers: array<vec4<f32>, 16>,
    motion: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> facade: FacadePrefix;

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);
    let m = get_world_from_local(vertex_in.instance_index);
    // Mêmes déformations d'archétype que le dessin (`facade_deform.wesl`, ajouté au bout de ce fichier).
    let size = vec3<f32>(length(m[0].xyz), length(m[1].xyz), length(m[2].xyz));
    let deformed = deform_local(vertex.position, get_tag(vertex_in.instance_index), size, m[3].y, m[3].xz, facade.frame.x, facade.audio.y, facade.frame.z, facade.frame.w);
    var wp = m * vec4<f32>(deformed, 1.0);
    let vista = 1.0 + 1.6 * smoothstep(35.0, 140.0, view.world_position.y);
    wp.y *= 1.0 - smoothstep(300.0 * vista, 440.0 * vista, distance(wp.xz, view.world_position.xz));
    wp = collapse_apply(wp, m[3].xz, facade.weather.w, facade.frame.x, facade.motion.w < 0.5 && facade.motion.y > 0.0);
    out.world_position = wp;
    out.position = position_world_to_clip(atmo_fold(wp.xyz, view.world_from_view));
@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS)
    out.world_normal = normalize((m * vec4<f32>(vertex.normal, 0.0)).xyz);
@if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = wp;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
    return out;
}

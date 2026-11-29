// Les tissus des tenues (C8, P2 §4.2) : rubans qui ondulent au vertex et cape Verlet, dans le même shader.
//
// Ruban : posé à plat dans son repère (x en travers, −y le long, normale +z). Miroir en Rust : `rider/outfit/wave.rs`
// (même déplacement, même anti-pénétration, même normale analytique ; un test la compare aux différences finies).
// Sa longueur (mm) et sa phase `h` sont dans le `MeshTag`. Cape : les points viennent de l'uniforme, par l'indice du
// sommet ; la normale est prise sur les voisins de la grille.
//
// Le tissu est éclairé par le bloc de scène de C3 (principale, remplissage, contre-jour) et prend la brume. Son bord
// émissif arrive déjà lissé par une pente bornée (règle 7) : le shader ne lit aucun signal audio brut.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::{get_world_from_local, get_tag};
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Même ordre que `ClothParams` (Rust).
struct Cloth {
    wave: vec4<f32>,
    kappa: vec4<f32>,
    accel: vec4<f32>,
    base: vec4<f32>,
    edge: vec4<f32>,
    points: array<vec4<f32>, 64>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> cloth: Cloth;

const TAU: f32 = 6.2831853;
const INERTIA_TAU: f32 = 0.12;
const MAX_ACCEL: f32 = 10.0;
const NOISE_FREQ: f32 = 2.5;
const PENETRATION: f32 = 0.2;

struct ClothVertex {
    @builtin(instance_index) instance_index: u32,
    @builtin(vertex_index) vertex_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct ClothVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

// `N2` et ses dérivées (x, y) : deux sinus, comme `wave.rs`.
fn noise(x: f32, y: f32, t: f32) -> vec3<f32> {
    let a = vec2<f32>(TAU * 1.3, TAU * 0.7);
    let b = vec2<f32>(TAU * -0.8, TAU * 1.6);
    let p1 = a.x * x + a.y * y + t;
    let p2 = b.x * x + b.y * y - 1.4 * t + 1.7;
    return 0.5 * vec3<f32>(sin(p1) + sin(p2), a.x * cos(p1) + b.x * cos(p2), a.y * cos(p1) + b.y * cos(p2));
}

fn clamp_length(v: vec3<f32>, max_len: f32) -> vec3<f32> {
    let l = length(v);
    return select(v, v * (max_len / l), l > max_len);
}

fn point(i: u32) -> vec3<f32> {
    return cloth.points[min(i, 63u)].xyz;
}

@vertex
fn vertex(v: ClothVertex) -> ClothVarying {
    let m = get_world_from_local(v.instance_index);
    let rot = mat3x3<f32>(normalize(m[0].xyz), normalize(m[1].xyz), normalize(m[2].xyz));
    var local = v.position;
    var n = vec3<f32>(0.0, 0.0, 1.0);
    if cloth.kappa.z < 0.5 {
        let tag = get_tag(v.instance_index);
        let len = max(f32(tag >> 8u) * 0.001, 0.01);
        let h = f32(tag & 255u) / 256.0;
        let su = v.position.x;
        let sv = -v.position.y;
        let att = clamp(v.uv.y, 0.0, 1.0);
        let dm = 1.0 / len;
        let ku = TAU * cloth.kappa.x;
        let kv = TAU * cloth.kappa.y;
        let arg = ku * su + kv * sv - cloth.wave.y + TAU * h;
        let nz = noise(su * NOISE_FREQ, sv * NOISE_FREQ, 0.7 * cloth.wave.w);
        let a2 = cloth.wave.z;
        let amp = cloth.wave.x;
        let shape = sin(arg) + a2 * nz.x;
        let d = amp * att * shape;
        let du = amp * att * (ku * cos(arg) + a2 * NOISE_FREQ * nz.y);
        let dv = amp * (dm * shape + att * (kv * cos(arg) + a2 * NOISE_FREQ * nz.z));
        // L'inertie, dans le repère du ruban : le tissu traîne derrière les accélérations du personnage.
        let inertia = -INERTIA_TAU * INERTIA_TAU * (transpose(rot) * clamp_length(cloth.accel.xyz, MAX_ACCEL));
        var delta = vec3<f32>(0.0, 0.0, d) + inertia * att;
        let floor_z = -PENETRATION * amp;
        let clipped = delta.z < floor_z;
        delta.z = max(delta.z, floor_z);
        local = v.position + delta;
        let nu = select(du, 0.0, clipped);
        let nv = select(dv + inertia.z * dm, 0.0, clipped);
        let pu = vec3<f32>(1.0, 0.0, nu);
        let pv = vec3<f32>(inertia.x * dm, -1.0 + inertia.y * dm, nv);
        n = normalize(cross(pv, pu));
    } else {
        let cols = u32(cloth.kappa.w + 0.5);
        let rows = u32(cloth.accel.w + 0.5);
        let i = v.vertex_index % cols;
        let j = v.vertex_index / cols;
        local = point(v.vertex_index);
        let left = point(j * cols + max(i, 1u) - 1u);
        let right = point(j * cols + min(i + 1u, cols - 1u));
        let up = point((max(j, 1u) - 1u) * cols + i);
        let down = point(min(j + 1u, rows - 1u) * cols + i);
        let c = cross(down - up, right - left);
        n = select(vec3<f32>(0.0, 0.0, 1.0), normalize(c), dot(c, c) > 1e-12);
    }
    var out: ClothVarying;
    out.world = (m * vec4<f32>(local, 1.0)).xyz;
    out.normal = normalize(rot * n);
    out.uv = v.uv;
    out.clip = position_world_to_clip(atmo_fold(out.world, view.world_from_view));
    return out;
}

@fragment
fn fragment(in: ClothVarying, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let cam = view.world_position;
    let v = normalize(cam - in.world);
    let n = select(-in.normal, in.normal, front);
    // Sans bloc de scène (démos, tests) : une lumière de repli, pour que le tissu ne soit pas noir.
    var key_dir = scene.dir_key.xyz;
    var key = scene.c_key.rgb;
    var fill = scene.c_fill.rgb;
    if dot(key_dir, key_dir) < 0.25 {
        key_dir = normalize(vec3<f32>(0.4, 0.8, 0.3));
        key = vec3<f32>(0.9);
        fill = vec3<f32>(0.25);
    }
    let wrap = 0.5 + 0.5 * dot(n, key_dir);
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0);
    var col = cloth.base.rgb * (fill + key * wrap * wrap) + cloth.base.rgb * scene.c_rim.rgb * rim;
    // Le bord émissif : les côtés et le bout libre du tissu.
    let side = abs(in.uv.x * 2.0 - 1.0);
    let edge = smoothstep(1.0 - cloth.edge.w, 1.0, max(side, in.uv.y));
    col += cloth.edge.rgb * edge;
    return vec4<f32>(atmo_fog(col, in.world, cam), 1.0);
}

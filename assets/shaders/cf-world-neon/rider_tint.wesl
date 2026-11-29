// Teinte de carrosserie des motos et de leurs pilotes : la couleur visée remplace celle de la texture, en gardant la
// luminance de la texture (usure, reliefs, ombres peintes). Le métal, la rugosité et les normales ne sont pas touchés :
// seule la couleur de base change, et seulement dans le masque (canal R de la texture d'occlusion) ou sur tout le matériau
// quand il n'y en a pas.
//
// Pourquoi par luminance et pas par décalage de teinte (la peinture de la voiture) : les carrosseries des motos sont
// grises ou brunes, sans teinte à décaler.
//
// Tenues (C8, P2 §4) : sur le matériau de peinture d'un pilote (`outfit.seam.w = 1`), la tenue remplace la couleur et la
// rugosité dans le masque et ajoute ses coutures lumineuses (P2 §4.1) et ses effets propres en émissif. Miroir en Rust :
// `rider/outfit/seam.rs`. Les coutures sont des bandes procédurales dans le repère du corps (`outfit.body_from_world`) ;
// `u_s` est la distance au sternum. Tout ce qui varie avec la musique arrive déjà borné : le kick et les transitoires
// par le limiteur photosensible (`kick` et `transient` de `drive` et `fx`), les enveloppes et le spectre par une pente
// bornée ; le chenillard passe au plus 3 fois par seconde en un point.
//
// Le shader reprend le fragment de `pbr.wesl` de Bevy et ne modifie que l'entrée PBR avant l'éclairage.

import bevy_pbr::render::{
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
};

// `tint` : rgb couleur visée (lumière linéaire), w masque présent (1) ou non (0).
// `params` : x luminance moyenne de la peinture d'origine, y luminosité de la couleur visée, z force (0 : rien).
struct Tint {
    tint: vec4<f32>,
    params: vec4<f32>,
}

// Même ordre que `OutfitParams` (Rust, `rider/tint.rs`).
struct Outfit {
    body_from_world: mat4x4<f32>,
    // xyz sternum (repère corps, m), w longueur des coutures `L_c`.
    sternum: vec4<f32>,
    // xyz haut de la tête, w hauteur du corps.
    head: vec4<f32>,
    // rgb couleur des coutures, w tenue présente (1).
    seam: vec4<f32>,
    // rgb second accent, w rugosité du tissu.
    accent: vec4<f32>,
    // x motif, y pas (m), z demi-largeur (m), w taille (y).
    pattern: vec4<f32>,
    // I0, I_k, I_s, I_φ.
    gains: vec4<f32>,
    // x pertes κ, y I_bout, z σ_p, w I_max.
    fibre: vec4<f32>,
    // visière, soleil dans le dos, iridescence, bord.
    extras: vec4<f32>,
    // x cartouches, y vu-mètre.
    extras2: vec4<f32>,
    // x phase du chenillard (tours), y kick limité, z part du chenillard, w E_s (lissé).
    drive: vec4<f32>,
    kick_ages: vec4<f32>,
    // x env(LM), y env(HM), z env(SB), w phase de mesure.
    env: vec4<f32>,
    // x transitoire limité.
    fx: vec4<f32>,
    spectrum: array<vec4<f32>, 8>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> tint: Tint;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var mask_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var mask_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> outfit: Outfit;

const TAU: f32 = 6.2831853;
const KICK_SPEED: f32 = 3.0;
const KICK_TAU: f32 = 0.25;
const KICK_SIGMA: f32 = 0.08;
const TIP_LENGTH: f32 = 0.02;
// Rayon du cylindre sur lequel les coutures verticales sont réparties (m).
const WRAP_RADIUS: f32 = 0.18;

fn band(i: u32) -> f32 {
    let v = outfit.spectrum[min(i, 31u) / 4u];
    let k = min(i, 31u) % 4u;
    return select(select(select(v.w, v.z, k == 2u), v.y, k == 1u), v.x, k == 0u);
}

// `Ŝ(f(u_s))` : bande `31·x`, interpolée.
fn spectrum_at(x: f32) -> f32 {
    let b = clamp(x, 0.0, 1.0) * 31.0;
    let i = min(u32(floor(b)), 30u);
    let f = b - f32(i);
    return mix(band(i), band(i + 1u), f);
}

fn kick_wave(u: f32) -> f32 {
    var w = 0.0;
    for (var i = 0; i < 4; i++) {
        let age = outfit.kick_ages[i];
        let x = (u - KICK_SPEED * age) / KICK_SIGMA;
        w += exp(-x * x) * exp(-age / KICK_TAU);
    }
    return min(w, 1.0);
}

fn stripes(x: f32, pitch: f32) -> f32 {
    return abs(fract(x / pitch + 0.5) - 0.5) * pitch;
}

// Distance au bord d'une cellule hexagonale (circuit G08), coordonnées en pas.
fn hex_edge(p: vec2<f32>) -> f32 {
    let r = vec2<f32>(1.0, 1.7320508);
    let h = r * 0.5;
    let a = (p - r * floor(p / r)) - h;
    let b = (p - h - r * floor((p - h) / r)) - h;
    let g = select(b, a, dot(a, a) < dot(b, b));
    let q = abs(g);
    return 0.5 - max(dot(q, normalize(r)), q.x);
}

// La distance à la couture la plus proche (m), selon le motif.
fn seam_distance(q: vec3<f32>, rel: vec3<f32>) -> f32 {
    let kind = u32(outfit.pattern.x + 0.5);
    let pitch = max(outfit.pattern.y, 0.005);
    let around = atan2(rel.x, rel.z) * WRAP_RADIUS;
    let vertical = stripes(around, pitch);
    let rings = stripes(q.y - outfit.pattern.w, pitch);
    let yoke = abs(q.y - (outfit.sternum.y + 0.08));
    if kind == 0u {
        return min(vertical, yoke);
    }
    if kind == 1u {
        return vertical;
    }
    if kind == 2u {
        return rings;
    }
    if kind == 3u {
        return min(vertical, rings);
    }
    let cell = vec2<f32>(around, q.y) / pitch;
    if kind == 4u {
        return max(hex_edge(cell), 0.0) * pitch;
    }
    // Points : un rond par cellule.
    return max(length(fract(cell) - 0.5) - 0.22, 0.0) * pitch;
}

// L'émission de la tenue au point `wp` (repère rendu), normale `n` (monde) ; `amount` : masque de peinture.
fn outfit_emission(wp: vec3<f32>, n: vec3<f32>, amount: f32) -> vec3<f32> {
    let q = (outfit.body_from_world * vec4<f32>(wp, 1.0)).xyz;
    let nb = normalize((outfit.body_from_world * vec4<f32>(n, 0.0)).xyz);
    let rel = q - outfit.sternum.xyz;
    let u = length(rel);
    let len = max(outfit.sternum.w, 0.1);
    let d = seam_distance(q, rel);
    let fw = fwidth(d);
    let w = outfit.pattern.z;
    let mask = (1.0 - smoothstep(w - fw, w + fw, d)) * amount;

    // Les cinq termes de P2 §4.1.
    let g = outfit.gains;
    let x = wrapped(u / len - outfit.drive.x) * len / max(outfit.fibre.z, 0.001);
    let chase = exp(-x * x);
    var i = g.x + g.y * outfit.drive.y * kick_wave(u) + g.z * spectrum_at(u / len) + g.w * outfit.drive.z * chase;
    if outfit.fibre.x > 0.0 || outfit.fibre.y > 0.0 {
        // Fibre : la lumière s'épuise, ressort au bout ; le bout scintille sur les transitoires (limités).
        i = i * exp(-outfit.fibre.x * u) + outfit.fibre.y * (1.0 + outfit.fx.x) * exp(-max(len - u, 0.0) / TIP_LENGTH);
    }
    let kind = u32(outfit.pattern.x + 0.5);
    if kind == 5u {
        // Points : voyants sur les transitoires, ou matrice vu-mètre sur le spectre.
        let pitch = max(outfit.pattern.y, 0.005);
        let col = floor(atan2(rel.x, rel.z) * WRAP_RADIUS / pitch);
        let row = (q.y - outfit.pattern.w) / max(outfit.head.y - outfit.pattern.w, 0.1);
        let level = spectrum_at(fract(abs(col) / 16.0));
        let meter = smoothstep(row - 0.05, row, level);
        i = mix(i + g.y * outfit.fx.x, g.x + g.z * meter, outfit.extras2.y);
    }
    var col = outfit.seam.rgb * clamp(mask * i, 0.0, outfit.fibre.w);

    let view_dir = normalize(view.world_position - wp);
    let head = distance(q, outfit.head.xyz);
    if outfit.extras.x > 0.0 {
        // Visière : lignes de balayage et trace d'oscilloscope des hauts-médiums, à l'avant de la tête. Sur kick
        // (limité), la couleur s'inverse.
        let front = smoothstep(0.1, 0.5, nb.z) * (1.0 - smoothstep(0.1, 0.16, head));
        let scan = 0.55 + 0.45 * sin(q.y * 900.0);
        let trace = exp(-pow((q.y - outfit.head.y + 0.09 - 0.03 * outfit.env.y * sin(q.x * 60.0)) / 0.006, 2.0));
        let hue = mix(outfit.seam.rgb, vec3<f32>(1.0) - outfit.seam.rgb, outfit.drive.y);
        col += hue * front * (0.35 * scan + 0.9 * trace) * outfit.extras.x;
    }
    if outfit.extras.y > 0.0 {
        // Soleil dans le dos : un dégradé qui monte avec l'énergie lente (déjà lissée).
        let back = smoothstep(0.2, 0.7, -nb.z);
        let top = mix(outfit.pattern.w, outfit.head.y, 0.25 + 0.6 * outfit.drive.w);
        let sun = (1.0 - smoothstep(top - 0.12, top, q.y)) * smoothstep(outfit.pattern.w - 0.2, outfit.pattern.w, q.y);
        col += mix(outfit.accent.rgb, outfit.seam.rgb, smoothstep(outfit.pattern.w, top, q.y)) * back * sun * 0.45 * amount;
    }
    if outfit.extras.w > 0.0 {
        // Bord de Fresnel, au rythme des sous-basses (enveloppe lissée).
        let rim = pow(1.0 - abs(dot(n, view_dir)), 3.0);
        col += outfit.accent.rgb * rim * (0.25 + 0.6 * outfit.env.z) * outfit.extras.w * amount;
    }
    if outfit.extras2.x > 0.0 {
        // Cartouches du masque : deux points qui respirent sur la mesure, `sin²(π·φ_bar)`.
        let c = outfit.head.xyz + vec3<f32>(0.0, -0.11, 0.09);
        let spot = 1.0 - smoothstep(0.02, 0.035, min(distance(q, c + vec3<f32>(0.06, 0.0, 0.0)), distance(q, c - vec3<f32>(0.06, 0.0, 0.0))));
        let s = sin(3.14159265 * outfit.env.w);
        col += outfit.accent.rgb * spot * (0.3 + 0.9 * s * s) * outfit.extras2.x;
    }
    return min(col, vec3<f32>(outfit.fibre.w));
}

fn wrapped(x: f32) -> f32 {
    return x - round(x);
}

// Film mince : la teinte glisse avec l'angle de vue et l'épaisseur, `∝ cos(2π·e·n·cosθ/λ)`.
fn thin_film(n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let e = 380.0 * (1.0 + 0.3 * outfit.env.y);
    let c = abs(dot(n, v));
    let phase = TAU * 2.0 * 1.4 * e * c / vec3<f32>(650.0, 530.0, 450.0);
    return 0.5 + 0.5 * cos(phase);
}

@fragment
fn fragment(vertex_output: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var in = vertex_output;
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );

    let base = pbr_input.material.base_color;
    let lum = dot(base.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    var amount = tint.params.z;
    if tint.tint.w > 0.5 {
        amount = amount * textureSample(mask_texture, mask_sampler, in.uv).r;
    }
    var goal = tint.tint.rgb;
    // Les dérivées (`fwidth`) avant toute branche dépendant du fragment : l'émission est calculée partout.
    let emission = outfit_emission(in.world_position.xyz, normalize(in.world_normal), amount);
    if outfit.seam.w > 0.5 && outfit.extras.z > 0.0 {
        goal = mix(goal, thin_film(normalize(in.world_normal), normalize(view.world_position - in.world_position.xyz)) * 0.6, outfit.extras.z);
    }
    let tinted = goal * tint.params.y * clamp(lum / max(tint.params.x, 0.0001), 0.0, 2.5);
    pbr_input.material.base_color = vec4<f32>(mix(base.rgb, tinted, amount), base.a);
    if outfit.seam.w > 0.5 {
        pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, outfit.accent.w, amount);
        pbr_input.material.emissive = vec4<f32>(pbr_input.material.emissive.rgb + emission, pbr_input.material.emissive.a);
    }

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}

// Hyper-Transit (C7 ; P1 §1.1 et §1.2) : le tube d'anneaux néon et la plaine synthwave, toutes pièces confondues.
//
// La sorte de pièce est dans les 4 bits bas du `MeshTag`, sa graine dans les bits 4..11, son tramage de LOD dans les
// bits 12..15 (`hyper/material.rs`). Tout est sans état : `f(position, uniformes)`. Les éclats (onde EV1, éclair EV2,
// stroboscope, choc EV5, arcs EV3) arrivent déjà passés par le limiteur ; ce shader ne lit jamais un kick brut pour
// une luminance (les âges de kick ne déforment que la géométrie : la respiration du tube).
//
// Écarts à P1 (voir le journal C7) : la courbure suit la phrase (`beat/16`, `beat/32`) et non `φ_bar/4` (qui saute à
// chaque mesure) ; elle est saturée (±15 m de côté, 10 m vers le bas) pour que la route droite ne perce jamais la paroi ;
// l'étirement d'EV2 et la vitesse verrouillée au tempo portent sur le réseau d'anneaux de lumière, pas sur la géométrie.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::{get_world_from_local, get_tag};
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Même ordre que `HyperParams` (Rust).
struct Hyper {
    frame: vec4<f32>,
    audio: vec4<f32>,
    tube: vec4<f32>,
    chase: vec4<f32>,
    cascade_age: vec4<f32>,
    fx: vec4<f32>,
    fx2: vec4<f32>,
    arcs: vec4<f32>,
    source: vec4<f32>,
    cyan: vec4<f32>,
    magenta: vec4<f32>,
    ink: vec4<f32>,
    sun: vec4<f32>,
    origin: vec4<f32>,
    colossus: vec4<f32>,
}

struct History {
    rows: array<vec4<f32>, 512>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> hyper: Hyper;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> history: History;

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;
const K_WALL: u32 = 0u;
const K_RIB: u32 = 1u;
const K_CARD: u32 = 2u;
const K_GROUND: u32 = 3u;
const K_PYLON: u32 = 4u;
const K_CABLE: u32 = 5u;
const K_ARC: u32 = 6u;
const K_TORUS: u32 = 7u;
const K_HORIZON: u32 = 8u;
const K_CAP: u32 = 9u;
const K_COLOSSUS: u32 = 10u;
// Respiration : onde de kick `a_K` et basses `a_B` (P1 §1.1), nombre de lobes `m`.
const A_KICK: f32 = 0.08;
const A_BASS: f32 = 0.04;
// Torsion `ω_tw` (rad/m) et sa part médiums `a_M`.
const TWIST: f32 = 0.0012;
const A_MID: f32 = 0.25;
// Saturation de la courbure (m) : de côté, vers le bas.
const BEND_SIDE: f32 = 15.0;
const BEND_DOWN: f32 = 10.0;
// Brume propre au tube : `1 − exp(−3·d/d_coupe)`, 95 % à la portée de coupe (`sight::cut_m`, `tube.x`) : la coupe des
// rangées lointaines ne se voit pas.
fn tube_haze(dz: f32) -> f32 {
    return 1.0 - exp(-3.0 * dz / max(hyper.tube.x, 1.0));
}
// Onde de kick de la respiration : célérité (m/s), durée de vie (s).
const KICK_C: f32 = 140.0;
const KICK_TAU: f32 = 0.25;

fn h11(x: f32) -> f32 {
    return fract(sin(x * 127.1 + 311.7) * 43758.5453);
}

fn h21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = h21(i);
    let b = h21(i + vec2<f32>(1.0, 0.0));
    let c = h21(i + vec2<f32>(0.0, 1.0));
    let d = h21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < 4; i++) {
        s += a * vnoise(p);
        p = p * 2.03 + vec2<f32>(1.7, 9.2);
        a *= 0.5;
    }
    return s;
}

// `W(d, t)` : l'onde des quatre derniers âges `ages`, célérité `c`, durée de vie `tau` (P1 §0).
fn wave(ages: vec4<f32>, d: f32, c: f32, tau: f32) -> f32 {
    var w = 0.0;
    for (var i = 0; i < 4; i++) {
        let t = ages[i] - d / c;
        w += exp(-max(t, 0.0) / tau) * step(0.0, t);
    }
    return w;
}

// `r_n(θ) = cos(π/n) / cos(mod(θ, 2π/n) − π/n)`, tourné pour qu'une face soit au sol.
fn polygon(theta: f32, n: f32) -> f32 {
    let seg = TAU / n;
    let t = theta + 0.5 * PI + PI / n;
    return cos(PI / n) / cos(t - seg * floor(t / seg) - PI / n);
}

fn section(theta: f32) -> f32 {
    return mix(polygon(theta, 6.0), polygon(theta, 8.0), clamp(hyper.audio.w, 0.0, 1.0));
}

// Distance le long de la route entre la caméra et un z du repère rendu.
fn road_distance(z: f32) -> f32 {
    return abs(view.world_position.z - z);
}

// La courbure « curved-world » saturée (`Δxy = κ·z²`), suivant la phrase.
fn bend(dz: f32) -> vec2<f32> {
    let beat = hyper.frame.y;
    let k = hyper.tube.z * vec2<f32>(sin(TAU * beat / 16.0), cos(TAU * beat / 32.0));
    let d2 = dz * dz;
    return vec2<f32>(BEND_SIDE * tanh(k.x * d2 / BEND_SIDE), -BEND_DOWN * tanh(abs(k.y) * d2 / BEND_DOWN));
}

// La lumière gardée hors plasma et horizon pendant l'apnée (EV4) : 1 → 0.
fn awake() -> f32 {
    return clamp((hyper.fx2.x - 0.2) / 0.8, 0.0, 1.0);
}

struct HyperVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct HyperVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) local: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) kind: u32,
    @location(4) @interpolate(flat) seed: f32,
    @location(5) @interpolate(flat) dither: f32,
    @location(6) @interpolate(flat) size: vec3<f32>,
    @location(7) angle: f32,
}

@vertex
fn vertex(v: HyperVertex) -> HyperVarying {
    let m = get_world_from_local(v.instance_index);
    let tag = get_tag(v.instance_index);
    var out: HyperVarying;
    out.kind = tag & 15u;
    out.seed = f32((tag >> 4u) & 255u);
    out.dither = f32((tag >> 12u) & 15u) / 15.0;
    out.size = vec3<f32>(length(m[0].xyz), length(m[1].xyz), length(m[2].xyz));
    out.uv = v.uv;
    out.local = v.position;
    out.angle = 0.0;
    var lp = v.position;
    let t = hyper.frame.x;
    if out.kind == K_WALL || out.kind == K_RIB || out.kind == K_CARD || out.kind == K_CAP {
        // Le tube : maillage unité (cercle en xy, z de −0,5 à 0,5). Section morphée, respiration, torsion.
        let base = (m * vec4<f32>(0.0, 0.0, lp.z, 1.0)).xyz;
        let dz = road_distance(base.z);
        let theta = atan2(lp.y, lp.x);
        let radial = length(lp.xy);
        let kick = wave(scene.kick_age, dz, KICK_C, KICK_TAU);
        let breath = 1.0 + A_KICK * min(kick, 1.5)
            + A_BASS * hyper.audio.x * cos(8.0 * theta) * sin(0.05 * dz - 3.0 * t);
        let twist = TWIST * dz + A_MID * hyper.audio.y * 0.1 * sin(0.02 * dz - TAU * hyper.frame.w);
        let r = radial * section(theta) * breath;
        lp = vec3<f32>(cos(theta + twist) * r, sin(theta + twist) * r, lp.z);
        out.angle = theta;
        var wp = (m * vec4<f32>(lp, 1.0)).xyz;
        wp = vec3<f32>(wp.xy + bend(dz), wp.z);
        out.world = wp;
        out.clip = position_world_to_clip(atmo_fold(wp, view.world_from_view));
        return out;
    }
    if out.kind == K_TORUS {
        // Le générateur : rayon mineur `ρ·[1 + a·B·sin(nθ − Ωt) + b·W(0,t)]`, `Ω = 2π·BPM/60·q` (ici le temps musical).
        let theta = atan2(lp.z, lp.x);
        // `Torus::new(0,64, 1)` : grand rayon 0,82, petit rayon 0,18.
        let ring = vec3<f32>(cos(theta), 0.0, sin(theta)) * 0.82;
        let offset = lp - ring;
        let kick = wave(scene.kick_age, 0.0, KICK_C, KICK_TAU);
        let rho = 1.0 + 0.35 * hyper.audio.x * sin(6.0 * theta - TAU * 0.5 * hyper.frame.y) + 0.25 * min(kick, 1.0);
        lp = ring + offset * rho;
        out.angle = theta;
    }
    if out.kind == K_ARC {
        // L'arc : `p(u) = mix(P0, P1, u) + n⊥·A·sin(πu)·N2(u·f_a, floor(t·r_a))`, `r_a = 12 + 40·H`.
        let u = clamp(lp.x, 0.0, 1.0);
        let rate = 12.0 + 40.0 * hyper.audio.z;
        let step_t = floor(t * rate);
        let n1 = vnoise(vec2<f32>(u * 9.0, step_t + out.seed * 3.1)) - 0.5;
        let n2 = vnoise(vec2<f32>(u * 7.0 + 4.0, step_t * 1.3 + out.seed)) - 0.5;
        let amp = 6.0 * sin(PI * u) / max(out.size.y, 1e-3);
        lp = vec3<f32>(lp.x, lp.y + n1 * amp, lp.z + n2 * amp * 0.6);
    }
    let wp = (m * vec4<f32>(lp, 1.0)).xyz;
    if out.kind == K_COLOSSUS {
        // Hologramme : le bord (Fresnel) se calcule au vertex, la capsule est lisse.
        let n = normalize((m * vec4<f32>(v.normal, 0.0)).xyz);
        let to_eye = normalize(view.world_position - wp);
        out.uv = vec2<f32>(1.0 - abs(dot(n, to_eye)), v.uv.y);
    }
    out.world = wp;
    out.clip = position_world_to_clip(atmo_fold(wp, view.world_from_view));
    return out;
}

// Trame ordonnée 4×4 : le fondu de LOD efface les fragments sous le seuil (`dither` 0 → rien, 1 → tout).
fn dithered(clip: vec4<f32>, amount: f32) -> bool {
    let p = vec2<u32>(u32(clip.x) & 3u, u32(clip.y) & 3u);
    var bayer = array<f32, 16>(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
    return (bayer[p.y * 4u + p.x] + 0.5) / 16.0 < amount;
}

// Le réseau d'anneaux de lumière : phase `u` (un anneau par entier), en m le long de la route.
fn lattice(world_z: f32) -> f32 {
    let stretch = 1.0 + 2.0 * hyper.tube.w;
    return (-world_z + hyper.chase.x) / (hyper.chase.w * stretch);
}

fn tube_inside(in: HyperVarying, dz: f32) -> vec3<f32> {
    let u = lattice(in.world.z);
    let beat_phase = hyper.frame.w;
    let bar_phase = hyper.frame.z;
    // Anneau de lumière : une ligne fine sur chaque entier de `u`.
    let fu = fract(u);
    let line = exp(-pow(min(fu, 1.0 - fu) * hyper.chase.w / 0.5, 2.0));
    // Chenillard `I(z) = pow(1 − fract((z − s·g)/Λ − φ), p)·(0,3 + 0,7·M)`, `Λ = 4L`.
    let chase = pow(1.0 - fract(hyper.chase.y * u / 4.0 - beat_phase), hyper.chase.z) * (0.3 + 0.7 * hyper.audio.y);
    let hue = fract(u / 8.0 + bar_phase);
    let color = mix(hyper.cyan.rgb, hyper.magenta.rgb, hue);
    // Néons longitudinaux aux arêtes de la section.
    let n = mix(6.0, 8.0, clamp(hyper.audio.w, 0.0, 1.0));
    let seg = TAU / n;
    let a = in.angle + 0.5 * PI + PI / n;
    let edge = abs(a - seg * floor(a / seg) - 0.0);
    let corner = exp(-pow(min(edge, seg - edge) * 30.0 / 0.6, 2.0));
    // Onde EV1 (limitée), stroboscope spatial (anneaux alternés), éclair EV2.
    let cascade = hyper.fx.x * min(wave(hyper.cascade_age, dz, hyper.arcs.z, 0.18), 1.5);
    let alternate = step(0.5, fract(floor(u) * 0.5));
    let strobe = hyper.fx.z * alternate;
    var light = color * (line * (0.35 + 1.6 * chase) * (1.0 + 2.5 * cascade + 2.0 * strobe));
    light += mix(hyper.cyan.rgb, hyper.magenta.rgb, 0.5) * corner * (0.25 + 0.5 * chase);
    light += vec3<f32>(1.0) * hyper.fx.y * 0.6 * line;
    let base = hyper.ink.rgb * (0.6 + 0.4 * fbm(vec2<f32>(in.angle * 4.0, in.world.z * 0.05)));
    return base + light * awake();
}

fn shock(world: vec3<f32>) -> f32 {
    // Anneau de choc EV5 : `I = exp(−((d − c·t)/σ)²)·exp(−t/τ)`, déjà limité (`fx2.w`).
    let d = distance(world.xz, hyper.source.xz);
    let t = hyper.fx2.z;
    let r = hyper.arcs.w * t;
    return hyper.fx2.w * exp(-pow((d - r) / 8.0, 2.0)) * exp(-t / 0.6);
}

@fragment
fn fragment(in: HyperVarying, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // Dérivées en tête (flot de contrôle uniforme).
    let grid_p = (in.world.xz + hyper.origin.xy) / 8.0;
    let grid_w = fwidth(grid_p) * 1.5;
    if in.dither > 0.0 && dithered(in.clip, in.dither) {
        discard;
    }
    let cam = view.world_position;
    let dz = road_distance(in.world.z);
    let glow = mix(hyper.cyan.rgb, hyper.magenta.rgb, 0.5);
    if in.kind == K_HORIZON {
        return horizon(in);
    }
    if in.kind == K_CARD {
        // La bouche vue de dehors : un disque émissif, plus clair au centre (la lumière du tube).
        let r = length(in.local.xy);
        let c = mix(hyper.magenta.rgb, hyper.cyan.rgb, r) * (1.0 - smoothstep(0.2, 1.0, r)) * 0.9 * awake();
        return vec4<f32>(c * atmo_fade(in.world, cam), 0.0);
    }
    if in.kind == K_COLOSSUS {
        // Colosse (C9) : bord lumineux, lignes de balayage qui montent, dissolution par tranches de 12 m, chaque tranche
        // s'éteint en fondu (jamais un éclat). La brume ne l'efface pas : il l'éclaire.
        let height = max(in.world.y - hyper.colossus.z, 0.0);
        let band = floor(height / 12.0);
        let h = h11(band * 1.37 + 0.5);
        let keep = smoothstep(h, h + 0.12, hyper.colossus.x * 1.12);
        let rim = pow(clamp(in.uv.x, 0.0, 1.0), 2.5);
        let scan = 0.65 + 0.35 * sin(height * 0.9 - hyper.frame.x * 5.0);
        let tint = mix(hyper.cyan.rgb, hyper.magenta.rgb, clamp(height / 400.0, 0.0, 1.0));
        let c = tint * (0.08 + 1.1 * rim) * scan * keep * hyper.colossus.y;
        return vec4<f32>(c * (0.35 + 0.65 * atmo_fade(in.world, cam)), 0.0);
    }
    if in.kind == K_ARC {
        let core = exp(-pow(in.local.y * 2.0 / 0.25, 2.0));
        let on = step(h11(in.seed + hyper.arcs.y * 7.13), hyper.arcs.x / 8.0);
        let c = mix(vec3<f32>(0.9, 0.95, 1.0), hyper.cyan.rgb, 0.4) * core * hyper.fx.w * on * 3.0;
        return vec4<f32>(c * atmo_fade(in.world, cam), 0.0);
    }
    var col = hyper.ink.rgb;
    if in.kind == K_CAP {
        return vec4<f32>(atmo_fog(hyper.ink.rgb * 0.5, in.world, cam), 1.0);
    }
    if in.kind == K_WALL {
        if front {
            // Coque, vue de dehors : métal sombre, cerclages faiblement lumineux.
            let u = fract(-in.world.z / hyper.chase.w);
            let band = exp(-pow(min(u, 1.0 - u) * hyper.chase.w / 0.8, 2.0));
            col = hyper.ink.rgb * 1.4 + glow * band * 0.25 * awake();
        } else {
            col = tube_inside(in, dz);
            col = mix(col, hyper.ink.rgb * 0.5, tube_haze(dz));
        }
    } else if in.kind == K_RIB {
        let hue = fract(in.seed * 0.5);
        let c = mix(hyper.cyan.rgb, hyper.magenta.rgb, step(0.5, hue));
        let cascade = hyper.fx.x * min(wave(hyper.cascade_age, dz, hyper.arcs.z, 0.18), 1.5);
        col = hyper.ink.rgb + c * (0.5 + 2.0 * cascade) * awake();
        col = mix(col, hyper.ink.rgb * 0.5, tube_haze(dz));
    } else if in.kind == K_GROUND {
        // Grille de sol : `g = 1 − smoothstep(0, w, abs(fract(x) − 0,5))`, `w = fwidth(x)·1,5`.
        let gx = 1.0 - smoothstep(vec2<f32>(0.0), grid_w, abs(fract(grid_p) - 0.5));
        let g = max(gx.x, gx.y);
        let fade = exp(-distance(in.world.xz, cam.xz) / 600.0);
        col = hyper.ink.rgb * 0.6 + hyper.magenta.rgb * g * (0.35 + 0.4 * hyper.audio.x) * fade * awake();
        col += glow * shock(in.world);
    } else if in.kind == K_PYLON {
        // Pylône : arêtes cyan, feu rouge en tête.
        let e = abs(in.local - vec3<f32>(0.0, 0.5, 0.0)) * 2.0;
        let edge = step(0.9, max(min(e.x, e.y), min(e.y, e.z)));
        col = hyper.ink.rgb * 1.2 + hyper.cyan.rgb * edge * 0.6 * awake();
        col += glow * shock(in.world) * 0.5;
    } else if in.kind == K_CABLE {
        col = hyper.ink.rgb + glow * 0.15 * awake();
    } else if in.kind == K_TORUS {
        // Plasma : FM `g = (1 + m_B·B)·sin(2π·f_c·t + β·M·sin(2π·f_m·t))`, texture `fbm(p + 2·fbm(p + t·u))` seuillée.
        let t = hyper.frame.x;
        let g = (1.0 + 0.8 * hyper.audio.x) * sin(TAU * 0.11 * t + 2.0 * hyper.audio.y * sin(TAU * 0.07 * t));
        let p = vec2<f32>(in.angle * 3.0, in.uv.y * 6.0);
        let tex = fbm(p + 2.0 * vec2<f32>(fbm(p + t * vec2<f32>(0.3, 0.1)), fbm(p + vec2<f32>(5.2, 1.3))));
        let plasma = smoothstep(0.35 + 0.15 * g, 0.75, tex);
        let charge = hyper.fx2.y;
        // L'apnée laisse le plasma à 20 % (`fx2.x`, et non `awake`).
        col = hyper.ink.rgb + mix(hyper.magenta.rgb, hyper.cyan.rgb, plasma) * (0.3 + 1.4 * charge * charge) * plasma
            * hyper.fx2.x;
    }
    return vec4<f32>(atmo_fog(col, in.world, cam), 1.0);
}

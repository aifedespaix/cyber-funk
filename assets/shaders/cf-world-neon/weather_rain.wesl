// La pluie de Neon City : gouttes qui tombent, éclaboussures au sol, embruns des roues. Tout est animé dans le vertex shader
// (aucune mise à jour du maillage côté CPU), en un seul draw call additif.
//
// Ce qui fait la pluie à l'image, ce n'est pas la goutte (2 à 4 mm, un pixel au mieux) mais la lumière qu'elle prend et la
// trace qu'elle laisse pendant la pose :
//
//  - la traînée suit la vitesse de la goutte RELATIVE À LA CAMÉRA (`cam.xyz`) : verticale vue d'un point fixe, elle fonce vers
//    l'œil dans une poursuite, elle file à l'horizontale le long de la voiture ;
//  - trois rideaux (`layers`) : proche, moyen, lointain. Une traînée n'est jamais plus fine qu'un pixel : elle pâlit
//    au lieu de maigrir, donc rien ne scintille ;
//  - la lumière est calculée au sommet : lampes de la route (phares, feux, gyrophares, panneaux), néons des façades voisines,
//    immeubles-vitrines. Loin de toute lumière, la pluie se devine à peine.
//
// À chaque chute, une goutte retire sa colonne au hasard (`cycle`) : aucun motif ne revient.
//
// Repère : tout est en repère rendu (relatif à l'origine flottante de `cf-render`). Le maillage n'a que des sommets nuls ;
// l'entité suit la caméra pour son `Aabb`, sa matrice n'est pas lue ici.
//
// Pli du monde (C9) : `atmosphere.wesl` est ajouté au bout (bloc `SceneLight` à `@binding(9)`) ; chaque goutte passe par
// `atmo_fold` avant la projection, pour tomber sur la route pliée et non sur la route à plat.
//
// Densité (qualité adaptative) : une goutte n'existe que si sa graine passe sous la densité. Les quatre sommets d'une goutte
// absente sont envoyés derrière le plan lointain : le rasterizer rejette le quad sans produire un seul fragment.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Même ordre de champs que `RainParams` (Rust, `ShaderType`). Tout en vec4.
struct Rain {
    // xyz : la voiture en repère rendu, w : densité de gouttes affichées, 0 → 1.
    car: vec4<f32>,
    // x : temps (s), yz : vent (m/s, x et z), w : vitesse de la voiture rapportée à la croisière, 0 → 1.
    frame: vec4<f32>,
    // xyz : vitesse de la caméra (m/s), w : temps de pose (s) : longueur de la traînée.
    cam: vec4<f32>,
    // xy : sinus et cosinus du lacet de la voiture, z : sa présence, w : gain des embruns.
    heading: vec4<f32>,
    ice: vec4<f32>,
    mood: vec4<f32>,
    // Les trois rideaux. xyz : boîte (m), w : demi-largeur d'une goutte (m).
    layers: array<vec4<f32>, 3>,
}

// Les lampes de la route (`Lamps` de `road.wesl`) et les façades du premier rang (`Street` de `road_water.wesl`) : la pluie
// prend la lumière que la chaussée reflète.
struct Lamps {
    pos: array<vec4<f32>, 24>,
    color: array<vec4<f32>, 24>,
}
struct Street {
    head: vec4<f32>,
    geo: array<vec4<f32>, 192>,
    look: array<vec4<f32>, 192>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> rain: Rain;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> lamps: Lamps;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> street: Street;

const STREET_CELLS: i32 = 96;
const STREET_CELL_M: f32 = 6.5;

// Sortes de quads (`corner.y` = sorte × 2 + coin). 0, 1, 2 : les rideaux.
const KIND_SPLASH: i32 = 3;
const KIND_SPRAY: i32 = 4;

// Zone des éclaboussures (m) : devant la caméra, sur la chaussée.
const SPLASH_AREA: vec2<f32> = vec2<f32>(17.0, 26.0);
const ROAD_HALF_M: f32 = 8.5;

struct RainVertex {
    @location(0) position: vec3<f32>,
    // x ∈ {-1, 1} (largeur), y : sorte × 2 + {0, 1} (le long de la traînée).
    @location(2) corner: vec2<f32>,
    // Graine : xy position, z vitesse et phase, w seuil de densité.
    @location(5) seed: vec4<f32>,
}

struct RainVarying {
    @builtin(position) clip: vec4<f32>,
    // `centroid` : sur un quad d'un pixel de large, le centre du pixel tombe souvent dehors ; l'extrapolation y donnait des
    // valeurs négatives (points noirs, traînées en pointillés).
    @location(0) @interpolate(perspective, centroid) corner: vec2<f32>,
    // Lumière déjà multipliée par l'opacité.
    @location(1) @interpolate(perspective, centroid) light: vec3<f32>,
    // x : sorte, y : tirage de la pièce, z : âge (0..1).
    @location(2) @interpolate(flat) info: vec3<f32>,
}

fn gone() -> RainVarying {
    var out: RainVarying;
    out.clip = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    return out;
}

fn pcg3(v_in: vec3<u32>) -> vec3<f32> {
    var v = v_in * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v >> vec3<u32>(8u)) / 16777216.0;
}

// Trois tirages pour la chute n° `cycle` d'une goutte.
fn redraw(seed: vec4<f32>, cycle: f32) -> vec3<f32> {
    return pcg3(vec3<u32>(bitcast<u32>(seed.x), bitcast<u32>(seed.y), bitcast<u32>(i32(cycle))));
}

// Replie `x` dans la boîte de côté `size` centrée sur `c`.
fn wrap(x: f32, c: f32, size: f32) -> f32 {
    return x - size * round((x - c) / size);
}

// Un point dans le repère de la voiture (x à droite, z vers l'arrière).
fn to_car(p: vec3<f32>) -> vec3<f32> {
    let q = p - rain.car.xyz;
    let h = rain.heading.xy;
    return vec3<f32>(q.x * h.y - q.z * h.x, q.y, q.x * h.x + q.z * h.y);
}

fn from_car(l: vec3<f32>) -> vec3<f32> {
    let h = rain.heading.xy;
    return rain.car.xyz + vec3<f32>(l.x * h.y + l.z * h.x, l.y, -l.x * h.x + l.z * h.y);
}

// La teinte des façades voisines : celle de chaque côté, d'autant plus forte que la goutte la frôle.
fn street_glow(p: vec3<f32>) -> vec3<f32> {
    let i = i32(floor((street.head.x - p.z) / STREET_CELL_M));
    if i < 0 || i >= STREET_CELLS {
        return vec3<f32>(0.0);
    }
    var sum = vec3<f32>(0.0);
    for (var s = 0; s < 2; s++) {
        let k = i + s * STREET_CELLS;
        let g = street.geo[k];
        if g.y > 0.0 {
            let d = abs(g.x - select(-1.0, 1.0, s == 1) * p.x);
            sum += street.look[k].rgb * exp(-d / 7.0) * (1.0 - smoothstep(g.y, g.y + 8.0, p.y));
        }
    }
    return sum * street.head.y;
}

// Lumière reçue par une goutte en `p`, vue le long de `dir` (de l'œil vers la goutte). Une goutte est une lentille : elle
// renvoie surtout la lumière vers l'avant, donc elle s'allume à contre-jour.
fn drop_light(p: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    var sum = mix(rain.ice.rgb, rain.mood.rgb, 0.45) * 0.34 + street_glow(p) * 1.3;
    let nose = vec3<f32>(-rain.heading.x, 0.0, -rain.heading.y);
    for (var i = 0; i < 24; i++) {
        let c = lamps.color[i].rgb;
        if c.r + c.g + c.b < 0.001 {
            continue;
        }
        let to = p - lamps.pos[i].xyz;
        let d2 = dot(to, to);
        let away = to / sqrt(max(d2, 0.0001));
        let through = max(-dot(away, dir), 0.0);
        var k = 1.0 / (1.0 + d2 / 2.2);
        if i < 2 {
            // Phare : un cône étroit qui porte loin.
            k = smoothstep(0.9, 0.99, dot(away, nose)) / (1.0 + d2 / 60.0) * 0.8;
        } else if i < 4 {
            k *= smoothstep(-0.1, 0.5, -dot(away, nose));
        }
        sum += c * k * (0.35 + 1.4 * through * through * through);
    }
    sum += field_light(p, vec3<f32>(0.0, 1.0, 0.0)) * 0.9;
    // Près d'un phare, une goutte sature au lieu de brûler : elle garde sa teinte.
    return sum / (1.0 + 0.9 * max(sum.r, max(sum.g, sum.b)));
}

// Le sommet `at` d'une pièce ancrée en `anchor`. La pièce se plie d'un bloc, du déplacement de son ancre : pliés chacun pour
// soi, les deux bouts d'une traînée s'écartaient sous un pli serré, et la goutte barrait l'image.
fn clip_of(at: vec3<f32>, anchor: vec3<f32>) -> vec4<f32> {
    return position_world_to_clip(atmo_fold(anchor, view.world_from_view) + (at - anchor));
}

// Une goutte en l'air ne suit que la montée du pli : l'enroulement latéral rassemblait toute la pluie en un faisceau.
fn clip_of_drop(at: vec3<f32>, anchor: vec3<f32>) -> vec4<f32> {
    let right = view.world_from_view[0].xyz;
    let aside = dot(atmo_fold(anchor, view.world_from_view) - anchor, right);
    return position_world_to_clip(atmo_fold(anchor, view.world_from_view) + (at - anchor) - right * aside);
}

// Taille d'un pixel à un mètre (m).
fn pixel_m() -> f32 {
    return 2.0 / (view.clip_from_view[1][1] * view.viewport.w);
}

// Une goutte qui tombe : rideau `layer`.
fn falling(corner: vec2<f32>, seed: vec4<f32>, layer: i32) -> RainVarying {
    let box_size = rain.layers[layer].xyz;
    let eye = view.world_position;
    let speed = 19.0 + 8.0 * seed.z;
    // Hauteur : chute continue, repliée autour de l'œil. Chaque repli est une nouvelle goutte.
    let fallen = -(seed.z * 7.0 + seed.y) * box_size.y - rain.frame.x * speed;
    let cycle = round((fallen - eye.y) / box_size.y);
    let y = fallen - cycle * box_size.y;
    if y < 0.02 {
        return gone();
    }
    let r = redraw(seed, cycle);
    // La boîte est surtout devant l'œil, où qu'il regarde.
    let look = -view.world_from_view[2].xyz;
    let c = eye.xz + look.xz * box_size.xz * 0.36;
    let wind = rain.frame.yz;
    // Le vent pousse la colonne en biais : décalage proportionnel à la hauteur, donc continu.
    let slant = wind * (-y / speed);
    let p = vec3<f32>(wrap(r.x * box_size.x + slant.x, c.x, box_size.x), y, wrap(r.y * box_size.z + slant.y, c.y, box_size.z));
    let to = p - eye;
    let dist = length(to);
    let dir = to / max(dist, 0.001);
    // Fondus : devant l'objectif, et au bord de la boîte (rien n'apparaît d'un coup).
    let edge = max(abs(p.x - c.x) / box_size.x, abs(p.z - c.y) / box_size.z);
    let fade = smoothstep(0.7, 1.8, dist) * (1.0 - smoothstep(0.38, 0.5, edge));
    if dot(to, look) < 0.2 || fade <= 0.001 {
        return gone();
    }
    // Pas de goutte dans l'habitacle.
    let l = to_car(p);
    if rain.heading.z > 0.5 && abs(l.x) < 0.95 && abs(l.z) < 2.3 && l.y > -0.3 && l.y < 1.45 {
        return gone();
    }
    let seen = vec3<f32>(wind.x, -speed, wind.y) - rain.cam.xyz;
    let trail = seen * rain.cam.w * (0.7 + 0.6 * r.z);
    // Une traînée dont un bout passe derrière l'œil deviendrait un grand triangle : elle n'est pas dessinée.
    if dot(to - trail, look) < 0.35 {
        return gone();
    }
    let right = normalize(cross(trail, dir) + vec3<f32>(1.0e-6, 0.0, 0.0));
    let half = rain.layers[layer].w * (0.6 + 0.8 * r.z);
    // Largeur à l'écran, au bout que l'on place : de deux pixels (elle pâlit) à quatre (elle ne grossit plus).
    let q = p - trail * corner.y;
    let pixel = distance(q, eye) * pixel_m();
    let wide = clamp(half, pixel, 2.2 * pixel);
    var out: RainVarying;
    out.clip = clip_of_drop(q + right * wide * corner.x, p);
    out.corner = corner;
    out.info = vec3<f32>(f32(layer), r.z, 0.0);
    // Vue de bout, une traînée ramasse toute sa lumière en un point : on la retient.
    let across = length(cross(normalize(trail), dir));
    let near = smoothstep(0.5, 2.2, distance(q, eye)) * mix(0.6, 1.0, smoothstep(2.0, 9.0, dist));
    out.light = drop_light(p, dir) * min(half / wide, 1.0) * near * fade * atmo_fade(p, eye) * smoothstep(0.0, 0.25, across) * 5.6;
    return out;
}

// Une éclaboussure : la couronne d'une goutte qui frappe la chaussée, quelques centimètres, un dixième de seconde.
fn splash(corner: vec2<f32>, seed: vec4<f32>) -> RainVarying {
    let beat = rain.frame.x * (2.2 + 2.0 * seed.z) + seed.x * 7.0;
    let cycle = floor(beat);
    let age = fract(beat) * 2.6;
    let eye = view.world_position;
    if age > 1.0 || eye.y > 14.0 {
        return gone();
    }
    let r = redraw(seed, cycle);
    let look = -view.world_from_view[2].xyz;
    let c = eye.xz + look.xz * SPLASH_AREA * 0.45;
    let at = vec3<f32>(wrap(r.x * SPLASH_AREA.x, c.x, SPLASH_AREA.x), 0.0, wrap(r.y * SPLASH_AREA.y, c.y, SPLASH_AREA.y));
    let l = to_car(at);
    if abs(at.x) > ROAD_HALF_M || (rain.heading.z > 0.5 && abs(l.x) < 0.9 && abs(l.z) < 2.2 && l.y > -0.6) {
        return gone();
    }
    let to = at - eye;
    let dist = length(to);
    let size = (0.02 + 0.05 * r.z) * (0.45 + 0.8 * age);
    let grown = max(size, 1.2 * dist * pixel_m());
    let side = view.world_from_view[0].xyz;
    var out: RainVarying;
    out.clip = clip_of(at + side * grown * corner.x + vec3<f32>(0.0, 1.3 * grown * corner.y, 0.0), at);
    out.corner = corner;
    out.info = vec3<f32>(f32(KIND_SPLASH), r.z, age);
    let fade = smoothstep(0.8, 2.0, dist) * (1.0 - smoothstep(9.0, 22.0, dist)) * (1.0 - age);
    out.light = drop_light(at + vec3<f32>(0.0, 0.05, 0.0), to / dist) * fade * size / grown * 1.8;
    return out;
}

// Les embruns : l'eau que les roues arrière arrachent à la route, une bouffée basse qui s'ouvre derrière la voiture.
fn spray(corner: vec2<f32>, seed: vec4<f32>) -> RainVarying {
    let beat = rain.frame.x * (1.5 + 0.8 * seed.z) + seed.x * 5.0;
    let age = fract(beat);
    let r = redraw(seed, floor(beat));
    let gain = rain.heading.w * (1.0 - smoothstep(0.1, 0.8, rain.car.y));
    if gain < 0.01 {
        return gone();
    }
    let side = select(-1.0, 1.0, seed.y > 0.5);
    let size = 0.12 + (0.35 + 0.35 * r.z) * age;
    let p = from_car(vec3<f32>(
        side * (0.78 + 0.35 * age * r.x) + (r.y - 0.5) * 0.3,
        0.12 + age * (0.25 + 0.5 * r.y),
        1.75 + age * (1.5 + 5.0 * rain.frame.w),
    ));
    let eye = view.world_position;
    let to = p - eye;
    let dist = length(to);
    let out_side = view.world_from_view[0].xyz * corner.x * 1.3;
    let up = view.world_from_view[1].xyz * (corner.y * 2.0 - 1.0);
    var out: RainVarying;
    out.clip = clip_of(p + (out_side + up) * size, p);
    out.corner = vec2<f32>(corner.x, corner.y * 2.0 - 1.0);
    out.info = vec3<f32>(f32(KIND_SPRAY), r.z * 40.0, age);
    // Bouffée traversée par l'œil : effacée avant de voiler l'image.
    let fade = smoothstep(1.5, 4.0, dist) * smoothstep(0.0, 0.12, age) * (1.0 - age) * (1.0 - age);
    out.light = drop_light(p, to / max(dist, 0.001)) * fade * gain * 1.5;
    return out;
}

@vertex
fn vertex(v: RainVertex) -> RainVarying {
    if v.seed.w > rain.car.w {
        return gone();
    }
    let kind = i32(floor(v.corner.y * 0.5));
    let corner = vec2<f32>(v.corner.x, v.corner.y - 2.0 * f32(kind));
    if kind == KIND_SPLASH {
        return splash(corner, v.seed);
    }
    if kind == KIND_SPRAY {
        return spray(corner, v.seed);
    }
    return falling(corner, v.seed, kind);
}

fn cell_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let a = pcg3(vec3<u32>(vec3<i32>(vec2<i32>(i), 7)));
    let b = pcg3(vec3<u32>(vec3<i32>(vec2<i32>(i) + vec2<i32>(0, 1), 7)));
    let c = pcg3(vec3<u32>(vec3<i32>(vec2<i32>(i) + vec2<i32>(1, 0), 7)));
    let d = pcg3(vec3<u32>(vec3<i32>(vec2<i32>(i) + vec2<i32>(1, 1), 7)));
    return mix(mix(a.x, c.x, f.x), mix(b.x, d.x, f.x), f.y);
}

// Bevy mélange `AlphaMode::Add` en alpha prémultiplié : la couleur arrive déjà multipliée par l'opacité, avec un alpha nul
// (voir `meteor_fx.wesl`).
@fragment
fn fragment(in: RainVarying) -> @location(0) vec4<f32> {
    let kind = i32(in.info.x + 0.5);
    var k = 0.0;
    if kind < KIND_SPLASH {
        // La goutte entre et sort de sa pose en fondu ; son bas est un peu plus vif.
        let t = in.corner.y;
        k = (1.0 - abs(in.corner.x)) * smoothstep(0.0, 0.12, t) * (1.0 - t) * 1.4;
    } else if kind == KIND_SPLASH {
        // Couronne : des gouttelettes sur un arc qui s'ouvre, et le cœur clair de l'impact.
        let q = vec2<f32>(in.corner.x, in.corner.y);
        let a = atan2(q.x, q.y + 0.15) * 3.2 + in.info.y * 9.0;
        let ring = length(vec2<f32>(q.x, q.y * 0.9)) - (0.35 + 0.45 * in.info.z);
        let beads = smoothstep(0.35, 0.95, abs(sin(a * 1.7)) * (0.6 + 0.4 * sin(a * 0.9 + 2.0)));
        k = exp(-ring * ring * 45.0) * beads + 0.8 * exp(-dot(q, q) * 22.0) * (1.0 - in.info.z);
        k *= 1.0 - smoothstep(0.75, 1.0, max(abs(q.x), q.y));
    } else {
        // Bouffée d'embruns : un nuage déchiré, sans bord net.
        let q = in.corner;
        let soft = max(1.0 - dot(q, q), 0.0);
        let n = cell_noise(q * 2.3 + in.info.y) * 0.6 + cell_noise(q * 4.3 + in.info.y * 1.7) * 0.4;
        k = soft * soft * smoothstep(0.15, 0.95, n);
    }
    return vec4<f32>(max(in.light, vec3<f32>(0.0)) * clamp(k, 0.0, 1.5), 0.0);
}

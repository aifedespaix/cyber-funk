// Route de Neon City : asphalte noir, liserés lumineux, tirets, joints, flaques et gouttes.
//
// Portage du fragment shader de `engine/road.ts` de Sillage (GLSL → WGSL/WESL), motif par motif, mêmes constantes.
//
// Repère : le maillage est un plan que le monde déplace sous la voiture ; les motifs (bords, tirets, joints) sont
// calculés sur la position monde RENDUE (`in.world_position`), c'est-à-dire relative à l'origine flottante de
// `cf-render` (multiple de 28 800 m, voir `origin.rs`). C'est l'équivalent de `vRel` de Sillage (« position du maillage
// moins l'origine des motifs ») : la coordonnée reste inférieure à ~15 km, donc précise au millimètre, et les périodes
// des motifs (9, 24, 100, 8, 5 m) divisent toutes le pas d'origine : aucun à-coup au recentrage.
//
// Teintes continues : dans Sillage, `prism(p.y * 0.035 + …)` et `prism(p.y * 0.05 - …)` lisent la coordonnée relative à
// l'origine, mais 28 800 m ne sont pas un multiple de leur période : la teinte des liserés et des joints sautait à chaque
// recentrage (toutes les ~14 min). `phase` réinjecte, en mètres et calculé en `f64` sur le processeur, la position de
// l'origine modulo la période commune des deux sinus de `prism` (`sin(t)` et `sin(1,7 t + 2,1)` reviennent ensemble tous
// les 2π × 10 / fréquence mètres) : la teinte est celle de la coordonnée absolue, sans saut. Près du départ (origine 0,
// `phase` nulle) le rendu est celui de Sillage au bit près.
//
// Le champ de la ville (`field.wesl`, ajouté au bout de ce fichier, J7-08) : reflet des lumières des immeubles-vitrines sur
// le sol mouillé (`field_sheen`), lueur diffuse (`field_light`), zone de glitch et décalque « ERROR ». Sans immeuble-vitrine
// tout vaut zéro, comme dans Sillage (lumières à y = -999, zone et décalque à force nulle).

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;

// Sol mouillé (cyber-funk, pas dans Sillage) : la chaussée réfléchit les lumières comme dans la vraie vie.
//
//  - `Lamps` : jusqu'à 24 lampes ponctuelles que le processeur choisit chaque image (feux et néons de la voiture, puis les
//    points lumineux les plus forts près d'elle : gyrophares, drones, feux de position), en repère rendu ;
//  - l'eau (`road_water.wesl`, ajouté au bout de ce fichier) : des flaques à rive franche, lisses comme un miroir, et entre
//    elles un film sur l'asphalte rugueux qui étire les lumières en traînées verticales. Elle reflète les vraies
//    façades du premier rang, le soleil, les lampes et la silhouette de la voiture ;
//  - la pluie dessine de petits anneaux, des impacts, et déforme les reflets (`rain_ripples`).

// L'atlas du mot « ERROR » que l'immeuble du même nom projette sur la chaussée (cuit à l'ouverture, J7-08).
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var decal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var decal_sampler: sampler;

// Même ordre de champs que `RoadParams` (Rust, `ShaderType`). Tout en vec4 : aucune surprise d'alignement.
struct Road {
    // Palette de la scène (lumière linéaire, w inutilisé).
    ink: vec4<f32>,
    mint: vec4<f32>,
    azure: vec4<f32>,
    violet: vec4<f32>,
    rose: vec4<f32>,
    ice: vec4<f32>,
    // Lueur sous la voiture (`uGlow`) et teinte d'ambiance de la section (`uMood`).
    glow: vec4<f32>,
    mood: vec4<f32>,
    // xyz : voiture en repère rendu (`uCar`), w : sa présence (0 à 1), qui dose l'ombre de contact.
    car: vec4<f32>,
    // x : temps (s), y : pouls (`uPulse`), z : basses (`uEnergy`), w : freinage (`uBrake`).
    frame: vec4<f32>,
    // x : part dessinée (`uDraw`, 1 = tout), y : humidité (`uWet`), z : pluie (`uRain`).
    look: vec4<f32>,
    // Position de l'origine flottante (m) modulo la période de la teinte : x pour les liserés (2π × 10 / 0,035 m), y pour
    // les joints (2π × 10 / 0,05 m). Voir plus haut, « teintes continues ». z, w : sinus et cosinus du lacet de la voiture.
    phase: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> road: Road;

// Les lampes que reflète le sol (même disposition que `RoadLamps`, Rust). Une couleur nulle : lampe éteinte.
struct Lamps {
    // xyz : position en repère rendu, w : rayon d'éclat en mètres.
    pos: array<vec4<f32>, 24>,
    // rgb : couleur déjà multipliée par l'éclat (lumière linéaire).
    color: array<vec4<f32>, 24>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> lamps: Lamps;

// `smoothstep(edge0, edge1, x)` de GLSL accepte edge0 > edge1 (Sillage s'en sert pour des liserés : `smoothstep(0.16,
// 0.0, d)`) ; WGSL l'interdit. 1 - smoothstep(e1, e0, x) donne exactement la même courbe.
fn sstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge0 < edge1 {
        return smoothstep(edge0, edge1, x);
    }
    return 1.0 - smoothstep(edge1, edge0, x);
}

// `mod(x, y)` de GLSL (x - y * floor(x / y)), différent de `%` en WGSL pour les négatifs.
fn gl_mod(x: f32, y: f32) -> f32 {
    return x - y * floor(x / y);
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

// `NOISE_GLSL` de Sillage (`landmarks/glsl.ts`).
fn h21(p_in: vec2<f32>) -> f32 {
    var p = fract(p_in * vec2<f32>(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

// Pas de recentrage de l'origine flottante (`ORIGIN_STEP` de `cf-render`), m.
const ORIGIN_STEP_M: f32 = 28800.0;

// Bruit de valeur (`NOISE_GLSL` de Sillage), continu au recentrage de l'origine : `scale` (m⁻¹) est l'échelle appliquée à la position rendue, et le
// treillis est replié sur `28 800 × scale` cellules (entier pour toutes les échelles de ce fichier), période centrée sur
// zéro. Près de l'origine (moins d'une demi-période) le résultat est celui du bruit de Sillage, au bit près ; au
// recentrage, les flaques et le relief ne sautent plus.
fn vnoise_world(p: vec2<f32>, scale: vec2<f32>) -> f32 {
    let t = round(ORIGIN_STEP_M * scale);
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let j = i + vec2<f32>(1.0);
    let a = i - t * round(i / t);
    let b = j - t * round(j / t);
    return mix(
        mix(h21(a), h21(vec2<f32>(b.x, a.y)), f.x),
        mix(h21(vec2<f32>(a.x, b.y)), h21(b), f.x),
        f.y,
    );
}

fn prism(t: f32) -> vec3<f32> {
    let a = 0.5 + 0.5 * sin(t);
    let b = 0.5 + 0.5 * sin(t * 1.7 + 2.1);
    return mix(mix(road.mint.rgb, road.azure.rgb, a), mix(road.violet.rgb, road.rose.rgb, b), 0.5);
}

// Trois tirages 0..1 pour une cellule et un cycle. Entier : un hachage en flottants se dégrade à 15 km de l'origine.
fn rain_draw(cell: vec2<f32>, cycle: f32, layer: i32) -> vec3<f32> {
    var v = vec3<u32>(vec3<i32>(vec2<i32>(cell), i32(cycle) * 4 + layer)) * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v >> vec3<u32>(8u)) / 16777216.0;
}

// Les gouttes qui frappent le sol : trois treillis tournés l'un par rapport à l'autre. À chaque cycle (1,3 à 3 Hz) une cellule
// retire l'existence, la place et la force de sa goutte : ni grille ni répétition. L'anneau reste petit (5 à 20 cm), fin
// d'un centimètre, avec une seconde onde à l'intérieur. Sous un pixel, il pâlit au lieu de scintiller.
// Rend la pente de la surface (xy), la crête des anneaux (z) et l'éclat de l'impact (w).
fn rain_ripples(p: vec2<f32>, time: f32, rain: f32, footprint: vec2<f32>) -> vec4<f32> {
    var out = vec4<f32>(0.0);
    for (var l = 0; l < 3; l++) {
        let sc = select(select(0.27, 0.36, l == 1), 0.55, l == 0);
        let turn = 0.5 + 0.9 * f32(l);
        let cs = vec2<f32>(cos(turn), sin(turn));
        let q = vec2<f32>(p.x * cs.x - p.y * cs.y, p.x * cs.y + p.y * cs.x) / sc;
        let id = floor(q);
        let own = rain_draw(id, 0.0, l);
        let beat = time * (1.3 + 1.7 * own.x) + own.y * 9.0;
        let ph = fract(beat);
        let r = rain_draw(id, floor(beat) + 1.0, l);
        if fract(r.z * 7.13) > rain * 0.7 {
            continue;
        }
        let reach = sc * (0.14 + 0.26 * r.z * r.z);
        let turned = (fract(q) - 0.5 - (r.xy - 0.5) * (1.0 - 2.0 * reach / sc)) * sc;
        let v = vec2<f32>(turned.x * cs.x + turned.y * cs.y, -turned.x * cs.y + turned.y * cs.x);
        let d = length(v);
        let dir = v / max(d, 0.0001);
        let px = length(dir * footprint);
        let thin = 0.006 + 0.008 * ph;
        let w = thin + 0.7 * px;
        let env = (1.0 - ph) * (1.0 - ph) * thin / w;
        let e = (d - ph * reach) / w;
        let e2 = (d - ph * reach * 0.55) / w;
        let wave = exp(-e * e) * env;
        let inner = exp(-e2 * e2) * env * 0.5;
        out = vec4<f32>(out.xy - dir * (e * wave + e2 * inner) * 0.34, out.z + wave + inner, out.w);
        let dot_r = 0.012 + 0.7 * px;
        out.w += exp(-d * d / (dot_r * dot_r)) * pow(1.0 - ph, 9.0) * (0.012 / dot_r);
    }
    return out;
}

// Les constantes et fonctions de surface du chantier C4 (rugosité réactive, ondes de kick, flaque de lumière) sont dans
// `road_surface.wesl`, ajouté au bout de ce fichier.

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let world = in.world_position.xyz;
    let p = world.xz; // x = largeur, y = profondeur (z monde)
    let time = road.frame.x;
    let pulse = road.frame.y;
    let energy = road.frame.z;
    let brake = road.frame.w;
    let draw = road.look.x;
    let wet = road.look.y;
    let rain = road.look.z;
    let car = road.car.xyz;
    let ink = road.ink.rgb;
    let ice = road.ice.rgb;
    let mood = road.mood.rgb;
    let glow_color = road.glow.rgb;
    let view_distance = length(view.world_position - world);

    // Asphalte presque noir, grain fin. Avec l'éclairage de scène (C4), le grain se fond dans sa moyenne dès qu'une
    // cellule passe sous deux pixels : aucun scintillement au loin (DA §2.2). Bloc à zéro : le grain d'avant.
    let grain_px = max(fwidth(p.x * 9.0), fwidth(p.y * 4.0));
    let grain_raw = hash(floor(p * vec2<f32>(9.0, 4.0)));
    let grain = mix(grain_raw, mix(grain_raw, 0.5, smoothstep(0.25, 0.6, grain_px)), scene.fog.w);
    var col = ink * (0.82 + 0.3 * grain);

    // L'eau : flaques à rive franche, film mince entre elles. Mouillé, l'asphalte s'assombrit (la rive aussi) ; une flaque ne
    // renvoie presque plus de lumière diffuse : c'est ce noir qui rend ses reflets nets.
    let footprint = fwidth(p);
    let cover = water_cover(p, max(wet, rain), footprint);
    let pud = cover.x;
    let film = smoothstep(0.0, 0.8, max(wet, rain));
    let wet_k = wet * (0.55 + 0.45 * pud);
    col *= (1.0 - 0.4 * film) * (1.0 - 0.6 * cover.y);
    // Part de la lumière diffuse (halos, lueurs) que la surface renvoie encore.
    let matte = (1.0 - 0.45 * film) * (1.0 - 0.88 * pud) * (0.7 + 0.6 * cover.z);

    // Bords : liserés lumineux qui changent de teinte le long de la route
    // L'ambiance du morceau (calme, groove, sommet) teinte les liserés.
    let edge_color = mix(prism((p.y + road.phase.x) * 0.035 + time * 0.35), mood, 0.55);
    let edge = sstep(0.16, 0.0, abs(abs(p.x) - 8.4));
    col += edge_color * (edge * (1.1 + pulse * 1.2)
        + wet_k * sstep(1.2, 0.0, abs(abs(p.x) - 8.4)) * (0.3 + 0.14 * pulse) * (0.6 + 0.4 * vnoise_world(vec2<f32>(p.y * 0.5, p.x * 2.0), vec2<f32>(0.5, 2.0))));

    // Tirets centraux
    let dash_d = abs(gl_mod(p.y + 1000.0, 9.0) - 4.5) - 1.9;
    let dash = sstep(0.1, 0.0, dash_d) * sstep(0.1, 0.0, abs(p.x) - 0.18);
    col += road.azure.rgb * (dash * (0.9 + pulse * 1.4) + wet_k * sstep(1.6, 0.0, dash_d) * sstep(0.9, 0.0, abs(p.x)) * 0.35);

    // Joints transversaux : une vague de lumière à chaque kick
    let seam_d = abs(gl_mod(p.y + 1000.0, 24.0) - 12.0);
    let seam = sstep(0.2, 0.0, seam_d) * sstep(8.6, 7.4, abs(p.x));
    col += prism((p.y + road.phase.y) * 0.05 - time) * seam * (0.2 + pulse * 0.9 + energy * 0.2);

    // Lueur colorée sous la voiture
    let d = (p - car.xz) / vec2<f32>(2.6, 4.2);
    let glow = exp(-dot(d, d));
    col += (mix(road.mint.rgb, glow_color, 0.6) * glow * (0.1 + pulse * 0.2 + energy * 0.1) + glow_color * exp(-dot(d, d) * 1.6) * 0.22) * matte;

    // Flaque de lumière sous le sujet (C4, DA §1.2 règle 6) : `c·exp(−r²/σ²)`, σ = 6 m, dans la teinte de la lumière
    // principale. Elle suit le sujet et lui garde le contraste local le plus fort. Bloc à zéro : rien.
    let pool_r = (p - scene.source.xz) / ROAD_POOL_SIGMA_M;
    col += scene.c_key.rgb * ROAD_POOL_GAIN * exp(-dot(pool_r, pool_r)) * scene.fog.w * matte;

    // Sol mouillé : les lumières des immeubles-vitrines y laissent un reflet et une lueur.
    col += field_sheen(world, view.world_position) * (0.38 + wet_k * 2.4)
        + ice * 0.06 * field_light(world, vec3<f32>(0.0, 1.0, 0.0)) * (1.0 + wet_k * 3.0);

    // Lueur diffuse des optiques sur l'asphalte mouillé (phares devant, feux rouges derrière) : le halo mat autour de la voiture.
    // Les reflets nets viennent des lampes, plus bas.
    let hq = p - car.xz;
    var ahead = 0.0;
    var behind = 0.0;
    for (var s = 0; s < 2; s++) {
        let sx = select(0.75, -0.75, s == 0);
        let da = (hq - vec2<f32>(sx, -9.0)) / vec2<f32>(0.8, 10.0);
        ahead += exp(-dot(da, da));
        let r = (hq - vec2<f32>(sx * 1.05, 2.8)) / vec2<f32>(0.5, 2.4);
        behind += exp(-dot(r, r));
    }
    // Faible, et jamais dans une flaque : l'eau renvoie les phares vers l'avant, pas vers l'œil. Trop forte, cette lueur
    // voilait tout ce que la route reflète.
    col += mix(ice, glow_color, 0.25) * ahead * wet_k * 0.12 * matte;
    col += road.rose.rgb * behind * wet_k * (0.12 + brake * 0.6) * matte;

    // Sol mouillé : reflets des lumières et des fenêtres, brisés par la pluie.
    let water = max(wet, rain);
    if water > 0.02 {
        let pudk = pud;
        let near_k = 1.0 - smoothstep(30.0, 110.0, view_distance);
        var rip = vec4<f32>(0.0);
        if rain > 0.01 {
            rip = rain_ripples(p, time, rain, footprint);
        }
        // Surface de l'eau : presque plane dans une flaque (un break la lisse tout à fait), un peu ondulée sur l'asphalte ;
        // la rugosité, elle, est dans l'étalement du reflet, pas dans ces pentes. Pluie et ondes de kick (C4) s'y ajoutent.
        let sigma = mix(0.02, 0.006, pudk) * (1.0 + 1.5 * rain) * mix(1.0, road_calm_relief(pudk, scene.surface.z), scene.fog.w);
        let n1 = vnoise_world(p * vec2<f32>(2.1, 0.55) + 3.0, vec2<f32>(2.1, 0.55)) - 0.5;
        let n2 = vnoise_world(p * vec2<f32>(0.9, 0.22) + 11.0, vec2<f32>(0.9, 0.22)) - 0.5;
        let slope = vec2<f32>(n1, n2 * 1.5) * sigma + (rip.xy * (0.25 + 0.75 * pudk) + kick_ripples(p) * scene.fog.w) * near_k;
        let normal = normalize(vec3<f32>(slope.x, 1.0, slope.y));
        let incident = normalize(world - view.world_position);
        var reflected = reflect(incident, normal);
        // Un reflet ne passe pas sous la route : une pente forte vue de loin l'y enverrait.
        reflected.y = max(reflected.y, 0.002);
        reflected = normalize(reflected);
        // Fresnel, un peu plus généreux que celui de l'eau pure : la caméra de poursuite regarde la route d'assez haut.
        let facing = clamp(dot(normal, -incident), 0.0, 1.0);
        let fresnel = 0.05 + 0.95 * pow(1.0 - facing, 3.0);
        // Le kick fait frémir les flaques : le reflet s'élargit pendant 180 ms (signal filtré, à plat en respiration).
        let rough = road_roughness(1.0, scene.surface.x * scene.fog.w, rain);
        let spread = mix(FILM_SPREAD, vec2<f32>(0.5 * rough, rough), pudk);
        let px = 0.0011;
        var seen = water_sees(world, reflected, spread, px, view_distance);
        // Aberration du reflet (C4) : près de la caméra et en plein détail, le rouge et le bleu se séparent le long de la
        // route, comme dans un film d'eau. Dans les flaques seulement : ailleurs l'étalement la noie.
        if scene.surface.w * scene.fog.w > 0.5 && near_k > 0.0 && pudk > 0.3 {
            let tilt = vec3<f32>(0.0, 0.0, ROAD_ABERRATION * near_k * pudk);
            let seen_b = water_sees(world, normalize(reflected + tilt), spread, px, view_distance);
            seen = vec3<f32>(seen.r, 0.5 * (seen.g + seen_b.g), seen_b.b);
        }
        // Le grain de l'asphalte casse le film en éclats ; une flaque est lisse.
        let gain = mix(FILM_GAIN * film * (0.5 + 1.0 * cover.z), PUDDLE_GAIN, pudk);
        col += min(seen, vec3<f32>(3.0)) * fresnel * gain;

        // Les gouttes : l'anneau se voit surtout parce qu'il tord le reflet (pente, plus haut) ; sa crête accroche en plus un
        // peu de ce que l'eau reflète. Sur l'asphalte à peine humide, il ne reste que l'éclat de l'impact.
        let lit = mix(ice, mood, 0.4) * 0.25 + field_light(world, vec3<f32>(0.0, 1.0, 0.0)) * 0.7 + min(seen, vec3<f32>(1.5)) * 0.5;
        col += lit * (rip.z * (0.1 + 0.5 * pudk) + rip.w * 0.8) * rain * near_k;
    }

    // Ombre de contact : après l'eau, car la caisse cache aussi au sol ce qu'il refléterait.
    col *= 1.0 - ROAD_SHADOW_DEPTH * car_shadow(p, road.car, road.phase.zw);

    // Zone de glitch : scanlines qui défilent, bandes aux canaux inversés.
    let zw = field_zone(world);
    let road_band = step(0.9, fract(world.z * 0.07 + time * 0.9));
    let road_scan = step(0.5, fract(world.z * 0.9 - time * 4.0));
    col = mix(col, col.brg * 1.4, zw * road_band);
    col += field.zone_tint.rgb * zw * road_scan * 0.3;

    // Décalque : le mot du panneau ERROR, projeté sur la route devant la voiture.
    if field.decal.x > 0.001 {
        let q = (world.xz - field.decal_box.xy) / field.decal_box.zw;
        if abs(q.x) < 1.0 && abs(q.y) < 1.0 {
            // Le haut du mot pointe vers l'avant (-z), pour qu'il se lise depuis le siège.
            let m = glyph_word(decal_map, decal_sampler, vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5), field.decal_word, field.decal.y, time);
            col += (field.zone_tint.rgb * (m.g * 1.6 + m.r) + ice * m.b * field.decal.y) * field.decal.x;
        }
    }

    // Pré-intro : les lignes néon se dessinent depuis la voiture vers l'horizon, avec un front lumineux.
    if draw < 0.999 {
        let reach = draw * 1100.0;
        let ahead_z = car.z - world.z;
        let drawn = 1.0 - smoothstep(reach - 40.0, reach, ahead_z);
        // `pow(x, 2.0)` de GLSL, écrit en produit : `pow` d'une base négative est indéfini en WGSL.
        let u = (ahead_z - reach + 6.0) / 5.0;
        let front = exp(-u * u) * 0.9 * step(ahead_z, reach + 1.0) * smoothstep(0.0, 0.05, draw);
        col = mix(ink * 0.8, col, drawn) + road.mint.rgb * front;
    }

    // Brouillard vers l'encre : la route se perd à l'horizon
    let fog = smoothstep(90.0 - 30.0 * rain, 340.0 - 90.0 * rain, view_distance);
    // Le fondu efface le détail au loin ; la perspective atmosphérique (C3, `atmosphere.wesl`) s'y ajoute.
    col = atmo_fog(mix(col, ink, fog), world, view.world_position);

    return vec4<f32>(col, 1.0);
}

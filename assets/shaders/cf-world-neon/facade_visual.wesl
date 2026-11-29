// Les 30 visuels de l'habillage (C6, P1 §3) sur les panneaux posés par `scenery/city/dressing/place.rs` : dix
// hologrammes (H01–H10, ce fichier), dix enseignes à motif de 16 pas (N01–N10, ce fichier) et dix graffitis UV (G01–G10,
// `facade_visual_graffiti.wesl`).
//
// Ce texte est ajouté au bout de `facade.wesl` (voir `FACADE_SOURCE` dans `material.rs`) : il lit le bloc `facade`. Un
// panneau est une pièce d'archétype (bit 23 du tag) dont les bits 27..31 portent le rang du visuel + 1 (1..30) ; 31 est la
// balise d'une antenne. Tout est `f(uv, temps, signaux)`, sans état ni texture.
//
// Sécurité photosensible (règle 7 de `CLAUDE.md`, WCAG 2.3.1) : rien ici ne lit le pouls brut du kick. Les extinctions
// des motifs de 16 pas et l'éclat des balises sont les niveaux de `FlashLimiter` calculés par `facade/signs.rs` (Rust) et
// rangés dans `facade.signs` ; les accents rapides lisent la voie limitée `facade.motion.x`, et le glitch des
// hologrammes la part rapide autorisée `facade.motion.y` (0 sans flashs, fondue en `MIN_FADE`). Le reste est lent ou à
// luminance moyenne constante (chenillards, rotations, alternance de teinte à la demi-mesure).

// Code de la balise d'antenne dans les bits 27..31.
const VIS_BEACON: u32 = 31u;
// Luminance des tubes d'enseigne (palier E2 de `facade_light.wesl`), des hologrammes et des peintures UV.
const VIS_SIGN_E: f32 = 1.5;
const VIS_HOLO_E: f32 = 1.3;
const VIS_PAINT_E: f32 = 0.9;
// Plafond des tags laser (G02, G10) avant le bloom (P1 §3.3).
const VIS_LASER_CAP: f32 = 1.2;
const VIS_TAU: f32 = 6.2831853;

// Ce que lit un visuel : position (unités de hauteur du panneau, centrée), uv brutes, et les signaux de l'image.
struct VisIn {
    c: vec2<f32>,
    uv: vec2<f32>,
    asp: f32,
    time: f32,
    // Temps musical continu (temps) et phase de la mesure.
    beat: f32,
    bar: f32,
    bass: f32,
    mid: f32,
    high: f32,
    // Voie rapide limitée (0..1) : remplace `k(t)` partout.
    kick: f32,
    seed: f32,
}

// Le niveau d'extinction limité du motif `k` (0 : allumé, 1 : éteint au plus profond).
fn vis_dip(k: u32) -> f32 {
    let v = facade.signs[k / 4u];
    let i = k % 4u;
    return select(select(select(v.w, v.z, i == 2u), v.y, i == 1u), v.x, i == 0u);
}

// Trait de largeur `w` autour d'une distance nulle.
fn vis_line(d: f32, w: f32) -> f32 {
    return 1.0 - smoothstep(0.5 * w, w, d);
}

fn vis_seg(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let t = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * t);
}

fn vis_rot(p: vec2<f32>, a: f32) -> vec2<f32> {
    let s = sin(a);
    let co = cos(a);
    return vec2<f32>(co * p.x - s * p.y, s * p.x + co * p.y);
}

// Distance approchée au bord d'une ellipse de demi-axes `e`.
fn vis_ellipse(p: vec2<f32>, e: vec2<f32>) -> f32 {
    return abs(length(p / e) - 1.0) * min(e.x, e.y);
}

// ---------------------------------------------------------------------------------------------------------------------
// Hologrammes (P1 §3.1). Chacun rend un masque 0..1 ; le shader commun y applique scanlines, glitch et Fresnel.

fn vis_h01(i: VisIn) -> f32 {
    // NEUROVA : cerveau filaire en rotation Y sur 8 mesures, synapses allumées par les aigus.
    let q = i.c - vec2<f32>(0.0, 0.04);
    let e = vec2<f32>(0.42, 0.3);
    var m = vis_line(vis_ellipse(q, e), 0.014);
    let rot = VIS_TAU * fract(i.bar / 8.0);
    for (var k = 0; k < 4; k++) {
        let a = abs(cos(rot + f32(k) * 0.785398)) * e.x + 0.002;
        m = max(m, 0.6 * vis_line(vis_ellipse(q, vec2<f32>(a, e.y)), 0.009));
    }
    let g = floor(q * 10.0);
    let r = h21(g + vec2<f32>(i.seed, 3.0));
    let inside = step(length(q / e), 0.95);
    let on = step(0.5, fract(r * 7.0 + floor(i.beat)));
    let syn = step(0.72, r) * vis_line(length(fract(q * 10.0) - 0.5), 0.2) * inside * (0.3 + 1.2 * i.high * on);
    return max(m, syn);
}

fn vis_h02(i: VisIn) -> f32 {
    // KIRIN-9 : canette et anneaux de liquide en orbite (4 mesures), rayon des anneaux ∝ basses.
    let can = abs(max(abs(i.c.x) - 0.12, abs(i.c.y) - 0.3));
    var m = vis_line(can, 0.016);
    let orbit = VIS_TAU * fract(i.bar / 4.0);
    for (var k = 0; k < 3; k++) {
        let y = 0.22 * sin(orbit + f32(k) * 2.094);
        let rx = 0.22 + 0.12 * i.bass + 0.03 * f32(k);
        m = max(m, 0.8 * vis_line(vis_ellipse(i.c - vec2<f32>(0.0, y), vec2<f32>(rx, 0.05)), 0.012));
    }
    // Éclaboussure sur le 1 : des gouttes qui s'écartent pendant le premier temps.
    let splash = 1.0 - smoothstep(0.0, 0.25, fract(i.bar / 4.0));
    let a = atan2(i.c.y - 0.3, i.c.x);
    let drops = step(0.8, fract(a * 2.0)) * vis_line(abs(length(i.c - vec2<f32>(0.0, 0.3)) - 0.1 - 0.2 * (1.0 - splash)), 0.02);
    return max(m, drops * splash);
}

fn vis_h03(i: VisIn) -> f32 {
    // AXIOM Motors : moto en nuage de points, balayage bas → haut (2 mesures), traînées ∝ médiums.
    let p = i.c;
    let wheels = min(abs(length(p - vec2<f32>(-0.25, -0.15)) - 0.12), abs(length(p - vec2<f32>(0.25, -0.15)) - 0.12));
    let frame = min(min(vis_seg(p, vec2<f32>(-0.25, -0.15), vec2<f32>(0.0, 0.05)), vis_seg(p, vec2<f32>(0.0, 0.05), vec2<f32>(0.25, -0.15))), vis_seg(p, vec2<f32>(-0.1, 0.08), vec2<f32>(0.2, 0.1)));
    let shape = vis_line(min(wheels, frame), 0.03);
    // Nuage de points : la forme échantillonnée sur une grille fine.
    let dots = vis_line(length(fract(p * 40.0) - 0.5), 0.45);
    let scan_y = mix(-0.4, 0.4, fract(i.bar / 2.0));
    let trail = smoothstep(-0.1 - 0.4 * i.mid, 0.0, p.x) * (1.0 - step(0.0, p.x)) * vis_line(abs(p.y + 0.0), 0.2);
    let swept = 0.4 + 0.6 * vis_line(abs(p.y - scan_y), 0.04);
    return max(shape * dots * swept, 0.4 * trail * dots * vis_line(wheels, 0.08));
}

fn vis_h04(i: VisIn) -> f32 {
    // LUXE//VOID : mannequin en tranches voxel, décalées en X par le kick (limité), recomposition sur 4 mesures.
    let slice = floor((i.c.y + 0.5) * 14.0);
    let phase = fract(i.bar / 4.0);
    let spread = sin(VIS_TAU * phase) * 0.06 + 0.08 * i.kick;
    let x = i.c.x - spread * (h21(vec2<f32>(slice, i.seed)) - 0.5) * 2.0;
    let head = length(vec2<f32>(x, i.c.y - 0.3)) - 0.07;
    let body = abs(x) - mix(0.05, 0.13, smoothstep(-0.4, 0.15, i.c.y)) * step(i.c.y, 0.2);
    let gap = step(0.15, fract((i.c.y + 0.5) * 14.0));
    return (1.0 - smoothstep(0.0, 0.01, min(head, body))) * gap * step(-0.42, i.c.y);
}

fn vis_h05(i: VisIn) -> f32 {
    // ORBITAL Bank : pièce-planète, anneau de chiffres qui précesse (16 mesures), chiffres à la vitesse des médiums.
    var m = vis_line(abs(length(i.c) - 0.18), 0.014);
    m = max(m, 0.5 * vis_line(abs(length(i.c) - 0.12), 0.01));
    let tilt = 0.4 * sin(VIS_TAU * i.bar / 16.0);
    let q = vis_rot(i.c, tilt);
    let ring = vis_ellipse(q, vec2<f32>(0.38, 0.09));
    let along = atan2(q.y / 0.09, q.x / 0.38) / VIS_TAU;
    let digit = step(0.35, fract(along * 24.0 - i.time * (0.1 + 0.5 * i.mid)));
    let front = select(0.35, 1.0, q.y < 0.0 || length(i.c) > 0.18);
    return max(m, vis_line(ring, 0.022) * digit * front);
}

fn vis_h06(i: VisIn) -> f32 {
    // SYNTHÉA : double hélice et gélules, montée en vis sans fin (8 mesures), pas ∝ 1 + 0,3·B.
    let pitch = 9.0 * (1.0 + 0.3 * i.bass);
    let y = i.c.y - fract(i.bar / 8.0) * 2.0;
    let s1 = 0.16 * sin(y * pitch);
    let s2 = -s1;
    var m = max(vis_line(abs(i.c.x - s1), 0.016), vis_line(abs(i.c.x - s2), 0.016));
    let rung = step(0.7, fract(y * pitch / VIS_TAU * 2.0)) * step(abs(i.c.x), abs(s1));
    m = max(m, 0.5 * rung);
    let caps = vis_line(length(vec2<f32>(i.c.x * 2.0, fract(y * 3.0) - 0.5)) - 0.12, 0.02) * step(0.3, abs(i.c.x));
    return max(m, 0.7 * caps);
}

fn vis_h07(i: VisIn) -> f32 {
    // HOSHI Air : drone-origami, quatre poses clés interpolées (4 mesures), changement de pose sur le temps.
    let pose = floor(i.beat) % 4.0;
    let t = smoothstep(0.0, 0.3, fract(i.beat));
    let fold0 = 0.1 + 0.08 * pose;
    let fold1 = 0.1 + 0.08 * ((pose + 1.0) % 4.0);
    let f = mix(fold0, fold1, t);
    let tip = vec2<f32>(0.0, 0.25);
    let l = vec2<f32>(-0.38, -0.1 + f);
    let r = vec2<f32>(0.38, -0.1 + f);
    let tail = vec2<f32>(0.0, -0.2);
    let d = min(min(vis_seg(i.c, tip, l), vis_seg(i.c, tip, r)), min(min(vis_seg(i.c, l, tail), vis_seg(i.c, r, tail)), vis_seg(i.c, tip, tail)));
    return vis_line(d, 0.016);
}

fn vis_h08(i: VisIn, par: vec2<f32>) -> f32 {
    // MIRAGE VR : visage masqué, faux volume par parallaxe (8 mesures), profondeur ∝ énergie lente (Δ de la scène).
    let depth = 0.04 + 0.1 * scene.c_fill.w;
    let sway = 0.3 * sin(VIS_TAU * i.bar / 8.0);
    var m = 0.0;
    for (var k = 0; k < 3; k++) {
        let z = f32(k) / 2.0;
        let q = i.c + (par + vec2<f32>(sway, 0.0)) * depth * z;
        let face = vis_ellipse(q, vec2<f32>(0.22 - 0.03 * z, 0.32 - 0.04 * z));
        let visor = abs(max(abs(q.x) - 0.17, abs(q.y - 0.06) - 0.04));
        m = max(m, (0.4 + 0.3 * z) * vis_line(min(face, visor), 0.014));
    }
    return m;
}

fn vis_h09(i: VisIn) -> f32 {
    // TITAN Cement : cube éclaté en 27 blocs (2 mesures), écartement = onde du kick limitée.
    let open = 0.5 - 0.5 * cos(VIS_TAU * fract(i.bar / 2.0));
    let gap = 0.02 + 0.05 * open + 0.04 * i.kick;
    let cell = 0.09;
    let pitch = cell + gap;
    let g = clamp(round(i.c / pitch), vec2<f32>(-1.0), vec2<f32>(1.0));
    let q = i.c - g * pitch;
    // Troisième dimension : le bloc arrière est décalé en diagonale.
    let back = q - vec2<f32>(0.04, 0.04) * (1.0 + open);
    let box = abs(max(abs(q.x), abs(q.y)) - cell * 0.5);
    let box_b = abs(max(abs(back.x), abs(back.y)) - cell * 0.5);
    return max(vis_line(box, 0.01), 0.4 * vis_line(box_b, 0.008));
}

fn vis_h10(i: VisIn) -> f32 {
    // ZÉNITH Énergie : soleil filaire, pulsation radiale sur la mesure, protubérances ∝ transitoires (voie limitée).
    let r = length(i.c);
    let a = atan2(i.c.y, i.c.x);
    let swell = 0.18 + 0.02 * sin(VIS_TAU * fract(i.bar));
    var m = vis_line(abs(r - swell), 0.014);
    m = max(m, 0.5 * vis_line(abs(r - swell * 0.6), 0.01));
    let flare = swell + (0.05 + 0.15 * facade.texture.x) * pow(max(sin(a * 7.0 + i.seed), 0.0), 6.0);
    m = max(m, vis_line(abs(r - flare), 0.012) * step(swell, r));
    return m;
}

// Le shader hologramme commun (P1 §3.1) : `α = fresnel² · (0,6 + 0,4·step(.5, fract(y·120 − t·3))) · (1 − glitch)`.
// Écart : un panneau plat vu de face a un Fresnel nul ; le terme est `0,45 + 0,55·fresnel²`.
fn vis_holo(k: u32, i: VisIn, n: vec3<f32>, to_eye: vec3<f32>, par: vec2<f32>) -> vec3<f32> {
    var m = 0.0;
    switch k {
        case 0u: { m = vis_h01(i); }
        case 1u: { m = vis_h02(i); }
        case 2u: { m = vis_h03(i); }
        case 3u: { m = vis_h04(i); }
        case 4u: { m = vis_h05(i); }
        case 5u: { m = vis_h06(i); }
        case 6u: { m = vis_h07(i); }
        case 7u: { m = vis_h08(i, par); }
        case 8u: { m = vis_h09(i); }
        default: { m = vis_h10(i); }
    }
    let fres = 1.0 - abs(dot(n, to_eye));
    let scan = 0.6 + 0.4 * step(0.5, fract(i.uv.y * 120.0 - i.time * 3.0));
    let glitch = step(0.97 - 0.1 * facade.texture.y, h21(vec2<f32>(floor(i.uv.y * 40.0), floor(i.time * 24.0)))) * facade.motion.y;
    let alpha = (0.45 + 0.55 * fres * fres) * scan * (1.0 - glitch);
    let hue = vis_holo_color(k);
    // Un voile ténu sur tout le panneau : le volume de projection.
    return hue * (m * alpha + 0.04) * VIS_HOLO_E;
}

fn vis_holo_color(k: u32) -> vec3<f32> {
    switch k {
        case 0u: { return vec3<f32>(0.3, 0.75, 1.0); }
        case 1u: { return vec3<f32>(0.55, 1.0, 0.45); }
        case 2u: { return vec3<f32>(1.0, 0.35, 0.15); }
        case 3u: { return vec3<f32>(0.95, 0.4, 1.0); }
        case 4u: { return vec3<f32>(1.0, 0.8, 0.3); }
        case 5u: { return vec3<f32>(0.4, 1.0, 0.85); }
        case 6u: { return vec3<f32>(0.85, 0.9, 1.0); }
        case 7u: { return vec3<f32>(0.6, 0.45, 1.0); }
        case 8u: { return vec3<f32>(0.8, 0.8, 0.75); }
        default: { return vec3<f32>(1.0, 0.6, 0.2); }
    }
}

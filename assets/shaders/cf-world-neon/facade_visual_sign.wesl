// Les dix enseignes néo-synthwave (C6, P1 §3.2), le panneau entier et la balise des antennes. Suite de
// `facade_visual.wesl` (mêmes outils `vis_*`), ajoutée au bout de `facade.wesl`.
//
// Une enseigne : un logo vectoriel en tubes à gauche (un carré de la hauteur du panneau), puis ses caractères. Le
// lecteur de façade n'a pas de police : un caractère est un idéogramme procédural de 3 à 5 traits tirés d'une grille 3×3
// (le texte de P1 garde son nombre de caractères). Motif de 16 pas : l'enseigne est allumée par défaut et chaque pas éteint
// devient une extinction demandée au limiteur (`facade/signs.rs`), dont le niveau arrive ici par `vis_dip`.

// Nombre de caractères du texte de chaque enseigne (N01..N10).
fn vis_sign_chars(k: u32) -> f32 {
    return select(select(2.0, 1.0, k == 3u), 5.0, k == 9u);
}

fn vis_sign_color(k: u32, bar: f32) -> vec3<f32> {
    switch k {
        case 0u: { return vec3<f32>(0.25, 0.95, 1.0); }
        case 1u: { return vec3<f32>(1.0, 0.42, 0.1); }
        case 2u: { return vec3<f32>(1.0, 0.2, 0.85); }
        case 3u: { return vec3<f32>(0.35, 1.0, 0.7); }
        case 4u: { return vec3<f32>(1.0, 0.72, 0.15); }
        case 5u: { return vec3<f32>(0.62, 0.3, 1.0); }
        // N07 : cyan et magenta en alternance à la demi-mesure (teinte seule, luminance voisine).
        case 6u: { return mix(vec3<f32>(0.25, 0.9, 1.0), vec3<f32>(1.0, 0.25, 0.85), step(0.5, fract(bar))); }
        case 7u: { return vec3<f32>(1.0, 0.45, 0.7); }
        case 8u: { return vec3<f32>(0.35, 0.55, 1.0); }
        default: { return vec3<f32>(0.75, 0.95, 1.0); }
    }
}

// Logo de l'enseigne `k`, `p` centré dans un carré de côté 1. Rend une distance au tube (unités du carré).
fn vis_logo(k: u32, p: vec2<f32>, bar: f32, beat: f32) -> f32 {
    switch k {
        case 0u: {
            // Circuit en spirale carrée.
            let s = max(abs(p.x), abs(p.y)) * 5.0 + atan2(p.y, p.x) / VIS_TAU;
            return select(abs(fract(s) - 0.5) / 5.0, 1.0, max(abs(p.x), abs(p.y)) > 0.4);
        }
        case 1u: {
            // Bol et trois volutes en chenillard (une volute vive par temps).
            let bowl = select(1.0, abs(length(p - vec2<f32>(0.0, 0.05)) - 0.35), p.y < 0.05);
            let rim = vis_seg(p, vec2<f32>(-0.38, 0.05), vec2<f32>(0.38, 0.05));
            var d = min(bowl, rim);
            for (var v = 0; v < 3; v++) {
                let x = -0.18 + 0.18 * f32(v);
                let y = p.y - 0.12;
                let curl = abs(p.x - x - 0.05 * sin(y * 18.0)) + select(1.0, 0.0, y > 0.0 && y < 0.3);
                let lit = select(0.6, 0.0, i32(floor(beat)) % 3 == v);
                d = min(d, curl + lit * 0.02);
            }
            return d;
        }
        case 2u: {
            // Double chevron.
            let q = vec2<f32>(abs(p.x), p.y);
            let c1 = vis_seg(q, vec2<f32>(0.0, 0.15), vec2<f32>(0.32, -0.1));
            let c2 = vis_seg(q, vec2<f32>(0.0, -0.05), vec2<f32>(0.32, -0.3));
            return min(c1, c2);
        }
        case 3u: {
            // Croix dans un hexagone.
            let q = abs(p);
            let hex = abs(max(q.x * 0.866 + q.y * 0.5, q.y) - 0.36);
            let cross = min(vis_seg(p, vec2<f32>(-0.16, 0.0), vec2<f32>(0.16, 0.0)), vis_seg(p, vec2<f32>(0.0, -0.16), vec2<f32>(0.0, 0.16)));
            return min(hex, cross);
        }
        case 4u: {
            // Trois losanges.
            var d = 1.0;
            for (var v = 0; v < 3; v++) {
                let q = p - vec2<f32>(-0.26 + 0.26 * f32(v), 0.0);
                d = min(d, abs(abs(q.x) + abs(q.y) * 0.7 - 0.11));
            }
            return d;
        }
        case 5u: {
            // Œil barré.
            let lid = max(length(p - vec2<f32>(0.0, -0.25)) - 0.42, length(p - vec2<f32>(0.0, 0.25)) - 0.42);
            let pupil = abs(length(p) - 0.08);
            let bar_d = vis_seg(p, vec2<f32>(-0.35, -0.3), vec2<f32>(0.35, 0.3));
            return min(min(abs(lid), pupil), bar_d);
        }
        case 6u: {
            // Clé et éclair.
            let ring = abs(length(p - vec2<f32>(-0.2, 0.15)) - 0.1);
            let shaft = vis_seg(p, vec2<f32>(-0.13, 0.08), vec2<f32>(0.1, -0.2));
            let tooth = vis_seg(p, vec2<f32>(0.03, -0.11), vec2<f32>(0.1, -0.05));
            let b0 = vis_seg(p, vec2<f32>(0.25, 0.35), vec2<f32>(0.12, 0.05));
            let b1 = vis_seg(p, vec2<f32>(0.12, 0.05), vec2<f32>(0.26, 0.02));
            let b2 = vis_seg(p, vec2<f32>(0.26, 0.02), vec2<f32>(0.14, -0.3));
            return min(min(ring, min(shaft, tooth)), min(b0, min(b1, b2)));
        }
        case 7u: {
            // Lemniscate tracée (le point traceur est ajouté par `vis_sign`).
            var d = 1.0;
            for (var s = 0; s < 32; s++) {
                let t = VIS_TAU * f32(s) / 32.0;
                let den = 1.0 + sin(t) * sin(t);
                let a = 0.38 * vec2<f32>(cos(t), sin(t) * cos(t)) / den;
                let t1 = VIS_TAU * f32(s + 1) / 32.0;
                let den1 = 1.0 + sin(t1) * sin(t1);
                let b = 0.38 * vec2<f32>(cos(t1), sin(t1) * cos(t1)) / den1;
                d = min(d, vis_seg(p, a, b));
            }
            return d;
        }
        case 8u: {
            // Verre incliné.
            let q = vis_rot(p, 0.35);
            let cup = min(vis_seg(q, vec2<f32>(-0.18, 0.3), vec2<f32>(0.0, 0.0)), vis_seg(q, vec2<f32>(0.18, 0.3), vec2<f32>(0.0, 0.0)));
            let stem = vis_seg(q, vec2<f32>(0.0, 0.0), vec2<f32>(0.0, -0.25));
            let foot = vis_seg(q, vec2<f32>(-0.12, -0.25), vec2<f32>(0.12, -0.25));
            return min(min(cup, stem), foot);
        }
        default: {
            // Skyline en cinq traits.
            var d = 1.0;
            var tops = array<f32, 6>(-0.1, 0.2, 0.05, 0.35, -0.05, 0.1);
            for (var s = 0; s < 5; s++) {
                let x0 = -0.4 + 0.16 * f32(s);
                d = min(d, vis_seg(p, vec2<f32>(x0, tops[s]), vec2<f32>(x0 + 0.16, tops[s + 1])));
            }
            return d;
        }
    }
}

// Un idéogramme procédural : 3 à 5 traits d'une grille 3×3, tirés de `code`. `p` dans [-0,5, 0,5]².
fn vis_glyph(p: vec2<f32>, code: f32) -> f32 {
    var d = 1.0;
    // Toujours un trait horizontal central ou vertical, pour que le caractère tienne.
    let spine = h21(vec2<f32>(code, 1.7)) > 0.5;
    d = select(vis_seg(p, vec2<f32>(0.0, -0.35), vec2<f32>(0.0, 0.35)), vis_seg(p, vec2<f32>(-0.35, 0.0), vec2<f32>(0.35, 0.0)), spine);
    for (var s = 0; s < 4; s++) {
        let r = h21(vec2<f32>(code, f32(s) * 3.1 + 0.4));
        let row = floor(r * 3.0) - 1.0;
        let kind = fract(r * 7.0);
        var a = vec2<f32>(-0.35, row * 0.32);
        var b = vec2<f32>(0.35, row * 0.32);
        if kind > 0.66 {
            a = vec2<f32>(row * 0.32, -0.35);
            b = vec2<f32>(row * 0.32, 0.35);
        } else if kind > 0.4 {
            a = vec2<f32>(-0.3, 0.3 * sign(row + 0.5));
            b = vec2<f32>(0.3 * sign(row + 0.1), -0.3);
        }
        d = min(d, vis_seg(p, a, b) + select(0.0, 1.0, fract(r * 13.0) < 0.25));
    }
    return d;
}

// L'enseigne `k` : tubes du logo et du texte, scintillement de tube commun, extinction limitée du motif.
fn vis_sign(k: u32, i: VisIn, white: vec3<f32>) -> vec3<f32> {
    let hgt = 1.0;
    let p = vec2<f32>(i.uv.x * i.asp, i.uv.y);
    let logo = vis_logo(k, p - vec2<f32>(0.5, 0.5), i.bar, i.beat);
    let chars = vis_sign_chars(k);
    // Les caractères remplissent ce qui reste à droite du logo, carrés, centrés.
    let room = max(i.asp - 1.0, 0.6);
    let cw = min(room / chars, hgt * 0.8);
    let x0 = 1.0 + 0.5 * (room - cw * chars);
    let ci = floor((p.x - x0) / cw);
    let inside = ci >= 0.0 && ci < chars;
    var text = 1.0;
    if inside {
        let q = vec2<f32>(fract((p.x - x0) / cw) - 0.5, (p.y - 0.5) / (cw / hgt * 0.9));
        text = vis_glyph(q, f32(k) * 7.0 + ci) * cw;
        // N10 : allumage lettre par lettre, un caractère par temps (le cinquième avec le quatrième) ; l'extinction sur le
        // 1 est celle du motif (voir `SIGN_MOTIFS`, Rust).
        if k == 9u {
            let lit = min(floor(fract(i.bar) * 4.0) + 1.0, 4.0) + select(0.0, 1.0, fract(i.bar) >= 0.75);
            text += select(1.0, 0.0, ci < lit);
        }
    }
    var d = min(logo, text);
    // N08 : le point traceur sur la lemniscate, `τ = 2π·φ_bar`.
    var tracer = 0.0;
    if k == 7u {
        let t = VIS_TAU * fract(i.bar);
        let den = 1.0 + sin(t) * sin(t);
        let at = vec2<f32>(0.5, 0.5) + 0.38 * vec2<f32>(cos(t), sin(t) * cos(t)) / den;
        tracer = vis_line(length(p - at), 0.06);
    }
    let base = vis_sign_color(k, i.bar);
    let tube = neon_tube(base, white, d, 0.035) + white * tracer;
    // Scintillement de tube : `I = motif · (0,92 + 0,08·N1(t·50 + h)) · (1 + 0,25·k(t))`, le motif étant l'extinction
    // limitée ; N04 respire en `sin²(π·φ_bar)` (une mesure, sans front).
    let n1 = vnoise(vec2<f32>(i.time * 50.0 + i.seed, i.seed));
    var gain = (1.0 - vis_dip(k)) * (0.92 + 0.08 * n1) * (1.0 + 0.25 * i.kick);
    if k == 3u {
        let s = sin(3.1415927 * fract(i.bar));
        gain *= 0.55 + 0.45 * s * s;
    }
    // Le caisson : une plaque sombre teintée par ses tubes.
    return base * 0.04 + tube * gain * VIS_SIGN_E;
}

// La pointe d'une antenne : un feu rouge d'obstacle. Toutes les balises battent ensemble (comme un parc d'éoliennes),
// sur la voie du limiteur `facade.signs[2].z` ; sans flashs il reste une veilleuse fixe.
fn vis_beacon(top_d: f32, mast: vec3<f32>) -> vec3<f32> {
    let lamp = 1.0 - smoothstep(0.25, 0.6, top_d);
    let red = vec3<f32>(1.0, 0.08, 0.04);
    return mast + red * lamp * (0.35 + 2.4 * facade.signs[2].z);
}

// Un panneau habillé : la face avant porte le visuel `code` (1..30), les autres faces sont le caisson. `dist` estompe le
// détail au loin (ce qui reste est la moyenne du motif, sans scintillement).
fn visual_panel(code: u32, local: vec3<f32>, size: vec3<f32>, normal_l: vec3<f32>, n: vec3<f32>, to_eye: vec3<f32>, cam_l: vec3<f32>, seed: f32, tint: vec3<f32>, white: vec3<f32>, dist: f32) -> vec3<f32> {
    let frame_col = tint * 0.03;
    if normal_l.z < 0.5 {
        return frame_col;
    }
    let k = code - 1u;
    var i: VisIn;
    i.uv = vec2<f32>(local.x / size.x + 0.5, local.y / size.y);
    i.asp = size.x / max(size.y, 0.01);
    i.c = vec2<f32>((i.uv.x - 0.5) * i.asp, i.uv.y - 0.5);
    i.time = facade.frame.x;
    i.beat = facade.audio.y;
    i.bar = facade.audio.y / 4.0;
    i.bass = facade.frame.z;
    i.mid = facade.frame.w;
    i.high = facade.texture.y;
    i.kick = facade.motion.x * facade.motion.y;
    i.seed = seed;
    var col: vec3<f32>;
    if k < 10u {
        // Parallaxe de H08 : la caméra dans le repère du panneau.
        let par = clamp(cam_l.xy / max(abs(cam_l.z), 0.1), vec2<f32>(-1.0), vec2<f32>(1.0));
        col = vis_holo(k, i, n, to_eye, par);
    } else if k < 20u {
        col = vis_sign(k - 10u, i, white);
    } else {
        col = vis_graffiti(k - 20u, i, tint, white);
    }
    // Le détail se fond dans sa moyenne au loin (et sous 4 pixels par motif).
    let fade = smoothstep(90.0, 220.0, dist);
    return mix(col, tint * 0.12 + white * 0.03, fade) + frame_col;
}

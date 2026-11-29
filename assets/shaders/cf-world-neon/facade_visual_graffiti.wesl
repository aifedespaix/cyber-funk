// Les dix graffitis procéduraux en UV (C6, P1 §3.3). Suite de `facade_visual.wesl`, ajoutée au bout de `facade.wesl`.
//
// `uv ∈ [0,1]²` (ici corrigé de l'allongement du panneau pour que les motifs restent isotropes), `c = uv − .5`,
// `r = length(c)`, `θ = atan2(c.y, c.x)`. Écarts à P1, assumés et sans état :
// - G02 : le rapport `a:b` est tiré par panneau (le shader ne connaît pas la section) ;
// - G07 : la longueur de coulure `∫B dt mod 1` devient `fract(temps musical / 16)` (une intégrale demande un état) ;
// - G10 : la forme d'onde est une somme de sinus pondérés par les bandes (pas de texture 1D), sans rémanence.

fn vis_fbm(p: vec2<f32>) -> f32 {
    return 0.5 * vnoise(p) + 0.3 * vnoise(p * 2.03 + 7.1) + 0.2 * vnoise(p * 4.1 + 3.7);
}

fn vis_g01(i: VisIn, q: vec2<f32>) -> f32 {
    // Truchet néon : quarts de cercle par tuile, nouveau tirage toutes les 4 mesures ; trait `w = 0,03 + 0,05·B`.
    let n = 5.0;
    let cell = floor(q * n);
    var g = fract(q * n);
    if h21(cell + vec2<f32>(floor(i.bar / 4.0) * 17.0, i.seed)) > 0.5 {
        g.x = 1.0 - g.x;
    }
    let d = min(abs(length(g) - 0.5), abs(length(g - 1.0) - 0.5));
    let w = 0.03 + 0.05 * i.bass;
    return 1.0 - smoothstep(0.0, w, d);
}

fn vis_g02(i: VisIn) -> f32 {
    // Laser-tag Lissajous : `P(τ) = 0,4·(sin(a·τ + δ), sin(b·τ))`, `δ = 2π·φ_bar`, `σ ∝ H`.
    let pick = floor(h21(vec2<f32>(i.seed, 9.3)) * 3.0);
    let ab = select(select(vec2<f32>(3.0, 4.0), vec2<f32>(5.0, 4.0), pick < 1.5), vec2<f32>(3.0, 2.0), pick < 0.5);
    let delta = VIS_TAU * fract(i.bar);
    let sigma = 0.02 + 0.02 * i.high;
    var acc = 0.0;
    for (var s = 0; s < 80; s++) {
        let t = VIS_TAU * f32(s) / 80.0;
        let p = 0.4 * vec2<f32>(sin(ab.x * t + delta), sin(ab.y * t));
        let d = i.c - p;
        acc += exp(-dot(d, d) / (sigma * sigma));
    }
    return min(acc, VIS_LASER_CAP);
}

fn vis_g03(i: VisIn, q: vec2<f32>) -> f32 {
    // Fissures Voronoï : `smoothstep(w, 0, F2 − F1)`, sites déplacés par `0,3·sin(2πφ + 6,28·h)`, `w ∝ k(t)` (limité).
    let n = 4.0;
    let p = q * n;
    let base = floor(p);
    var f1 = 9.0;
    var f2 = 9.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let cell = base + vec2<f32>(f32(x), f32(y));
            let h = h21(cell + i.seed);
            let site = cell + 0.5 + 0.3 * sin(VIS_TAU * fract(i.beat) + 6.28 * vec2<f32>(h, fract(h * 13.7)));
            let d = length(p - site);
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    let w = 0.06 + 0.12 * i.kick;
    return 1.0 - smoothstep(0.0, w, f2 - f1);
}

fn vis_g04(i: VisIn) -> f32 {
    // Rosace polaire : `|r − 0,4·|cos(kθ/2)||`, `k = 3 + floor(5·M)`, rotation `θ += 2π·φ_bar/4`.
    let k = 3.0 + floor(5.0 * clamp(i.mid, 0.0, 0.99));
    let th = atan2(i.c.y, i.c.x) + VIS_TAU * fract(i.bar) / 4.0;
    let d = abs(length(i.c) - 0.4 * abs(cos(k * th / 2.0)));
    return 1.0 - smoothstep(0.0, 0.025, d);
}

fn vis_g05(i: VisIn) -> f32 {
    // Moiré bi-centre : `.5 + .5·sin(f·|c − c1|)·sin(f·|c + c1|)`, `c1 = 0,1·B·(cos t, sin t)`, `f = 60 + 80·H`.
    let c1 = (0.03 + 0.1 * i.bass) * vec2<f32>(cos(i.time), sin(i.time));
    let f = 60.0 + 80.0 * i.high;
    let m = 0.5 + 0.5 * sin(f * length(i.c - c1)) * sin(f * length(i.c + c1));
    return m * (1.0 - smoothstep(0.35, 0.5, length(i.c)));
}

fn vis_g06(i: VisIn, q: vec2<f32>) -> f32 {
    // Glitch en bandes : `uv.x += (h(floor(uv.y·N), floor(t·r)) − .5)·A`, `A = 0,2·transitoire` (voie limitée), puis le tag.
    let n = 12.0;
    let rate = 4.0;
    let shift = (h21(vec2<f32>(floor(i.uv.y * n), floor(i.beat * rate))) - 0.5) * 0.2 * facade.texture.x;
    let p = vec2<f32>(q.x + shift - 0.5 * i.asp, q.y - 0.5);
    // Le tag : trois lettres procédurales penchées.
    let s = vec2<f32>(p.x + 0.25 * p.y, p.y);
    let ci = clamp(floor(s.x / 0.36 + 1.5), 0.0, 2.0);
    let g = vec2<f32>(s.x - (ci - 1.0) * 0.36, s.y) / 0.36;
    return 1.0 - smoothstep(0.0, 0.035, vis_glyph(g, i.seed + ci * 5.0) * 0.36);
}

fn vis_g07(i: VisIn) -> f32 {
    // Pochoir à coulures : un pochoir (étoile) dont la peinture coule, netteté `s ∝ 1 − M`.
    let a = atan2(i.c.y - 0.05, i.c.x);
    let star = length(i.c - vec2<f32>(0.0, 0.05)) - (0.2 + 0.07 * cos(5.0 * a));
    let drip_len = fract(i.beat / 16.0);
    let drip = 0.08 * vis_fbm(i.c * vec2<f32>(8.0, 1.5) + vec2<f32>(0.0, -drip_len * 3.0));
    let runs = select(0.0, smoothstep(0.0, -0.35, i.c.y) * step(0.6, vnoise(vec2<f32>(i.c.x * 30.0, 1.0))) * 0.3, abs(i.c.x) < 0.25);
    let s = 0.01 + 0.04 * (1.0 - clamp(i.mid, 0.0, 1.0));
    return 1.0 - smoothstep(-s, s, star - drip - runs);
}

fn vis_g08(i: VisIn, q: vec2<f32>) -> f32 {
    // Circuit hexagonal : arêtes `|max(|g.x|, |g.y|, |g.x + g.y|) − .5|`, pistes actives si `h < ρ = 0,2 + 0,6·Δ`,
    // impulsion le long des pistes `fract(dist − 2φ)`.
    let n = 5.0;
    let hq = vec2<f32>(q.x * 2.0 / 1.7320508, q.y - q.x / 1.7320508) * n;
    let cell = floor(hq + 0.5);
    let g = hq - cell;
    let d = abs(max(max(abs(g.x), abs(g.y)), abs(g.x + g.y)) - 0.5);
    let rho = 0.2 + 0.6 * clamp(scene.c_fill.w, 0.0, 1.0);
    let on_track = step(h21(cell + i.seed), rho);
    let pulse = fract(length(cell) * 0.3 - 2.0 * fract(i.beat));
    let edge = 1.0 - smoothstep(0.0, 0.06, d);
    return edge * (0.25 + on_track * (0.4 + 0.6 * pulse));
}

fn vis_g09(i: VisIn) -> f32 {
    // Spirale logarithmique : `step(.5, fract(a·ln r + n·θ/2π − φ_bar))`, `n = 2 + floor(4·B)`, `a ∝ 1 + M`.
    let r = max(length(i.c), 1e-3);
    let n = 2.0 + floor(4.0 * clamp(i.bass, 0.0, 0.99));
    let a = 1.5 * (1.0 + i.mid);
    let s = fract(a * log(r) + n * atan2(i.c.y, i.c.x) / VIS_TAU - fract(i.bar));
    return smoothstep(0.45, 0.5, s) * (1.0 - smoothstep(0.95, 1.0, s)) * (1.0 - smoothstep(0.4, 0.5, r));
}

fn vis_g10(i: VisIn) -> f32 {
    // Tag oscilloscope : `smoothstep(w, 0, |c.y − 0,3·wave(uv.x)|)`.
    let x = i.uv.x * i.asp;
    let wave = 0.5 * i.bass * sin(x * 6.0 - i.time * 2.0) + 0.3 * i.mid * sin(x * 17.0 + i.time * 3.0) + 0.2 * i.high * sin(x * 41.0 - i.time * 5.0) + 0.15 * sin(x * 3.0 + i.seed);
    let d = abs(i.c.y - 0.3 * wave);
    return min(1.0 - smoothstep(0.0, 0.02, d), VIS_LASER_CAP);
}

// Le graffiti `k` : motif, vieillissement commun `I·(0,6 + 0,4·fbm(uv·30))·mix(1, 0,3, usure(h))`, peinture UV teintée.
fn vis_graffiti(k: u32, i: VisIn, tint: vec3<f32>, white: vec3<f32>) -> vec3<f32> {
    let q = vec2<f32>(i.uv.x * i.asp, i.uv.y);
    var m = 0.0;
    switch k {
        case 0u: { m = vis_g01(i, q); }
        case 1u: { m = vis_g02(i); }
        case 2u: { m = vis_g03(i, q); }
        case 3u: { m = vis_g04(i); }
        case 4u: { m = vis_g05(i); }
        case 5u: { m = vis_g06(i, q); }
        case 6u: { m = vis_g07(i); }
        case 7u: { m = vis_g08(i, q); }
        case 8u: { m = vis_g09(i); }
        default: { m = vis_g10(i); }
    }
    let wear = h21(vec2<f32>(i.seed, 4.2));
    let aged = m * (0.6 + 0.4 * vis_fbm(i.uv * 30.0)) * mix(1.0, 0.3, wear * wear);
    // Deux encres fluorescentes : la teinte de l'immeuble et sa complémentaire tournée de 120°.
    let ink2 = hue_shifted(tint, 120.0);
    let pick = step(0.5, fract(i.uv.x * 2.0 + i.uv.y + i.seed * 0.13));
    let paint = mix(tint, ink2, pick * 0.6) * 1.2 + white * 0.05;
    return paint * aged * VIS_PAINT_E;
}

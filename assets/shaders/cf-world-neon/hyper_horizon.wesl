// L'horizon d'Hyper-Transit (P1 §1.2 et DA §5, idée n° 2), ajouté au bout de `hyper.wesl`. Une bande additive posée dans
// la couche de fond (devant la voûte, derrière tout le monde) : soleil à bandes, lueur d'horizon et ville-spectrogramme.
//
// La ville-spectrogramme : la profondeur est l'axe du temps. Seize plans de silhouettes, du plus récent (devant, net,
// clair) au plus ancien (derrière, petit, sombre) ; la hauteur d'une tour du plan d'âge `a` est `H = H0·(0,3 + S[a][j])`,
// `j` la bande logarithmique de sa colonne (`f_x = f_min·(f_max/f_min)^x`). Aucune variation de luminance : seules les
// hauteurs bougent, une ligne par temps.
//
// Le maillage est le tube unité couché (axe vertical) : `uv.x` est l'azimut (0..1), `uv.y` la hauteur dans la bande.

const SKY_LAYERS: i32 = 16;
// Hauteur des tours au premier plan (fraction de la bande) et leur largeur (colonnes par quart de tour).
const SKY_H0: f32 = 0.2;
const SKY_COLUMNS: f32 = 48.0;
// Soleil : centre (azimut 0,5 = devant, hauteur), rayon (fraction de la bande), bandes `n`, défilement `v_s`.
const SUN_Y: f32 = 0.34;
const SUN_R: f32 = 0.26;
const SUN_BANDS: f32 = 14.0;
const SUN_SCROLL: f32 = 0.12;

fn spectro(age: i32, band: i32) -> f32 {
    let i = age * 32 + band;
    return history.rows[i / 4][i % 4];
}

fn horizon(in: HyperVarying) -> vec4<f32> {
    let presence = clamp(hyper.source.w, 0.0, 1.0);
    if presence <= 0.0 {
        return vec4<f32>(0.0);
    }
    let y = clamp(in.uv.y, 0.0, 1.0);
    // Azimut centré devant la route (−z) : 0 devant, ±0,5 derrière.
    let az = fract(in.uv.x + 0.25) - 0.5;
    // Lueur d'horizon.
    var col = hyper.magenta.rgb * exp(-y * 9.0) * 0.6 + hyper.cyan.rgb * exp(-y * 22.0) * 0.25;
    // Soleil à bandes : `mask = step(fract(y·n − t·v_s), 0,35 + 0,5·y)`, rayon `R_s·(1 + 0,04·k)` (k : onde de kick, une
    // déformation de taille, pas d'éclat).
    let kick = min(wave(scene.kick_age, 0.0, 1.0, 0.12), 1.0);
    let aspect = 6.0;
    let d = length(vec2<f32>(az * aspect, y - SUN_Y));
    let radius = SUN_R * (1.0 + 0.04 * kick);
    let disc = 1.0 - smoothstep(radius - 0.006, radius, d);
    let sy = (y - (SUN_Y - radius)) / (2.0 * radius);
    let bands = select(1.0, step(fract(sy * SUN_BANDS - hyper.frame.x * SUN_SCROLL), 0.35 + 0.5 * sy), y < SUN_Y);
    let sun = mix(hyper.magenta.rgb, hyper.sun.rgb, smoothstep(SUN_Y - radius, SUN_Y + radius, y));
    col += sun * disc * bands * 1.4;
    // Ville-spectrogramme : du plan le plus récent au plus ancien, le premier qui couvre le pixel le colore.
    let x = abs(az) * 2.0;
    for (var layer = 0; layer < SKY_LAYERS; layer++) {
        let age = layer * 4;
        let depth = f32(layer) / f32(SKY_LAYERS);
        let shift = f32(layer) * 0.137;
        let column = floor((x + shift) * SKY_COLUMNS * (1.0 + depth));
        let xf = fract(column / (SKY_COLUMNS * 2.0));
        let band = clamp(i32(xf * 32.0), 0, 31);
        let s = spectro(age, band);
        let h = SKY_H0 * (0.3 + s) * (1.0 - 0.6 * depth) * (0.75 + 0.5 * h11(column + f32(layer) * 13.0));
        if y < h {
            let edge = 1.0 - smoothstep(0.0, 0.006 + depth * 0.004, h - y);
            let tint = mix(hyper.cyan.rgb, hyper.magenta.rgb, depth);
            // Le corps de la tour cache le soleil et la lueur derrière elle.
            col = hyper.ink.rgb * 0.3 + tint * (edge * (1.0 - depth) * 0.9 + 0.04);
            break;
        }
    }
    return vec4<f32>(col * presence * hyper.fx2.x, 0.0);
}

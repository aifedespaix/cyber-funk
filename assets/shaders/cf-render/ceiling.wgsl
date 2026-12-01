// Plafond mesuré (verrou final, WCAG 2.3.1) : dernière passe sur l'image composée, après tonemapping et grain.
// Libre (`enabled = 0`), l'image passe telle quelle. Plafonnée, chaque pixel est mélangé à la sortie de l'image
// précédente dans la proportion juste nécessaire pour que la luminance moyenne de sa case (grille 16 × 9) ne varie que
// de max_step (et le rouge saturé de max_step · red_ratio) : out = mix(image, précédente, part). La part est calculée
// par case (moyennes de l'image d'entrée `cells_in`, mesurées juste avant dans la même image, et de la sortie
// précédente `cells_prev`), puis interpolée entre centres de cases (pas de blocs). Une zone dont la moyenne ne bouge
// pas n'est pas touchée. max_step = 0 : l'image est tenue. Jamais de coupure.
// La sortie est aussi écrite dans l'historique (seconde cible) : c'est la « précédente » de l'image suivante.
// Miroir Rust de référence : `cf_show::limiter::ceiling::{cell_hold, ceiling_pixel}`.

struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct Ceiling {
    max_step: f32,
    enabled: f32,
    red_ratio: f32,
    parity: u32,
};

const GRID: vec2<u32> = vec2<u32>(16u, 9u);

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var history_texture: texture_2d<f32>;
@group(0) @binding(2) var<uniform> ceiling: Ceiling;
@group(0) @binding(3) var<storage, read> cells_in: array<vec2<f32>>;
@group(0) @binding(4) var<storage, read> cells_prev: array<vec2<f32>>;

struct Out {
    @location(0) color: vec4<f32>,
    @location(1) history: vec4<f32>,
};

fn part(delta: f32, allowed: f32) -> f32 {
    return select(0.0, 1.0 - allowed / delta, delta > allowed);
}

// Part de la sortie précédente à garder dans la case `c` (miroir de `cell_hold`).
fn cell_hold(c: vec2<u32>) -> f32 {
    let i = c.y * GRID.x + c.x;
    let d = abs(cells_in[i] - cells_prev[i]);
    let step = max(ceiling.max_step, 0.0);
    return clamp(max(part(d.x, step), part(d.y, step * ceiling.red_ratio)), 0.0, 1.0);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> Out {
    let px = vec2<i32>(in.position.xy);
    let c = textureLoad(screen_texture, px, 0);
    var o = c.rgb;
    if (ceiling.enabled > 0.5) {
        let p = textureLoad(history_texture, px, 0).rgb;
        // Position dans la grille, en centres de cases ; bords tenus par la case du bord.
        let size = vec2<f32>(textureDimensions(screen_texture));
        let g = clamp(in.position.xy / size * vec2<f32>(GRID) - 0.5, vec2<f32>(0.0), vec2<f32>(GRID - 1u));
        let c0 = vec2<u32>(floor(g));
        let c1 = min(c0 + 1u, GRID - 1u);
        let f = g - floor(g);
        let top = mix(cell_hold(c0), cell_hold(vec2<u32>(c1.x, c0.y)), f.x);
        let bottom = mix(cell_hold(vec2<u32>(c0.x, c1.y)), cell_hold(c1), f.x);
        o = mix(c.rgb, p, mix(top, bottom, f.y));
    }
    return Out(vec4<f32>(o, c.a), vec4<f32>(o, 1.0));
}

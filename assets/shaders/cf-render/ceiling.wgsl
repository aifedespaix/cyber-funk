// Plafond mesuré (verrou final, WCAG 2.3.1) : dernière passe sur l'image composée, après tonemapping et grain.
// Libre (`enabled = 0`), l'image passe telle quelle. Plafonnée, l'image en cours est assombrie (gain) ou éclaircie
// (remontée vers le blanc) juste assez pour que la luminance moyenne de chaque case (grille 16 × 9) ne varie que de
// max_step : les détails restent, et aucune image passée n'est rejouée (elle laisserait des copies derrière tout ce qui
// bouge). Seul le rouge saturé (variation max_step · red_ratio) se mêle à la couleur moyenne précédente de la case. Les
// retouches sont interpolées entre centres de cases (pas de blocs). Une case dont la moyenne ne bouge pas n'est pas
// touchée. max_step = 0 : luminance tenue. Jamais de coupure.
// Miroir Rust de référence : `cf_show::limiter::tone::{cell_tone, ceiling_pixel}`.

struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct Ceiling {
    max_step: f32,
    enabled: f32,
    red_ratio: f32,
};

const GRID: vec2<u32> = vec2<u32>(16u, 9u);
const RED_FLOOR: f32 = 0.01;

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var<uniform> ceiling: Ceiling;
@group(0) @binding(2) var<storage, read> cells_in: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read> cells_prev: array<vec2<f32>>;
@group(0) @binding(4) var<storage, read> colors_prev: array<vec4<f32>>;

fn index(c: vec2<u32>) -> u32 {
    return c.y * GRID.x + c.x;
}

fn part(delta: f32, allowed: f32) -> f32 {
    return select(0.0, 1.0 - allowed / delta, delta > allowed);
}

// Retouche de la case `c` : x = gain, y = remontée, z = part de la couleur précédente (miroir de `cell_tone`).
fn cell_tone(c: vec2<u32>) -> vec3<f32> {
    let i = index(c);
    let input = cells_in[i];
    let prev = cells_prev[i];
    let max_step = max(ceiling.max_step, 0.0);
    let target_y = prev.x + clamp(input.x - prev.x, -max_step, max_step);
    var gain = 1.0;
    var lift = 0.0;
    if (input.x > target_y) {
        gain = clamp(target_y / input.x, 0.0, 1.0);
    } else if (input.x < target_y && input.x < 1.0) {
        lift = clamp((target_y - input.x) / (1.0 - input.x), 0.0, 1.0);
    }
    let allowed = max_step * ceiling.red_ratio;
    let toned = input.y * gain * (1.0 - lift);
    if (max(input.y, prev.y) < RED_FLOOR || (lift <= 0.0 && abs(toned - prev.y) <= allowed)) {
        return vec3<f32>(gain, lift, 0.0);
    }
    // Le gain et la remontée ne retiendraient pas ce rouge : la case entière se mêle à sa couleur moyenne précédente.
    let hold = max(part(abs(input.x - prev.x), max_step), part(abs(input.y - prev.y), allowed));
    return vec3<f32>(1.0, 0.0, clamp(hold, 0.0, 1.0));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.position.xy);
    let c = textureLoad(screen_texture, px, 0);
    if (ceiling.enabled <= 0.5) {
        return c;
    }
    // Position dans la grille, en centres de cases ; bords tenus par la case du bord.
    let size = vec2<f32>(textureDimensions(screen_texture));
    let g = clamp(in.position.xy / size * vec2<f32>(GRID) - 0.5, vec2<f32>(0.0), vec2<f32>(GRID - 1u));
    let c0 = vec2<u32>(floor(g));
    let c1 = min(c0 + 1u, GRID - 1u);
    let c10 = vec2<u32>(c1.x, c0.y);
    let c01 = vec2<u32>(c0.x, c1.y);
    // Chaque case garde sa retouche exacte sur son cœur, le raccord se fait près des bords : une interpolation d'un
    // centre à l'autre manquait la moyenne visée et laissait passer des flashs.
    let f = smoothstep(vec2<f32>(0.3), vec2<f32>(0.7), g - floor(g));
    let tone = mix(mix(cell_tone(c0), cell_tone(c10), f.x), mix(cell_tone(c01), cell_tone(c1), f.x), f.y);
    var o = c.rgb * tone.x;
    o += (vec3<f32>(1.0) - min(o, vec3<f32>(1.0))) * tone.y;
    if (tone.z > 0.0) {
        let top = mix(colors_prev[index(c0)], colors_prev[index(c10)], f.x);
        let bottom = mix(colors_prev[index(c01)], colors_prev[index(c1)], f.x);
        o = mix(o, mix(top, bottom, f.y).rgb, tone.z);
    }
    return vec4<f32>(o, c.a);
}

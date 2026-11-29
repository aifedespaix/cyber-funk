// Balayage temporel (DA §5, idée n° 4). Deux points d'entrée :
//   `capture`   (demi-résolution) : l'image de la scène, réduite, écrite dans la couche `head` de l'anneau ;
//   `composite` (pleine résolution) : C(uv) = Hist[t − d(uv)], d = max_delay·|uv.x − 0.5|·2 images, interpolé entre deux
//               couches voisines ; mêlé à l'image courante selon `amount·d` (le centre reste net).
// Miroir Rust : `postfx::slit`. Le flash du spectacle s'ajoute après (étalonnage) : il n'est jamais retardé.

struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct Slit {
    amount: f32,
    max_delay: f32,
    head: u32,
    capture: u32,
};

const RING: i32 = 8;

@group(0) @binding(0) var scene_texture: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> slit: Slit;

@fragment
fn capture(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let texel = 0.5 / vec2<f32>(textureDimensions(scene_texture));
    var c = vec3<f32>(0.0);
    c += textureSampleLevel(scene_texture, linear_sampler, in.uv + vec2<f32>(-texel.x, -texel.y), 0.0).rgb;
    c += textureSampleLevel(scene_texture, linear_sampler, in.uv + vec2<f32>(texel.x, -texel.y), 0.0).rgb;
    c += textureSampleLevel(scene_texture, linear_sampler, in.uv + vec2<f32>(-texel.x, texel.y), 0.0).rgb;
    c += textureSampleLevel(scene_texture, linear_sampler, in.uv + vec2<f32>(texel.x, texel.y), 0.0).rgb;
    return vec4<f32>(c * 0.25, 1.0);
}

@group(0) @binding(3) var ring_texture: texture_2d_array<f32>;

fn ring_at(uv: vec2<f32>, back: i32) -> vec3<f32> {
    let layer = (i32(slit.head) - back + RING * 2) % RING;
    return textureSampleLevel(ring_texture, linear_sampler, uv, layer, 0.0).rgb;
}

@fragment
fn composite(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(scene_texture, linear_sampler, in.uv, 0.0).rgb;
    let g = abs(in.uv.x - 0.5) * 2.0;
    let d = slit.max_delay * g;
    let lo = i32(floor(d));
    let f = d - f32(lo);
    let past = mix(ring_at(in.uv, lo), ring_at(in.uv, min(lo + 1, RING - 1)), f);
    let w = clamp(slit.amount * clamp(d, 0.0, 1.0), 0.0, 1.0);
    return vec4<f32>(mix(c, past, w), 1.0);
}

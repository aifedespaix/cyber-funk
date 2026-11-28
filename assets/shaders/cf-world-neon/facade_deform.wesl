// Déformations au vertex des pièces d'archétype de la ville procédurale (C5, P1 « maths de structure » 1 à 3).
//
// Ajouté au bout de `facade.wesl` et de `facade_prepass.wesl` : le passage de profondeur déplace les sommets à l'identique.
// Les pièces de la ville de Sillage n'ont pas le bit 23 du tag : elles ne sont jamais déformées. Miroir Rust et constantes :
// `scenery/city/mod.rs` (`TWIST_HALF_RAD`, `KICK_*`, `NOISE_AMP`), qui élargit l'`Aabb` des pièces d'autant
// (`DEFORM_HALF_EXTENTS`) : aucun `NoFrustumCulling`.
//
// Tout est sans état : `f(position, tag, temps, temps musical, basses, médiums)`.

const DEFORM_ARCH_FLAG: u32 = 0x800000u;
const DEFORM_TWIST_HALF_RAD: f32 = 0.13;
const DEFORM_KICK_SWELL: f32 = 0.06;
const DEFORM_KICK_LIFT_M: f32 = 0.3;
const DEFORM_KICK_LIFT_MIN_M: f32 = 2.0;
const DEFORM_KICK_WAVE_M_PER_BEAT: f32 = 120.0;
const DEFORM_NOISE_AMP: f32 = 0.04;

// Le type de déformation d'une pièce : 0 aucune, 1 bruit, 2 onde de kick, 3 torsion (bits 8..9 d'un tag d'archétype).
fn deform_kind(tag: u32) -> u32 {
    return select(0u, (tag >> 8u) & 3u, (tag & DEFORM_ARCH_FLAG) != 0u);
}

fn deform_hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(127.31, 311.73));
    q += dot(q, q + 31.7);
    return fract(q.x * q.y);
}

fn deform_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(deform_hash(i), deform_hash(i + vec2<f32>(1.0, 0.0)), f.x),
        mix(deform_hash(i + vec2<f32>(0.0, 1.0)), deform_hash(i + vec2<f32>(1.0, 1.0)), f.x),
        f.y,
    );
}

// Déforme le sommet `p` du pavé unité (base à y = 0, x et z dans ±0,5) d'une pièce de taille `size` (m), dont la base est à
// l'altitude `base_y` et l'axe en `axis_xz` (monde). Rend le sommet déformé, toujours en coordonnées du pavé unité.
//
// - Torsion (A01, A08, A09) : `(x, z)' = Rot(±α·(0,5 + M))·(x, z)` du pied au sommet de la pièce, en mètres (pas en unités
//   du pavé, qui cisaillerait une pièce non carrée).
// - Onde de kick (A02, B01, B02, C03) : un front monte à 120 m par temps depuis le dernier temps, `W = exp(−((y − y_f)/8)²)
//   ·(1 − φ)²·basses` ; `S_xz = 1 + a·W·(0,5 + 0,5·h(id))`, levée de `b·W` sur les pièces d'au moins 2 m.
// - Bruit (A06, A10, C01) : déplacement radial depuis l'axe, `A·w(y)·basses·N(p/40 + (0, −t))`, base ancrée par
//   `w(y) = smoothstep(0, 0,15·H, y)`. La direction ne dépend que de la position : les sommets confondus de deux faces
//   bougent ensemble, la boîte ne se fend pas.
fn deform_local(p: vec3<f32>, tag: u32, size: vec3<f32>, base_y: f32, axis_xz: vec2<f32>, time: f32, beat: f32, bass: f32, mid: f32) -> vec3<f32> {
    let kind = deform_kind(tag);
    if kind == 0u {
        return p;
    }
    let y = base_y + p.y * size.y;
    var q = p.xz * size.xz;
    var out_y = p.y;
    if kind == 3u {
        let a = DEFORM_TWIST_HALF_RAD * (2.0 * p.y - 1.0) * (0.5 + clamp(mid, 0.0, 1.0));
        let c = cos(a);
        let s = sin(a);
        q = vec2<f32>(c * q.x + s * q.y, -s * q.x + c * q.y);
    } else if kind == 2u {
        let phase = fract(beat);
        let front = phase * DEFORM_KICK_WAVE_M_PER_BEAT;
        let id = deform_hash(axis_xz * 0.013 + vec2<f32>(f32(tag & 0xFFu), 3.0));
        let dy = (y - front) / 8.0;
        let w = exp(-dy * dy) * (1.0 - phase) * (1.0 - phase) * clamp(bass, 0.0, 1.0);
        q *= 1.0 + DEFORM_KICK_SWELL * w * (0.5 + 0.5 * id);
        out_y += select(0.0, DEFORM_KICK_LIFT_M * w / size.y, size.y >= DEFORM_KICK_LIFT_MIN_M);
    } else {
        let world = axis_xz + q;
        let n = deform_noise(vec2<f32>(world.x + world.y, y) / 40.0 + vec2<f32>(0.0, -time * 0.25)) * 2.0 - 1.0;
        let top = max(base_y + size.y, 1.0);
        let anchor = smoothstep(0.0, 0.15 * top, y);
        let amp = DEFORM_NOISE_AMP * min(size.x, size.z) * anchor * clamp(bass, 0.0, 1.0);
        let r = length(q);
        q += select(vec2<f32>(0.0), q / max(r, 1e-4) * amp * n, r > 1e-4);
    }
    return vec3<f32>(q.x / size.x, out_y, q.y / size.z);
}

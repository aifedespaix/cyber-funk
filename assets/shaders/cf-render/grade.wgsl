// Passe d'étalonnage finale : aberration, gouttes sur l'objectif, vignette, grain, et les effets du spectacle.
//
// Portage de `engine/postfx-grade.ts` de Sillage (GLSL → WGSL). Elle travaille en lumière linéaire HDR, après le
// bloom et avant le tonemapping, exactement comme le `ShaderPass` de Sillage entre l'`UnrealBloomPass` et
// l'`OutputPass`. Les niveaux de flash et de vague (`flash`, `sweep`) viennent du limiteur photosensible de cf-show :
// ce shader ne fait que les appliquer.
//
// Repère : Bevy donne des UV avec y vers le bas, three.js avec y vers le haut. Tous les calculs se font en UV « à la
// three.js » (`v_uv`, y vers le haut) pour garder le sens des gouttes (elles glissent vers le bas) ; seule la lecture
// de texture retourne y (`screen`).

struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// Même ordre de champs que `GradeUniforms` (Rust, `ShaderType`) : la disposition mémoire en découle.
struct Grade {
    aberration: f32,
    time: f32,
    halation: f32,
    lens: f32,
    rain_time: f32,
    aspect: f32,
    flash: f32,
    sweep: f32,
    sweep_pos: f32,
    contrast: f32,
    saturation: f32,
    slow: f32,
    flash_color: vec3<f32>,
    blur: f32,
    sweep_color: vec3<f32>,
    rays: f32,
    rays_pos: vec2<f32>,
    glitch: f32,
    transient: f32,
};

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> grade: Grade;

const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

// Lecture de l'image source en UV three.js (y vers le haut). `textureSampleLevel` : pas d'exigence de flot uniforme,
// la lecture reste permise dans les branches.
fn screen(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(screen_texture, screen_sampler, vec2<f32>(uv.x, 1.0 - uv.y), 0.0).rgb;
}

fn hh(p: vec2<f32>, k: f32) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7)) + k * 91.7) * 43758.5453);
}

// Une couche de gouttes sur l'objectif : au plus une par cellule, retirée au hasard à chaque vie (place, taille, forme). Elle se
// pose, tient, glisse un peu à la fin et s'efface. Ce n'est pas une bille : son contour est irrégulier, et elle n'a pas de
// lumière à elle. C'est une petite lentille qui montre la scène à l'envers et en réduction.
// Renvoie xy = décalage de réfraction, z = ombre du bord.
fn drop_layer(uv: vec2<f32>, scale: f32, amount: f32, seed: f32, slide: f32) -> vec3<f32> {
    let p = vec2<f32>(uv.x * grade.aspect, uv.y) * scale;
    let id = floor(p);
    let beat = grade.rain_time * (0.07 + 0.08 * hh(id, seed)) + 17.0 * hh(id, seed + 1.0);
    let life = fract(beat);
    // Numéro de vie, replié : l'argument du sinus reste petit après des heures de pluie.
    let key = seed + 0.37 * (floor(beat) % 512.0);
    // Moins de gouttes au centre de l'image, où est le sujet.
    let middle = length((id + 0.5) / scale - vec2<f32>(0.5 * grade.aspect, 0.5));
    if (hh(id, key + 2.0) > amount * mix(0.35, 1.0, smoothstep(0.15, 0.6, middle))) {
        return vec3<f32>(0.0);
    }
    let h1 = hh(id, key + 3.0);
    let h2 = hh(id, key + 4.0);
    let h3 = hh(id, key + 5.0);
    let r = (0.07 + 0.15 * h3 * h3) * smoothstep(0.0, 0.03, life) * (1.0 - smoothstep(0.8, 1.0, life));
    if (r < 0.004) {
        return vec3<f32>(0.0);
    }
    let run = slide * h1 * smoothstep(0.45, 1.0, life);
    let c = vec2<f32>((h1 - 0.5) * 0.5, (h2 - 0.5) * 0.4 + 0.2 * slide - 0.4 * run);
    var d = fract(p) - 0.5 - c;
    // Contour : deux harmoniques tirées par goutte, et une goutte qui coule s'étire vers le haut.
    let a = atan2(d.y, d.x);
    let wobble = 1.0 + 0.16 * sin(2.0 * a + h1 * 40.0) + 0.09 * sin(3.0 * a + h2 * 40.0);
    d.y *= mix(1.0, 0.6, run * step(0.0, d.y));
    let n = d / (r * wobble);
    let e = length(n);
    let body = 1.0 - smoothstep(0.4, 1.0, e);
    return vec3<f32>(-n * r / scale * body * 3.6 / vec2<f32>(grade.aspect, 1.0), body * smoothstep(0.35, 1.0, e));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let v_uv = vec2<f32>(in.uv.x, 1.0 - in.uv.y);
    var uv = v_uv;
    var rim = 0.0;
    // Branches sur des uniformes : toute l'image prend le même chemin, elles ne coûtent rien quand elles sont fermées.
    if (grade.lens > 0.001) {
        let big = drop_layer(uv, 8.0, 0.1 * grade.lens, 1.0, 1.0);
        let small = drop_layer(uv + 0.37, 26.0, 0.045 * grade.lens, 7.0, 0.0);
        // Bornée à l'image : une lentille près du bord lirait hors du cadre.
        uv = clamp(uv + big.xy + small.xy, vec2<f32>(0.002), vec2<f32>(0.998));
        rim = max(big.z, small.z * 0.7);
    }
    // Défilement UV glitché [L] : bandes horizontales décalées. Son amplitude vient du limiteur (ShowFx::glitch).
    if (grade.glitch > 0.0001) {
        let band = floor(v_uv.y * 24.0);
        let on = step(0.72, hh(vec2<f32>(band, floor(grade.time * 24.0)), 3.0));
        uv.x += (hh(vec2<f32>(band, 1.0), 5.0) - 0.5) * 2.0 * grade.glitch * on;
    }
    let c = v_uv - 0.5;
    // Aberration ciblée (DA §3.1) : A = A0·smoothstep(0.35, 1, r)²·(0.3 + 0.7·smoothstep(0.5, 2, Y))·(1 + 3·env(TR)).
    // Nulle au centre, forte dans les coins et sur les hautes lumières ; bornée à 0,01.
    let radius = 2.0 * length(c);
    let edge = smoothstep(0.35, 1.0, radius);
    let source_y = dot(screen(uv), LUMA);
    let highlight = 0.3 + 0.7 * smoothstep(0.5, 2.0, source_y);
    let amount = min(grade.aberration * edge * edge * highlight * (1.0 + 3.0 * clamp(grade.transient, 0.0, 1.0)), 0.01);
    let shift = normalize(c + vec2<f32>(1e-6, 0.0)) * amount;
    let r = screen(uv + shift).r;
    let g = screen(uv).g;
    let b = screen(uv - shift).b;
    var col = vec3<f32>(r, g, b);
    // Halation : frange chaude autour des hautes lumières, C += flou(max(C − 1.5, 0))·(1, 0.35, 0.15)·0.25.
    if (grade.halation > 0.001) {
        let step_uv = vec2<f32>(0.004, 0.004 * grade.aspect);
        var halo = vec3<f32>(0.0);
        for (var i = 0; i < 8; i++) {
            let a = f32(i) * 0.785398;
            halo += max(screen(uv + vec2<f32>(cos(a), sin(a)) * step_uv) - vec3<f32>(1.5), vec3<f32>(0.0));
        }
        col += (halo / 8.0) * vec3<f32>(1.0, 0.35, 0.15) * grade.halation;
    }
    // Rayons en espace écran : on marche vers la source, on ne garde que les hautes lumières. Coupés aux paliers bas.
    if (grade.rays > 0.001) {
        var shafts = vec3<f32>(0.0);
        var weight = 1.0;
        let toward = (grade.rays_pos - v_uv) / 10.0;
        for (var i = 1; i <= 10; i++) {
            let s = screen(v_uv + toward * f32(i));
            shafts += max(s - vec3<f32>(1.0), vec3<f32>(0.0)) * weight;
            weight *= 0.88;
        }
        col += shafts * (grade.rays * 0.1);
    }
    // Bullet-time : flou radial léger (quelques prises vers le centre), plus fort vers les bords.
    if (grade.blur > 0.001) {
        var acc = col;
        for (var i = 1; i <= 4; i++) {
            acc += screen(uv - c * (f32(i) * 0.014 * grade.blur));
        }
        col = acc / 5.0;
    }
    // Étalonnage du niveau : saturation et contraste ≥ 1, pivot bas pour ne pas boucher les noirs.
    let luma = dot(col, LUMA);
    col = max(vec3<f32>(0.0), mix(vec3<f32>(luma), col, grade.saturation));
    col = max(vec3<f32>(0.0), 0.1 + (col - 0.1) * grade.contrast);
    // Goutte : son bord renvoie la lumière hors de l'œil, il est plus sombre.
    col *= 1.0 - 0.22 * rim;
    // Vignette et lignes de balayage très discrètes
    let vignette = smoothstep(0.95, 0.25, length(c) * 1.25);
    col *= mix(0.5, 1.0, vignette);
    col *= 0.97 + 0.03 * sin(v_uv.y * 1100.0);
    if (grade.slow > 0.001) {
        col = mix(col, vec3<f32>(dot(col, LUMA)), 0.35 * grade.slow);
        col *= 1.0 - 0.3 * grade.slow * smoothstep(0.25, 0.85, length(c) * 1.4);
    }
    // Vague de lumière d'un changement de niveau, puis flash : leurs niveaux viennent du limiteur photosensible.
    // `pow(x, 2.0)` de GLSL devient `x * x` : WGSL (comme GLSL) ne définit pas `pow` pour une base négative.
    let across = (v_uv.x - grade.sweep_pos) / 0.18;
    let band = exp(-(across * across));
    col += grade.sweep_color * (grade.sweep * band);
    col += grade.flash_color * grade.flash;
    return vec4<f32>(col, 1.0);
}

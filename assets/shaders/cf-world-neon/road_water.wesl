// L'eau sur la chaussée : où elle se tient (flaques, film), et ce qu'elle reflète (façades, soleil, lampes, voiture).
//
// Ce texte est ajouté au bout de `road.wesl` (voir `ROAD_SOURCE` dans `material.rs`) : il lit ses blocs `road` et `lamps`,
// et `scene` d'`atmosphere.wesl`. Il n'importe rien.
//
// Tout est analytique : ni seconde caméra, ni texture d'écran. Les façades reflétées sont pourtant les VRAIES : le
// processeur range les tours du premier plan par cellules de 6,5 m (`Street`, miroir Rust `road/street.rs`), et le rayon
// réfléchi y lit la tour qu'il touche en deux lectures, sans boucle. Teinte, hauteur, arêtes néon, ceinture lumineuse et
// fenêtres allumées suivent les mêmes lois que `facade.wesl` : la traînée tombe à l'aplomb du néon qui la fait.
//
// L'étalement d'un reflet est anisotrope (`spread` : largeur, hauteur, en radians). En vue rasante, un sol rugueux étire
// une lumière en hauteur bien plus qu'en largeur : c'est ce qui dessine les longues traînées verticales. L'étalement
// est calculé (intégré), pas tiré au hasard par un bruit de normale : rien ne scintille au loin.

// Cellules par côté, longueur d'une cellule (m).
const STREET_CELLS: i32 = 96;
const STREET_CELL_M: f32 = 6.5;

// Même ordre de champs que `StreetParams` (Rust, `ShaderType`). Côté gauche d'abord, puis côté droit.
struct Street {
    // x : z rendu du bord arrière de la cellule 0, y : présence de la ville (0..1), z : présence du ciel (0..1).
    head: vec4<f32>,
    // x : distance de la façade à l'axe (m), y : sommet (m ; 0 : pas de tour), z, w : bords arrière et avant, en mètres
    // devant `head.x`.
    geo: array<vec4<f32>, 192>,
    // rgb : teinte de la tour (lumière linéaire), w : graine + 1024 × étage de la ceinture lumineuse (0 : aucune).
    look: array<vec4<f32>, 192>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> street: Street;

// Niveau de l'eau : relief (0..1) au-dessus duquel la chaussée est noyée, humide puis détrempée.
const WATER_LEVEL_DAMP: f32 = 0.62;
const WATER_LEVEL_SOAKED: f32 = 0.49;
// Part de la chaussée noyée, aux mêmes humidités : la moyenne où les flaques se fondent au loin.
const WATER_SHARE_DAMP: f32 = 0.2;
const WATER_SHARE_SOAKED: f32 = 0.5;
// Demi-largeur de la rive d'une flaque, en unité de relief : franche.
const WATER_SHORE: f32 = 0.012;
// Étalement d'un reflet sur l'asphalte mouillé : largeur, hauteur (rad).
const FILM_SPREAD: vec2<f32> = vec2<f32>(0.022, 0.15);
// Gain des reflets, sur le film et dans une flaque.
const FILM_GAIN: f32 = 1.35;
const PUDDLE_GAIN: f32 = 2.2;

// Part de flaque (x), de rive sombre (y) et grain de l'asphalte (z, moyenne 0,5) au point `p`. `footprint` : taille d'un pixel sur la route (m, en large et en
// long). À appeler hors de toute branche (dérivées déjà prises par l'appelant).
fn water_cover(p: vec2<f32>, wet: f32, footprint: vec2<f32>) -> vec3<f32> {
    let broad = vnoise_world(p * vec2<f32>(0.25, 0.09) + 7.0, vec2<f32>(0.25, 0.09));
    let fine = vnoise_world(p * vec2<f32>(0.9, 0.35), vec2<f32>(0.9, 0.35));
    let grit = vnoise_world(p * vec2<f32>(4.0, 1.75) + 3.0, vec2<f32>(4.0, 1.75));
    // La chaussée est bombée : l'eau va vers les bords.
    let relief = 0.62 * broad + 0.33 * fine + 0.05 * grit + 0.09 * smoothstep(4.0, 8.2, abs(p.x));
    let level = mix(WATER_LEVEL_DAMP, WATER_LEVEL_SOAKED, wet);
    // Pente typique du relief × taille du pixel : la rive reste lissée sur un pixel.
    let shore = WATER_SHORE + 0.3 * footprint.x + 0.12 * footprint.y;
    let pud = smoothstep(level - shore, level + shore, relief);
    let rim = smoothstep(level - 0.07 - shore, level, relief);
    let blur = smoothstep(0.8, 3.5, footprint.y);
    let share = mix(WATER_SHARE_DAMP, WATER_SHARE_SOAKED, wet);
    // Gravillons : deux octaves lisses, fondues dans leur moyenne avant de devenir plus petites qu'un pixel.
    let stones = vnoise_world(p * vec2<f32>(22.0, 11.0), vec2<f32>(22.0, 11.0));
    let stone_k = 1.0 - smoothstep(0.03, 0.12, max(footprint.x * 1.5, footprint.y * 0.7));
    let grain = mix(0.5, 0.35 * grit + 0.65 * stones, stone_k);
    return vec3<f32>(vec2<f32>(mix(pud, share, blur), mix(rim, share, blur)) * smoothstep(0.02, 0.2, wet), grain);
}

// Une ligne lumineuse de demi-largeur `r` vue à travers un étalement `s` : sa lumière s'étale, elle ne s'ajoute pas (à la
// racine près : un néon garde un cœur lisible, comme l'œil le perçoit).
fn spread_line(d: f32, r: f32, s: f32) -> f32 {
    let w = r + s;
    let q = d / w;
    return exp(-q * q) * sqrt(r / w);
}

fn street_index(z: f32, right: bool) -> i32 {
    let i = i32(floor((street.head.x - z) / STREET_CELL_M));
    if i < 0 || i >= STREET_CELLS {
        return -1;
    }
    return i + select(0, STREET_CELLS, right);
}

// La façade que touche le rayon réfléchi `r` lancé de `p`. rgb : sa lumière, a : ce qu'elle cache du ciel.
// `px` : angle d'un pixel (rad), `seen_m` : distance de l'œil au point `p` (m).
fn street_reflection(p: vec3<f32>, r: vec3<f32>, spread: vec2<f32>, px: f32, seen_m: f32) -> vec4<f32> {
    let right = r.x >= 0.0;
    let side = select(-1.0, 1.0, right);
    let across = max(abs(r.x), 0.002);
    // Premier lancer sur le plan moyen du premier rang, second sur la façade trouvée.
    var t = (15.0 - side * p.x) / across;
    var i = street_index(p.z + r.z * t, right);
    if i < 0 {
        return vec4<f32>(0.0);
    }
    if street.geo[i].y > 0.0 {
        t = (street.geo[i].x - side * p.x) / across;
        i = street_index(p.z + r.z * t, right);
        if i < 0 {
            return vec4<f32>(0.0);
        }
    }
    let g = street.geo[i];
    if g.y <= 0.0 || t > 320.0 || t < 0.0 {
        return vec4<f32>(0.0);
    }
    let h = p.y + r.y * t;
    let z = p.z + r.z * t;
    let along = street.head.x - z;
    let pixel = px * (seen_m + t);
    // Étalement sur le mur (m) : en long, un mur vu de biais l'agrandit.
    let bz = (spread.x * t + pixel) / max(across, 0.12);
    let by = spread.y * t + pixel;
    let cover = smoothstep(g.z - bz, g.z + bz, along) * (1.0 - smoothstep(g.w - bz, g.w + bz, along))
        * (1.0 - smoothstep(g.y - by, g.y + by, h));

    let tint = street.look[i].rgb;
    let belt_floor = floor(street.look[i].w / 1024.0);
    let seed = street.look[i].w - belt_floor * 1024.0;
    let face = select(1.0, 2.0, right);
    let ice = road.ice.rgb;

    // Fenêtres : la grille et les tirages de `facade.wesl`, donc les mêmes fenêtres que sur le mur.
    let uu = (0.5 * (g.z + g.w) - along) / 1.3 + 64.0;
    let vv = h / 2.4;
    let cell = vec2<f32>(floor(uu), floor(vv));
    let f = vec2<f32>(fract(uu), fract(vv));
    let share = ROAD_WINDOW_SHARE_CALM + ROAD_WINDOW_SHARE_DELTA * clamp(scene.c_fill.w, 0.0, 1.0);
    let floor_on = step(h21(vec2<f32>(cell.y * 1.37 + 5.0, seed * 0.53 + face)), share);
    let lit = step(h21(cell + vec2<f32>(seed * 0.37 + face * 3.1, seed * 0.11)), mix(ROAD_WINDOW_OFF_FLOOR, ROAD_WINDOW_ON_FLOOR, floor_on))
        * step(0.17, h21(vec2<f32>(cell.y, seed * 0.77 + face)));
    let pane = smoothstep(0.1, 0.22, f.x) * (1.0 - smoothstep(0.78, 0.9, f.x))
        * smoothstep(0.15, 0.3, f.y) * (1.0 - smoothstep(0.7, 0.85, f.y));
    // Étirées en hauteur, les fenêtres d'une travée se fondent en une colonne ; étirées en largeur aussi, en une teinte.
    let column = 0.4 + 1.2 * h21(vec2<f32>(cell.x, seed * 0.19 + face));
    let mean = 0.34 * share * mix(column, 1.0, smoothstep(0.3, 1.0, bz / 1.3));
    let sharp = 1.0 - smoothstep(0.25, 0.8, max(bz / 1.3, by / 2.4));
    let window_tint = mix(tint, ice, 0.15 + 0.5 * step(0.75, h21(cell + 57.0)) * sharp);
    var light = tint * 0.06 + window_tint * mix(mean, lit * pane * 0.75, sharp);

    // Arêtes néon : les traînées. Mêmes tours éclairées que `trimmed` de `facade.wesl`.
    let edge_d = min(abs(along - g.z), abs(along - g.w));
    let trimmed = step(0.45, fract(seed * 0.0531));
    light += mix(tint, ice, 0.12) * trimmed * 2.4 * spread_line(edge_d, 0.16, bz);
    // Chanfrein de toit (un immeuble sur trois) et ceinture lumineuse.
    light += tint * step(h21(vec2<f32>(seed * 0.43, 17.0)), 0.3333) * 1.2 * spread_line(g.y - h, 0.15, by);
    if belt_floor > 0.0 {
        light += mix(ice, tint, 0.5) * 1.1 * spread_line(h - (belt_floor - 0.5) * 2.4, 0.4, by);
    }
    // Les arêtes débordent un peu de la tour une fois étalées : la couverture des lumières est plus large que le mur.
    let glow = smoothstep(g.z - 2.0 * bz, g.z, along) * (1.0 - smoothstep(g.w, g.w + 2.0 * bz, along))
        * (1.0 - smoothstep(g.y, g.y + 2.0 * by, h));
    // Retenue du champ proche, comme les façades (`near_gain`).
    let near = mix(0.55, 1.0, smoothstep(25.0, 110.0, seen_m + t));
    let far = 1.0 - smoothstep(180.0, 320.0, seen_m + t);
    return vec4<f32>(light * glow * near * far, cover) * street.head.y;
}

// Le ciel : nébuleuse violette, et le soleil rayé de `sky_dome.wesl` (mêmes direction, rayon et teintes), droit devant.
fn sky_reflection(r: vec3<f32>, spread: vec2<f32>) -> vec3<f32> {
    let up = clamp(r.y, 0.0, 1.0);
    var col = mix(road.violet.rgb * 0.4, road.violet.rgb * 0.06, smoothstep(0.0, 0.7, up));
    let to = r - vec3<f32>(0.0, 0.0698, -0.9976);
    let size = vec2<f32>(0.2) + spread;
    let e = length(to.xy / size);
    let soft = clamp(spread.y / size.y, 0.03, 1.0);
    let disc = (1.0 - smoothstep(1.0 - soft, 1.0 + 0.5 * soft, e)) * (0.04 / (size.x * size.y)) * step(r.z, 0.0);
    let down = clamp((0.2 - to.y) / 0.4, 0.0, 1.0);
    let stripe = smoothstep(0.0, 0.08, abs(fract(to.y * 35.0) - 0.5) * 2.0 - down * 0.9);
    let bands = mix(1.0, mix(stripe, 0.55, smoothstep(0.004, 0.02, spread.y)), smoothstep(0.35, 0.55, down));
    col += mix(road.rose.rgb, road.violet.rgb, down) * disc * bands * 0.75;
    return col * street.head.z;
}

// Part du rayon réfléchi que la caisse arrête : la voiture se voit, sombre, dans la flaque qu'elle longe.
fn car_blocks(p: vec3<f32>, r: vec3<f32>) -> f32 {
    let s = road.phase.zw;
    let q = p - road.car.xyz;
    let o = vec3<f32>(q.x * s.y - q.z * s.x, q.y - 0.75, q.x * s.x + q.z * s.y);
    var d = vec3<f32>(r.x * s.y - r.z * s.x, r.y, r.x * s.x + r.z * s.y);
    d = select(d, vec3<f32>(1.0e-4), abs(d) < vec3<f32>(1.0e-4));
    let a = (-vec3<f32>(0.9, 0.55, 2.15) - o) / d;
    let b = (vec3<f32>(0.9, 0.55, 2.15) - o) / d;
    let lo = min(a, b);
    let hi = max(a, b);
    let enter = max(max(lo.x, lo.y), lo.z);
    let leave = min(min(hi.x, hi.y), hi.z);
    return smoothstep(0.0, 0.35, leave - max(enter, 0.0)) * road.car.w;
}

// Reflet des lampes : feux de la voiture, trafic, panneaux.
fn lamp_reflection(p: vec3<f32>, r: vec3<f32>, spread: vec2<f32>) -> vec3<f32> {
    var acc = vec3<f32>(0.0);
    let flat_side = normalize(vec3<f32>(-r.z, 0.0, r.x) + vec3<f32>(1.0e-5, 0.0, 0.0));
    let nose = vec3<f32>(-road.phase.z, 0.0, -road.phase.w);
    for (var i = 0; i < 24; i++) {
        let c = lamps.color[i].rgb;
        if c.r + c.g + c.b < 0.001 {
            continue;
        }
        let size = lamps.pos[i].w;
        let to = lamps.pos[i].xyz - p;
        let along = dot(to, r);
        if along < 0.2 {
            continue;
        }
        // Écart de la lampe au rayon, en largeur et en hauteur, et étalement du reflet à cette distance.
        let off = to - r * along;
        let side = dot(off, flat_side);
        let rise = sqrt(max(dot(off, off) - side * side, 0.0));
        let w = vec2<f32>(size) + spread * along;
        let q = vec2<f32>(side, rise) / w;
        var k = exp(-dot(q, q)) * sqrt(size * size / (w.x * w.y));
        // Les optiques de la voiture n'éclairent que devant elles (rangs 0, 1) ou derrière (2, 3) : vus de l'autre côté,
        // leurs reflets faisaient un voile autour de la caisse.
        if i < 4 {
            let facing = dot(normalize(p - lamps.pos[i].xyz), nose) * select(-1.0, 1.0, i < 2);
            k *= smoothstep(0.0, 0.4, facing);
        }
        acc += c * k;
    }
    return acc;
}

// Tout ce que l'eau reflète le long de `r`. Un film rugueux mêle au ciel bas le ciel noir du zénith : il est plus sombre que
// la flaque voisine, et la rive se lit.
fn water_sees(p: vec3<f32>, r: vec3<f32>, spread: vec2<f32>, px: f32, seen_m: f32) -> vec3<f32> {
    let wall = street_reflection(p, r, spread, px, seen_m);
    let open = 1.0 - 0.94 * car_blocks(p, r);
    return (wall.rgb + sky_reflection(r, spread) * (1.0 - wall.a) * mix(1.0, 0.55, smoothstep(0.03, 0.12, spread.y))) * open + lamp_reflection(p, r, spread);
}

// La ville qui glisse sur la voiture : réflexion analytique des deux rangées de façades, du ciel et des liserés de route.
//
// Ce texte est ajouté au bout de `car_paint.wesl` et de `car_glass.wesl` (voir `car/reflect.rs`). Il n'importe rien.
//
// Pas de sonde ni de rendu en plus : le rayon réfléchi est lancé contre les plans des façades (x = ±15,5 m), comme
// `facade_reflection` de la route. Mais on n'y lit pas les petites fenêtres : à 40 m/s, une travée de 1,3 m bat à 30 Hz sur
// la tôle et scintille. Le motif est donc net en hauteur (filets d'étages : ils ne défilent pas, ils dessinent le galbe) et
// très doux le long de la route (ondes de 32, 96 et 160 m : c'est elles qu'on voit glisser). Ces périodes divisent le pas
// de l'origine flottante (28 800 m) : aucun saut au recentrage. Rien ne lit le kick.

// Même ordre de champs que `CityParams` (Rust, `ShaderType`). Couleurs en lumière linéaire.
struct City {
    // Bas des façades (la rue éclairée).
    low: vec4<f32>,
    // Haut des façades et filets d'étages.
    high: vec4<f32>,
    // rgb : ciel ; w : gain de tous les reflets (0 : aucun).
    sky: vec4<f32>,
    // Liseré lumineux du bord de route.
    edge: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> city: City;

// Plan des façades et liserés de la route (m depuis l'axe), hauteur d'un étage du motif (m).
const CITY_WALL_X: f32 = 15.5;
const CITY_EDGE_X: f32 = 8.4;
const CITY_STOREY_M: f32 = 3.6;
const CITY_TAU: f32 = 6.2831853;

// Ce que voit le rayon réfléchi `r` lancé de `p` (repère rendu). `rough` : étalement angulaire du reflet (rad). Rendu
// borné à 1. Lit des dérivées d'écran : à appeler hors de toute branche.
fn city_reflection(p: vec3<f32>, r: vec3<f32>, rough: f32) -> vec3<f32> {
    let side = select(-1.0, 1.0, r.x >= 0.0);
    let t = max(CITY_WALL_X - side * p.x, 0.5) / max(abs(r.x), 0.001);
    let hit = p + r * t;
    let blur = rough * t;

    // Ondes le long de la rue : hauteur des toits et éclairage des façades. Les deux côtés sont déphasés.
    let w96 = sin(hit.z * CITY_TAU / 96.0 + side * 1.3);
    let w160 = sin(hit.z * CITY_TAU / 160.0 - side * 0.7);
    let w32 = sin(hit.z * CITY_TAU / 32.0 + side * 2.1) * (1.0 - smoothstep(4.0, 16.0, blur + fwidth(hit.z)));
    let top = 34.0 + 5.0 * w96 + 3.0 * w160;
    let lit = 0.6 + 0.22 * w32 + 0.12 * w96 + 0.06 * w160;

    // Filets d'étages, fondus dans leur moyenne dès qu'un étage devient trop petit à l'écran ou trop flou.
    let storey = hit.y / CITY_STOREY_M;
    let soft = fwidth(storey) + blur / CITY_STOREY_M;
    let d = abs(fract(storey) - 0.5);
    let band = 1.0 - smoothstep(0.1 - min(soft, 0.08), 0.12 + soft, d);
    let line = mix(band, 0.24, smoothstep(0.2, 0.6, soft));

    let up = clamp(hit.y / top, 0.0, 1.0);
    let wall = mix(city.low.rgb, city.high.rgb, up) * lit * (0.35 + 0.4 * (1.0 - up)) + city.high.rgb * line * lit * 1.3;

    // Le ciel, plus clair vers l'horizon ; sous l'horizon, la chaussée : presque rien.
    let sky = mix(city.low.rgb * 0.35, city.sky.rgb, smoothstep(0.0, 0.45, r.y)) * smoothstep(-0.06, 0.04, r.y);
    let on_wall = smoothstep(-0.2 - blur, 0.2 + blur, hit.y)
        * (1.0 - smoothstep(top - 1.5 - blur, top + 1.5 + blur, hit.y))
        * (1.0 - smoothstep(90.0, 240.0, t));
    var seen = mix(sky, wall, on_wall);

    // Liseré du bord de route : une droite parallèle à z, donc un calcul dans le plan (x, y). Il souligne le bas de caisse.
    let ray = r.xy / max(length(r.xy), 0.001);
    let to_edge = vec2<f32>(side * CITY_EDGE_X, 0.0) - p.xy;
    let along = dot(to_edge, ray);
    let off = to_edge.x * ray.y - to_edge.y * ray.x;
    let width = 0.14 + rough * max(along, 0.0);
    seen += city.edge.rgb * (0.14 / width) * exp(-(off * off) / (width * width)) * step(0.0, along);

    return min(seen, vec3<f32>(1.0)) * city.sky.w;
}

// Fresnel de Schlick : `f0` de face, 1 en incidence rasante.
fn city_fresnel(f0: f32, ndv: f32) -> f32 {
    return f0 + (1.0 - f0) * pow(1.0 - clamp(ndv, 0.0, 1.0), 5.0);
}

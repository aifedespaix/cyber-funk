// Mesure de l'image finale (verrou final, WCAG 2.3.1) : réduction de l'image à une grille 16 × 9.
// Un groupe de travail par case ; chaque fil lit un pixel sur deux en x et en y (un quart des pixels : un flash est un
// phénomène de surface), puis réduction en mémoire partagée. Sortie par case : luminance relative moyenne et moyenne de
// max(R − G − B, 0) sur les pixels rouges saturés (R / (R + G + B) ≥ 0,8), composantes linéaires 0..1.
// Lu par le processeur avec 1 à 3 images de retard (`cf-render`, `postfx::ceiling_node`).

const GRID_W: u32 = 16u;
const GRID_H: u32 = 9u;
const STRIDE: u32 = 2u;
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> cells: array<vec2<f32>>;
// Couleur moyenne de la case (linéaire), lue à l'image suivante par `ceiling.wgsl` pour retenir le rouge saturé.
@group(0) @binding(2) var<storage, read_write> colors: array<vec4<f32>>;

var<workgroup> acc: array<vec3<f32>, 256>;
var<workgroup> acc_color: array<vec3<f32>, 256>;

@compute @workgroup_size(16, 16, 1)
fn measure(
    @builtin(workgroup_id) cell: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(local_invocation_index) li: u32,
) {
    let size = textureDimensions(image);
    let x0 = cell.x * size.x / GRID_W;
    let x1 = (cell.x + 1u) * size.x / GRID_W;
    let y0 = cell.y * size.y / GRID_H;
    let y1 = (cell.y + 1u) * size.y / GRID_H;
    var sum = vec3<f32>(0.0);
    var sum_color = vec3<f32>(0.0);
    for (var y = y0 + lid.y * STRIDE; y < y1; y += 16u * STRIDE) {
        for (var x = x0 + lid.x * STRIDE; x < x1; x += 16u * STRIDE) {
            let c = clamp(textureLoad(image, vec2<i32>(i32(x), i32(y)), 0).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
            let total = c.r + c.g + c.b;
            let red = select(0.0, max(c.r - c.g - c.b, 0.0), total > 0.0 && c.r >= 0.8 * total);
            sum += vec3<f32>(dot(c, LUMA), red, 1.0);
            sum_color += c;
        }
    }
    acc[li] = sum;
    acc_color[li] = sum_color;
    workgroupBarrier();
    for (var s = 128u; s > 0u; s >>= 1u) {
        if (li < s) {
            acc[li] += acc[li + s];
            acc_color[li] += acc_color[li + s];
        }
        workgroupBarrier();
    }
    if (li == 0u) {
        let n = max(acc[0].z, 1.0);
        cells[cell.y * GRID_W + cell.x] = vec2<f32>(acc[0].x / n, acc[0].y / n);
        colors[cell.y * GRID_W + cell.x] = vec4<f32>(acc_color[0] / n, 1.0);
    }
}

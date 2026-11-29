//! Quartier B, Ruche : slums techwear, empilements, bâches et câbles, réponse nerveuse et fragmentée (P1 §2, B01 à B10).

#![allow(clippy::many_single_char_names)] // les notations de P1 (r, h, n, s) : les formules se lisent comme le document

use super::{FIT, Frame, Shape, polar, turn};

#[allow(clippy::too_many_lines)] // dix archétypes, un bras chacun : ils se lisent de haut en bas comme la table de P1
pub(super) fn compose(local: usize, f: &Frame, s: &mut Shape) {
    let r = f.r * FIT;
    let h = f.h * f.prop[1];
    let [px, _, pz] = f.prop;
    let d = |k: usize| f.draws[k % 8];
    match local {
        // B01 Pile de Conteneurs : 5 à 9 boîtes empilées, tournées de ±8°, une enseigne par boîte, deux paraboles.
        0 => {
            let n = f.n.max(1);
            let step = h / f32::from(n);
            for k in 0..n {
                let yaw = (d(usize::from(k)) - 0.5) * 0.28;
                let dx = (d(usize::from(k) + 3) - 0.5) * 0.2 * r;
                let (w, dd) = (1.15 * r * px, 0.5 * r * pz);
                if k == 0 {
                    s.ground(dx, 0.0, w, step, dd, yaw);
                } else {
                    s.block([dx, step * f32::from(k), 0.0], [w, step * 0.96, dd], yaw);
                }
                if k % 2 == 1 {
                    s.accent();
                }
                s.face(
                    [dx, step * (f32::from(k) + 0.5), dd / 2.0],
                    [0.0, 1.0],
                    w * 0.6,
                    step * 0.7,
                );
            }
            s.roof([-0.3 * r, h, 0.0], 0.2 * r);
            s.roof([0.3 * r, h, 0.0], 0.2 * r);
        }
        // B02 Capsule-Hôtel : grille 6×10 de capsules (façade égaliseur : 60 hublots), un totem.
        1 => {
            let (w, dd) = (1.3 * r * px, 0.6 * r * pz);
            s.ground(0.0, 0.0, w, h, dd, 0.0);
            s.mast(w * 0.4, h, 0.0, 0.5, h * 0.25);
            s.face([0.0, h / 2.0, dd / 2.0], [0.0, 1.0], w, h);
            s.roof([-w * 0.2, h, 0.0], 0.2 * r);
        }
        // B03 Échoppe Bâchée : boîte basse et auvent, bordure d'auvent, une lanterne.
        2 => {
            let hh = h.clamp(4.0, 12.0);
            let (w, dd) = (1.1 * r * px, 0.7 * r * pz);
            s.ground(0.0, -0.1 * r, w, hh, dd, 0.0);
            s.block([0.0, hh * 0.6, 0.35 * r], [w * 1.05, 0.25, 0.45 * r], 0.0)
                .accent();
            s.under([0.0, hh * 0.6, 0.45 * r], w, 0.45 * r);
            s.edge([-w / 2.0, hh * 0.6, 0.57 * r], [w / 2.0, hh * 0.6, 0.57 * r]);
            s.corner([w / 2.0, hh * 0.6, 0.57 * r], [0.7, 0.7], 0.6);
            s.face([0.0, hh * 0.85, dd / 2.0 - 0.1 * r], [0.0, 1.0], w * 0.8, hh * 0.25);
        }
        // B04 Tour Parasite : fût mince et greffons latéraux, trois antennes fouet.
        3 => {
            let core = 0.4 * r;
            s.ground(0.0, 0.0, core, h, core, 0.0);
            let n = f.n.min(12);
            for k in 0..n {
                let a = turn(f32::from(k) * 5.0);
                let (x, z) = polar(core * 0.5 + 0.22 * r, a);
                let y = h * (0.15 + 0.75 * f32::from(k) / f32::from(n.max(1)));
                // Bornée par la hauteur : une emprise large et basse ne pousse pas le dernier greffon au-dessus de
                // `1,5·h` (jamais atteint dans la Ruche, R ≤ 15 m et H ≥ 8 m ; trouvé par la propriété d'emprise).
                let size = (0.3 * r * (0.7 + 0.6 * d(usize::from(k)))).min(0.6 * h + 2.0);
                s.block([x, y, z], [size, size * 0.8, size], -a);
                if k % 3 == 0 {
                    s.accent();
                }
                if k < 8 {
                    s.face(
                        [x + 0.5 * size * a.cos(), y + size * 0.4, z + 0.5 * size * a.sin()],
                        [a.cos(), a.sin()],
                        size,
                        size * 0.8,
                    );
                }
            }
            for k in 0..3 {
                let (x, z) = polar(core * 0.3, turn(4.0 * k as f32));
                s.mast(x, h, z, 0.2, h * (0.15 + 0.1 * d(k)));
                s.roof([x, h, z], 0.15 * core);
            }
        }
        // B05 Passerelle Marché : pont-caisson entre deux fûts, deux garde-corps, enseignes drapeau.
        4 => {
            let shaft = 0.32 * r;
            let x0 = 0.62 * r;
            s.ground(-x0, 0.0, shaft, h, shaft, 0.0);
            s.ground(x0, 0.0, shaft, h * 0.85, shaft, 0.0);
            let yb = h * 0.55;
            let deck = (h * 0.08).max(1.2);
            s.block([0.0, yb, 0.0], [2.0 * x0, deck, 0.35 * r * pz], 0.0).accent();
            s.edge([-x0, yb + deck, 0.17 * r], [x0, yb + deck, 0.17 * r]);
            s.edge([-x0, yb + deck, -0.17 * r], [x0, yb + deck, -0.17 * r]);
            for k in 0..4 {
                let x = -x0 * 0.6 + x0 * 0.4 * k as f32;
                s.corner([x, yb, 0.18 * r], [0.0, 1.0], 0.8);
            }
            s.under([0.0, yb, 0.0], 2.0 * x0, 0.35 * r);
        }
        // B06 Nid de Câbles : mât et transformateur ; les seize guirlandes partent des ancres de coin (câbles, C6).
        5 => {
            s.ground(0.0, 0.0, 0.35 * r, h * 0.2, 0.35 * r, 0.0).accent();
            s.mast(0.0, h * 0.2, 0.0, 0.16 * r, h * 0.8);
            for k in 0..8 {
                let a = turn(1.5 * k as f32);
                let (x, z) = polar(0.1 * r, a);
                s.corner([x, h * (0.85 + 0.1 * d(k)), z], [a.cos(), a.sin()], 0.3);
            }
            s.roof([0.0, h * 0.2, 0.0], 0.15 * r);
        }
        // B07 Bloc Clim : cube et unités extrudées (disques de ventilateurs : des pavés plats sur les faces).
        6 => {
            let side = 1.2 * r;
            s.ground(0.0, 0.0, side * px, h, side * pz, 0.0);
            let n = f.n.min(12);
            for k in 0..n {
                let face = k % 4;
                let t = d(usize::from(k)) - 0.5;
                let y = h * (0.15 + 0.7 * f32::from(k / 4) / 3.0);
                let u = 0.18 * r.min(h);
                let (x, z, yaw) = match face {
                    0 => (side * px / 2.0, t * side * 0.7, 0.0),
                    1 => (-side * px / 2.0, t * side * 0.7, 0.0),
                    2 => (t * side * 0.7, side * pz / 2.0, 0.0),
                    _ => (t * side * 0.7, -side * pz / 2.0, 0.0),
                };
                s.block([x * 0.98, y, z * 0.98], [u, u * 0.6, u], yaw).accent();
            }
            s.box_faces(0.0, 0.0, side * px, side * pz, 0.0, h);
        }
        // B08 Escalier-Rue : hélice de dalles autour d'un noyau, nez de marche, un lampadaire.
        7 => {
            let core = 0.3 * r;
            s.ground(0.0, 0.0, core, h, core, 0.0);
            let n = f.n.min(12);
            for k in 0..n {
                let a = turn(f32::from(k) * 12.0 / f32::from(n.max(1)));
                let (x, z) = polar(0.45 * r, a);
                let y = h * f32::from(k) / f32::from(n.max(1));
                s.block([x, y, z], [0.55 * r, (h * 0.03).max(0.4), 0.3 * r], -a);
                if k % 3 == 0 {
                    let (xa, za) = polar(0.72 * r, a);
                    s.edge([xa, y, za], [x, y, z]);
                }
            }
            s.mast(0.0, h, 0.0, 0.2, h * 0.15);
            s.corner([0.0, h, 0.0], [1.0, 0.0], 0.5);
        }
        // B09 Citerne Squat : sphère (deux pavés croisés) sur trépied, cabanes en couronne.
        8 => {
            let hs = h * 0.5;
            let ball = 0.8 * r.min(0.6 * h);
            for k in 0..3 {
                let (x, z) = polar(0.45 * r, turn(4.0 * k as f32));
                s.ground(x, z, 0.08 * r, hs, 0.08 * r, 0.0);
            }
            s.block([0.0, hs, 0.0], [ball, ball * 0.8, ball], 0.0);
            s.block(
                [0.0, hs + ball * 0.1, 0.0],
                [ball * 0.95, ball * 0.6, ball * 0.95],
                turn(1.5),
            )
            .accent();
            s.edge([-ball / 2.0, hs + ball * 0.4, 0.0], [ball / 2.0, hs + ball * 0.4, 0.0]);
            for k in 0..5 {
                let a = turn(2.4 * k as f32);
                let (x, z) = polar(0.65 * r, a);
                let c = 0.22 * r;
                s.block([x, hs - c, z], [c, c, c], -a);
                s.face(
                    [x + c * 0.5 * a.cos(), hs - c * 0.5, z + c * 0.5 * a.sin()],
                    [a.cos(), a.sin()],
                    c,
                    c,
                );
            }
        }
        // B10 Façade Patchwork : plan découpé en tôles (BSP), une sur quatre émissive (façade égaliseur), deux paraboles.
        _ => {
            let (w, dd) = (1.3 * r * px, 0.5 * r * pz);
            s.ground(0.0, 0.0, w, h, dd, 0.0);
            let n = f.n.min(12);
            // BSP : chaque tôle coupe le reste en deux, alternativement en x et en y.
            let (mut x0, x1, mut y0, y1) = (-w / 2.0, w / 2.0, 0.0, h);
            for k in 0..n {
                let t = 0.3 + 0.4 * d(usize::from(k));
                let (cx, cy, pw, ph);
                if k % 2 == 0 {
                    let xs = x0 + (x1 - x0) * t;
                    (cx, cy, pw, ph) = (f32::midpoint(x0, xs), f32::midpoint(y0, y1), xs - x0, y1 - y0);
                    x0 = xs;
                } else {
                    let ys = y0 + (y1 - y0) * t;
                    (cx, cy, pw, ph) = (f32::midpoint(x0, x1), f32::midpoint(y0, ys), x1 - x0, ys - y0);
                    y0 = ys;
                }
                s.block([cx, cy - ph * 0.48, dd / 2.0], [pw * 0.94, ph * 0.96, 0.3], 0.0);
                if k % 4 == 0 {
                    s.accent();
                    s.face([cx, cy, dd / 2.0 + 0.3], [0.0, 1.0], pw, ph);
                }
            }
            s.roof([-w * 0.3, h, 0.0], 0.15 * r);
            s.roof([w * 0.3, h, 0.0], 0.15 * r);
        }
    }
}

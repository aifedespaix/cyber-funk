//! Quartier C, Fonderie : cœur industriel, tuyaux, cuves, torchères, réponse pulsée et mécanique (P1 §2, C01 à C10).

#![allow(clippy::many_single_char_names)] // les notations de P1 (r, h, n, s) : les formules se lisent comme le document

use super::{FIT, Frame, Shape, polar, turn};

#[allow(clippy::too_many_lines)] // dix archétypes, un bras chacun : ils se lisent de haut en bas comme la table de P1
pub(super) fn compose(local: usize, f: &Frame, s: &mut Shape) {
    let r = f.r * FIT;
    let h = f.h * f.prop[1];
    let [px, _, pz] = f.prop;
    match local {
        // C01 Tour de Refroidissement : hyperboloïde à une nappe (cinq tranches de profil hyperbolique, en dodécagone),
        // lèvre haute, méridiens ; bruit au vertex.
        0 => {
            let n = 5u8;
            let slab = h / f32::from(n);
            for k in 0..n {
                let y = (f32::from(k) + 0.5) / f32::from(n);
                let w = 1.27 * r * (0.62 + 0.38 * ((y - 0.7) / 0.45).powi(2).min(1.0)).sqrt().min(1.0);
                let yaw = turn(f32::from(k % 3));
                if k == 0 {
                    s.ground(0.0, 0.0, w, slab, w, yaw);
                } else {
                    s.block([0.0, slab * f32::from(k), 0.0], [w, slab, w], yaw);
                }
            }
            s.edge([-0.5 * r, h, 0.0], [0.5 * r, h, 0.0]);
            for k in 0..4 {
                let (x, z) = polar(0.55 * r, turn(3.0 * k as f32));
                s.edge([x, 0.0, z], [x, h, z]);
            }
            s.roof([0.0, h, 0.0], 0.5 * r);
        }
        // C02 Torchère : treillis élancé (quatre pieds et des entretoises), flamme au sommet, trois balises.
        1 => {
            let base = 0.3 * r;
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                s.ground(x * base / 2.0, z * base / 2.0, 0.4, h, 0.4, 0.0);
            }
            for k in 1..4 {
                s.block([0.0, h * k as f32 / 4.0, 0.0], [base, 0.35, base], 0.0);
            }
            s.mast(0.0, h, 0.0, base * 0.5, h * 0.12);
            s.roof([0.0, h, 0.0], base * 0.4);
            for k in 1..4 {
                s.corner([base / 2.0, h * k as f32 / 4.0, base / 2.0], [0.7, 0.7], 0.4);
            }
        }
        // C03 Colonne de Distillation : cylindre et plateformes annulaires (onde de kick par plateforme), échelle lumineuse.
        2 => {
            let core = 0.5 * r;
            s.ground(0.0, 0.0, core, h, core, 0.0);
            s.ground(0.0, 0.0, core, h * 0.98, core, turn(1.5));
            let n = f.n.max(1);
            for k in 0..n {
                let y = h * (f32::from(k) + 0.7) / (f32::from(n) + 0.5);
                s.block(
                    [0.0, y, 0.0],
                    [1.15 * r, (0.012 * h).max(0.5), 1.15 * r],
                    turn(f32::from(k % 2) * 1.5),
                )
                .accent();
                s.edge([-0.57 * r, y, 0.0], [0.57 * r, y, 0.0]);
            }
            s.mast(core * 0.55, 0.0, 0.0, 0.3, h)
                .corner([core * 0.55, h, 0.0], [1.0, 0.0], 0.5);
        }
        // C04 Cuves Jumelles : deux sphères (pavés croisés) et une passerelle, deux équateurs.
        3 => {
            let ball = 0.75 * r;
            let hh = h * 0.7;
            for side in [-1.0f32, 1.0] {
                let x = side * 0.5 * r;
                s.ground(x, 0.0, ball * 0.35, hh * 0.3, ball * 0.35, 0.0);
                s.block([x, hh * 0.3, 0.0], [ball, hh * 0.7, ball * pz], 0.0);
                s.block(
                    [x, hh * 0.38, 0.0],
                    [ball * 0.92, hh * 0.54, ball * 0.92 * pz],
                    turn(1.5),
                )
                .accent();
                s.edge([x - ball / 2.0, hh * 0.65, 0.0], [x + ball / 2.0, hh * 0.65, 0.0]);
            }
            s.block([0.0, hh * 0.85, 0.0], [r, 0.8, 0.12 * r], 0.0);
            s.edge([-0.5 * r, hh * 0.85, 0.0], [0.5 * r, hh * 0.85, 0.0]);
        }
        // C05 Halle Fonderie : nef à sheds (toit en dents de scie), verrières, porte-four.
        4 => {
            let (w, d) = (1.45 * r * px, 0.6 * r * pz);
            let nave = h * 0.35;
            s.ground(0.0, 0.0, w, nave, d, 0.0);
            let n = f.n.max(1);
            let pitch = w / f32::from(n);
            for k in 0..n {
                let x = -w / 2.0 + pitch * (f32::from(k) + 0.5);
                s.block([x - pitch * 0.15, nave, 0.0], [pitch * 0.55, h * 0.12, d * 0.96], 0.0);
                s.face([x + pitch * 0.15, nave + h * 0.06, 0.0], [1.0, 0.0], d, h * 0.12);
            }
            s.face([0.0, nave * 0.4, d / 2.0], [0.0, 1.0], w * 0.3, nave * 0.8);
        }
        // C06 Pipe-Rack : portiques répétés et faisceau de tubes (flux animé sur les arêtes).
        5 => {
            let n = f.n.max(2);
            let len = 1.6 * r;
            let wd = 0.45 * r * pz;
            let hh = (h * 0.4).max(8.0);
            for k in 0..n {
                let x = -len / 2.0 + len * f32::from(k) / f32::from(n - 1);
                s.ground(x, -wd / 2.0, 0.5, hh, 0.5, 0.0)
                    .ground(x, wd / 2.0, 0.5, hh, 0.5, 0.0);
                s.block([x, hh, 0.0], [0.6, 0.6, wd + 0.5], 0.0);
            }
            for k in 0..3 {
                let z = -wd / 3.0 + wd / 3.0 * k as f32;
                s.block([0.0, hh + 0.6, z], [len, 0.9, 0.9], 0.0).accent();
            }
            for k in 0..6 {
                let z = -wd * 0.4 + wd * 0.16 * k as f32;
                s.edge([-len / 2.0, hh + 1.5, z], [len / 2.0, hh + 1.5, z]);
            }
        }
        // C07 Réacteur Tokamak : tore (anneau de quatre pavés), bobines en D, cœur plasma.
        6 => {
            let ring = 0.62 * r;
            let hh = h * 0.45;
            s.ground(0.0, 0.0, 0.45 * r, hh * 0.4, 0.45 * r, 0.0);
            for k in 0..4 {
                let a = turn(3.0 * k as f32);
                let (x, z) = polar(ring, a);
                s.block([x, hh * 0.4, z], [0.2 * r, hh * 0.3, 1.25 * ring], -a);
            }
            for k in 0..8 {
                let a = turn(1.5 * k as f32 + 0.75);
                let (x, z) = polar(ring, a);
                s.block([x, hh * 0.3, z], [0.08 * r, hh * 0.55, 0.28 * r], -a).accent();
                s.corner([x, hh * 0.85, z], [a.cos(), a.sin()], 0.08 * r);
            }
            s.block([0.0, hh * 0.4, 0.0], [0.3 * r, hh * 0.5, 0.3 * r], turn(1.5))
                .accent();
            s.roof([0.0, hh * 0.9, 0.0], 0.15 * r);
        }
        // C08 Portique-Grue : portique en A (deux paires de pieds), poutre, chariot ; rail, deux gyrophares.
        7 => {
            let span = 1.5 * r;
            let hh = h * 0.6;
            for x in [-span / 2.0 + 0.5, span / 2.0 - 0.5] {
                s.ground(x, -0.15 * r, 0.6, hh, 0.6, 0.0)
                    .ground(x, 0.15 * r, 0.6, hh, 0.6, 0.0);
            }
            s.block([0.0, hh, 0.0], [span, (h * 0.04).max(1.0), 0.4 * r], 0.0);
            let trolley = (f.draws[0] - 0.5) * span * 0.7;
            s.block([trolley, hh - 1.6, 0.0], [0.15 * r, 1.6, 0.3 * r], 0.0)
                .accent();
            s.edge([-span / 2.0, hh, 0.0], [span / 2.0, hh, 0.0]);
            s.corner([-span / 2.0, hh, 0.0], [-1.0, 0.0], 0.4);
            s.corner([span / 2.0, hh, 0.0], [1.0, 0.0], 0.4);
        }
        // C09 Transfo-Ruche : grille 4×4 d'isolateurs (seize pointes à arcs) sur un socle.
        8 => {
            let side = 1.2 * r;
            let socle = h * 0.25;
            s.ground(0.0, 0.0, side, socle, side, 0.0);
            let pitch = side / 4.0;
            for k in 0..16u8 {
                let (i, j) = (f32::from(k % 4), f32::from(k / 4));
                let (x, z) = (-side / 2.0 + pitch * (i + 0.5), -side / 2.0 + pitch * (j + 0.5));
                s.mast(x, socle, z, pitch * 0.3, h - socle);
                if k % 2 == 0 {
                    s.roof([x, h, z], pitch * 0.2);
                }
            }
        }
        // C10 Cheminée Triple : trois fûts tronconiques liés par deux colliers, couronnes et balises.
        _ => {
            for (k, draw) in f.draws.iter().take(3).enumerate() {
                let a = turn(4.0 * k as f32);
                let (x, z) = polar(0.42 * r, a);
                let hk = h * (0.85 + 0.15 * draw);
                s.ground(x, z, 0.34 * r, hk * 0.6, 0.34 * r, 0.0);
                s.block([x, hk * 0.6, z], [0.26 * r, hk * 0.4, 0.26 * r], 0.0);
                s.roof([x, hk, z], 0.12 * r);
                s.edge([x, 0.0, z], [x, hk, z]);
            }
            s.block([0.0, h * 0.35, 0.0], [0.9 * r, 0.6, 0.9 * r], turn(1.0))
                .accent();
            s.block([0.0, h * 0.7, 0.0], [0.8 * r, 0.6, 0.8 * r], turn(1.0))
                .accent();
        }
    }
}

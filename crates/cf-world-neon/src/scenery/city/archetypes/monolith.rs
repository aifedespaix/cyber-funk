//! Quartier A, Monolithes : mégastructures brutalistes, peu d'émissif, réponse lente et massive (P1 §2, A01 à A10).

#![allow(clippy::many_single_char_names)] // les notations de P1 (r, h, n, s) : les formules se lisent comme le document

use super::{FIT, Frame, Shape, polar, turn};

#[allow(clippy::too_many_lines)] // dix archétypes, un bras chacun : ils se lisent de haut en bas comme la table de P1
pub(super) fn compose(local: usize, f: &Frame, s: &mut Shape) {
    let r = f.r * FIT;
    let h = f.h * f.prop[1];
    let [px, _, pz] = f.prop;
    match local {
        // A01 Stèle Zéro : prisme 1:1:8, chanfrein à 45° (un second prisme tourné de 45°), mât sommital.
        0 => {
            let side = (h / 8.0).clamp(0.3 * r, 1.3 * r) * px;
            s.ground(0.0, 0.0, side, h, side, 0.0);
            s.ground(0.0, 0.0, side * 0.86, h * 0.98, side * 0.86, turn(1.5));
            s.mast(0.0, h, 0.0, 1.6, h * 0.12);
            for k in 0..4 {
                let (x, z) = polar(side * 0.7, turn(1.5 + 3.0 * k as f32));
                s.edge([x, 0.0, z], [x, h, z]);
            }
            s.roof([0.0, h, 0.0], side * 0.4);
        }
        // A02 Ziggourat Kessler : terrasses décroissantes (rapport 0,82), un liseré par terrasse, deux antennes.
        1 => {
            let n = f.n.max(1);
            let step = h / f32::from(n);
            let mut side = 1.27 * r;
            for k in 0..n {
                let top = step * f32::from(k + 1);
                if k == 0 {
                    s.ground(0.0, 0.0, side * px, top, side * pz, 0.0);
                } else {
                    s.block([0.0, step * f32::from(k), 0.0], [side * px, step, side * pz], 0.0);
                }
                s.edge(
                    [-side * px / 2.0, top, side * pz / 2.0],
                    [side * px / 2.0, top, side * pz / 2.0],
                );
                side *= 0.82;
            }
            s.mast(-side * 0.3, h, 0.0, 1.4, h * 0.08)
                .mast(side * 0.3, h, 0.0, 1.4, h * 0.06);
            s.roof([0.0, h, 0.0], side * 0.5);
            s.roof([0.0, h, 0.0], side * 0.3);
        }
        // A03 Arche Tectonique : portique en Π (deux pieds et un linteau), sous-face linéaire.
        2 => {
            let span = 1.5 * r;
            let foot = 0.22 * r;
            let hh = h * 0.6;
            let lintel = hh * 0.14;
            let d = 0.5 * r * pz;
            s.ground(-span / 2.0 + foot / 2.0, 0.0, foot, hh, d, 0.0);
            s.ground(span / 2.0 - foot / 2.0, 0.0, foot, hh, d, 0.0);
            s.block([0.0, hh - lintel, 0.0], [span, lintel, d], 0.0).accent();
            s.under([0.0, hh - lintel, 0.0], span - 2.0 * foot, d);
            s.corner([-span / 2.0, 0.0, d / 2.0], [-0.7, 0.7], foot);
            s.corner([span / 2.0, 0.0, d / 2.0], [0.7, 0.7], foot);
            s.face([0.0, hh - lintel / 2.0, d / 2.0], [0.0, 1.0], span, lintel);
        }
        // A04 Peigne : lames parallèles sur un socle, la tranche de chaque lame.
        3 => {
            let n = f.n.max(1);
            let w = 1.2 * r;
            let d = 0.75 * r * pz;
            let socle = h * 0.12;
            s.ground(0.0, 0.0, w, socle, d, 0.0);
            let pitch = w / f32::from(n);
            for k in 0..n {
                let x = -w / 2.0 + pitch * (f32::from(k) + 0.5);
                let top = h * (0.7 + 0.3 * f.draws[usize::from(k) % 8]);
                s.block([x, socle, 0.0], [pitch * 0.35, top - socle, d * 0.95], 0.0);
                s.edge([x, top, -d / 2.0], [x, top, d / 2.0]);
            }
            s.face([0.0, socle / 2.0, d / 2.0], [0.0, 1.0], w, socle);
        }
        // A05 Bloc Porte-à-Faux : deux boîtes décalées de 40 %, enseigne XL et néon sous le porte-à-faux.
        4 => {
            let side = r * 1.04;
            let split = h * 0.55;
            s.ground(-0.2 * side, 0.0, side * px, split, side * pz, 0.0);
            s.block([0.2 * side, split, 0.0], [side * px, h - split, side * pz], 0.0);
            s.under([0.5 * side, split, 0.0], 0.4 * side, side * pz);
            s.face(
                [0.2 * side, f32::midpoint(split, h), side * pz / 2.0],
                [0.0, 1.0],
                side * px,
                h - split,
            );
        }
        // A06 Silo des Archives : cylindre cannelé (dodécagone de trois pavés), cannelures en arêtes, bruit au vertex.
        5 => {
            let a = 1.27 * r;
            for k in 0..3 {
                s.ground(0.0, 0.0, a, h, a, turn(f32::from(k as u8)));
            }
            for k in 0..8 {
                let (x, z) = polar(a * 0.5, turn(1.5 * k as f32));
                s.edge([x, 0.0, z], [x, h, z]);
            }
            s.roof([0.0, h, 0.0], a * 0.45);
        }
        // A07 Brise-Soleil : dalle à grille d'alvéoles (façade égaliseur), deux grandes faces.
        6 => {
            let (w, d) = (1.6 * r * px, 0.4 * r * pz);
            s.ground(0.0, 0.0, w, h, d, 0.0);
            s.face([0.0, h / 2.0, d / 2.0], [0.0, 1.0], w, h);
            s.face([0.0, h / 2.0, -d / 2.0], [0.0, -1.0], w, h);
            s.edge([-w / 2.0, h, 0.0], [w / 2.0, h, 0.0]);
        }
        // A08 Tour Vrillée : prisme carré torsadé de 90° sur sa hauteur (six tranches tournées de 15°, chacune vrillée au
        // vertex sur ±7,5° : la torsion est continue), couronne.
        7 => {
            let side = 1.25 * r;
            let slab = h / 6.0;
            for k in 0..6u8 {
                let yaw = (f32::from(k) + 0.5) * std::f32::consts::FRAC_PI_2 / 6.0;
                if k == 0 {
                    s.ground(0.0, 0.0, side, slab, side, yaw);
                } else {
                    s.block([0.0, slab * f32::from(k), 0.0], [side, slab, side], yaw);
                }
            }
            s.block(
                [0.0, h, 0.0],
                [side * 0.5, h * 0.04, side * 0.5],
                std::f32::consts::FRAC_PI_2,
            )
            .accent();
            for k in 0..4 {
                let (x, z) = polar(side * 0.7, turn(1.5 + 3.0 * k as f32));
                s.edge([x, 0.0, z], [x, h, z]);
            }
            s.roof([0.0, h * 1.04, 0.0], side * 0.25);
        }
        // A09 Pyramide Inverse : tronc de pyramide retourné (tranches qui s'élargissent), anneau de base, quatre arêtes.
        8 => {
            let n = f.n.max(2);
            let slab = h / f32::from(n);
            for k in 0..n {
                let t = f32::from(k) / f32::from(n - 1);
                let side = r * (0.55 + 0.72 * t);
                if k == 0 {
                    s.ground(0.0, 0.0, side, slab, side, 0.0);
                } else {
                    s.block([0.0, slab * f32::from(k), 0.0], [side, slab, side], 0.0);
                }
            }
            let top = 1.27 * r / 2.0;
            for (x, z) in [(-top, -top), (top, -top), (top, top), (-top, top)] {
                s.edge([x * 0.43, 0.0, z * 0.43], [x, h, z]);
            }
            s.under([0.0, slab, 0.0], 0.6 * r, 0.6 * r);
            s.roof([0.0, h, 0.0], top);
        }
        // A10 Mur-Barrage : paroi courbe (arc de 60°, cinq pans), contreforts, crête linéaire ; bruit au vertex.
        _ => {
            let rho = 1.5 * r;
            let hh = h * 0.6;
            let n = f.n.clamp(2, 9);
            for k in 0..5 {
                let a = (-30.0 + 15.0 * k as f32).to_radians();
                let (x, z) = (rho * a.sin(), rho * a.cos() - 1.15 * r);
                s.ground(x, z, rho * 0.27, hh, 0.12 * r, -a);
            }
            for k in 0..n {
                let a = (-27.0 + 54.0 * f32::from(k) / f32::from(n - 1)).to_radians();
                let (x, z) = ((rho - 0.25 * r) * a.sin(), (rho - 0.25 * r) * a.cos() - 1.15 * r);
                s.ground(x, z, 0.06 * r, hh * 0.85, 0.35 * r, -a);
                if k % 3 == 0 {
                    s.corner([x, hh * 0.85, z], [-a.sin(), -a.cos()], 0.06 * r);
                }
            }
            let (xa, za) = (rho * (-0.5f32).sin(), rho * 0.5f32.cos() - 1.15 * r);
            s.edge([xa, hh, za], [-xa, hh, za]);
            s.face([0.0, hh / 2.0, 0.35 * r], [0.0, 1.0], rho, hh);
        }
    }
}

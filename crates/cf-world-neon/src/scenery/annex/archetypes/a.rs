//! Quartier A, Monolithes : dix mégastructures brutalistes (P1 §2, A01..A10).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_6};

use super::{Boxes, detail};
use crate::scenery::annex::lot::Lot;

pub(super) fn compose(lot: &Lot, b: &mut Boxes) {
    let n = f32::from(lot.shape_n.max(1));
    match lot.archetype {
        // A01 Stèle Zéro : prisme 1:1:8 à chanfrein 45° (octogone).
        0 => b.prism([0.0, 0.0], 0.34, 0.0, 1.0),
        // A02 Ziggourat Kessler : N terrasses décroissantes, ratio 0,82.
        1 => {
            for k in 0..lot.shape_n {
                let w = 0.95 * 0.82_f32.powi(i32::from(k));
                b.add([0.0, 0.0], [w, w], f32::from(k) / n, f32::from(k + 1) / n, 0.0);
            }
        }
        // A03 Arche Tectonique : portique en Π.
        2 => {
            b.add([-0.78, 0.0], [0.2, 0.3], 0.0, 0.72, 0.0);
            b.add([0.78, 0.0], [0.2, 0.3], 0.0, 0.72, 0.0);
            b.add([0.0, 0.0], [1.0, 0.3], 0.72, 1.0, 0.0);
        }
        // A04 Peigne : N lames parallèles sur un socle.
        3 => {
            b.add([0.0, 0.0], [1.0, 1.0], 0.0, 0.06, 0.0);
            for k in 0..lot.shape_n {
                let z = -0.85 + 1.7 * f32::from(k) / (n - 1.0).max(1.0);
                let top = 0.55 + 0.45 * detail(lot, u32::from(k));
                b.add([0.0, z], [0.95, 0.07], 0.06, top, 0.0);
            }
        }
        // A05 Bloc Porte-à-Faux : deux boîtes décalées de 40 %.
        4 => {
            b.add([-0.3, 0.0], [0.6, 0.7], 0.0, 0.6, 0.0);
            b.add([0.18, 0.0], [0.6, 0.7], 0.6, 1.0, 0.0);
        }
        // A06 Silo des Archives : cylindre cannelé (octogone ; les 24 cannelures sont des rainures de façade).
        5 => b.prism([0.0, 0.0], 0.8, 0.0, 1.0),
        // A07 Brise-Soleil : dalle 12×40 alvéoles (la matrice est lue par le shader).
        6 => b.add([0.0, 0.0], [1.0, 0.2], 0.0, 1.0, 0.0),
        // A08 Tour Vrillée : prisme carré torsadé de 90° sur H, en N strates tournées l'une sur l'autre.
        7 => {
            for k in 0..lot.shape_n {
                let twist = FRAC_PI_2 * f32::from(k) / (n - 1.0).max(1.0);
                b.add([0.0, 0.0], [0.55, 0.55], f32::from(k) / n, f32::from(k + 1) / n, twist);
            }
        }
        // A09 Pyramide Inverse : tronc retourné, large en haut.
        8 => {
            for k in 0..lot.shape_n {
                let w = 0.35 + 0.65 * f32::from(k + 1) / n;
                b.add([0.0, 0.0], [w, w], f32::from(k) / n, f32::from(k + 1) / n, 0.0);
            }
        }
        // A10 Mur-Barrage : paroi courbe sur un arc de 60°, en N segments tangents.
        _ => {
            for k in 0..lot.shape_n {
                let t = (f32::from(k) + 0.5) / n;
                let a = (t - 0.5) * 2.0 * FRAC_PI_6; // −30° à +30°
                // La corde bombe vers l'arrière au centre : z = 0,3·(1 − cos a)·… resserré pour tenir dans l'emprise.
                let c = [(t - 0.5) * 1.6, 0.5 * (a.cos() - 1.0) * 2.0];
                b.add(c, [0.9 / n, 0.14], 0.0, 1.0, a);
            }
        }
    }
}

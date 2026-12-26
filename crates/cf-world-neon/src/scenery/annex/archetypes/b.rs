//! Quartier B, Ruche : dix empilements de slums techwear (P1 §2, B01..B10).

use std::f32::consts::{FRAC_PI_4, TAU};

use super::{Boxes, detail};
use crate::scenery::annex::lot::Lot;

pub(super) fn compose(lot: &Lot, b: &mut Boxes) {
    let n = f32::from(lot.shape_n.max(1));
    match lot.archetype {
        // B01 Pile de Conteneurs : 5 à 9 boîtes empilées, rotation ±8°.
        0 => {
            for k in 0..lot.shape_n {
                let (dx, dyaw) = (detail(lot, u32::from(k)) - 0.5, detail(lot, 20 + u32::from(k)) - 0.5);
                let w = 0.75 + 0.2 * detail(lot, 40 + u32::from(k));
                b.add([dx * 0.3, 0.0], [w, 0.42], f32::from(k) / n, f32::from(k + 1) / n, dyaw * 0.28);
            }
        }
        // B02 Capsule-Hôtel : socle et fût à grille 6×10 de capsules (les hublots sont lus par le shader).
        1 => {
            b.add([0.0, 0.0], [1.0, 0.8], 0.0, 0.15, 0.0);
            b.add([0.0, 0.0], [0.85, 0.65], 0.15, 1.0, 0.0);
        }
        // B03 Échoppe Bâchée : boîte basse et auvent (posé à plat : le pavé n'a que le lacet).
        2 => {
            b.add([0.0, -0.2], [0.7, 0.55], 0.0, 0.7, 0.0);
            b.add([0.0, 0.62], [0.95, 0.4], 0.62, 0.72, 0.0);
        }
        // B04 Tour Parasite : fût mince et N greffons latéraux.
        3 => {
            b.add([0.0, 0.0], [0.25, 0.25], 0.0, 1.0, 0.0);
            for k in 0..lot.shape_n {
                let side = if k % 2 == 0 { -1.0 } else { 1.0 };
                let y0 = 0.1 + 0.7 * f32::from(k) / n;
                b.add([side * 0.5, f32::from(k % 3) * 0.4 - 0.4], [0.2, 0.2], y0, y0 + 0.14, 0.0);
            }
        }
        // B05 Passerelle Marché : pont-caisson entre deux fûts.
        4 => {
            b.add([-0.8, 0.0], [0.2, 0.35], 0.0, 1.0, 0.0);
            b.add([0.8, 0.0], [0.2, 0.35], 0.0, 0.85, 0.0);
            b.add([0.0, 0.0], [0.62, 0.3], 0.45, 0.55, 0.0);
        }
        // B06 Nid de Câbles : un mât (les 16 caténaires sont de C6) et son transfo.
        5 => {
            b.add([0.0, 0.0], [0.1, 0.1], 0.0, 1.0, 0.0);
            b.add([0.28, 0.2], [0.2, 0.2], 0.0, 0.22, 0.0);
        }
        // B07 Bloc Clim : cube et N unités extrudées (les 30 ventilateurs sont des sockets).
        6 => {
            b.add([0.0, 0.0], [0.8, 0.8], 0.0, 1.0, 0.0);
            for k in 0..lot.shape_n {
                let a = TAU * f32::from(k) / n;
                let y0 = 0.15 + 0.6 * detail(lot, u32::from(k));
                b.add([0.72 * a.cos(), 0.72 * a.sin()], [0.14, 0.14], y0, y0 + 0.09, a);
            }
        }
        // B08 Escalier-Rue : hélice de dalles autour d'un noyau.
        7 => {
            b.add([0.0, 0.0], [0.18, 0.18], 0.0, 1.0, 0.0);
            for k in 0..lot.shape_n {
                let a = FRAC_PI_4 * f32::from(k);
                let y0 = 0.9 * f32::from(k) / n;
                b.add([0.5 * a.cos(), 0.5 * a.sin()], [0.42, 0.2], y0, y0 + 0.05, a);
            }
        }
        // B09 Citerne Squat : sphère (octogone) sur trépied, N cabanes en couronne.
        8 => {
            b.add([0.0, 0.0], [0.28, 0.28], 0.0, 0.4, 0.0);
            b.prism([0.0, 0.0], 0.6, 0.4, 0.85);
            for k in 0..lot.shape_n {
                let a = TAU * f32::from(k) / n;
                b.add([0.88 * a.cos(), 0.88 * a.sin()], [0.15, 0.15], 0.3, 0.45, a);
            }
        }
        // B10 Façade Patchwork : N tôles à profondeurs inégales (BSP aplati).
        _ => {
            for k in 0..lot.shape_n {
                let x = -0.8 + 1.6 * (f32::from(k) + 0.5) / n;
                let z = (detail(lot, u32::from(k)) - 0.5) * 0.6;
                let top = 0.6 + 0.4 * detail(lot, 20 + u32::from(k));
                b.add([x, z], [0.8 / n * 1.1, 0.5], 0.0, top, 0.0);
            }
        }
    }
}

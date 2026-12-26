//! Quartier C, Fonderie : dix installations industrielles (P1 §2, C01..C10).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use super::{Boxes, detail};
use crate::scenery::annex::lot::Lot;

pub(super) fn compose(lot: &Lot, b: &mut Boxes) {
    let n = f32::from(lot.shape_n.max(1));
    match lot.archetype {
        // C01 Tour de Refroidissement : hyperboloïde à une nappe, cinq strates dont la taille dessine le col.
        0 => {
            for (k, w) in [0.95_f32, 0.78, 0.66, 0.74, 0.9].into_iter().enumerate() {
                let yaw = if k % 2 == 0 { 0.0 } else { FRAC_PI_4 };
                b.add([0.0, 0.0], [w * 0.8, w * 0.8], k as f32 / 5.0, (k + 1) as f32 / 5.0, yaw);
            }
        }
        // C02 Torchère : treillis élancé, plateforme, pied de flamme (la flamme est un billboard).
        1 => {
            b.add([0.0, 0.0], [0.12, 0.12], 0.0, 0.9, 0.0);
            b.add([0.0, 0.0], [0.3, 0.3], 0.9, 0.95, 0.0);
            b.add([0.0, 0.0], [0.08, 0.08], 0.95, 1.0, 0.0);
        }
        // C03 Colonne de Distillation : cylindre et N plateformes annulaires.
        2 => {
            b.prism([0.0, 0.0], 0.45, 0.0, 1.0);
            for k in 0..lot.shape_n {
                let y = (f32::from(k) + 1.0) / (n + 1.0);
                b.add([0.0, 0.0], [0.8, 0.8], y, y + 0.02, 0.0);
            }
        }
        // C04 Cuves Jumelles : deux sphères (octogones) reliées par une passerelle.
        3 => {
            b.prism([-0.55, 0.0], 0.42, 0.0, 0.7);
            b.prism([0.55, 0.0], 0.42, 0.0, 0.7);
            b.add([0.0, 0.0], [0.2, 0.08], 0.45, 0.5, 0.0);
        }
        // C05 Halle Fonderie : nef et N sheds en dents de scie.
        4 => {
            b.add([0.0, 0.0], [1.0, 0.8], 0.0, 0.5, 0.0);
            for k in 0..lot.shape_n {
                let x = -0.9 + 1.8 * (f32::from(k) + 0.5) / n;
                let top = if k % 2 == 0 { 0.62 } else { 0.7 };
                b.add([x, 0.0], [0.9 / n, 0.8], 0.5, top, 0.0);
            }
        }
        // C06 Pipe-Rack : deux rails, trois portiques, un faisceau de tubes.
        5 => {
            b.add([-0.9, 0.0], [0.08, 0.95], 0.0, 0.55, 0.0);
            b.add([0.9, 0.0], [0.08, 0.95], 0.0, 0.55, 0.0);
            for z in [-0.8_f32, 0.0, 0.8] {
                b.add([0.0, z], [0.9, 0.08], 0.55, 0.62, 0.0);
            }
            b.add([0.0, 0.0], [0.85, 0.1], 0.62, 0.75, 0.0);
        }
        // C07 Réacteur Tokamak : tore en huit bobines autour d'un cœur, sur un socle.
        6 => {
            b.add([0.0, 0.0], [0.9, 0.9], 0.0, 0.15, 0.0);
            b.add([0.0, 0.0], [0.3, 0.3], 0.15, 0.6, 0.0);
            for k in 0..8_u8 {
                let a = TAU * f32::from(k) / 8.0;
                b.add([0.62 * a.cos(), 0.62 * a.sin()], [0.3, 0.14], 0.15, 0.6, a + FRAC_PI_2);
            }
        }
        // C08 Portique-Grue : portique en A, poutre, chariot mobile.
        7 => {
            b.add([-0.8, 0.0], [0.12, 0.5], 0.0, 1.0, 0.0);
            b.add([0.8, 0.0], [0.12, 0.5], 0.0, 1.0, 0.0);
            b.add([0.0, 0.0], [0.95, 0.2], 0.9, 1.0, 0.0);
            b.add([0.2 + 0.3 * (detail(lot, 0) - 0.5), 0.0], [0.18, 0.3], 0.8, 0.9, 0.0);
        }
        // C09 Transfo-Ruche : socle et quatre rangées d'isolateurs (la grille 4×4 de pointes est en sockets).
        8 => {
            b.add([0.0, 0.0], [0.95, 0.95], 0.0, 0.3, 0.0);
            for z in [-0.6_f32, -0.2, 0.2, 0.6] {
                b.add([0.0, z], [0.9, 0.06], 0.3, 0.5, 0.0);
            }
        }
        // C10 Cheminée Triple : trois troncs liés, chacun couronné.
        _ => {
            for (k, c) in [[-0.6_f32, -0.3], [0.6, -0.3], [0.0, 0.6]].into_iter().enumerate() {
                let top = 0.8 + 0.2 * detail(lot, k as u32);
                b.add(c, [0.3, 0.3], 0.0, top, FRAC_PI_4);
                b.add(c, [0.34, 0.34], top - 0.06, top, FRAC_PI_4);
            }
        }
    }
}

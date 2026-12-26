//! Les 30 archétypes de P1 §2, composés de pavés (arbitrage du plan : « d'abord à partir du pavé unité », un seul lot de
//! dessin).
//!
//! Un archétype est une liste d'au plus [`MAX_BOXES`] pavés dans le repère du lot : `x` et `z` en **unités d'emprise**
//! (le carré `[−1, 1]²` est inscrit dans le cercle de rayon `R_in`), `y` en **fraction de la hauteur** du lot. Un pavé qui
//! touche le sol (`y0 = 0`) est prolongé plus tard jusqu'à `−BASE_DEPTH_M` (aucun bâtiment ne flotte au-dessus du vide).
//!
//! Ce que le pavé ne sait pas dessiner (cylindre, tore, hyperboloïde, sphère, coque courbe) est approché par des pavés
//! tournés (un octogone vaut deux carrés à 45°) ; la forme exacte vient des déformations au vertex (`archetypes`, C5, voir
//! le journal) et des socles de C6. Les centaines de cellules d'une façade (alvéoles de A07, hublots de B02) ne sont pas des
//! pavés : elles sont lues par le shader dans les données d'instance.

mod a;
mod b;
mod c;
mod names;

pub use names::{NAMES, name, shape_range};

use super::lot::Lot;
use super::params::Annex;

/// Pavés au plus par archétype.
pub const MAX_BOXES: usize = 12;

/// Un pavé d'archétype.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoxSpec {
    /// Centre `(x, z)`, en unités d'emprise.
    pub c: [f32; 2],
    /// Demi-largeur et demi-profondeur, en unités d'emprise (avant lacet).
    pub half: [f32; 2],
    /// Base et sommet, en fraction de la hauteur du lot (0 : sol).
    pub y: [f32; 2],
    /// Lacet propre du pavé, en rad, autour de son centre (en plus de celui du lot).
    pub yaw: f32,
}

impl BoxSpec {
    /// Le pavé touche-t-il le sol (et doit donc plonger sous la route) ?
    #[must_use]
    pub fn grounded(&self) -> bool {
        self.y[0] <= 0.0
    }
}

/// Les pavés d'un archétype : un tableau de taille fixe, sans allocation.
#[derive(Debug, Clone, Copy)]
pub struct Boxes {
    items: [BoxSpec; MAX_BOXES],
    len: usize,
}

impl Default for Boxes {
    fn default() -> Self {
        Self {
            items: [BoxSpec::default(); MAX_BOXES],
            len: 0,
        }
    }
}

impl Boxes {
    /// Les pavés composés.
    #[must_use]
    pub fn as_slice(&self) -> &[BoxSpec] {
        &self.items[..self.len]
    }

    /// Ajoute un pavé (ignoré au-delà de [`MAX_BOXES`] : les tables ne le dépassent pas, un test le vérifie).
    pub(super) fn add(&mut self, c: [f32; 2], half: [f32; 2], y0: f32, y1: f32, yaw: f32) {
        if let Some(slot) = self.items.get_mut(self.len) {
            *slot = BoxSpec {
                c,
                half,
                y: [y0, y1],
                yaw,
            };
            self.len += 1;
        }
    }

    /// Prisme octogonal : deux carrés de même apothème, l'un tourné de 45°.
    pub(super) fn prism(&mut self, c: [f32; 2], apothem: f32, y0: f32, y1: f32) {
        self.add(c, [apothem, apothem], y0, y1, 0.0);
        self.add(c, [apothem, apothem], y0, y1, std::f32::consts::FRAC_PI_4);
    }
}

/// Compose l'archétype du lot.
#[must_use]
pub fn compose(lot: &Lot) -> Boxes {
    let mut boxes = Boxes::default();
    match lot.annex {
        Annex::Monoliths => a::compose(lot, &mut boxes),
        Annex::Hive => b::compose(lot, &mut boxes),
        Annex::Foundry => c::compose(lot, &mut boxes),
    }
    boxes
}

/// Un tirage de détail `n` du lot, dans [0, 1) : `graine_détail(n)`.
pub(super) fn detail(lot: &Lot, n: u32) -> f32 {
    lot.seed.draw(0xDE7A_0000 + n) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Seed;
    use crate::scenery::annex::lot::{Band, Lot};

    fn lot_of(annex: Annex, archetype: u8, shape_n: u8, k: u32) -> Lot {
        Lot {
            annex,
            i: 0,
            j: 0,
            s: 0.0,
            x: 0.0,
            radius: 20.0,
            height: 100.0,
            archetype,
            yaw: 0.0,
            scale: [1.0, 1.0],
            shape_n,
            palette: [0, 1],
            wear: 0.0,
            phase: 0.0,
            band: Band::Mid,
            seed: Seed::world(k),
        }
    }

    #[test]
    fn trente_archetypes_composes_et_contenus() {
        for annex in Annex::ALL {
            for archetype in 0..10 {
                let (n0, dn) = shape_range(annex, archetype);
                for n in n0..=n0 + dn {
                    for k in 0..20 {
                        let boxes = compose(&lot_of(annex, archetype, n, k));
                        let id = name(annex, archetype);
                        assert!(!boxes.as_slice().is_empty(), "{id} vide");
                        assert!(boxes.as_slice().iter().any(BoxSpec::grounded), "{id} flotte");
                        for b in boxes.as_slice() {
                            assert!(b.y[0] >= 0.0 && b.y[1] <= 1.0001 && b.y[1] > b.y[0], "{id} : y {:?}", b.y);
                            // Chaque coin, tourné, reste dans le cercle de rayon √2 (le carré d'emprise [−1,1]²).
                            let (sin, cos) = b.yaw.sin_cos();
                            for (sx, sz) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                                let (lx, lz) = (sx * b.half[0], sz * b.half[1]);
                                let (x, z) = (b.c[0] + lx * cos - lz * sin, b.c[1] + lx * sin + lz * cos);
                                assert!(x.hypot(z) <= std::f32::consts::SQRT_2 + 1e-3, "{id} déborde ({x}, {z})");
                            }
                        }
                    }
                }
            }
        }
    }
}

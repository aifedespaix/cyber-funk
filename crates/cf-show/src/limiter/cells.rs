//! Les cases de la grille de mesure qui ont flashé : pour dire **où** pulse l'image (journal `flash.measured`).
//!
//! Le détecteur ([`super::meter`]) compte des transitions sur un champ de l'écran ; pour calibrer le contenu il faut
//! aussi savoir quelles cases battent (le ciel ? la route ? une façade à gauche ?). Un masque de 144 bits, de taille
//! fixe, réuni sur la seconde du bilan, puis rendu lisible : une carte de 9 lignes de 16 caractères et une zone
//! dominante (tiers vertical × tiers horizontal où se trouvent le plus de cases).

use super::meter::{CELLS, GRID_H, GRID_W};

/// Un ensemble de cases de la grille 16 × 9 (bit `k` : case `k`, ligne par ligne, en haut à gauche d'abord).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellMask([u64; 3]);

impl CellMask {
    /// Aucune case.
    pub const EMPTY: Self = Self([0; 3]);

    /// Ajoute la case `k` (hors grille : ignorée).
    pub fn insert(&mut self, k: usize) {
        if k < CELLS {
            self.0[k / 64] |= 1 << (k % 64);
        }
    }

    /// La case `k` est-elle dans l'ensemble ?
    #[must_use]
    pub const fn contains(&self, k: usize) -> bool {
        k < CELLS && self.0[k / 64] & (1 << (k % 64)) != 0
    }

    /// Réunit `other` à cet ensemble.
    pub fn union(&mut self, other: Self) {
        for (a, b) in self.0.iter_mut().zip(other.0) {
            *a |= b;
        }
    }

    /// Nombre de cases.
    #[must_use]
    pub const fn len(&self) -> usize {
        (self.0[0].count_ones() + self.0[1].count_ones() + self.0[2].count_ones()) as usize
    }

    /// Vrai si aucune case.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0[0] == 0 && self.0[1] == 0 && self.0[2] == 0
    }

    /// Part de l'écran couverte (0..1).
    #[must_use]
    pub fn share(&self) -> f32 {
        self.len() as f32 / CELLS as f32
    }

    /// La carte : `GRID_H` lignes de `GRID_W` caractères, `#` pour une case de l'ensemble, `.` sinon.
    #[must_use]
    pub fn rows(&self) -> [String; GRID_H] {
        std::array::from_fn(|y| {
            (0..GRID_W)
                .map(|x| if self.contains(y * GRID_W + x) { '#' } else { '.' })
                .collect()
        })
    }

    /// La zone dominante : le neuvième de l'écran (tiers vertical × tiers horizontal) qui contient le plus de cases,
    /// `None` si l'ensemble est vide. Nom lisible : `"haut-gauche"`, `"milieu-centre"`, `"bas-droite"`…
    #[must_use]
    pub fn zone(&self) -> Option<&'static str> {
        const NAMES: [[&str; 3]; 3] = [
            ["haut-gauche", "haut-centre", "haut-droite"],
            ["milieu-gauche", "milieu-centre", "milieu-droite"],
            ["bas-gauche", "bas-centre", "bas-droite"],
        ];
        let mut counts = [[0_usize; 3]; 3];
        for k in (0..CELLS).filter(|&k| self.contains(k)) {
            let (x, y) = (k % GRID_W, k / GRID_W);
            counts[y * 3 / GRID_H][x * 3 / GRID_W] += 1;
        }
        let mut best = None;
        let mut best_n = 0;
        for (row, names) in counts.iter().zip(NAMES) {
            for (&n, name) in row.iter().zip(names) {
                if n > best_n {
                    best_n = n;
                    best = Some(name);
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_masque_retient_ses_cases_et_les_dessine() {
        let mut m = CellMask::EMPTY;
        assert!(m.is_empty());
        assert_eq!(m.zone(), None);
        m.insert(0);
        m.insert(63);
        m.insert(64);
        m.insert(CELLS - 1);
        m.insert(CELLS);
        assert_eq!(m.len(), 4);
        assert!(m.contains(63) && m.contains(64) && !m.contains(1) && !m.contains(CELLS));
        let rows = m.rows();
        assert_eq!(rows[0], "#...............");
        assert_eq!(rows[3], "...............#");
        assert_eq!(rows[4], "#...............");
        assert_eq!(rows[8], "...............#");
    }

    #[test]
    fn la_zone_dominante_est_le_neuvieme_le_plus_garni() {
        let mut m = CellMask::EMPTY;
        // Trois cases en bas au centre, une en haut à gauche.
        for x in 6..9 {
            m.insert(8 * GRID_W + x);
        }
        m.insert(0);
        assert_eq!(m.zone(), Some("bas-centre"));
        let mut sky = CellMask::EMPTY;
        for x in 0..GRID_W {
            sky.insert(x);
        }
        let mut both = m;
        both.union(sky);
        assert_eq!(both.len(), 19);
        // La première ligne : 6 cases à gauche, 5 au centre, 5 à droite.
        assert_eq!(both.zone(), Some("haut-gauche"));
        assert!((sky.share() - 16.0 / 144.0).abs() < 1e-6);
    }
}

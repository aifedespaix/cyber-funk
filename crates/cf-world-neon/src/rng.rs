//! Hasard déterministe de Sillage (`random.ts`) : même graine, même résultat, sur toutes les images et toutes les
//! machines (à l'ulp de `sin` près).

/// Hash déterministe dans [0, 1) : repris tel quel de `hash(seed, salt)` de `random.ts`.
///
/// Le `sin` de Sillage est gardé (et non remplacé par un mélangeur entier) pour que les positions tirées par les
/// graines de Sillage, ponts en tête, retombent aux mêmes endroits : les données de référence en dépendent.
#[must_use]
pub fn hash(seed: f64, salt: f64) -> f64 {
    let x = (seed * 127.1 + salt * 311.7).sin() * 43_758.545_3;
    x - x.floor()
}

/// Mélangeur entier `lowbias32` (P2 §3.1) : un bit d'entrée change la moitié des bits de sortie.
#[must_use]
pub const fn lowbias32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Graine entière de la ville procédurale (C5), dans la hiérarchie
/// `monde → quartier(q) → cellule(i, j) → socket(type, k) → détail(n)`.
///
/// Chaque niveau se dérive du précédent par [`Seed::child`] : une cellule se régénère donc à l'identique, seule, dans
/// n'importe quel ordre (le streaming les vit dans le désordre). Elle ne remplace pas [`hash`], dont les données de
/// référence de Sillage dépendent : la ville historique garde ses tirages, les quartiers annexes ont les leurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Seed(pub u32);

impl Seed {
    /// La graine du monde : un entier quelconque, déjà mélangé (0 ne donne pas une graine dégénérée).
    #[must_use]
    pub const fn world(n: u32) -> Self {
        Self(lowbias32(n ^ 0x9e37_79b9))
    }

    /// Le niveau en dessous : `H(parent, étiquette)`.
    #[must_use]
    pub const fn child(self, label: u32) -> Self {
        Self(lowbias32(self.0.rotate_left(16) ^ lowbias32(label ^ 0xa511_e9b3)))
    }

    /// La graine de la cellule `(i, j)` : les deux indices (négatifs compris) entrent par deux dérivations.
    #[must_use]
    pub const fn cell(self, i: i32, j: i32) -> Self {
        self.child(i as u32).child((j as u32) ^ 0x5bd1_e995)
    }

    /// Un tirage dans [0, 1) : `x / 2³²`.
    #[must_use]
    pub fn unit(self) -> f64 {
        f64::from(self.0) / 4_294_967_296.0
    }

    /// Le tirage de l'étiquette `label` sous cette graine, dans [0, 1).
    #[must_use]
    pub fn draw(self, label: u32) -> f64 {
        self.child(label).unit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dans_zero_un_et_deterministe() {
        for seed in 0..500 {
            for salt in [41.0, 42.0, 43.0] {
                let h = hash(f64::from(seed), salt);
                assert!((0.0..1.0).contains(&h), "{h}");
                assert!((h - hash(f64::from(seed), salt)).abs() < f64::EPSILON);
            }
        }
    }

    #[test]
    fn la_graine_derivee_est_stable_et_distincte() {
        let w = Seed::world(7);
        assert_eq!(w.child(1), w.child(1));
        assert_ne!(w.child(1), w.child(2));
        assert_ne!(Seed::world(0), Seed(0), "0 ne donne pas une graine nulle");
        assert_eq!(w.cell(-3, 4), w.cell(-3, 4));
        assert_ne!(w.cell(1, 2), w.cell(2, 1), "l'ordre (i, j) compte");
    }

    #[test]
    fn les_tirages_sont_uniformes() {
        let w = Seed::world(2026);
        let mut buckets = [0u32; 10];
        for i in -50..50 {
            for j in -50..50 {
                let u = w.cell(i, j).unit();
                assert!((0.0..1.0).contains(&u));
                buckets[(u * 10.0) as usize] += 1;
            }
        }
        // 10 000 tirages : chaque dixième en reçoit 1 000 ± 15 %.
        assert!(buckets.iter().all(|&b| (850..1150).contains(&b)), "{buckets:?}");
    }
}

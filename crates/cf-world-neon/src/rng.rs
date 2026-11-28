//! Hasard déterministe de Sillage (`random.ts`) : même graine, même résultat, sur toutes les images et toutes les
//! machines (à l'ulp de `sin` près).
//!
//! La ville procédurale (C5, P2 §3.1) tire, elle, d'un hachage entier exact ([`lowbias32`]) et d'une hiérarchie de
//! graines ([`Seed`]) : `monde → quartier → cellule (i, j) → socket (type, k) → détail (n)`. Chaque niveau se dérive du
//! précédent par `H(parent, étiquette)`, sans état : une cellule se régénère à l'identique, seule, dans n'importe quel
//! ordre (streaming), et sur toutes les machines au bit près (aucun flottant dans la dérivation).

/// Hash déterministe dans [0, 1) : repris tel quel de `hash(seed, salt)` de `random.ts`.
///
/// Le `sin` de Sillage est gardé (et non remplacé par un mélangeur entier) pour que les positions tirées par les
/// graines de Sillage, ponts en tête, retombent aux mêmes endroits : les données de référence en dépendent.
#[must_use]
pub fn hash(seed: f64, salt: f64) -> f64 {
    let x = (seed * 127.1 + salt * 311.7).sin() * 43_758.545_3;
    x - x.floor()
}

/// Mélangeur entier `lowbias32` (P2 §3.1) : `x ^= x >> 16 ; x *= 0x7feb352d ; x ^= x >> 15 ; x *= 0x846ca68b ;
/// x ^= x >> 16`.
#[must_use]
pub const fn lowbias32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Étiquette d'un niveau de la hiérarchie, tirée d'un nom (FNV-1a 32 bits, évaluable à la compilation) : les sels se
/// lisent (`label("presence")`) au lieu d'être des nombres magiques.
#[must_use]
pub const fn label(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut h: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u32;
        h = h.wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
}

/// Une graine de la hiérarchie de la ville procédurale. `Copy`, sans état : dériver un enfant ne change pas le parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Seed(pub u32);

impl Seed {
    /// L'enfant d'étiquette `tag` : `H(parent, étiquette)`. Le parent passe par le mélangeur avant le mélange pour que
    /// `H(a, b)` et `H(b, a)` diffèrent.
    #[must_use]
    pub const fn child(self, tag: u32) -> Self {
        Self(lowbias32(lowbias32(self.0 ^ 0x9e37_79b9) ^ tag))
    }

    /// L'enfant d'un index signé (cellule, socket, détail) : les 64 bits comptent, `-1` et `u32::MAX` diffèrent.
    #[must_use]
    pub const fn index(self, i: i64) -> Self {
        let u = i as u64;
        self.child(u as u32).child((u >> 32) as u32 ^ 0x5bd1_e995)
    }

    /// La graine de la cellule `(i, j)`.
    #[must_use]
    pub const fn cell(self, i: i64, j: i64) -> Self {
        self.index(i).index(j)
    }

    /// Le tirage de cette graine dans [0, 1) : `h = x / 2³²`.
    #[must_use]
    pub fn unit(self) -> f64 {
        f64::from(lowbias32(self.0)) / 4_294_967_296.0
    }

    /// Le tirage d'étiquette `tag` dans [0, 1) : `h(graine, étiquette)`.
    #[must_use]
    pub fn draw(self, tag: u32) -> f64 {
        self.child(tag).unit()
    }

    /// Le tirage entier d'étiquette `tag` dans `0..n` (0 si `n` vaut 0).
    #[must_use]
    pub fn below(self, tag: u32, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        ((self.draw(tag) * f64::from(n)) as u32).min(n - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowbias32_reference() {
        // Valeurs recalculées à la main (même suite d'opérations en Python, entiers 32 bits).
        assert_eq!(lowbias32(0), 0);
        assert_eq!(lowbias32(1), 0x6889_90c0);
    }

    #[test]
    fn la_hierarchie_ne_depend_que_du_chemin() {
        let world = Seed(42);
        let a = world
            .child(label("quartier"))
            .cell(-3, 7)
            .child(label("socket"))
            .index(2);
        let b = Seed(42)
            .child(label("quartier"))
            .cell(-3, 7)
            .child(label("socket"))
            .index(2);
        assert_eq!(a, b);
        assert_ne!(world.cell(1, 2), world.cell(2, 1));
        assert_ne!(world.index(-1), world.index(i64::from(u32::MAX)));
        assert_ne!(world.child(1).child(2), world.child(2).child(1));
    }

    #[test]
    fn tirages_uniformes() {
        let seed = Seed(7);
        let n = 20_000;
        let mut bins = [0u32; 10];
        for k in 0..n {
            let h = seed.index(k).draw(label("x"));
            assert!((0.0..1.0).contains(&h));
            bins[(h * 10.0) as usize] += 1;
        }
        for b in bins {
            assert!((1_700..2_300).contains(&b), "{bins:?}");
        }
        assert!((0..1000).all(|k| seed.index(k).below(3, 7) < 7));
    }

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
}

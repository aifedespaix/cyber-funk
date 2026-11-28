//! Bruit de valeur 2D et sa somme fractale, tirés de la hiérarchie de graines : sans table, sans état, sans fonction
//! transcendante (le même résultat sur toutes les machines).

#![allow(clippy::many_single_char_names)] // notations usuelles du bruit de valeur

use crate::rng::Seed;

/// Bruit de valeur 2D dans [0, 1] : valeurs des nœuds du réseau entier, interpolées par `smoothstep`.
#[must_use]
pub fn value2(seed: Seed, x: f64, y: f64) -> f64 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (i, j) = (ix as i64, iy as i64);
    let n = |di: i64, dj: i64| seed.cell(i + di, j + dj).unit();
    let a = n(0, 0) + (n(1, 0) - n(0, 0)) * ux;
    let b = n(0, 1) + (n(1, 1) - n(0, 1)) * ux;
    a + (b - a) * uy
}

/// Somme fractale de 4 octaves (lacunarité 2, gain 0,5), renormalisée dans [0, 1].
#[must_use]
pub fn fbm2(seed: Seed, x: f64, y: f64) -> f64 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 0.5, 0.0, 1.0);
    for octave in 0..4 {
        sum += amp * value2(seed.child(octave), x * f, y * f);
        norm += amp;
        amp *= 0.5;
        f *= 2.0;
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borne_continue_et_deterministe() {
        let seed = Seed(9);
        let mut last = fbm2(seed, 0.0, -3.3);
        for k in 1..2_000 {
            let x = f64::from(k) * 0.01;
            let v = fbm2(seed, x, -3.3);
            assert!((0.0..=1.0).contains(&v));
            assert!((v - last).abs() < 0.05, "saut à {x}");
            last = v;
            assert!((v - fbm2(seed, x, -3.3)).abs() < f64::EPSILON);
        }
    }
}

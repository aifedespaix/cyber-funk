//! Bruit de valeur 2D et sa somme d'octaves, tirés de la hiérarchie de graines (`fbm` de P2 §3.2).
//!
//! Pur et sans état : le bruit en un point ne dépend que de la graine et du point, jamais d'un voisin déjà calculé.

use crate::rng::Seed;

/// `smoothstep(e0, e1, x)` de GLSL, bornée à [0, 1].
#[must_use]
pub fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Bruit de valeur dans [0, 1] : les quatre sommets de la maille entière, interpolés en `smoothstep`.
#[must_use]
pub fn value2(seed: Seed, x: f64, y: f64) -> f64 {
    let (xf, yf) = (x.floor(), y.floor());
    let (fx, fy) = (x - xf, y - yf);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (xi, yi) = (xf as i32, yf as i32);
    let at = |dx: i32, dy: i32| seed.cell(xi.wrapping_add(dx), yi.wrapping_add(dy)).unit();
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * sx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * sx;
    top + (bottom - top) * sy
}

/// Somme de trois octaves (amplitude ½ par octave, fréquence ×2), normalisée dans [0, 1].
#[must_use]
pub fn fbm(seed: Seed, x: f64, y: f64) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for octave in 0..3_u32 {
        sum += amp * value2(seed.child(octave), x * freq, y * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

/// Le `fbm` recentré : la somme de trois octaves se tient entre 0,2 et 0,8, `sat((fbm − 0,25)/0,5)` rend à P2 toute sa
/// plage (écart assumé : sans cela, `sat(fbm)^1.8` ne dépasse presque jamais 0,4 et la ville reste basse).
#[must_use]
pub fn fbm_spread(seed: Seed, x: f64, y: f64) -> f64 {
    ((fbm(seed, x, y) - 0.25) / 0.5).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_bruit_reste_dans_zero_un_et_est_continu() {
        let seed = Seed::world(5);
        let mut prev = value2(seed, 0.0, 0.37);
        for k in 1..2000 {
            let v = value2(seed, f64::from(k) * 0.01, 0.37);
            assert!((0.0..=1.0).contains(&v));
            assert!((v - prev).abs() < 0.08, "saut en {k} : {prev} → {v}");
            prev = v;
        }
    }

    #[test]
    fn le_fbm_recentre_couvre_la_plage() {
        let seed = Seed::world(11);
        let (mut lo, mut hi) = (1.0_f64, 0.0_f64);
        for i in 0..80 {
            for j in 0..80 {
                let v = fbm_spread(seed, f64::from(i) * 0.9, f64::from(j) * 0.9);
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        assert!(lo < 0.15 && hi > 0.85, "plage {lo}..{hi}");
    }
}

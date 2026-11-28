//! Câbles en caténaire exacte (P2 §3.3) : résolution de Newton à la génération, une fois par câble.
//!
//! Ancres `P0`, `P1`, portée horizontale `d`, dénivelé `v = y1 − y0`, longueur `L = (1 + mou)·|P1 − P0|`.
//!
//! 1. `sinh(u)/u = r`, `r = √(L² − v²)/d` : départ `u0 = √(6·(r − 1))`, puis des pas de Newton
//!    `u ← u − (sinh u − r·u)/(cosh u − r)` (quatre suffisent pour un mou de 3 à 15 % ; on en fait jusqu'à huit, arrêtés
//!    dès que le pas est négligeable : un mou faible ou un fort dénivelé démarrent plus loin de la racine).
//! 2. `a = d/(2u)`, sommet en `x_v = d/2 − a·atanh(v/L)`.
//! 3. `y(x) = y0 + a·(cosh((x − x_v)/a) − cosh(x_v/a))`, `x ∈ [0, d]`.
//! 4. Flèche `f`, l'écart maximal à la corde (au sommet pour deux ancres de même hauteur), qui règle le balancement.

#![allow(clippy::many_single_char_names)] // notations de P2 §3.3 (d, v, r, u, a, x)

/// Mou au plus : au-delà le câble traîne.
pub const MAX_SLACK: f64 = 0.5;

/// Une caténaire résolue, dans le plan vertical des deux ancres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Catenary {
    /// Ancre de départ (x, y, z), en m.
    pub p0: [f64; 3],
    /// Ancre d'arrivée.
    pub p1: [f64; 3],
    /// Portée horizontale `d`, en m.
    pub span: f64,
    /// Paramètre `a`, en m.
    pub a: f64,
    /// Abscisse du sommet `x_v` depuis `P0`, en m (peut sortir de `[0, d]` pour un câble très incliné).
    pub vertex: f64,
    /// Longueur visée `L`, en m.
    pub length: f64,
    /// Flèche `f`, en m.
    pub sag: f64,
}

impl Catenary {
    /// Résout la caténaire de `p0` à `p1` pour un mou `slack` (0,03 à 0,15 dans la ville). `None` si les ancres sont
    /// à la verticale l'une de l'autre, confondues, ou si le mou est hors de `(0, MAX_SLACK]`.
    #[must_use]
    pub fn solve(p0: [f64; 3], p1: [f64; 3], slack: f64) -> Option<Self> {
        let d = (p1[0] - p0[0]).hypot(p1[2] - p0[2]);
        let v = p1[1] - p0[1];
        let chord = d.hypot(v);
        if d < 1e-3 || !(slack > 0.0 && slack <= MAX_SLACK) {
            return None;
        }
        let length = (1.0 + slack) * chord;
        let r = (length * length - v * v).sqrt() / d;
        let mut u = (6.0 * (r - 1.0)).sqrt().max(1e-3);
        for _ in 0..8 {
            let step = (u.sinh() - r * u) / (u.cosh() - r);
            u -= step;
            u = u.max(1e-6);
            if step.abs() < 1e-12 * u.max(1.0) {
                break;
            }
        }
        let a = d / (2.0 * u);
        let vertex = d / 2.0 - a * (v / length).atanh();
        let mut cat = Self {
            p0,
            p1,
            span: d,
            a,
            vertex,
            length,
            sag: 0.0,
        };
        // Flèche mesurée où la pente du câble égale celle de la corde (`x_v + a·asinh(v/d)`) : c'est l'écart maximal à la
        // corde, et il vaut `x_v` pour des ancres de même hauteur. Écart à P2, qui la mesure au sommet `x_v` : un câble
        // très incliné a son sommet hors de la portée, et sa flèche y serait nulle.
        let x = (vertex + a * (v / d).asinh()).clamp(0.0, d);
        cat.sag = p0[1] + v * x / d - cat.height_at(x);
        Some(cat)
    }

    /// Altitude du câble à l'abscisse `x` (depuis `P0`, dans `[0, d]`).
    #[must_use]
    pub fn height_at(&self, x: f64) -> f64 {
        self.p0[1] + self.a * (((x - self.vertex) / self.a).cosh() - (self.vertex / self.a).cosh())
    }

    /// Longueur de l'arc de `0` à `d`.
    #[must_use]
    pub fn arc_length(&self) -> f64 {
        self.a * (((self.span - self.vertex) / self.a).sinh() + (self.vertex / self.a).sinh())
    }

    /// Le point du câble au paramètre `t ∈ [0, 1]` (fraction de la portée), en m.
    #[must_use]
    pub fn point(&self, t: f64) -> [f64; 3] {
        let x = t * self.span;
        [
            self.p0[0] + (self.p1[0] - self.p0[0]) * t,
            self.height_at(x),
            self.p0[2] + (self.p1[2] - self.p0[2]) * t,
        ]
    }

    /// Altitude la plus basse du câble entre `t0` et `t1` (fractions de la portée).
    #[must_use]
    pub fn lowest(&self, t0: f64, t1: f64) -> f64 {
        let (x0, x1) = (t0.min(t1) * self.span, t0.max(t1) * self.span);
        let x = self.vertex.clamp(x0, x1);
        self.height_at(x).min(self.height_at(x0)).min(self.height_at(x1))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        /// Les deux ancres sont atteintes, la longueur vaut `L` à 0,1 % près, la flèche est positive.
        #[test]
        fn ancres_atteintes_et_longueur_tenue(
            x0 in -50.0f64..50.0, y0 in 0.0f64..80.0, z0 in -50.0f64..50.0,
            dx in -60.0f64..60.0, dy in -30.0f64..30.0, dz in -60.0f64..60.0,
            slack in 0.03f64..0.15,
        ) {
            prop_assume!(dx.hypot(dz) > 8.0);
            let cat = Catenary::solve([x0, y0, z0], [x0 + dx, y0 + dy, z0 + dz], slack)
                .ok_or_else(|| TestCaseError::fail("pas de solution"))?;
            prop_assert!((cat.height_at(0.0) - y0).abs() < 1e-6);
            prop_assert!((cat.height_at(cat.span) - (y0 + dy)).abs() < 1e-3 * cat.length, "{}", cat.height_at(cat.span) - y0 - dy);
            prop_assert!((cat.arc_length() - cat.length).abs() < 1e-3 * cat.length, "{} pour {}", cat.arc_length(), cat.length);
            prop_assert!(cat.sag > 0.0);
            prop_assert!(cat.lowest(0.0, 1.0) <= y0.min(y0 + dy) + 1e-9);
        }
    }

    #[test]
    fn refuse_les_cas_degeneres() {
        assert!(Catenary::solve([0.0; 3], [0.0, 10.0, 0.0], 0.1).is_none());
        assert!(Catenary::solve([0.0; 3], [10.0, 0.0, 0.0], 0.0).is_none());
        assert!(Catenary::solve([0.0; 3], [10.0, 0.0, 0.0], 0.9).is_none());
    }

    #[test]
    fn un_cable_horizontal_est_symetrique() {
        let cat = Catenary::solve([0.0, 20.0, 0.0], [30.0, 20.0, 0.0], 0.1).expect("solution");
        assert!((cat.vertex - 15.0).abs() < 1e-9);
        assert!((cat.height_at(10.0) - cat.height_at(20.0)).abs() < 1e-9);
    }
}

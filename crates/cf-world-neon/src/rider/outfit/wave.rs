//! L'onde de tissu au vertex de P2 §4.2, miroir en Rust de `rider_cloth.wesl` (testé sans GPU).
//!
//! Un ruban est posé à plat dans son repère : `x` en travers (`s_u`, m), `−y` le long du ruban (`s_v`, m, de 0 à
//! `L`), normale `+z`. Le déplacement :
//!
//! `Δp = n·A·m_att·[ sin(2π·(κ_u·s_u + κ_v·s_v) − φ + 2π·h) + a2·N2(s_u·f_n, s_v·f_n, 0,7·t) ] − m_att·τ_i²·a_perso`
//!
//! avec `m_att = s_v/L` (cousu en haut, libre au bout), `φ = 2π·q·temps musical` (une ondulation dure `1/q` temps),
//! puis l'anti-pénétration : la composante normale est écrêtée à `−0,2·A`. La normale est celle de la surface déformée,
//! par les dérivées analytiques : `n' = normalize(∂p/∂s_v × ∂p/∂s_u)` (au premier ordre, c'est la formule de P2
//! `n − ∂Δ/∂u·t_u − ∂Δ/∂v·t_v`, qui ignore l'inertie).
//!
//! Écarts à P2 : `κ` en tours par mètre (et non par unité d'UV) pour qu'un ruban long ondule autant qu'un court ; `N2`
//! est une somme de deux sinus (dérivable exactement), pas un bruit de gradient.

use bevy::math::Vec3;

/// `τ_i` (s) : le tissu traîne derrière les accélérations du personnage.
pub const INERTIA_TAU_S: f32 = 0.12;
/// L'accélération du personnage est bornée (m/s²) : un saut du repère (origine flottante, téléportation) ne fait pas
/// partir le tissu au loin, et l'`Aabb` reste bornée.
pub const MAX_ACCEL: f32 = 10.0;
/// Fréquence spatiale du bruit `f_n` (1/m).
pub const NOISE_FREQ: f32 = 2.5;
/// Part de la composante vers le corps permise : `Δp·n ≥ −0,2·A`.
pub const PENETRATION: f32 = 0.2;

/// Les réglages de l'image d'un ruban.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveParams {
    /// `A` (m).
    pub amplitude: f32,
    /// `φ − 2π·h` (rad).
    pub phase: f32,
    /// `a2`.
    pub a2: f32,
    /// Temps du bruit (s, borné).
    pub noise_t: f32,
    /// `κ_u`, `κ_v` (tours par m).
    pub kappa: (f32, f32),
    /// Longueur du ruban `L` (m).
    pub length_m: f32,
    /// Accélération du personnage, repère du ruban, bornée à [`MAX_ACCEL`].
    pub accel: Vec3,
}

/// `N2` et ses deux dérivées (par rapport à `x` et `y`).
fn noise(x: f32, y: f32, t: f32) -> (f32, f32, f32) {
    use std::f32::consts::TAU;
    let (a1, b1) = (TAU * 1.3, TAU * 0.7);
    let (a2, b2) = (TAU * -0.8, TAU * 1.6);
    let p1 = a1 * x + b1 * y + t;
    let p2 = a2 * x + b2 * y - 1.4 * t + 1.7;
    (
        f32::midpoint(p1.sin(), p2.sin()),
        f32::midpoint(a1 * p1.cos(), a2 * p2.cos()),
        f32::midpoint(b1 * p1.cos(), b2 * p2.cos()),
    )
}

/// Le déplacement normal `D` (sans écrêtage ni inertie) et ses dérivées par mètre.
#[allow(clippy::many_single_char_names)] // Les noms des formules de P2 §4.2.
fn normal_offset(s_u: f32, s_v: f32, w: &WaveParams) -> (f32, f32, f32) {
    use std::f32::consts::TAU;
    let l = w.length_m.max(0.01);
    let m = (s_v / l).clamp(0.0, 1.0);
    let dm = if (0.0..=l).contains(&s_v) { 1.0 / l } else { 0.0 };
    let (ku, kv) = (TAU * w.kappa.0, TAU * w.kappa.1);
    let arg = ku * s_u + kv * s_v - w.phase;
    let (n, nx, ny) = noise(s_u * NOISE_FREQ, s_v * NOISE_FREQ, 0.7 * w.noise_t);
    let shape = arg.sin() + w.a2 * n;
    let shape_u = ku * arg.cos() + w.a2 * NOISE_FREQ * nx;
    let shape_v = kv * arg.cos() + w.a2 * NOISE_FREQ * ny;
    let a = w.amplitude;
    (a * m * shape, a * m * shape_u, a * (dm * shape + m * shape_v))
}

fn inertia(w: &WaveParams) -> Vec3 {
    -INERTIA_TAU_S * INERTIA_TAU_S * w.accel.clamp_length_max(MAX_ACCEL)
}

/// La position déformée du point `(s_u, s_v)` du ruban, repère du ruban.
#[must_use]
pub fn displaced(s_u: f32, s_v: f32, w: &WaveParams) -> Vec3 {
    let rest = Vec3::new(s_u, -s_v, 0.0);
    let m = (s_v / w.length_m.max(0.01)).clamp(0.0, 1.0);
    let (d, _, _) = normal_offset(s_u, s_v, w);
    let mut delta = Vec3::Z * d + inertia(w) * m;
    let floor = -PENETRATION * w.amplitude;
    if delta.z < floor {
        delta.z = floor;
    }
    rest + delta
}

/// La normale analytique au point `(s_u, s_v)`.
#[must_use]
#[allow(clippy::many_single_char_names)] // Les noms des formules de P2 §4.2.
pub fn normal(s_u: f32, s_v: f32, w: &WaveParams) -> Vec3 {
    let l = w.length_m.max(0.01);
    let m = (s_v / l).clamp(0.0, 1.0);
    let dm = if (0.0..=l).contains(&s_v) { 1.0 / l } else { 0.0 };
    let (d, du, dv) = normal_offset(s_u, s_v, w);
    let i = inertia(w);
    let clipped = d + i.z * m < -PENETRATION * w.amplitude;
    // ∂p/∂s_u = t_u + n·∂D/∂s_u ; ∂p/∂s_v = t_v + n·∂D/∂s_v + inertie·∂m/∂s_v. Écrêtée, la composante normale est
    // constante : ses dérivées s'annulent.
    let (nu, nv) = if clipped { (0.0, 0.0) } else { (du, dv + i.z * dm) };
    let pu = Vec3::new(1.0, 0.0, nu);
    let pv = Vec3::new(i.x * dm, -1.0 + i.y * dm, nv);
    pv.cross(pu).normalize_or(Vec3::Z)
}

/// De combien le tissu peut sortir de sa pose de repos (m) : à élargir dans l'`Aabb` du pilote (`A0 + A_k`, inertie).
#[must_use]
pub fn reach(a0_m: f32) -> f32 {
    1.5 * a0_m * (1.0 + 0.4 * 2.0) + INERTIA_TAU_S * INERTIA_TAU_S * MAX_ACCEL
}

/// L'amplitude de l'image : `A = A0·(0,3 + 0,7·env(LM)) + A_k·ressort(k(t))`, `A_k = 0,5·A0`. `spring` : réponse du
/// ressort au dernier kick (−1..1, [`kick_spring`]).
#[must_use]
pub fn amplitude(a0_m: f32, env_lm: f32, spring: f32) -> f32 {
    a0_m * (0.3 + 0.7 * env_lm.clamp(0.0, 1.0)) + 0.5 * a0_m * spring.clamp(-1.0, 1.0)
}

/// `ressort(k(t); 4 Hz, ζ = 0,4)` : la réponse impulsionnelle d'un oscillateur amorti au kick d'âge `age_s`.
#[must_use]
pub fn kick_spring(age_s: f32) -> f32 {
    const HZ: f32 = 4.0;
    const ZETA: f32 = 0.4;
    if !(0.0..10.0).contains(&age_s) {
        return 0.0;
    }
    let w0 = std::f32::consts::TAU * HZ;
    let wd = w0 * (1.0 - ZETA * ZETA).sqrt();
    (-ZETA * w0 * age_s).exp() * (wd * age_s).sin()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn params(phase: f32, accel: Vec3) -> WaveParams {
        WaveParams {
            amplitude: 0.06,
            phase,
            a2: 0.5,
            noise_t: 3.0,
            kappa: (0.5, 1.2),
            length_m: 0.6,
            accel,
        }
    }

    /// Normale par différences finies centrées : `normalize(∂p/∂s_v × ∂p/∂s_u)`.
    fn finite_normal(s_u: f32, s_v: f32, w: &WaveParams) -> Vec3 {
        let h = 1e-3;
        let pu = (displaced(s_u + h, s_v, w) - displaced(s_u - h, s_v, w)) / (2.0 * h);
        let pv = (displaced(s_u, s_v + h, w) - displaced(s_u, s_v - h, w)) / (2.0 * h);
        pv.cross(pu).normalize()
    }

    proptest! {
        /// La normale analytique suit la surface déformée, loin du bord de l'écrêtage (où la dérivée saute).
        #[test]
        fn la_normale_analytique_suit_les_differences_finies(
            s_u in -0.2f32..0.2,
            s_v in 0.02f32..0.58,
            phase in 0.0f32..std::f32::consts::TAU,
            ax in -8.0f32..8.0,
            ay in -8.0f32..8.0,
            az in -8.0f32..8.0,
        ) {
            let w = params(phase, Vec3::new(ax, ay, az));
            let (d, _, _) = normal_offset(s_u, s_v, &w);
            let m = s_v / w.length_m;
            let margin = d + inertia(&w).z * m + PENETRATION * w.amplitude;
            prop_assume!(margin.abs() > 2e-3);
            let a = normal(s_u, s_v, &w);
            let f = finite_normal(s_u, s_v, &w);
            prop_assert!(a.dot(f) > 0.9995, "analytique {a}, différences finies {f}");
        }

        /// Anti-pénétration : le tissu ne rentre jamais dans le corps de plus de `0,2·A`, inertie comprise.
        #[test]
        fn le_tissu_ne_penetre_pas_le_corps(
            s_u in -0.2f32..0.2,
            s_v in 0.0f32..0.6,
            phase in 0.0f32..std::f32::consts::TAU,
            az in -50.0f32..50.0,
        ) {
            let w = params(phase, Vec3::new(0.0, 0.0, az));
            let p = displaced(s_u, s_v, &w);
            prop_assert!(p.z >= -PENETRATION * w.amplitude - 1e-6, "z = {}", p.z);
        }
    }

    #[test]
    fn le_bord_cousu_ne_bouge_pas() {
        let w = params(1.0, Vec3::new(3.0, -2.0, 1.0));
        for s_u in [-0.1, 0.0, 0.1] {
            let p = displaced(s_u, 0.0, &w);
            assert!((p - Vec3::new(s_u, 0.0, 0.0)).length() < 1e-6, "{p}");
        }
    }

    #[test]
    fn le_deplacement_reste_dans_la_portee_de_l_aabb() {
        let a0 = 0.06;
        for k in 0..200 {
            let spring = kick_spring(k as f32 * 0.005);
            let mut w = params(k as f32 * 0.1, Vec3::new(40.0, -40.0, 40.0));
            w.amplitude = amplitude(a0, 1.0, spring);
            for s_v in [0.0, 0.3, 0.6] {
                let p = displaced(0.1, s_v, &w);
                let rest = Vec3::new(0.1, -s_v, 0.0);
                assert!((p - rest).length() <= reach(a0) + 1e-5);
            }
        }
    }

    #[test]
    fn le_ressort_du_kick_s_amortit() {
        assert!(kick_spring(0.0).abs() < 1e-6);
        let first = (1..60).map(|i| kick_spring(i as f32 * 0.002)).fold(0.0f32, f32::max);
        let later = (0..60)
            .map(|i| kick_spring(0.8 + i as f32 * 0.002).abs())
            .fold(0.0f32, f32::max);
        assert!(first > 0.5 && later < 0.05, "{first} {later}");
    }
}

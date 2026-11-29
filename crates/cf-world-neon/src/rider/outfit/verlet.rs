//! La cape Verlet de P2 §4.2, pour le pilote au premier plan seulement : une grille `N × M` de 64 points au plus,
//! dans des tampons de taille fixe (aucune allocation, ni à l'ouverture ni par image).
//!
//! Pas fixe `h = 1/120 s`, au plus 4 pas par image (après une image longue, la cape ralentit, elle n'explose pas) :
//!
//! ```text
//! x' = x + (x − x_préc)·(1 − amort) + a·h²         a = g + traînée(vent − vitesse du point) + F_audio − a_repère
//! 2 itérations : arêtes de structure (raideur 1) puis de flexion à 2 pas (raideur 0,3)
//! collision : capsule du torse, projection vers l'extérieur
//! attache longue portée : un point de la rangée j reste à j·l0 au plus de son point d'épaule
//! ```
//!
//! La simulation vit dans le repère du pilote : le vent relatif et l'accélération du repère (force d'inertie) y
//! entrent comme forces, si bien qu'un recentrage de l'origine flottante ne la touche pas. L'attache longue portée
//! (*long range attachment*) est ajoutée à P2 : deux itérations ne suffisent pas à tenir la longueur sous un vent de
//! 40 m/s, elle garantit qu'aucun point ne passe la longueur de la cape.

use bevy::math::Vec3;

/// Au plus ce nombre de points (P2 §4 : 64).
pub const MAX_POINTS: usize = 64;
/// Au plus ce nombre de colonnes.
pub const MAX_COLUMNS: usize = 10;
/// Pas de simulation (s).
pub const STEP_S: f32 = 1.0 / 120.0;
/// Au plus ce nombre de pas par image.
pub const MAX_STEPS: u32 = 4;
/// Amortissement par pas.
pub const DAMPING: f32 = 0.02;
/// Raideur des arêtes de flexion.
pub const BEND_STIFFNESS: f32 = 0.3;
/// Coefficient de traînée `c_d` (1/s) : le vent tire le point vers sa vitesse.
pub const DRAG: f32 = 1.2;
/// Itérations de contraintes par pas.
pub const ITERATIONS: usize = 2;

/// Une capsule (segment et rayon), repère du pilote.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Capsule {
    /// Haut du segment.
    pub a: Vec3,
    /// Bas du segment.
    pub b: Vec3,
    /// Rayon (m).
    pub radius: f32,
}

impl Capsule {
    /// Sort `p` de la capsule s'il y est.
    fn push_out(&self, p: Vec3) -> Vec3 {
        let ab = self.b - self.a;
        let t = ((p - self.a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
        let c = self.a + ab * t;
        let d = p - c;
        let len = d.length();
        if len >= self.radius {
            return p;
        }
        let dir = if len > 1e-6 { d / len } else { Vec3::NEG_Z };
        c + dir * self.radius
    }
}

/// Les forces de l'image, repère du pilote.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CapeForces {
    /// Gravité (m/s²).
    pub gravity: Vec3,
    /// Vent relatif `u_vent − v_perso` (m/s).
    pub wind: Vec3,
    /// Accélération du repère du pilote (m/s²) : la cape la subit à l'opposé.
    pub frame_accel: Vec3,
    /// Direction de la poussée audio (le dos, vers l'extérieur).
    pub outward: Vec3,
    /// `F_B·env(SB) + F_k·k(t)` (m/s²) : la basse gonfle la cape, le kick la claque.
    pub audio: f32,
    /// Temps du bruit (s, borné).
    pub noise_t: f32,
}

/// La cape.
#[derive(Debug, Clone)]
pub struct Cape {
    columns: usize,
    rows: usize,
    x: [Vec3; MAX_POINTS],
    prev: [Vec3; MAX_POINTS],
    anchors: [Vec3; MAX_COLUMNS],
    dx: f32,
    dy: f32,
    torso: Capsule,
    accumulator: f32,
}

impl Cape {
    /// Une cape de `columns × rows` points attachée de `left` à `right` (rangée d'épaules), longue de `length_m`,
    /// drapée au repos le long de `down`. La grille est bornée à [`MAX_COLUMNS`] colonnes et [`MAX_POINTS`] points.
    #[must_use]
    pub fn new(
        columns: usize,
        rows: usize,
        (left, right): (Vec3, Vec3),
        length_m: f32,
        down: Vec3,
        torso: Capsule,
    ) -> Self {
        let columns = columns.clamp(2, MAX_COLUMNS);
        let rows = rows.clamp(2, MAX_POINTS / columns);
        let mut cape = Self {
            columns,
            rows,
            x: [Vec3::ZERO; MAX_POINTS],
            prev: [Vec3::ZERO; MAX_POINTS],
            anchors: [Vec3::ZERO; MAX_COLUMNS],
            dx: left.distance(right) / (columns - 1) as f32,
            dy: length_m.max(0.05) / (rows - 1) as f32,
            torso,
            accumulator: 0.0,
        };
        let down = down.normalize_or(Vec3::NEG_Y);
        for (i, anchor) in cape.anchors.iter_mut().take(columns).enumerate() {
            *anchor = left.lerp(right, i as f32 / (columns - 1) as f32);
        }
        for j in 0..rows {
            for i in 0..columns {
                let p = cape.anchors[i] + down * (j as f32 * cape.dy);
                cape.x[j * columns + i] = p;
                cape.prev[j * columns + i] = p;
            }
        }
        cape
    }

    /// Colonnes et rangées.
    #[must_use]
    pub const fn size(&self) -> (usize, usize) {
        (self.columns, self.rows)
    }

    /// Les points, rangée par rangée (rangée 0 : les épaules).
    #[must_use]
    pub fn points(&self) -> &[Vec3] {
        &self.x[..self.columns * self.rows]
    }

    /// Longueur de la cape (m), de l'épaule au bas.
    #[must_use]
    pub fn length(&self) -> f32 {
        self.dy * (self.rows - 1) as f32
    }

    /// La plus grande distance d'un point à son point d'épaule (m).
    #[must_use]
    pub fn reach(&self) -> f32 {
        self.points()
            .iter()
            .enumerate()
            .map(|(k, p)| p.distance(self.anchors[k % self.columns]))
            .fold(0.0, f32::max)
    }

    /// Avance de `dt_s` (une image) : des pas fixes, au plus [`MAX_STEPS`]. Rend le nombre de pas faits.
    pub fn advance(&mut self, dt_s: f32, forces: &CapeForces) -> u32 {
        let dt = if dt_s.is_finite() { dt_s.max(0.0) } else { 0.0 };
        // Une demi-marche de marge : quatre pas sont faits malgré l'arrondi des soustractions.
        self.accumulator = (self.accumulator + dt).min(STEP_S * (MAX_STEPS as f32 + 0.5));
        let mut steps = 0;
        while self.accumulator >= STEP_S && steps < MAX_STEPS {
            self.step(forces);
            self.accumulator -= STEP_S;
            steps += 1;
        }
        steps
    }

    fn step(&mut self, f: &CapeForces) {
        let h = STEP_S;
        let base = f.gravity - f.frame_accel;
        let count = self.columns * self.rows;
        for k in self.columns..count {
            let (x, prev) = (self.x[k], self.prev[k]);
            let velocity = (x - prev) / h;
            // Un bruit sans état par point : la basse ne gonfle pas la cape d'un bloc.
            let n = ((k as f32) * 1.7 + f.noise_t * 2.3).sin() * 0.5 + 0.5;
            let accel = base + DRAG * (f.wind - velocity) + f.outward * (f.audio * n);
            let next = x + (x - prev) * (1.0 - DAMPING) + accel * h * h;
            self.prev[k] = x;
            self.x[k] = if next.is_finite() { next } else { x };
        }
        for _ in 0..ITERATIONS {
            self.relax(1, 0, self.dx, 1.0);
            self.relax(0, 1, self.dy, 1.0);
            self.relax(2, 0, 2.0 * self.dx, BEND_STIFFNESS);
            self.relax(0, 2, 2.0 * self.dy, BEND_STIFFNESS);
        }
        for k in self.columns..count {
            self.x[k] = self.torso.push_out(self.x[k]);
        }
        self.tether();
    }

    /// Les arêtes de pas `(di, dj)` ramenées à `rest` ; les points de la rangée d'épaules ne bougent pas (`w = 0`).
    fn relax(&mut self, di: usize, dj: usize, rest: f32, stiffness: f32) {
        let (n, m) = (self.columns, self.rows);
        for j in 0..m.saturating_sub(dj) {
            for i in 0..n.saturating_sub(di) {
                let a = j * n + i;
                let b = (j + dj) * n + i + di;
                let delta = self.x[b] - self.x[a];
                let len = delta.length();
                if len < 1e-6 {
                    continue;
                }
                let corr = delta * ((1.0 - rest / len) * stiffness);
                let (wa, wb) = match (a < n, b < n) {
                    (true, true) => continue,
                    (true, false) => (0.0, 1.0),
                    (false, true) => (1.0, 0.0),
                    (false, false) => (0.5, 0.5),
                };
                self.x[a] += corr * wa;
                self.x[b] -= corr * wb;
            }
        }
    }

    fn tether(&mut self) {
        let n = self.columns;
        for j in 1..self.rows {
            let limit = j as f32 * self.dy;
            for i in 0..n {
                let k = j * n + i;
                let anchor = self.anchors[i];
                let d = self.x[k] - anchor;
                let len = d.length();
                if len > limit {
                    self.x[k] = anchor + d * (limit / len);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cape(columns: usize, rows: usize) -> Cape {
        let torso = Capsule {
            a: Vec3::new(0.0, -0.05, 0.08),
            b: Vec3::new(0.0, -0.5, 0.08),
            radius: 0.14,
        };
        Cape::new(
            columns,
            rows,
            (Vec3::new(-0.2, 0.0, -0.05), Vec3::new(0.2, 0.0, -0.05)),
            0.8,
            Vec3::NEG_Y,
            torso,
        )
    }

    /// 10 minutes à cadence variable (de 240 à 4 images par seconde, avec des à-coups d'une demi-seconde), vent, inertie,
    /// gravité qui tourne (virages, saltos) et poussées audio : la cape reste finie et ne dépasse jamais sa longueur.
    #[test]
    fn la_cape_tient_dix_minutes_a_cadence_variable() {
        for (columns, rows) in [(8, 8), (6, 10)] {
            let mut c = cape(columns, rows);
            let mut t = 0.0f32;
            let mut frames = 0u32;
            while t < 600.0 {
                let r = crate::rng::lowbias32(frames ^ 0x9e37_79b9);
                let dt = if r.is_multiple_of(97) {
                    0.5
                } else {
                    1.0 / 240.0 + (r % 1000) as f32 / 1000.0 * (0.25 - 1.0 / 240.0)
                };
                let spin = t * 0.7;
                let forces = CapeForces {
                    gravity: Vec3::new(9.81 * spin.sin() * 0.3, -9.81 * spin.cos(), 0.0),
                    wind: Vec3::new(3.0 * (t * 0.3).sin(), 0.0, -40.0 * (0.5 + 0.5 * (t * 0.05).sin())),
                    frame_accel: Vec3::new(8.0 * (t * 1.3).sin(), 6.0 * (t * 0.9).cos(), 10.0 * (t * 0.2).sin()),
                    outward: Vec3::NEG_Z,
                    audio: if r.is_multiple_of(5) { 30.0 } else { 4.0 },
                    noise_t: t % 1000.0,
                };
                let steps = c.advance(dt, &forces);
                assert!(steps <= MAX_STEPS);
                assert!(c.points().iter().all(|p| p.is_finite()), "point non fini à {t} s");
                assert!(
                    c.reach() <= c.length() * (1.0 + 1e-4),
                    "{} > {} à {t} s",
                    c.reach(),
                    c.length()
                );
                t += dt;
                frames += 1;
            }
            assert!(frames > 4_000, "{frames}");
        }
    }

    #[test]
    fn au_repos_la_cape_pend_sous_les_epaules() {
        let mut c = cape(8, 8);
        let still = CapeForces {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            ..CapeForces::default()
        };
        for _ in 0..600 {
            c.advance(1.0 / 60.0, &still);
        }
        let bottom = c.points()[c.points().len() - 4];
        assert!(bottom.y < -0.6, "bas de la cape à {bottom}");
        assert!(
            c.points()[..8].iter().all(|p| p.y.abs() < 1e-6),
            "les épaules ont bougé"
        );
    }

    #[test]
    fn le_vent_de_la_course_fait_flotter_la_cape_derriere() {
        let mut c = cape(8, 8);
        let ride = CapeForces {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            wind: Vec3::new(0.0, 0.0, -30.0),
            ..CapeForces::default()
        };
        for _ in 0..600 {
            c.advance(1.0 / 60.0, &ride);
        }
        let bottom = c.points()[c.points().len() - 4];
        assert!(bottom.z < -0.4, "la cape ne flotte pas : {bottom}");
    }

    #[test]
    fn une_image_tres_longue_ne_fait_que_quatre_pas() {
        let mut c = cape(8, 8);
        assert_eq!(c.advance(3.0, &CapeForces::default()), MAX_STEPS);
        assert_eq!(c.advance(f32::NAN, &CapeForces::default()), 0);
    }

    #[test]
    fn la_grille_est_bornee_a_64_points() {
        let c = cape(10, 10);
        let (n, m) = c.size();
        assert!(n * m <= MAX_POINTS, "{n}×{m}");
    }
}

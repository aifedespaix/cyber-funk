//! La ville-spectrogramme (DA §5, idée de rupture n° 2) : l'horizon d'Hyper-Transit n'est plus le spectre instantané
//! mais son histoire. La profondeur de la silhouette est l'axe du temps : 64 temps × 32 bandes logarithmiques, une ligne
//! poussée par temps, la plus récente au premier plan. Au drop, l'histoire se vide puis se réécrit.
//!
//! Taille fixe (un tableau de 2 048 valeurs, 512 `vec4` d'uniforme), aucune allocation. Aucune variation de luminance :
//! seules des hauteurs changent.

/// Temps gardés.
pub const HISTORY: usize = 64;
/// Bandes par temps.
pub const BANDS: usize = 32;
/// `vec4` d'uniforme pour toute l'histoire.
pub const HISTORY_VEC4: usize = HISTORY * BANDS / 4;
/// Relâchement de l'enveloppe d'une bande (s) : elle monte d'un coup, redescend en `τ` (DA §5).
pub const RELEASE_S: f32 = 0.25;

/// L'histoire du spectre.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrogram {
    rows: [[f32; BANDS]; HISTORY],
    /// Ligne la plus récente.
    head: usize,
    /// L'enveloppe du temps en cours.
    current: [f32; BANDS],
    last_beat: Option<i64>,
}

impl Default for Spectrogram {
    fn default() -> Self {
        Self {
            rows: [[0.0; BANDS]; HISTORY],
            head: 0,
            current: [0.0; BANDS],
            last_beat: None,
        }
    }
}

impl Spectrogram {
    /// Avance d'une image : l'enveloppe suit le spectre (montée immédiate, relâchement `τ`), et une ligne est poussée à
    /// chaque nouveau temps.
    pub fn update(&mut self, spectrum: &[f32; BANDS], beat: f64, dt_s: f32) {
        let release = (-dt_s.max(0.0) / RELEASE_S).exp();
        for (env, &x) in self.current.iter_mut().zip(spectrum) {
            let x = if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
            *env = x.max(*env * release);
        }
        let n = beat.floor() as i64;
        if self.last_beat.is_some_and(|last| n > last) {
            self.head = (self.head + 1) % HISTORY;
            self.rows[self.head] = self.current;
        }
        self.last_beat = Some(n);
    }

    /// Le drop : l'histoire se vide (elle se réécrit d'elle-même, un temps après l'autre).
    pub fn clear(&mut self) {
        self.rows = [[0.0; BANDS]; HISTORY];
    }

    /// La valeur de la bande `band` il y a `age` temps (0 : le temps qui vient de finir).
    #[must_use]
    pub fn at(&self, age: usize, band: usize) -> f32 {
        let row = (self.head + HISTORY - age % HISTORY) % HISTORY;
        self.rows[row][band.min(BANDS - 1)]
    }

    /// L'histoire pour l'uniforme : la ligne d'âge `a` occupe les `vec4` `8a..8a + 8` (la plus récente d'abord).
    pub fn write_uniform(&self, out: &mut [[f32; 4]; HISTORY_VEC4]) {
        for age in 0..HISTORY {
            for chunk in 0..BANDS / 4 {
                out[age * BANDS / 4 + chunk] = std::array::from_fn(|k| self.at(age, chunk * 4 + k));
            }
        }
    }
}

/// La hauteur d'une tour de la ville-spectrogramme : `H = H0·(0,3 + S)` (DA §5).
#[must_use]
pub fn tower_height(h0: f32, s: f32) -> f32 {
    h0 * (0.3 + s.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_ligne_par_temps_la_plus_recente_d_abord() {
        let mut spec = Spectrogram::default();
        let mut beat = 0.0;
        for k in 0..10 {
            let mut s = [0.0; BANDS];
            s[k] = 1.0;
            for _ in 0..30 {
                spec.update(&s, beat, 1.0 / 60.0);
                beat += 1.0 / 30.0;
            }
        }
        // Le dernier temps fini portait la bande 9 ; celui d'avant la 8 (plus un reste du relâchement de la 7).
        assert!(spec.at(0, 9) > 0.9, "{}", spec.at(0, 9));
        assert!(spec.at(1, 8) > 0.9);
        assert!(spec.at(1, 9) < 0.01);
        let mut out = [[0.0; 4]; HISTORY_VEC4];
        spec.write_uniform(&mut out);
        assert!(
            (out[2][1] - spec.at(0, 9)).abs() < 1e-6,
            "bande 9 = vec4 2, composante 1"
        );
        spec.clear();
        assert!((0..HISTORY).all(|a| (0..BANDS).all(|b| spec.at(a, b) == 0.0)));
    }

    #[test]
    fn relachement_en_un_quart_de_seconde() {
        let mut spec = Spectrogram::default();
        let mut s = [1.0; BANDS];
        spec.update(&s, 0.0, 1.0 / 60.0);
        s = [0.0; BANDS];
        for _ in 0..15 {
            spec.update(&s, 0.1, 1.0 / 60.0);
        }
        let env = spec.current[0];
        assert!((env - (-1.0_f32).exp()).abs() < 0.01, "{env}");
        assert!((tower_height(100.0, 0.5) - 80.0).abs() < 1e-4);
    }
}

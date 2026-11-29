//! La vitesse verrouillée au tempo (P1 §1.1) : les anneaux de lumière passent sur le temps.
//!
//! `v* = n_r·L·BPM/60·(1 + a_E·E_s)`, lissée `v̇ = (v* − v)/τ_v`, intégrée `s = ∫v dt` (jamais `t·v` : un changement de
//! BPM ferait sauter `s`), puis rattrapée sur la grille `v += k_p·wrap(L·n_r·N − s)`.
//!
//! Écart : la voiture garde son allure (`pilot::pace`, que les cascades et les événements lisent). Ce sont les anneaux
//! **de lumière** peints sur le tube qui défilent à `v*` autour d'elle : le shader les décale de `s − s_voiture`. Le
//! résultat à l'écran est celui de P1 (un anneau par demi-temps qui passe la caméra), sans toucher au pilote.

/// Réglages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedTuning {
    /// Anneaux par temps `n_r`.
    pub rings_per_beat: f64,
    /// Écart des anneaux `L` (m).
    pub spacing_m: f64,
    /// Gain d'énergie `a_E`.
    pub energy_gain: f64,
    /// Constante de lissage `τ_v` (s).
    pub tau_s: f64,
    /// Gain du rattrapage de phase `k_p` (1/s).
    pub phase_gain: f64,
}

impl Default for SpeedTuning {
    fn default() -> Self {
        Self {
            rings_per_beat: 2.0,
            spacing_m: f64::from(super::layout::RING_SPACING_M),
            // L'énergie ne doit pas désaccorder les anneaux de la grille : elle se lit dans `v*` mais le rattrapage la
            // ramène sur le temps (le gain reste petit).
            energy_gain: 0.0,
            tau_s: 1.5,
            phase_gain: 0.8,
        }
    }
}

/// L'intégrateur. Taille fixe.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TempoSpeed {
    /// Vitesse lissée (m/s).
    pub v: f64,
    /// Distance intégrée (m).
    pub s: f64,
}

/// `wrap` : la différence ramenée à une demi-période `[−p/2, p/2)`.
fn wrap(x: f64, period: f64) -> f64 {
    (x + period / 2.0).rem_euclid(period) - period / 2.0
}

impl TempoSpeed {
    /// Avance de `dt` s. `beat` : temps musical continu ; `mul` : multiplicateur des anneaux (EV2 : ×2).
    pub fn update(&mut self, tuning: &SpeedTuning, dt: f64, bpm: f64, beat: f64, energy: f64, mul: f64) -> f64 {
        if !(dt > 0.0 && bpm.is_finite() && bpm > 1.0) {
            return self.s;
        }
        let n_r = tuning.rings_per_beat * mul.max(0.0);
        let target = n_r * tuning.spacing_m * bpm / 60.0 * (1.0 + tuning.energy_gain * energy);
        self.v += (target - self.v) * (1.0 - (-dt / tuning.tau_s).exp());
        // La grille : un anneau au début de chaque `1/n_r` temps. Le rattrapage ne vise que la phase d'un anneau.
        // `beat` est celui de la fin de l'image : l'écart se mesure à la position qu'on atteindrait sans rattrapage.
        let error = wrap(tuning.spacing_m * n_r * beat - (self.s + self.v * dt), tuning.spacing_m);
        // Jamais de recul : au démarrage (v ≈ 0) le rattrapage attend plutôt que de rembobiner.
        self.s += (self.v + tuning.phase_gain * error).max(0.0) * dt;
        self.s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulate(bpm_at: impl Fn(f64) -> f64, seconds: f64) -> Vec<(f64, f64, TempoSpeed)> {
        let tuning = SpeedTuning::default();
        let mut speed = TempoSpeed::default();
        let (dt, mut beat) = (1.0 / 60.0, 0.0);
        let mut out = Vec::new();
        for i in 0..(seconds / dt) as usize {
            let t = i as f64 * dt;
            beat += bpm_at(t) / 60.0 * dt;
            speed.update(&tuning, dt, bpm_at(t), beat, 0.5, 1.0);
            out.push((t, beat, speed));
        }
        out
    }

    #[test]
    fn a_128_bpm_deux_anneaux_par_temps_passent_sur_le_temps() {
        let out = simulate(|_| 128.0, 30.0);
        let (_, beat, last) = out.last().copied().expect("vide");
        // v* = 2 × 13 × 128/60 = 55,47 m/s.
        assert!((last.v - 2.0 * 13.0 * 128.0 / 60.0).abs() < 0.1, "{}", last.v);
        // En régime établi, la phase des anneaux colle à la grille.
        let phase = wrap(13.0 * 2.0 * beat - last.s, 13.0).abs();
        assert!(phase < 0.5, "décalage de {phase} m");
    }

    #[test]
    fn un_changement_de_bpm_ne_fait_pas_sauter_la_distance() {
        let out = simulate(|t| if t < 10.0 { 128.0 } else { 174.0 }, 25.0);
        let max_step = out.windows(2).map(|w| w[1].2.s - w[0].2.s).fold(0.0, f64::max);
        // Au plus la vitesse finale plus le rattrapage, sur une image.
        assert!(
            max_step < (2.0 * 13.0 * 174.0 / 60.0 + 0.8 * 6.5) / 60.0 + 1e-6,
            "{max_step}"
        );
        assert!(
            out.windows(2).all(|w| w[1].2.s >= w[0].2.s),
            "la distance ne recule jamais"
        );
    }
}

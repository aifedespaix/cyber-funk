//! Les signaux de l'image des tenues, communs à tous les pilotes, **déjà bornés** (règle 7) : ce que les shaders des
//! coutures et des tissus lisent.
//!
//! - Le kick et les transitoires (`z(F_TR) > 2`) passent par un [`CarFlash`] (les deux limiteurs de la voiture, même
//!   politique que le post-process : rien sans spectacle, rien en respiration, 3 départs par seconde au plus).
//! - Les enveloppes `env(LM)`, `env(HM)`, `env(SB)`, l'énergie lente `E_s` et les 32 bandes du spectre suivent leur
//!   cible par une pente bornée ([`Slew`]) : aucune ne monte plus vite que `MIN_FADE`.
//! - Le chenillard passe au plus 3 fois par seconde en un point (`seam::chase_phase`) et se pondère par la confiance
//!   dans la grille (c'est un mouvement, `FilteredSignals::movement`).

use cf_analysis::SPECTRUM_BANDS;

use super::seam::chase_phase;
use super::wave::kick_spring;
use crate::car::safety::{CarFlash, Slew};

/// Seuil du score z des transitoires (P2 §4, style 2).
pub const TRANSIENT_Z: f32 = 2.0;
/// Constante de temps de l'énergie lente `E_s` (s).
const SLOW_ENERGY_S: f32 = 4.0;

/// Ce que l'analyse donne à l'image.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OutfitInput<'a> {
    /// Pas de l'image (s) et horloge (s).
    pub dt_s: f32,
    /// Horloge (s).
    pub now: f64,
    /// `(flashes, respiration)` du spectacle, `None` sans spectacle.
    pub policy: Option<(bool, bool)>,
    /// Pouls du kick (0..1).
    pub pulse: f32,
    /// Âges des quatre derniers kicks.
    pub kick_ages: [f32; 4],
    /// Score z des transitoires.
    pub z_transient: f32,
    /// Sous-basses, bas-médiums, hauts-médiums (0..1) et volume.
    pub bands: [f32; 3],
    /// Volume global.
    pub loud: f32,
    /// Spectre de l'image.
    pub spectrum: Option<&'a [f32; SPECTRUM_BANDS]>,
    /// Phases de temps et de mesure vues à l'écran, temps musical, tempo, confiance dans la grille.
    pub beat_phase: f32,
    /// Phase de mesure.
    pub bar_phase: f32,
    /// Temps musical (temps), continu.
    pub beat: f64,
    /// Tempo.
    pub bpm: f32,
    /// Confiance dans la grille, 0..1.
    pub grid_trust: f32,
}

/// L'état des signaux des tenues : limiteurs et pentes, de taille fixe.
#[derive(Debug, Clone)]
pub struct OutfitSignals {
    flash: CarFlash,
    env: [Slew; 3],
    slow_raw: f32,
    slow: Slew,
    spectrum: [Slew; SPECTRUM_BANDS],
    out: OutfitDrive,
}

impl Default for OutfitSignals {
    fn default() -> Self {
        Self {
            flash: CarFlash::default(),
            env: [Slew::default(); 3],
            slow_raw: 0.0,
            slow: Slew::default(),
            spectrum: [Slew::default(); SPECTRUM_BANDS],
            out: OutfitDrive::default(),
        }
    }
}

/// Les signaux bornés de l'image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutfitDrive {
    /// Niveau du limiteur du kick, 0..1.
    pub kick_gain: f32,
    /// Niveau du limiteur des transitoires, 0..1.
    pub transient_gain: f32,
    /// Âges des kicks (l'onde le long des coutures).
    pub kick_ages: [f32; 4],
    /// `env(SB)`, `env(LM)`, `env(HM)`, lissées.
    pub env: [f32; 3],
    /// `E_s`, lissée.
    pub slow_energy: f32,
    /// Spectre lissé.
    pub spectrum: [f32; SPECTRUM_BANDS],
    /// Phase du chenillard (tours) et sa part (confiance dans la grille).
    pub chase: (f32, f32),
    /// Phase de mesure.
    pub bar_phase: f32,
    /// Temps musical (temps), pour la phase des tissus.
    pub beat: f64,
    /// Réponse du ressort au dernier kick, −1..1 (géométrie seulement, pas de lumière).
    pub spring: f32,
}

impl Default for OutfitDrive {
    fn default() -> Self {
        Self {
            kick_gain: 0.0,
            transient_gain: 0.0,
            kick_ages: [60.0; 4],
            env: [0.0; 3],
            slow_energy: 0.0,
            spectrum: [0.0; SPECTRUM_BANDS],
            chase: (0.0, 0.0),
            bar_phase: 0.0,
            beat: 0.0,
            spring: 0.0,
        }
    }
}

impl OutfitSignals {
    /// Relie le pouls de la tenue au budget de flashs unique de l'écran (mêmes limiteurs que la voiture).
    pub fn link(&mut self, gate: &std::sync::Arc<cf_show::limiter::FlashGate>) {
        self.flash.link(gate);
    }

    /// Avance d'une image.
    pub fn update(&mut self, input: &OutfitInput<'_>) -> &OutfitDrive {
        let dt = if input.dt_s.is_finite() {
            input.dt_s.max(0.0)
        } else {
            0.0
        };
        let transient = input.z_transient > TRANSIENT_Z;
        self.flash.update(dt, input.now, input.policy, input.pulse, transient);
        let breathing = input.policy.is_none_or(|(_, b)| b);
        let mut env = [0.0; 3];
        for (k, slew) in self.env.iter_mut().enumerate() {
            env[k] = slew.toward(input.bands[k].clamp(0.0, 1.0), dt, 1.0);
        }
        self.slow_raw += (input.loud.clamp(0.0, 1.0) - self.slow_raw) * (1.0 - (-dt / SLOW_ENERGY_S).exp());
        let slow_energy = self.slow.toward(self.slow_raw, dt, 1.0);
        let mut spectrum = [0.0; SPECTRUM_BANDS];
        for (k, slew) in self.spectrum.iter_mut().enumerate() {
            // En respiration, le spectre retombe à plat (comme celui du bloc de scène).
            let goal = if breathing {
                0.0
            } else {
                input.spectrum.map_or(0.0, |s| s[k].clamp(0.0, 1.0))
            };
            spectrum[k] = slew.toward(goal, dt, 1.0);
        }
        let (phase, _) = chase_phase(input.beat_phase, input.bar_phase, 1.0, input.bpm);
        self.out = OutfitDrive {
            kick_gain: self.flash.kick(),
            transient_gain: self.flash.blink(),
            kick_ages: input.kick_ages,
            env,
            slow_energy,
            spectrum,
            chase: (phase, input.grid_trust.clamp(0.0, 1.0)),
            bar_phase: input.bar_phase,
            beat: input.beat,
            spring: kick_spring(input.kick_ages[0]),
        };
        &self.out
    }

    /// Les signaux de la dernière image.
    #[must_use]
    pub const fn drive(&self) -> &OutfitDrive {
        &self.out
    }
}

#[cfg(test)]
mod tests {
    use cf_show::limiter::MIN_FADE;

    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn input(i: usize, policy: Option<(bool, bool)>, spectrum: &[f32; SPECTRUM_BANDS]) -> OutfitInput<'_> {
        let t = i as f32 * DT;
        let since = t % 0.25;
        OutfitInput {
            dt_s: DT,
            now: f64::from(t),
            policy,
            pulse: (-since / 0.11).exp(),
            kick_ages: [since, since + 0.25, since + 0.5, since + 0.75],
            z_transient: if i.is_multiple_of(7) { 3.0 } else { 0.0 },
            bands: [if i.is_multiple_of(2) { 1.0 } else { 0.0 }; 3],
            loud: 0.8,
            spectrum: Some(spectrum),
            beat_phase: (t / 0.25).fract(),
            bar_phase: (t / 1.0).fract(),
            beat: f64::from(t / 0.25),
            bpm: 240.0,
            grid_trust: 1.0,
        }
    }

    /// Règle 7 : un kick à 240 BPM (4 par seconde) et des transitoires à 8,6 par seconde ne donnent jamais plus de
    /// 3 départs par seconde ; sans spectacle, rien.
    #[test]
    fn les_coutures_ne_flashent_que_par_le_limiteur() {
        let spectrum = [1.0; SPECTRUM_BANDS];
        let mut s = OutfitSignals::default();
        let (mut rises, mut was) = (0, false);
        for i in 0..600 {
            let d = s.update(&input(i, Some((true, false)), &spectrum));
            let up = d.kick_gain > 0.5;
            if up && !was {
                rises += 1;
            }
            was = up;
        }
        assert!((1..=30).contains(&rises), "{rises} départs en 10 s");
        let mut off = OutfitSignals::default();
        for i in 0..600 {
            let d = off.update(&input(i, None, &spectrum));
            assert!(d.kick_gain.abs() < 1e-6 && d.transient_gain.abs() < 1e-6);
        }
    }

    /// Les enveloppes et le spectre, même s'ils sautent de 0 à 1 à chaque image, ne montent jamais plus vite que
    /// `MIN_FADE` pour la pleine échelle.
    #[test]
    fn les_enveloppes_suivent_une_pente_bornee() {
        let spectrum = [1.0; SPECTRUM_BANDS];
        let mut s = OutfitSignals::default();
        let mut last = OutfitDrive::default();
        for i in 0..300 {
            let d = *s.update(&input(i, Some((true, false)), &spectrum));
            let max_step = DT / MIN_FADE + 1e-4;
            for k in 0..3 {
                assert!((d.env[k] - last.env[k]).abs() <= max_step);
            }
            assert!((d.spectrum[5] - last.spectrum[5]).abs() <= max_step);
            last = d;
        }
    }
}

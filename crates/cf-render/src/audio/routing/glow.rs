//! L'accent **lumineux** du kick : ce que lit tout ce qui change de luminance sur le kick (route, ciel, façades,
//! enseignes, trafic, voiture, bloom…), à la place de l'impulsion brute [`KickWave::pulse`](super::KickWave::pulse).
//!
//! # Pourquoi une enveloppe à part
//!
//! L'impulsion brute saute de 0 à 1 en une image et retombe en 0,11 s : parfaite pour un mouvement (secousse, échelle),
//! c'est un **flash** dès qu'elle module une lumière. À 128 BPM, un kick toutes les 0,47 s, chaque kick fait une montée
//! et une descente : si la luminance moyenne d'une zone de l'écran (≥ 2,1 %, trois cases de la grille de mesure)
//! varie de 10 % ou plus, c'est 2,1 flashs/s au sens de WCAG 2.3.1, et le verrou final plafonne l'image en continu.
//!
//! # La règle
//!
//! La luminance ne bat sur le kick que par cette enveloppe, bornée :
//!
//! - **en amplitude** : au plus [`GLOW_PEAK`] (≈ 0,3 au sommet réel, voir les tests), au lieu de 1 ; les shaders
//!   gardent leurs gains (`1 + a·pouls`), c'est le pouls qui est plus doux ;
//! - **en pente** : la montée prend au moins [`GLOW_RISE_S`] (le `MIN_FADE` du limiteur), la descente suit une
//!   exponentielle de constante [`GLOW_RELEASE_S`] ; ni front d'une image, ni chute d'une image.
//!
//! Le flash franc d'un kick reste possible, mais seulement par un effet relié au budget de flashs
//! (`FlashLimiter::link`) : enseignes, faisceaux, façades, flash du show. Il est alors compté, espacé et refusé au besoin.

/// Sommet de l'enveloppe lumineuse (0..1) : la part de l'impulsion brute que la lumière a le droit de suivre.
///
/// Calé en répétition sous le verrou final (étape 6 de la feuille de route « prêt pour le live ») : à 1 (l'ancien
/// pouls), le contenu battait à 2–3 flashs/s mesurés ; voir `docs/PANNES.md`.
pub const GLOW_PEAK: f32 = 0.35;
/// Durée minimale (s) d'une montée de 0 au sommet : le `MIN_FADE` du limiteur photosensible.
pub const GLOW_RISE_S: f32 = 0.08;
/// Constante de temps (s) de la descente : un peu plus lente que l'impulsion (0,11 s), la lumière « respire ».
pub const GLOW_RELEASE_S: f32 = 0.16;

/// L'enveloppe : suit l'impulsion brute avec une montée de pente bornée et une descente exponentielle. Taille fixe.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct KickGlow {
    /// Niveau normalisé (0..1) avant le sommet [`GLOW_PEAK`].
    level: f32,
}

impl KickGlow {
    /// Une enveloppe au niveau normalisé `level` (0..1) : démos et tests qui posent un kick à un niveau donné.
    #[must_use]
    pub fn at(level: f32) -> Self {
        Self {
            level: if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 },
        }
    }

    /// Avance de `dt` secondes vers l'impulsion brute `pulse` (0..1). Entrées non finies : traitées comme 0.
    pub fn step(&mut self, dt: f32, pulse: f32) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        let target = if pulse.is_finite() { pulse.clamp(0.0, 1.0) } else { 0.0 };
        if target > self.level {
            self.level = (self.level + dt / GLOW_RISE_S).min(target);
        } else {
            self.level += (target - self.level) * (1.0 - (-dt / GLOW_RELEASE_S).exp());
        }
    }

    /// L'accent lumineux, 0 à [`GLOW_PEAK`] × `peak_scale` (`peak_scale` : 1 en show, réglable en calibration).
    #[must_use]
    pub fn value(&self, peak_scale: f32) -> f32 {
        self.level * GLOW_PEAK * peak_scale
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::audio::routing::{KICK_PULSE_TAU_S, KickWave};

    /// Un kick à `bpm` pendant `seconds`, à `fps` images par seconde : les valeurs de l'enveloppe à chaque image.
    fn run(bpm: f32, seconds: f32, fps: f32) -> Vec<f32> {
        let dt = 1.0 / fps;
        let period = 60.0 / bpm;
        let mut wave = KickWave::default();
        let mut glow = KickGlow::default();
        let mut next_kick = 0.0;
        let mut out = Vec::new();
        let mut t = 0.0;
        while t < seconds {
            wave.age(dt);
            if t >= next_kick {
                wave.push();
                next_kick += period;
            }
            glow.step(dt, wave.pulse(KICK_PULSE_TAU_S));
            out.push(glow.value(1.0));
            t += dt;
        }
        out
    }

    #[test]
    fn a_128_bpm_l_enveloppe_monte_sans_front_et_reste_sous_son_sommet() {
        let values = run(128.0, 8.0, 60.0);
        let max = values.iter().copied().fold(0.0, f32::max);
        // Le sommet réel : la montée bornée croise l'impulsion qui retombe déjà (≈ 0,7 du sommet nominal).
        assert!(max <= GLOW_PEAK + 1e-6);
        assert!(max > 0.6 * GLOW_PEAK && max < 0.8 * GLOW_PEAK, "{max}");
        let max_rise = values.windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max);
        assert!(max_rise <= GLOW_PEAK / GLOW_RISE_S / 60.0 + 1e-6, "{max_rise}");
        // L'instantané du sommet et du creux, pour voir une dérive des constantes en revue.
        let min_late = values[240..].iter().copied().fold(1.0, f32::min);
        insta::assert_snapshot!(format!(
            "sommet {max:.3} creux {min_late:.3} montée max/image {max_rise:.4}"
        ));
    }

    proptest! {
        /// Quelles que soient les impulsions et la cadence : jamais au-dessus du sommet, jamais de montée plus raide que
        /// `GLOW_PEAK / GLOW_RISE_S`, jamais de chute plus raide que l'exponentielle de relâchement.
        #[test]
        fn pente_et_amplitude_bornees(
            pulses in proptest::collection::vec(0.0_f32..=1.0, 1..400),
            fps in 24.0_f32..=144.0,
        ) {
            let dt = 1.0 / fps;
            let mut glow = KickGlow::default();
            let mut prev = glow.value(1.0);
            for p in pulses {
                glow.step(dt, p);
                let v = glow.value(1.0);
                prop_assert!((0.0..=GLOW_PEAK + 1e-6).contains(&v));
                prop_assert!(v - prev <= GLOW_PEAK * dt / GLOW_RISE_S + 1e-5);
                prop_assert!(prev - v <= prev * (1.0 - (-dt / GLOW_RELEASE_S).exp()) + 1e-5);
                prev = v;
            }
        }
    }
}

//! L'audio tel que le chef du spectacle le lit, compacté pour l'enregistrement.
//!
//! Le chef ne lit que sept champs d'[`AudioFeatures`] : `live`, `kick`, `count`, `beat`, `bpm`, `section`,
//! `intensity`. Ils sont enregistrés à chaque image ; `intensity` est quantifiée sur 16 bits (pas de 1,5 × 10⁻⁵).
//!
//! Pour que le rejeu soit exact, le show en direct donne au chef **la même valeur quantifiée** que celle enregistrée
//! ([`ShowAudio::apply_to`]) : l'écart avec la valeur brute est sans effet visible, mais le rejeu n'a ainsi rien à
//! deviner. Les autres champs (spectre, sous-bandes…) ne sont pas enregistrés : au rejeu ils valent
//! `AudioFeatures::NEUTRAL`. Si un jour le chef en lit un, le rejeu diverge et le dit (champ, image) : c'est le signal
//! qu'il faut l'ajouter ici.

use cf_analysis::{AudioFeatures, Section};

/// Pas de quantification de l'intensité (0..1 sur 16 bits).
const INTENSITY_STEPS: f32 = 65_535.0;

/// Les champs d'[`AudioFeatures`] que lit le chef du spectacle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShowAudio {
    /// Une source livre du signal.
    pub live: bool,
    /// Kick sur cette image.
    pub kick: bool,
    /// Kicks depuis le démarrage de l'analyse.
    pub count: u32,
    /// Compteur continu de temps.
    pub beat: f64,
    /// Tempo (BPM).
    pub bpm: Option<f32>,
    /// Section courante.
    pub section: Section,
    /// Intensité quantifiée, 0..65 535 (0 → 1).
    pub intensity_q: u16,
}

impl ShowAudio {
    /// Capture (et quantifie) ce que le chef lira. Une intensité hors de 0..1 est bornée, non finie : 0.
    #[must_use]
    pub fn capture(features: &AudioFeatures) -> Self {
        let intensity = if features.intensity.is_finite() {
            features.intensity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            live: features.live,
            kick: features.kick,
            count: features.count,
            beat: features.beat,
            bpm: features.bpm,
            section: features.section,
            intensity_q: (intensity * INTENSITY_STEPS).round() as u16,
        }
    }

    /// L'intensité vue par le chef.
    #[must_use]
    pub fn intensity(&self) -> f32 {
        f32::from(self.intensity_q) / INTENSITY_STEPS
    }

    /// `base` avec les sept champs du chef remplacés par la version enregistrée.
    #[must_use]
    pub fn apply_to(&self, base: &AudioFeatures) -> AudioFeatures {
        AudioFeatures {
            live: self.live,
            kick: self.kick,
            count: self.count,
            beat: self.beat,
            bpm: self.bpm,
            section: self.section,
            intensity: self.intensity(),
            ..*base
        }
    }

    pub(crate) fn section_code(&self) -> u8 {
        match self.section {
            Section::Calm => 0,
            Section::Groove => 1,
            Section::Peak => 2,
        }
    }

    pub(crate) fn section_of(code: u8) -> Option<Section> {
        match code {
            0 => Some(Section::Calm),
            1 => Some(Section::Groove),
            2 => Some(Section::Peak),
            _ => None,
        }
    }
}

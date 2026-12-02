//! Les réglages de la courbe de densité (`DensityTuning`) et les cinq états de `Δ` (`DensityBand`, DA §4.2).

use cf_analysis::Section;
use crate::limiter::{Channel, FlashLimiter, FlashRequest, MAX_SWEEP_PEAK, MIN_FADE};

/// Réglages de la courbe (valeurs de départ de DA §4.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensityTuning {
    /// `table[section]` : calme, groove, sommet.
    pub table: [f32; 3],
    /// Constante de temps de montée (en temps).
    pub rise_beats: f32,
    /// Constante de temps de descente (en temps).
    pub fall_beats: f32,
    /// Constante de temps de montée juste après la frappe (en temps) : un drop ne se fait pas attendre.
    pub strike_rise_beats: f32,
    /// Durée (en temps) pendant laquelle la montée rapide de la frappe s'applique.
    pub strike_beats: f32,
    /// Temps passés haut avant que la fatigue ne commence.
    pub fatigue_after_beats: f32,
    /// Temps de la rampe de fatigue.
    pub fatigue_ramp_beats: f32,
    /// Perte maximale du plafond par fatigue.
    pub fatigue_loss: f32,
    /// Temps sans passage sous [`BREATH_THRESHOLD`] avant une mesure d'épure.
    pub breath_after_beats: f32,
    /// Durée d'une mesure d'épure (en temps).
    pub epure_beats: f32,
    /// Longueur normale du creux d'avant-drop (en temps).
    pub predrop_beats: f32,
    /// Longueur maximale du creux quand le climax manque de contraste (une mesure).
    pub predrop_max_beats: f32,
    /// Contraste minimal climax / moyenne des 8 mesures précédentes.
    pub contrast: f32,
    /// Plafond de `Δ` en mode respiration.
    pub breathing_cap: f32,
}

impl Default for DensityTuning {
    fn default() -> Self {
        Self {
            table: [0.35, 0.65, 1.0],
            rise_beats: 2.0,
            fall_beats: 8.0,
            strike_rise_beats: 0.25,
            strike_beats: 2.0,
            fatigue_after_beats: 32.0,
            fatigue_ramp_beats: 32.0,
            fatigue_loss: 0.3,
            breath_after_beats: 64.0,
            epure_beats: 4.0,
            predrop_beats: 1.0,
            predrop_max_beats: 4.0,
            contrast: 2.0,
            breathing_cap: 0.5,
        }
    }
}

/// Les cinq états de `Δ` (tableau de DA §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DensityBand {
    /// 0–0,15.
    Apnea,
    /// 0,15–0,35.
    Calm,
    /// 0,35–0,6.
    #[default]
    Groove,
    /// 0,6–0,8.
    Rise,
    /// 0,8–1.
    Climax,
}

impl DensityBand {
    /// Bornes hautes des quatre premiers états.
    const EDGES: [f32; 4] = [0.15, 0.35, 0.6, 0.8];
    /// Marge d'hystérésis : un état n'est quitté qu'au-delà de la frontière de cette marge.
    const MARGIN: f32 = 0.02;

    const ALL: [Self; 5] = [Self::Apnea, Self::Calm, Self::Groove, Self::Rise, Self::Climax];

    /// Rang 0..4.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// État de `delta`, avec hystérésis par rapport à l'état précédent.
    #[must_use]
    pub fn of(delta: f32, previous: Self) -> Self {
        let i = previous.index();
        let low = if i == 0 {
            f32::NEG_INFINITY
        } else {
            Self::EDGES[i - 1] - Self::MARGIN
        };
        let high = if i == 4 {
            f32::INFINITY
        } else {
            Self::EDGES[i] + Self::MARGIN
        };
        if (low..high).contains(&delta) {
            return previous;
        }
        let rank = Self::EDGES.iter().filter(|&&edge| delta >= edge).count();
        Self::ALL[rank]
    }

    /// Part des fenêtres allumées de DA §4.2 (5, 20, 35, 45, 60 %), pour les tests et le panneau opérateur.
    #[must_use]
    pub const fn lit_fraction(self) -> f32 {
        [0.05, 0.20, 0.35, 0.45, 0.60][self.index()]
    }
}

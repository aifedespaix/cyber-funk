//! Ce que le rendu renvoie au runtime : la cadence des images et l'état du verrou final.
//!
//! Le runtime (voyant de santé, battement de cœur du journal) ne dépend pas du rendu. Le rendu, lui, publie ces deux
//! ressources : [`FrameFeedback`] (diagnostics, une fois par image en `CfSet::Present`) et [`LockFeedback`] (verrou
//! final, à chaque image mesurée). Absentes sans rendu (rejeu logique, tests) : le runtime les lit en `Option`.

use bevy::prelude::*;

/// Coût d'une passe du graphe de rendu, en ms. `None` : non mesuré (pas de requêtes de timestamp, passe absente).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PassCost {
    /// Temps CPU d'enregistrement des commandes, en ms.
    pub cpu_ms: Option<f64>,
    /// Temps GPU, en ms.
    pub gpu_ms: Option<f64>,
}

/// La cadence des images vue par le rendu. Écrite par le seul système des diagnostics (`cf_render::diagnostics`).
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameFeedback {
    /// Images retenues dans la fenêtre glissante ; 0 = pas encore de mesure.
    pub frame_samples: usize,
    /// Images/s, déduites de la moyenne de la fenêtre.
    pub fps: f32,
    /// 99ᵉ centile des temps d'image, en ms.
    pub frame_p99_ms: f32,
    /// Somme des temps GPU des passes de premier niveau, en ms.
    pub gpu_total_ms: Option<f64>,
    /// Coût des passes du verrou final : plafonnement, mesure de l'entrée, mesure de la sortie.
    pub lock_passes: LockPassCosts,
}

/// Coût des trois passes du verrou final (battement de cœur du journal).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LockPassCosts {
    /// Passe `cf_flash_ceiling`.
    pub ceiling: Option<PassCost>,
    /// Passe `cf_flash_measure_in`.
    pub measure_in: Option<PassCost>,
    /// Passe `cf_flash_measure`.
    pub measure: Option<PassCost>,
}

/// Ce que l'opérateur voit du verrou final (voyant « image mesurée »).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeasuredStatus {
    /// Des mesures arrivent (faux sans carte graphique, ou avant la première lecture).
    pub measuring: bool,
    /// Flashs mesurés sur la dernière seconde glissante.
    pub flashes: u8,
    /// Part de l'écran qui a flashé (0..1).
    pub share: f32,
    /// Niveau du plafond, 0 (libre) → 1.
    pub level: f32,
    /// Mesure en retard (plafond engagé par prudence).
    pub blind: bool,
    /// Retard de la dernière mesure, en images.
    pub lag_frames: u64,
}

/// L'état du verrou final, recopié par le rendu à chaque image (seul écrivain : le système du verrou). Présente dès que
/// le post-process est branché.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Deref)]
pub struct LockFeedback(pub MeasuredStatus);

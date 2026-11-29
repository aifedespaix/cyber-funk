//! Ce qu'Hyper-Transit lit de l'analyse **hors rythme** : niveaux de bandes, volume, brillance, scores z des flux et
//! tempo. Le rythme (temps, phases, kicks) passe par `FilteredSignals`, comme le veut le contrat rythmique
//! (`docs/rythme.md`) : ce fichier est le seul du quartier à nommer l'analyse.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cf_render::AudioFeatures;

/// Les niveaux de l'image.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Levels {
    /// Tempo, s'il est établi.
    pub bpm: Option<f32>,
    /// Basses, médiums, aigus, 0..1.
    pub bass: f32,
    /// Médiums.
    pub mid: f32,
    /// Aigus.
    pub high: f32,
    /// Volume global, 0..1.
    pub loud: f32,
    /// Brillance (centroïde), 0..1.
    pub brightness: f32,
    /// `z(F_B)` : score z du flux du punch.
    pub z_pb: f32,
    /// `z(F_H)` : score z du flux des transitoires.
    pub z_tr: f32,
}

/// L'analyse, si elle tourne.
#[allow(missing_debug_implementations)] // Paramètre système : un accès à une ressource, rien à afficher.
#[derive(SystemParam)]
pub struct Analysis<'w> {
    features: Option<Res<'w, AudioFeatures>>,
}

impl Analysis<'_> {
    /// Les niveaux de l'image (au repos sans analyse).
    #[must_use]
    pub fn levels(&self) -> Levels {
        self.features.as_deref().map_or_else(Levels::default, |f| Levels {
            bpm: f.0.bpm,
            bass: f.0.bass,
            mid: f.0.mid,
            high: f.0.high,
            loud: f.0.loud,
            brightness: f.0.brightness,
            z_pb: f.0.z_pb,
            z_tr: f.0.z_tr,
        })
    }
}

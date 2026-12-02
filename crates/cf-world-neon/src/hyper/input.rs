//! Ce qu'Hyper-Transit lit de l'analyse **hors rythme** : niveaux de bandes, volume, brillance, scores z des flux et
//! tempo. Le rythme (temps, phases, kicks) passe par `FilteredSignals`, comme le veut le contrat rythmique
//! (`docs/rythme.md`) : ce fichier est le seul du quartier à nommer l'analyse.

use bevy::ecs::system::SystemParam;
use cf_runtime::WorldAudio;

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
    features: WorldAudio<'w>,
}

impl Analysis<'_> {
    /// Les niveaux de l'image (au repos sans analyse).
    #[must_use]
    pub fn levels(&self) -> Levels {
        self.features.energy().map_or_else(Levels::default, |f| Levels {
            bpm: f.bpm,
            bass: f.bass,
            mid: f.mid,
            high: f.high,
            loud: f.loud,
            brightness: f.brightness,
            z_pb: f.z_pb,
            z_tr: f.z_tr,
        })
    }
}

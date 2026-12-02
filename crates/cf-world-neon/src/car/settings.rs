//! Les réglages et les ordres de la voiture : ce que le pilote décide (`CarControls`), les réglages de l'opérateur
//! (`CarSettings`), la qualité du modèle et le choix de la voiture (`CarVariant`).

use bevy::asset::{Assets, Handle};
use bevy::color::{LinearRgba, Mix};
use bevy::light::{PointLight, SpotLight};
use bevy::math::{DVec3, Quat, Vec3, Vec4};
use bevy::pbr::StandardMaterial;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use cf_render::warmup::StepId;
use cf_render::{AbsolutePosition, LoadTracker, SceneColor, ScenePalette};
use cf_runtime::CurrentShowFx;
use cf_runtime::audio::FilteredSignals;
use super::effects;
use super::glb::CarModelError;
use super::glow::{
    CarPalette, HEADLIGHT_LEVEL, HIGH_BEAMS_LEVEL, HIGH_BEAMS_RATIO, LightInputs, LightLevels, NEON_INTENSITY, Tinted,
};
use super::materials::{CarLightMaterial, CarPaintMaterial};
use super::model::{CarModelAsset, NEON_GRAD_COUNT, Side};
use super::motion::{MotionInput, MotionPose};
use super::paint::paint_scales;
use super::rig::{Car, CarRig, CarState, Emissive, Look};
use super::spawn::{CarAssets, spawn_car};
use super::switch::{ActiveCar, CarModels};
use crate::RoadLook;
use crate::chase::Runner;


/// Vitesse de croisière de la voiture, m/s : la référence de `speed_ratio` (la vitesse du point suivi provisoire).
pub const CRUISE_SPEED_MPS: f32 = crate::chase::CRUISE_SPEED_MPS as f32;

/// Ce que le pilote (J5-06) décide et que la voiture ne peut pas déduire de son mouvement. La vitesse, la vitesse
/// latérale et l'accélération, elles, sont mesurées sur sa position absolue.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct CarControls {
    /// Angle du volant, −1 (gauche) à 1 (droite) : braque les roues et commande le clignotant.
    pub steer: f32,
    /// Freinage ou levé de pied, 0 à 1 : feux stop, fumée, reflets rouges dans la chaussée.
    pub brake: f32,
    /// Couleur du faisceau que la voiture traverse (`beams.sample`) : la lumière migre vers elle en 0,5 s. `None` :
    /// le violet de la palette.
    pub lit: Option<LinearRgba>,
    /// Part des phares allumée, 0 à 1 (`setLightLevel` de Sillage) : la pré-intro les allume avant le départ. 1 : normal.
    pub light_scale: f32,
    /// Présence de la voiture, 0 (absente, invisible) à 1 (pleinement là) : taille, couleurs puis lumières (voir
    /// `sync.rs`). La mise en scène la fait toujours changer hors champ ou au loin. 1 : normal.
    pub presence: f32,
    /// Mode calme (« réduire les animations »).
    pub calm: bool,
    /// Progression du déploiement du mode volant, 0 (au sol) à 1 (en vol) : bascule les roues et allume leurs répulseurs
    /// (voir `hover.rs`). Écrite par le pilote (`hover_amount`).
    pub hover: f32,
    /// Rebond de la caisse sur ses répulseurs, m (le pilote le calcule au décollage).
    pub bounce_m: f32,
    /// Chaussée mouillée, 0 à 1 : la peinture se lisse et reflète plus fort le liseré néon (mode pluie).
    pub wet: f32,
}

impl Default for CarControls {
    fn default() -> Self {
        Self {
            steer: 0.0,
            brake: 0.0,
            lit: None,
            light_scale: 1.0,
            presence: 1.0,
            calm: false,
            hover: 0.0,
            bounce_m: 0.0,
            wet: 0.0,
        }
    }
}

/// Réglages que la qualité adaptative (J4-0x) peut baisser sans toucher au reste.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct CarSettings {
    /// Densité de la fumée, 0 à 1 (`density` de `Tires.update` : 0,4 au plus bas de la qualité, 0,25 à l'arrêt).
    pub smoke_density: f32,
}

impl Default for CarSettings {
    fn default() -> Self {
        Self { smoke_density: 1.0 }
    }
}

/// Version du modèle à charger (`pickQuality` de Sillage : la légère pour les machines modestes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelQuality {
    /// `car-*-high.glb` : textures 2k.
    High,
    /// `car-*-low.glb` : textures 1k.
    Low,
    /// La légère sur quatre cœurs ou moins (comme Sillage : « peu de mémoire ou de cœurs »), la haute sinon.
    #[default]
    Auto,
}

impl ModelQuality {
    /// La version légère est-elle celle à charger ?
    #[must_use]
    pub fn is_low(self) -> bool {
        match self {
            Self::High => false,
            Self::Low => true,
            Self::Auto => std::thread::available_parallelism().is_ok_and(|n| n.get() <= 4),
        }
    }
}

/// Laquelle des deux voitures est à l'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CarVariant {
    /// La « dirty car » (volant à gauche), la voiture actuelle.
    #[default]
    Dirty,
    /// La `CyberCar` d'origine de Sillage.
    Cyber,
}

impl CarVariant {
    /// Les deux voitures, dans l'ordre où l'opérateur les voit.
    pub const ALL: [Self; 2] = [Self::Dirty, Self::Cyber];

    /// Chemin du modèle, relatif au dossier `assets/`.
    #[must_use]
    pub fn path(self, quality: ModelQuality) -> &'static str {
        match (self, quality.is_low()) {
            (Self::Dirty, false) => "models/car/car-dirty-high.glb",
            (Self::Dirty, true) => "models/car/car-dirty-low.glb",
            (Self::Cyber, false) => "models/car/car-cyber-high.glb",
            (Self::Cyber, true) => "models/car/car-cyber-low.glb",
        }
    }

    /// Identifiant stable (celui des réglages sauvegardés et de [`CarSelection`](cf_runtime::CarSelection)).
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Dirty => "dirty",
            Self::Cyber => "cyber",
        }
    }

    /// La voiture qu'un identifiant désigne.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|variant| variant.key() == key)
    }

    /// Nom affiché à l'opérateur.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Dirty => "Dirty car",
            Self::Cyber => "CyberCar",
        }
    }
}

impl From<cf_show::persist::CarChoice> for CarVariant {
    fn from(choice: cf_show::persist::CarChoice) -> Self {
        match choice {
            cf_show::persist::CarChoice::Dirty => Self::Dirty,
            cf_show::persist::CarChoice::Cyber => Self::Cyber,
        }
    }
}

impl From<CarVariant> for cf_show::persist::CarChoice {
    fn from(variant: CarVariant) -> Self {
        match variant {
            CarVariant::Dirty => Self::Dirty,
            CarVariant::Cyber => Self::Cyber,
        }
    }
}

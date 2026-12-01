//! Qui demande un flash au budget unique ([`super::budget`]), et à quel rang.

/// Rang d'une demande de flash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlashPriority {
    /// Le monde : voiture, trafic, enseignes, météo, astres…
    Ambient = 0,
    /// Le look ou une macro (post-process, routage), et la coupe caméra sombre ↔ clair.
    Look = 1,
    /// Le drop qui frappe.
    Drop = 2,
}

impl FlashPriority {
    pub(super) const COUNT: usize = 3;
    pub(super) const ALL: [Self; Self::COUNT] = [Self::Ambient, Self::Look, Self::Drop];
}

/// Qui demande un flash : une entrée par famille d'effets (plusieurs limiteurs peuvent partager une source).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // Noms explicites ; le détail de chaque source est dans `name`.
pub enum FlashSource {
    PostFx = 0,
    Routing,
    Density,
    DropFx,
    Fog,
    Beams,
    Signs,
    Facade,
    Car,
    Traffic,
    Meteors,
    Storm,
    Hyper,
    Landmarks,
    CameraCut,
}

impl FlashSource {
    /// Nombre de sources.
    pub const COUNT: usize = 15;
    /// Toutes les sources, dans l'ordre de leur indice.
    pub const ALL: [Self; Self::COUNT] = [
        Self::PostFx,
        Self::Routing,
        Self::Density,
        Self::DropFx,
        Self::Fog,
        Self::Beams,
        Self::Signs,
        Self::Facade,
        Self::Car,
        Self::Traffic,
        Self::Meteors,
        Self::Storm,
        Self::Hyper,
        Self::Landmarks,
        Self::CameraCut,
    ];

    /// Rang par défaut de la source (un effet peut le relever, ex. le post-process pendant un drop).
    #[must_use]
    pub const fn priority(self) -> FlashPriority {
        match self {
            Self::DropFx | Self::Fog => FlashPriority::Drop,
            Self::PostFx | Self::Routing | Self::Density | Self::CameraCut => FlashPriority::Look,
            _ => FlashPriority::Ambient,
        }
    }

    /// Nom stable, pour le journal (`flash.denied`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PostFx => "postfx",
            Self::Routing => "routing",
            Self::Density => "density",
            Self::DropFx => "dropfx",
            Self::Fog => "fog",
            Self::Beams => "beams",
            Self::Signs => "signs",
            Self::Facade => "facade",
            Self::Car => "car",
            Self::Traffic => "traffic",
            Self::Meteors => "meteors",
            Self::Storm => "storm",
            Self::Hyper => "hyper",
            Self::Landmarks => "landmarks",
            Self::CameraCut => "camera-cut",
        }
    }

    pub(super) const fn index(self) -> usize {
        self as usize
    }
}

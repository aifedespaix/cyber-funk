//! Matrice de routage et chaîne de filtrage de l'audio (P2 §2.2 et §2.3, chantier C1).
//!
//! Les shaders et les systèmes de rendu ne lisent plus les `AudioFeatures` bruts : ils lisent [`FilteredSignals`], où
//! chaque *cible* (macro-géométrie, tremblement de caméra, flash laser…) est une valeur déjà normalisée, lissée,
//! bornée et, quand c'est une variation de luminance, passée par le limiteur photosensible de `cf-show`.
//!
//! ```text
//! AudioFeatures ──▶ Route (RON) : source ▶ niveau/AGC ▶ courbe ▶ seuil ▶ lissage ▶ crête ▶ pente ▶ gain/bornes
//!                                          ▶ quantification ▶ limiteur ──▶ FilteredSignals[cible]
//! ```
//!
//! La matrice par défaut (`default_routing.ron`) reproduit P2 §2.3 ; on peut la remplacer par un fichier
//! ([`RoutingMatrix::load`]), validé au chargement.

mod beat_clock;
mod chain;
mod engine;
mod glow;
mod matrix;
mod plugin;
mod signals;
mod trust;
mod types;

pub use beat_clock::BeatClock;
pub use engine::RoutingEngine;
pub use glow::{GLOW_PEAK, GLOW_RELEASE_S, GLOW_RISE_S, KickGlow};
pub use matrix::{RoutingError, RoutingMatrix};
pub use plugin::{CalibrationMute, RoutingPlugin, RuptureOverride, Stage, VisualDensity};
pub use signals::{FilteredSignals, KICK_NEVER_S, KICK_PULSE_TAU_S, KickWave, visual_phase};
pub use types::{Curve, Detector, LimiterLane, Quantize, Route, Slew, Smooth, Source, Target};

#[cfg(test)]
mod tests;

//! L'état de l'application (chargement, puis spectacle) et la condition « le spectacle peut avancer ».
//!
//! Le chargement et la préchauffe des pipelines vivent dans le rendu (`cf_render::warmup`), qui fait passer l'état à
//! [`AppState::Ready`] ; le runtime (chef du spectacle, sauvegarde) ne lit que l'état, jamais le détail du chargement.

use bevy::prelude::*;

/// État de l'application : chargement, puis spectacle.
#[derive(States, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    /// Chargement et préchauffe : le projecteur reste noir, l'opérateur voit la progression.
    #[default]
    Loading,
    /// Tout est chargé et compilé : le spectacle tourne.
    Ready,
}

/// Condition d'exécution : le spectacle peut avancer. Vraie sans `WarmupPlugin` (tests, exemples), sinon seulement à
/// `Ready` : l'horloge d'un show ne doit pas courir pendant le chargement.
#[must_use]
pub fn show_may_run(state: Option<Res<State<AppState>>>) -> bool {
    state.is_none_or(|state| *state.get() == AppState::Ready)
}

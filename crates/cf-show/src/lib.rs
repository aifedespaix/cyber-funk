//! Le show : modèle de données et chef du spectacle, sans dépendance à Bevy.
//!
//! Événement → créneaux DJ → listes de cues → looks (fichiers RON). Le chef du spectacle fait avancer les cues,
//! prépare les drops, applique les portes du look courant et publie un `ShowState` en lecture seule pour tous les
//! systèmes, comme le `ShowDirector` de Sillage. Le limiteur photosensible (WCAG 2.3.1) et la sauvegarde continue
//! vivent aussi ici (voir skills `show-model` et `live-safety`).

pub mod density;
pub mod director;
pub mod district;
pub mod drop;
#[cfg(any(test, feature = "fault-injection"))]
pub mod fault;
pub mod freshness;
pub mod gates;
pub mod guard;
pub mod limiter;
pub mod load;
pub mod model;
pub mod persist;
pub mod replay;
pub mod sim;
pub mod stage;
pub mod time_scale;
pub mod validate;
pub mod wait;

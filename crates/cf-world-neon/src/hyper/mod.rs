//! Le quartier signature « Hyper-Transit » (C7 de `CHANTIERS.md`, P1 §1, P2 §3.4) : une plaine synthwave que la route
//! traverse en tube polygonal d'anneaux néon.
//!
//! C'est un type du moteur de quartiers existant (`DistrictKind::Tunnel`) : le gouverneur le choisit comme les autres,
//! ses rangées n'ont ni couronnes ni bâtiments procéduraux, et ce module les habille.
//!
//! - [`layout`] : où est le tube (fonction pure de la rangée et du plan de quartiers) ;
//! - [`sight`] : la portée de vue dans un tube courbe et le culling du tunnel ;
//! - [`trigger`], [`events`] : les cinq événements EV1–EV5 (Schmitt, quantification, cooldown, limiteur) ;
//! - [`speed`] : la vitesse des anneaux verrouillée au tempo ;
//! - [`spectrogram`] : la ville-spectrogramme de l'horizon (DA §5, idée n° 2).

pub mod events;
pub mod layout;
pub mod sight;
pub mod spectrogram;
pub mod speed;
pub mod trigger;

pub use events::{EventTuning, HyperEvents, HyperFx, HyperInput};
pub use layout::{TUBE_RADIUS_M, Zone, zone_at};
pub use sight::{RowShow, TubeView, cut_m, tube_sight_m};
pub use spectrogram::Spectrogram;
pub use speed::{SpeedTuning, TempoSpeed};

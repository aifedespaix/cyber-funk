//! Le contrat entre l'opérateur et le monde pour démarrer et arrêter le show.
//!
//! L'opérateur envoie un [`RunOrder`] ; le monde (qui possède la séquence 3D) tient [`RunPhase`] à jour. Sans
//! séquenceur installé (exemples, outils, tests), la phase reste `Running` : rien ne change.

use bevy::prelude::*;

mod framing;

pub use framing::{FRAMING_STYLES, Framing, HandoverFeed, HandoverView, Staging, StagingFeed, StagingView};

/// Ordre de l'opérateur au monde.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOrder {
    /// Lancer la séquence de démarrage (depuis l'attente seulement).
    Start,
    /// Lancer la séquence d'arrêt (depuis le show en cours seulement).
    Stop,
    /// Reprendre un set interrompu (depuis l'attente seulement) : le show joue tout de suite, quartier levé et voiture
    /// en place, **sans** la séquence d'ouverture ni le reset du chef du spectacle (qui vient d'être replacé au cue
    /// sauvegardé, `show::autosave`).
    Resume,
    /// Lancer le changement de DJ (depuis le show en cours seulement). `None` : le DJ qui suit l'actuel dans la
    /// liste ; `Some(i)` : le DJ de rang `i`.
    Handover {
        /// Rang du DJ visé dans la liste du show.
        slot: Option<usize>,
    },
}

/// Le DJ visé par la passation en cours. Écrit par le monde seulement ; `None` hors passation.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RunHandover(pub Option<usize>);

/// Le décor est au repos : la route seule, sans brouillard, sans panneaux publicitaires, sans projecteurs ni événements.
/// Écrit par le monde seulement (le séquenceur : attente, arrêt terminé, passation tant que le quartier est replié) ;
/// lu par la météo, les enseignes, les projecteurs et le trafic. Faux sans séquenceur.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SceneIdle(pub bool);

/// Marque qu'un séquenceur pilote [`RunPhase`] : l'opérateur en suit alors la phase au lieu de basculer seul.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct RunSequenced;

/// Où en est le show, du point de vue du monde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    /// Scène d'attente : caméra sur la route, rien ne joue.
    Waiting,
    /// Séquence de démarrage.
    Starting,
    /// Le show joue.
    #[default]
    Running,
    /// Séquence d'arrêt.
    Stopping,
    /// Changement de DJ : le quartier se replie, la nouvelle voiture double l'ancienne, le portique annonce le nouveau DJ.
    Handover,
}

/// La phase courante et l'avancement (0 à 1) de la séquence en cours. Écrite par le monde seulement.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct RunPhase {
    /// Phase courante.
    pub phase: Phase,
    /// Avancement de la phase (1 hors séquence).
    pub progress: f32,
}

impl Default for RunPhase {
    fn default() -> Self {
        Self {
            phase: Phase::Running,
            progress: 1.0,
        }
    }
}

impl RunPhase {
    /// Le chef du spectacle a-t-il le droit de jouer ? Pas avant la fin de l'ouverture : aucun cue ne part tant que
    /// le quartier n'est pas entièrement levé.
    #[must_use]
    pub fn show_armed(&self) -> bool {
        match self.phase {
            Phase::Running | Phase::Stopping | Phase::Handover => true,
            Phase::Starting | Phase::Waiting => false,
        }
    }

    /// Le quartier est-il établi ? Faux pendant toute séquence (ouverture, clôture, passation) : le monde n'y lance
    /// aucun événement de lui-même, le décor est en train d'apparaître ou de disparaître.
    #[must_use]
    pub fn settled(&self) -> bool {
        self.phase == Phase::Running
    }
}

/// Condition d'exécution : le show peut-il jouer ? Vrai sans séquenceur.
#[must_use]
pub fn show_armed(phase: Option<Res<RunPhase>>) -> bool {
    phase.is_none_or(|p| p.show_armed())
}

/// Le monde peut-il lancer un événement de lui-même ? Vrai sans séquenceur, sinon seulement quartier établi.
#[must_use]
pub fn scene_settled(phase: Option<&RunPhase>) -> bool {
    phase.is_none_or(RunPhase::settled)
}

/// Le show peut-il être retouché à chaud (looks édités, J8-03) ? Seulement à l'attente quand un monde pilote la
/// séquence (`sequenced`) : pendant l'ouverture, le show, la passation ou la clôture, on ne touche pas au show qui joue.
/// Sans séquenceur, la phase reste `Running` par défaut et ne dit rien de l'opérateur : c'est à lui de juger.
#[must_use]
pub fn show_retouchable(phase: Option<&RunPhase>, sequenced: bool) -> bool {
    !sequenced || phase.is_some_and(|p| p.phase == Phase::Waiting)
}

/// Enregistre le contrat (idempotent : l'opérateur et le monde peuvent tous deux l'ajouter).
#[derive(Debug, Default, Clone, Copy)]
pub struct RunPlugin;

impl Plugin for RunPlugin {
    fn is_unique(&self) -> bool {
        false
    }

    fn build(&self, app: &mut App) {
        app.add_message::<RunOrder>()
            .init_resource::<RunPhase>()
            .init_resource::<RunHandover>()
            .init_resource::<SceneIdle>()
            .init_resource::<HandoverFeed>()
            .init_resource::<StagingFeed>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(phase: Phase, progress: f32) -> RunPhase {
        RunPhase { phase, progress }
    }

    #[test]
    fn default_phase_is_running() {
        assert_eq!(RunPhase::default().phase, Phase::Running);
    }

    #[test]
    fn show_armed_without_resource_is_true() {
        let mut app = App::new();
        app.add_systems(Update, |p: Option<Res<RunPhase>>| assert!(show_armed(p)));
        app.update();
    }

    #[test]
    fn show_armed_false_while_waiting() {
        assert!(!at(Phase::Waiting, 0.0).show_armed());
    }

    #[test]
    fn show_never_armed_during_the_opening() {
        assert!(!at(Phase::Starting, 0.0).show_armed());
        assert!(!at(Phase::Starting, 0.999).show_armed());
        assert!(at(Phase::Running, 1.0).show_armed());
        assert!(at(Phase::Stopping, 0.2).show_armed());
    }

    #[test]
    fn the_scene_is_settled_only_while_running() {
        assert!(at(Phase::Running, 1.0).settled());
        for phase in [Phase::Waiting, Phase::Starting, Phase::Stopping, Phase::Handover] {
            assert!(!at(phase, 0.5).settled(), "{phase:?}");
        }
        assert!(scene_settled(None), "sans séquenceur, rien ne change");
    }

    #[test]
    fn show_armed_during_a_handover_whatever_the_progress() {
        assert!(at(Phase::Handover, 0.0).show_armed());
        assert!(at(Phase::Handover, 1.0).show_armed());
    }

    #[test]
    fn handover_order_is_copy_and_comparable() {
        let a = RunOrder::Handover { slot: Some(2) };
        let b = a;
        assert_eq!(a, b);
        assert_ne!(a, RunOrder::Handover { slot: None });
    }

    #[test]
    fn handover_target_defaults_to_none() {
        assert_eq!(RunHandover::default(), RunHandover(None));
    }

    #[test]
    fn plugin_is_idempotent() {
        let mut app = App::new();
        app.add_plugins((RunPlugin, RunPlugin));
        app.update();
    }
}

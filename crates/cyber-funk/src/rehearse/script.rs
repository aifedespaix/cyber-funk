//! Le déroulé de la répétition filmée, sans Bevy : une machine à états qui lit la phase publiée par le monde
//! ([`Phase`]) et rend l'ordre à envoyer. Testée sans GPU (voir `tests`).
//!
//! Deux départs possibles, décidés par ce que l'application publie à la première image :
//!
//! - **attente** (un séquenceur pilote la phase, `RunSequenced` : fenêtre opérateur présente) : quelques secondes
//!   d'attente filmée, `Démarrer`, ouverture, show, `Arrêter`, clôture, retour à l'attente, fin ;
//! - **départ direct** (pas de séquenceur : `--no-operator`, la phase reste `Running` dès l'ouverture) : le show joue
//!   d'emblée, la répétition le filme `run_s` secondes et ferme, sans `Arrêter` (personne ne le prendrait).
//!
//! Une répétition se ferme **toujours** d'elle-même : si une étape dure plus que [`STEP_LIMIT_S`] (séquence bloquée,
//! ordre jamais pris), elle ferme en erreur ([`Exit::Stuck`]). Avant ce garde-fou, une répétition sans séquenceur
//! attendait `Waiting` pour toujours et ne finissait que tuée par `timeout`, sans marque de fin d'enregistrement
//! (`inputs.cfrec` « NON FERMÉ ») ni bilan final du verrou (`flash.summary`).

use cf_runtime::Phase;

/// Attente filmée avant `Démarrer` (s).
pub(crate) const LEAD_IN_S: f32 = 9.0;
/// Attente filmée après la fin de l'arrêt (s).
pub(crate) const LEAD_OUT_S: f32 = 4.0;
/// Durée maximale d'une étape (s, temps simulé) avant d'abandonner. L'ouverture la plus longue dure ~30 s et la
/// clôture ~12 s : 120 s ne coupe jamais une séquence normale, et borne une répétition bloquée à quelques minutes.
pub(crate) const STEP_LIMIT_S: f32 = 120.0;

/// Où en est la répétition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Première image : le départ (attente ou direct) n'est pas encore décidé.
    Boot,
    /// Attente filmée avant `Démarrer`.
    LeadIn,
    /// Séquence d'ouverture.
    Starting,
    /// Le show joue.
    Running,
    /// Séquence de clôture.
    Stopping,
    /// Attente filmée après la clôture.
    LeadOut,
    /// Fermeture demandée : plus rien à faire.
    Done,
}

impl Step {
    /// Étiquette des captures (nom de fichier).
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Boot | Self::LeadIn => "attente",
            Self::Starting => "demarrage",
            Self::Running => "show",
            Self::Stopping => "arret",
            Self::LeadOut | Self::Done => "fin",
        }
    }
}

/// Comment la répétition se ferme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exit {
    /// Séquence complète : code 0.
    Done,
    /// Une étape n'a pas avancé en [`STEP_LIMIT_S`] : fermeture propre, mais en erreur.
    Stuck(Step),
}

/// Ce que la répétition demande à cette image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    /// Envoyer `Démarrer` (renvoyé tant que le séquenceur ne l'a pas pris).
    Start,
    /// Envoyer `Arrêter`.
    Stop,
    /// Fermer l'application.
    Exit(Exit),
}

/// Le déroulé, avancé une fois par image.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Script {
    /// Secondes de show entre la fin du démarrage et `Arrêter` (ou la fermeture, en départ direct).
    run_s: f32,
    step: Step,
    in_step_s: f32,
    /// Départ direct : pas de séquenceur, donc ni `Démarrer` ni `Arrêter`.
    direct: bool,
}

impl Script {
    /// Un déroulé neuf, `run_s` secondes de show.
    pub(crate) fn new(run_s: f32) -> Self {
        Self {
            run_s,
            step: Step::Boot,
            in_step_s: 0.0,
            direct: false,
        }
    }

    /// L'étape courante.
    pub(crate) fn step(&self) -> Step {
        self.step
    }

    /// Secondes passées dans l'étape courante.
    pub(crate) fn in_step_s(&self) -> f32 {
        self.in_step_s
    }

    /// Le départ a-t-il été direct (pas de séquenceur) ?
    pub(crate) fn direct(&self) -> bool {
        self.direct
    }

    /// Avance d'une image de `dt_s` secondes. `phase` : la phase publiée par le monde ; `sequenced` : un séquenceur la
    /// pilote (sinon elle ne bouge jamais de `Running`).
    pub(crate) fn update(&mut self, dt_s: f32, phase: Phase, sequenced: bool) -> Option<Command> {
        if self.step == Step::Done {
            return None;
        }
        self.in_step_s += dt_s.max(0.0);
        let (next, command) = self.decide(phase, sequenced);
        if next != self.step {
            self.step = next;
            self.in_step_s = 0.0;
        } else if self.in_step_s >= STEP_LIMIT_S {
            let stuck = self.step;
            self.step = Step::Done;
            return Some(Command::Exit(Exit::Stuck(stuck)));
        }
        if let Some(Command::Exit(_)) = command {
            self.step = Step::Done;
        }
        command
    }

    /// La transition de l'étape courante selon la phase publiée.
    fn decide(&mut self, phase: Phase, sequenced: bool) -> (Step, Option<Command>) {
        let step = self.step;
        let waited = self.in_step_s;
        match (step, phase) {
            // Le départ se lit à la première image : un séquenceur publie `Waiting` ; sans lui la phase est `Running`
            // d'emblée (le show joue dès l'ouverture). Une phase de séquence (reprise, passation) se suit telle quelle.
            (Step::Boot, Phase::Waiting) => (Step::LeadIn, None),
            (Step::Boot, Phase::Running) if !sequenced => {
                self.direct = true;
                (Step::Running, None)
            }
            // Ouverture si brève qu'elle est finie entre deux images : de l'attente directement au show.
            (Step::Boot | Step::LeadIn | Step::Starting, Phase::Running) | (Step::Boot, Phase::Handover) => {
                (Step::Running, None)
            }
            (Step::Boot | Step::LeadIn, Phase::Starting) => (Step::Starting, None),
            (Step::LeadIn, Phase::Waiting) if waited >= LEAD_IN_S => (step, Some(Command::Start)),
            (Step::Running, Phase::Running) if waited >= self.run_s => {
                if self.direct {
                    (step, Some(Command::Exit(Exit::Done)))
                } else {
                    (step, Some(Command::Stop))
                }
            }
            (Step::Boot | Step::Running, Phase::Stopping) => (Step::Stopping, None),
            (Step::Running | Step::Stopping, Phase::Waiting) => (Step::LeadOut, None),
            (Step::LeadOut, _) if waited >= LEAD_OUT_S => (step, Some(Command::Exit(Exit::Done))),
            _ => (step, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.05;

    /// Un séquenceur jouet, au comportement de `cf_world_neon::run::RunSequencer` : prend `Démarrer` en attente,
    /// `Arrêter` en show, ouverture et clôture de durées fixes.
    struct FakeWorld {
        phase: Phase,
        t: f32,
        sequenced: bool,
        opening_s: f32,
        closing_s: f32,
        /// Le séquenceur ignore les ordres (bloqué).
        deaf: bool,
    }

    impl FakeWorld {
        fn sequenced() -> Self {
            Self {
                phase: Phase::Waiting,
                t: 0.0,
                sequenced: true,
                opening_s: 30.0,
                closing_s: 12.0,
                deaf: false,
            }
        }

        fn direct() -> Self {
            Self {
                phase: Phase::Running,
                sequenced: false,
                ..Self::sequenced()
            }
        }

        fn take(&mut self, command: Option<Command>) {
            if self.deaf || !self.sequenced {
                return;
            }
            match (self.phase, command) {
                (Phase::Waiting, Some(Command::Start)) => (self.phase, self.t) = (Phase::Starting, 0.0),
                (Phase::Running, Some(Command::Stop)) => (self.phase, self.t) = (Phase::Stopping, 0.0),
                _ => {}
            }
        }

        fn step(&mut self) {
            self.t += DT;
            match self.phase {
                Phase::Starting if self.t >= self.opening_s => self.phase = Phase::Running,
                Phase::Stopping if self.t >= self.closing_s => self.phase = Phase::Waiting,
                _ => {}
            }
        }
    }

    /// Fait tourner la répétition jusqu'à sa fermeture ; rend la fermeture, les étapes traversées et le temps simulé.
    fn run(world: &mut FakeWorld, run_s: f32) -> (Exit, Vec<Step>, f32) {
        let ended = run_until_exit(world, run_s);
        ended.expect("la répétition ne s'est pas fermée en 10 min simulées")
    }

    fn run_until_exit(world: &mut FakeWorld, run_s: f32) -> Option<(Exit, Vec<Step>, f32)> {
        let mut script = Script::new(run_s);
        let mut steps = vec![script.step()];
        let mut t = 0.0;
        // Borne de sécurité du test lui-même : 10 min simulées.
        while t < 600.0 {
            let command = script.update(DT, world.phase, world.sequenced);
            if steps.last() != Some(&script.step()) {
                steps.push(script.step());
            }
            if let Some(Command::Exit(exit)) = command {
                return Some((exit, steps, t));
            }
            world.take(command);
            world.step();
            t += DT;
        }
        None
    }

    #[test]
    fn with_a_sequencer_the_full_sequence_is_played_then_closes() {
        let (exit, steps, t) = run(&mut FakeWorld::sequenced(), 12.0);
        assert_eq!(exit, Exit::Done);
        assert_eq!(
            steps,
            [
                Step::Boot,
                Step::LeadIn,
                Step::Starting,
                Step::Running,
                Step::Stopping,
                Step::LeadOut,
                Step::Done
            ]
        );
        // 9 s d'attente, 30 s d'ouverture, 12 s de show, 12 s de clôture, 4 s de fin (à quelques images près).
        assert!((t - 67.0).abs() < 0.5, "{t}");
    }

    #[test]
    fn without_a_sequencer_the_show_starts_directly_and_closes_after_run_s() {
        let mut world = FakeWorld::direct();
        let (exit, steps, t) = run(&mut world, 12.0);
        assert_eq!(exit, Exit::Done);
        assert_eq!(steps, [Step::Boot, Step::Running, Step::Done]);
        assert!((t - 12.0).abs() < 0.2, "{t}");
    }

    #[test]
    fn a_direct_start_never_sends_start_or_stop() {
        let mut script = Script::new(1.0);
        for _ in 0..100 {
            let command = script.update(DT, Phase::Running, false);
            assert!(!matches!(command, Some(Command::Start | Command::Stop)), "{command:?}");
        }
        assert!(script.direct());
        assert_eq!(script.step(), Step::Done);
    }

    #[test]
    fn a_sequencer_that_never_takes_start_ends_the_rehearsal_in_error() {
        let mut world = FakeWorld {
            deaf: true,
            ..FakeWorld::sequenced()
        };
        let (exit, _, t) = run(&mut world, 12.0);
        assert_eq!(exit, Exit::Stuck(Step::LeadIn));
        assert!(t <= STEP_LIMIT_S + 1.0, "{t}");
    }

    #[test]
    fn a_closing_that_never_ends_is_cut_by_the_step_limit() {
        let mut world = FakeWorld {
            closing_s: 1.0e6,
            ..FakeWorld::sequenced()
        };
        let (exit, steps, _) = run(&mut world, 2.0);
        assert_eq!(exit, Exit::Stuck(Step::Stopping));
        assert!(steps.contains(&Step::Running));
    }

    #[test]
    fn nothing_is_asked_after_closing() {
        let mut script = Script::new(0.1);
        let mut exits = 0;
        for _ in 0..50 {
            if let Some(Command::Exit(_)) = script.update(DT, Phase::Running, false) {
                exits += 1;
            }
        }
        assert_eq!(exits, 1, "une seule demande de fermeture");
    }

    #[test]
    fn a_resumed_show_is_followed_from_where_it_is() {
        // Le séquenceur publie `Running` (reprise) : la répétition filme le show puis demande l'arrêt.
        let mut script = Script::new(1.0);
        assert_eq!(script.update(DT, Phase::Running, true), None);
        assert_eq!(script.step(), Step::Running);
        assert!(!script.direct());
        let mut stop = false;
        for _ in 0..40 {
            stop |= script.update(DT, Phase::Running, true) == Some(Command::Stop);
        }
        assert!(stop);
    }
}

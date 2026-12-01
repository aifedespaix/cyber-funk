//! Superviseur de processus : le filet de survie du live.
//!
//! En soirée, le binaire se lance en deux processus. Le **superviseur** ne fait presque rien : il ne crée ni fenêtre,
//! ni contexte GPU, ni flux audio. Il lance l'**application** (le même exécutable, mêmes arguments, marqué par
//! [`SUPERVISED_VAR`]) et attend sa fin :
//!
//! - fin propre (code 0 : l'opérateur a quitté, ou l'installateur de mise à jour a pris la main) : le superviseur
//!   s'arrête avec elle ;
//! - tout autre fin (panique, plantage natif du pilote, gel abandonné par le watchdog avec
//!   [`cf_debuglog::STALL_EXIT_CODE`], processus tué) : il la relance aussitôt.
//!
//! Pourquoi un processus à part plutôt qu'une relance depuis l'application elle-même : un processus planté ou gelé
//! tient encore la carte son, le GPU et le plein écran. Le relancer depuis lui-même fait démarrer la copie pendant que
//! l'original vit encore (périphérique audio pris, écran disputé). Ici la relance n'a lieu qu'une fois l'ancien
//! processus mort, quand le système a tout libéré.
//!
//! Garde contre la boucle infinie : au plus [`MAX_RESTARTS`] relances par fenêtre glissante de [`RESTART_WINDOW`].
//! Une application qui plante dès son démarrage (fichier de show cassé, pilote absent) épuise ce budget en quelques
//! secondes : le superviseur abandonne et rend le dernier code d'échec, au lieu de clignoter toute la nuit.

use std::collections::VecDeque;
use std::process::{Command, ExitCode, ExitStatus};
use std::time::{Duration, Instant};

use crate::cli::Cli;

/// Présente dans l'environnement de l'application lancée par le superviseur (valeur : `1`).
pub const SUPERVISED_VAR: &str = "CF_SUPERVISED";
/// Nombre de relances déjà faites par le superviseur (0 au premier lancement), transmis à l'application.
pub const RESTART_COUNT_VAR: &str = "CF_RESTART_COUNT";
/// Cause de la dernière relance (texte lisible), transmise à l'application pour son journal de session.
pub const RESTART_REASON_VAR: &str = "CF_RESTART_REASON";

/// Relances permises dans la fenêtre glissante.
pub const MAX_RESTARTS: usize = 5;
/// Fenêtre glissante du budget de relances.
pub const RESTART_WINDOW: Duration = Duration::from_mins(10);
/// Pause avant une relance : laisse le système finir de libérer le périphérique audio et l'écran.
const RESTART_PAUSE: Duration = Duration::from_millis(500);

/// Budget de relances sur une fenêtre glissante (logique pure, testée sans processus).
#[derive(Debug)]
pub struct RestartBudget {
    max: usize,
    window: Duration,
    recent: VecDeque<Instant>,
}

impl RestartBudget {
    /// Au plus `max` relances par `window`.
    #[must_use]
    pub fn new(max: usize, window: Duration) -> Self {
        Self {
            max,
            window,
            recent: VecDeque::with_capacity(max + 1),
        }
    }

    /// Demande une relance à l'instant `now` : `true` (et elle est comptée) si le budget le permet.
    pub fn try_restart(&mut self, now: Instant) -> bool {
        while self
            .recent
            .front()
            .is_some_and(|&t| now.saturating_duration_since(t) >= self.window)
        {
            self.recent.pop_front();
        }
        if self.recent.len() >= self.max {
            return false;
        }
        self.recent.push_back(now);
        true
    }
}

/// Ce que le superviseur fait d'une fin de l'application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Fin voulue : le superviseur s'arrête aussi.
    Quit,
    /// Fin anormale : relancer ; le texte en dit la cause pour le journal.
    Restart(String),
}

/// Classe une fin de l'application.
#[must_use]
pub fn classify(status: ExitStatus) -> Outcome {
    match status.code() {
        Some(0) => Outcome::Quit,
        Some(code) if code == cf_debuglog::STALL_EXIT_CODE => Outcome::Restart("gel (watchdog)".into()),
        // 101 : code d'une panique Rust qui a déroulé jusqu'à `main`.
        Some(101) => Outcome::Restart("panique".into()),
        Some(code) => Outcome::Restart(format!("code de sortie {code}")),
        // Unix : tué par un signal (SIGSEGV du pilote, SIGKILL, OOM…).
        None => Outcome::Restart(format!("arrêt brutal ({status})")),
    }
}

/// Faut-il lancer le superviseur pour cette ligne de commande ?
///
/// Oui par défaut en release (`--no-supervisor` pour s'en passer), non en développement (`--supervisor` pour
/// l'essayer). Jamais dans l'application déjà supervisée, ni pour les modes outils : autocontrôle, verdict ou test
/// d'endurance (un plantage doit s'y voir, pas être masqué), répétition filmée, sonde de test (l'outil tue
/// l'application volontairement).
#[must_use]
pub fn wanted(cli: &Cli, already_supervised: bool) -> bool {
    if already_supervised
        || cli.no_supervisor
        || cli.self_check
        || cli.soak.is_some()
        || cli.soak_report.is_some()
        || cli.rehearse.is_some()
        || cli.replay.is_some()
        || probe_requested(cli)
    {
        return false;
    }
    cli.supervisor || !cfg!(debug_assertions)
}

#[cfg(feature = "probe")]
const fn probe_requested(cli: &Cli) -> bool {
    cli.probe
}

#[cfg(not(feature = "probe"))]
const fn probe_requested(_cli: &Cli) -> bool {
    false
}

/// Le superviseur : lance l'application, la relance tant que le budget le permet, rend son dernier code.
// Les journaux `tracing` appartiennent à l'application ; le superviseur n'a que la console (souvent invisible en
// release) et, surtout, le journal de session de l'application relancée, qui consigne la cause de la relance.
#[allow(clippy::print_stderr)]
pub fn run() -> ExitCode {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("superviseur : exécutable introuvable ({error}), lancement sans filet");
            return ExitCode::FAILURE;
        }
    };
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut budget = RestartBudget::new(MAX_RESTARTS, RESTART_WINDOW);
    let mut restarts: u32 = 0;
    let mut reason: Option<String> = None;
    loop {
        let mut command = Command::new(&exe);
        command
            .args(&args)
            .env(SUPERVISED_VAR, "1")
            .env(RESTART_COUNT_VAR, restarts.to_string());
        match &reason {
            Some(reason) => command.env(RESTART_REASON_VAR, reason),
            None => command.env_remove(RESTART_REASON_VAR),
        };
        let status = match command.status() {
            Ok(status) => status,
            Err(error) => {
                eprintln!("superviseur : impossible de lancer l'application ({error})");
                return ExitCode::FAILURE;
            }
        };
        match classify(status) {
            Outcome::Quit => return ExitCode::SUCCESS,
            Outcome::Restart(cause) => {
                if !budget.try_restart(Instant::now()) {
                    eprintln!(
                        "superviseur : {cause} ; {MAX_RESTARTS} relances en moins de {} min, abandon",
                        RESTART_WINDOW.as_secs() / 60
                    );
                    return ExitCode::FAILURE;
                }
                eprintln!("superviseur : {cause}, relance");
                restarts = restarts.saturating_add(1);
                reason = Some(cause);
                std::thread::sleep(RESTART_PAUSE);
            }
        }
    }
}

/// Vu de l'application : lancée par le superviseur ?
#[must_use]
pub fn is_supervised() -> bool {
    std::env::var_os(SUPERVISED_VAR).is_some_and(|v| v == "1")
}

/// Vu de l'application : la relance en cours (`(numéro, cause)`), `None` au premier lancement.
#[must_use]
pub fn current_restart() -> Option<(u32, String)> {
    let count: u32 = std::env::var(RESTART_COUNT_VAR).ok()?.parse().ok()?;
    (count > 0).then(|| {
        let reason = std::env::var(RESTART_REASON_VAR).unwrap_or_default();
        (count, reason)
    })
}

#[cfg(test)]
mod tests {
    use clap::Parser as _;

    use super::*;

    fn cli(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("cyber-funk").chain(args.iter().copied())).expect("arguments valides")
    }

    #[test]
    fn le_budget_refuse_au_dela_du_maximum_puis_se_libere() {
        let t0 = Instant::now();
        let mut budget = RestartBudget::new(3, Duration::from_secs(60));
        assert!(budget.try_restart(t0));
        assert!(budget.try_restart(t0 + Duration::from_secs(1)));
        assert!(budget.try_restart(t0 + Duration::from_secs(2)));
        assert!(
            !budget.try_restart(t0 + Duration::from_secs(3)),
            "4e relance dans la minute"
        );
        // La première relance sort de la fenêtre : une place se libère, une seule.
        assert!(budget.try_restart(t0 + Duration::from_secs(60)));
        assert!(!budget.try_restart(t0 + Duration::from_secs(60)));
    }

    #[test]
    fn une_soiree_avec_des_pannes_espacees_n_epuise_jamais_le_budget() {
        let t0 = Instant::now();
        let mut budget = RestartBudget::new(MAX_RESTARTS, RESTART_WINDOW);
        // Une panne toutes les 5 minutes pendant 8 h : jamais plus de 2 dans la fenêtre de 10 min.
        for i in 0..96 {
            assert!(budget.try_restart(t0 + Duration::from_secs(300 * i)), "panne {i}");
        }
    }

    #[test]
    fn le_superviseur_est_reserve_au_show() {
        assert!(!wanted(&cli(&[]), true), "jamais dans l'application supervisée");
        assert!(!wanted(&cli(&["--no-supervisor"]), false));
        assert!(!wanted(&cli(&["--self-check", "--supervisor"]), false));
        assert!(!wanted(&cli(&["--soak", "1", "--supervisor"]), false));
        assert!(!wanted(&cli(&["--soak-report", "x.csv", "--supervisor"]), false));
        assert!(!wanted(&cli(&["--rehearse", "cap", "--supervisor"]), false));
        #[cfg(feature = "probe")]
        assert!(!wanted(&cli(&["--probe", "--supervisor"]), false));
        assert!(wanted(&cli(&["--supervisor"]), false));
        assert_eq!(
            wanted(&cli(&[]), false),
            !cfg!(debug_assertions),
            "par défaut : en release seulement"
        );
    }

    #[cfg(unix)]
    #[test]
    fn les_fins_sont_classees() {
        use std::os::unix::process::ExitStatusExt as _;
        // Statut brut Unix : code de sortie dans l'octet haut, signal dans l'octet bas.
        let exited = |code: i32| ExitStatus::from_raw(code << 8);
        assert_eq!(classify(exited(0)), Outcome::Quit);
        assert_eq!(
            classify(exited(cf_debuglog::STALL_EXIT_CODE)),
            Outcome::Restart("gel (watchdog)".into())
        );
        assert_eq!(classify(exited(101)), Outcome::Restart("panique".into()));
        assert_eq!(classify(exited(1)), Outcome::Restart("code de sortie 1".into()));
        assert!(matches!(classify(ExitStatus::from_raw(11)), Outcome::Restart(c) if c.starts_with("arrêt brutal")));
    }
}

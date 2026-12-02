//! Ligne de commande de cyber-funk.

use std::convert::Infallible;
use std::path::PathBuf;
use std::str::FromStr;

use cf_runtime::AudioSource;
use clap::{Parser, ValueEnum};

/// Écran choisi pour le projecteur (`--projector-monitor`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MonitorChoice {
    /// L'écran principal du système (défaut).
    #[default]
    Primary,
    /// Le n-ième écran, dans l'ordre où le système les énumère (0 = premier).
    Index(usize),
    /// L'écran dont le nom correspond (sans tenir compte de la casse ; une partie unique du nom suffit).
    Name(String),
}

impl FromStr for MonitorChoice {
    type Err = Infallible;

    /// Un entier est un index ; tout autre texte est un nom d'écran.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.trim();
        Ok(value
            .parse::<usize>()
            .map_or_else(|_| Self::Name(value.to_owned()), Self::Index))
    }
}

/// Niveau de journalisation demandé par `--log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LogLevel {
    /// Erreurs seulement.
    Error,
    /// Erreurs et avertissements.
    Warn,
    /// Défaut : démarrage, fenêtres, événements notables.
    Info,
    /// Détails de diagnostic.
    Debug,
    /// Tout (très bavard).
    Trace,
}

impl LogLevel {
    /// Nom du niveau tel que `tracing_subscriber::EnvFilter` l'écrit.
    #[must_use]
    pub fn as_filter_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

/// Source audio de départ (`--audio-source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AudioSourceArg {
    /// Micro, avec gain automatique.
    Mic,
    /// Entrée ligne d'une carte son, sans gain automatique.
    Line,
    /// Pistes de démo (défaut).
    Demo,
}

impl From<AudioSourceArg> for AudioSource {
    fn from(arg: AudioSourceArg) -> Self {
        match arg {
            AudioSourceArg::Mic => Self::Microphone,
            AudioSourceArg::Line => Self::Line,
            AudioSourceArg::Demo => Self::Demo,
        }
    }
}

/// Options de la ligne de commande.
#[derive(Debug, Parser)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "options de ligne de commande indépendantes, une par drapeau"
)]
#[command(version, about = "Visuels 3D temps réel pour soirées DJ")]
pub struct Cli {
    /// Fichier de show (RON) à charger au démarrage.
    #[arg(long, value_name = "FICHIER")]
    pub show: Option<PathBuf>,

    /// Écran du projecteur : index (0, 1, …) ou nom (les écrans détectés sont listés dans les journaux).
    #[arg(long, value_name = "INDEX|NOM")]
    pub projector_monitor: Option<MonitorChoice>,

    /// Projecteur dans une fenêtre ordinaire plutôt qu'en plein écran (développement).
    #[arg(long)]
    pub windowed: bool,

    /// Pas de fenêtre opérateur (le projecteur seul).
    #[arg(long)]
    pub no_operator: bool,

    /// Niveau de journalisation. Prioritaire sur `RUST_LOG` quand il est donné.
    #[arg(long, value_enum, value_name = "NIVEAU")]
    pub log: Option<LogLevel>,

    /// Source audio de départ ; l'opérateur en change ensuite à chaud. Sans cette option : la dernière source choisie
    /// (réglages sauvegardés), sinon les pistes de démo.
    #[arg(long, value_enum, value_name = "SOURCE")]
    pub audio_source: Option<AudioSourceArg>,

    /// Dossier des pistes de démo (le sous-dossier `local/` est lu aussi).
    #[arg(long, value_name = "DOSSIER", default_value_os_t = crate::assets::default_music_dir())]
    pub music_dir: PathBuf,

    /// Décalage visuel initial en millisecondes (0 à 500), réglable ensuite dans le panneau opérateur.
    #[arg(long, value_name = "MS", default_value_t = 0.0)]
    pub latency_ms: f32,

    /// Joue les démos vers une sortie nulle au lieu de la carte son (machines sans audio, démonstrations muettes).
    #[arg(long)]
    pub null_audio_output: bool,

    /// Dossier des ressources : profils de contrôle (`controllers/`), looks (`looks/`), titres (`titles/`), voiture.
    /// Par défaut à côté de l'exécutable (`Contents/Resources` sur macOS), pas relatif au dossier de travail.
    #[arg(long, value_name = "DOSSIER", default_value_os_t = crate::assets::default_assets_dir())]
    pub assets_dir: PathBuf,

    /// N'ouvre aucun port MIDI (le clavier reste actif).
    #[arg(long)]
    pub no_midi: bool,

    /// Test d'endurance : joue le show en boucle avec des actions aléatoires pendant ce nombre d'heures, écrit un
    /// CSV de mesures (voir `--soak-csv`) puis ferme l'application.
    #[arg(long, value_name = "HEURES")]
    pub soak: Option<f64>,

    /// Fichier CSV du test d'endurance.
    #[arg(long, value_name = "FICHIER", default_value = "soak.csv", requires = "soak")]
    pub soak_csv: PathBuf,

    /// Lit le CSV d'un test d'endurance et dit si ses critères sont tenus (mémoire plate après 15 min, aucune image de
    /// plus de 50 ms hors passation), puis sort : code 0 si le verdict est réussi, 1 sinon.
    #[arg(long, value_name = "FICHIER", conflicts_with_all = ["soak", "self_check"])]
    pub soak_report: Option<PathBuf>,

    /// Autocontrôle : assemble l'application comme pour un show, initialise tous ses systèmes sans ouvrir de fenêtre
    /// ni jouer une image, puis sort (code 0 si tout est sain). La release le lance sur le binaire avant de publier.
    #[arg(long, conflicts_with = "soak")]
    pub self_check: bool,

    /// Répétition filmée (développement) : joue seule la vraie séquence à pas de temps fixe (attente, démarrage, show,
    /// arrêt avec la fenêtre opérateur ; départ direct puis show sans elle), écrit des captures du projecteur et
    /// `luma.csv` dans ce dossier, puis ferme l'application (code 0 ; 3 si une étape reste bloquée).
    #[arg(long, value_name = "DOSSIER", conflicts_with = "soak", hide = true)]
    pub rehearse: Option<PathBuf>,

    /// Rejoue l'enregistrement des entrées d'une session (dossier `logs/session-…` ou fichier `inputs.cfrec`) et
    /// vérifie que le chef du spectacle refait exactement la même chose, image par image. Sans fenêtre (logique seule,
    /// rapide) sauf avec `--replay-render`. Code 0 : trace identique ; 1 : écart (instant, image, champ) ; 2 : rien de
    /// rejouable.
    #[arg(long, value_name = "SESSION", conflicts_with_all = ["soak", "self_check", "rehearse", "soak_report"])]
    pub replay: Option<PathBuf>,
    /// Avec `--replay` : rejoue dans l'application complète (fenêtre, monde, rendu), une image enregistrée par image
    /// affichée. Seul le chef du spectacle est comparé (le rendu n'est pas déterministe).
    #[arg(long, requires = "replay")]
    pub replay_render: bool,
    /// N'enregistre pas les entrées du show (`inputs.cfrec` du journal de session) : pas de rejeu possible.
    #[arg(long)]
    pub no_record: bool,
    /// Pas de superviseur : en cas de plantage ou de gel, l'application n'est pas relancée. Par défaut une release se
    /// lance sous superviseur (deux processus : un surveillant sans fenêtre et l'application).
    #[arg(long, conflicts_with = "supervisor")]
    pub no_supervisor: bool,

    /// Superviseur forcé, même dans un binaire de développement (pour l'essayer).
    #[arg(long)]
    pub supervisor: bool,

    /// Sous superviseur : une image qui n'arrive plus depuis ce nombre de secondes fait abandonner l'application, que
    /// le superviseur relance. 0 : un gel est seulement journalisé. Assez long pour ne pas couper un chargement ou un
    /// déplacement de fenêtre (qui peut suspendre la boucle sous Windows).
    #[arg(long, value_name = "SECONDES", default_value_t = 20)]
    pub stall_restart_s: u64,

    /// Sonde de test : ouvre un canal de contrôle local (127.0.0.1, port choisi par le système, écrit dans
    /// `probe.json`). Disponible seulement dans un binaire compilé avec la feature `probe`.
    #[cfg(feature = "probe")]
    #[arg(long, hide = true)]
    pub probe: bool,

    /// Entrée OSC : écoute cette adresse UDP (par exemple `127.0.0.1:9000`, ou `0.0.0.0:9000` pour tout le réseau
    /// local : aucune authentification). Les adresses sont dans `docs/osc.md`. Seulement avec la feature `osc`.
    #[cfg(feature = "osc")]
    #[arg(long, value_name = "ADRESSE:PORT")]
    pub osc: Option<std::net::SocketAddr>,

    /// Active Ableton Link : le tempo et la phase des autres applications du réseau local deviennent une source de
    /// tempo. Seulement avec la feature `link` (bibliothèque GPL, voir `docs/ableton-link.md`).
    #[cfg(feature = "link")]
    #[arg(long)]
    pub link: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("cyber-funk").chain(args.iter().copied())).expect("arguments valides")
    }

    #[test]
    fn sans_argument_tout_est_par_defaut() {
        let cli = parse(&[]);
        assert_eq!(cli.show, None);
        assert_eq!(cli.projector_monitor, None);
        assert!(!cli.windowed && !cli.no_operator);
        assert_eq!(cli.log, None);
        assert_eq!(cli.audio_source, None);
        assert_eq!(cli.music_dir, crate::assets::default_music_dir());
        assert!(!cli.null_audio_output);
        assert_eq!(cli.assets_dir, crate::assets::default_assets_dir());
        assert!(!cli.no_midi);
    }

    #[test]
    fn les_options_audio_se_lisent() {
        let cli = parse(&["--audio-source", "line", "--latency-ms", "80", "--null-audio-output"]);
        assert_eq!(cli.audio_source.map(AudioSource::from), Some(AudioSource::Line));
        assert!((cli.latency_ms - 80.0).abs() < f32::EPSILON);
        assert!(cli.null_audio_output);
    }

    #[test]
    fn l_ecran_est_un_index_ou_un_nom() {
        assert_eq!(
            parse(&["--projector-monitor", "2"]).projector_monitor,
            Some(MonitorChoice::Index(2))
        );
        assert_eq!(
            parse(&["--projector-monitor", "DP-1"]).projector_monitor,
            Some(MonitorChoice::Name("DP-1".into()))
        );
    }

    #[test]
    fn toutes_les_options_se_combinent() {
        let cli = parse(&[
            "--show",
            "assets/shows/demo.ron",
            "--windowed",
            "--no-operator",
            "--log",
            "debug",
        ]);
        assert_eq!(cli.show, Some(PathBuf::from("assets/shows/demo.ron")));
        assert!(cli.windowed && cli.no_operator);
        assert_eq!(cli.log, Some(LogLevel::Debug));
    }

    #[test]
    fn un_niveau_inconnu_est_refuse() {
        assert!(Cli::try_parse_from(["cyber-funk", "--log", "bavard"]).is_err());
    }
}

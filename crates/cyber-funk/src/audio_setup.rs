//! Réglages audio de l'application, tirés de la ligne de commande et des réglages sauvegardés.

use cf_render::settings;
use cf_runtime::{AudioConfig, AudioSource, OutputChoice};
use cf_show::persist::AppSettings;

use crate::cli::Cli;

/// Réglages audio tirés de la ligne de commande.
pub(crate) fn audio_config(cli: &Cli, settings: Option<&AppSettings>) -> AudioConfig {
    let mut config = AudioConfig {
        initial_source: AudioSource::Demo,
        music_dir: cli.music_dir.clone(),
        latency_ms: cli.latency_ms,
        // En répétition filmée et en rejeu rendu (pas imposé), la sortie nulle suit l'horloge de l'image : à l'horloge
        // murale, la musique défilerait dix fois plus vite que la simulation sous rendu logiciel, et tout ce qui bat sur
        // le kick avec.
        output: if cli.null_audio_output && (cli.rehearse.is_some() || cli.replay_render) {
            OutputChoice::Paced
        } else if cli.null_audio_output {
            OutputChoice::Null { speed: 1.0 }
        } else {
            OutputChoice::Default
        },
        // La musique démarre avec `Démarrer` (séquence de démarrage). Sans opérateur ou en `--soak`, rien ne la pilote :
        // elle joue d'emblée.
        autoplay: cli.soak.is_some() || cli.no_operator,
        ..AudioConfig::default()
    };
    // Les réglages sauvegardés donnent la source et les périphériques ; la ligne de commande garde le dernier mot.
    if let Some(settings) = settings {
        settings::apply_audio(settings, &mut config, cli.audio_source.map(AudioSource::from));
    } else if let Some(source) = cli.audio_source {
        config.initial_source = source.into();
    }
    config
}

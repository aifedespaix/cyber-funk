//! Au lancement : y a-t-il un set à reprendre ? Lecture (au démarrage, avant la boucle d'images) de la sauvegarde
//! d'état écrite toutes les 5 s par `cf_runtime::show::autosave`, et décision.
//!
//! - Relance par le superviseur (plantage, gel) et sauvegarde valide : reprise **d'office**, au créneau et au cue
//!   sauvegardés, sans séquence d'ouverture (le public l'a déjà vue).
//! - Lancement manuel et sauvegarde valide : la reprise est **proposée** à l'opérateur (un clic), jamais imposée.
//! - Sinon (pas de sauvegarde, autre événement, plus de 15 min, illisible) : le show part du début ; le refus est
//!   consigné au journal (`show.resume`) quand il y avait quelque chose à reprendre ou une relance.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use cf_debuglog::{Level, Recorder};
use cf_runtime::show::autosave::refusal;
use cf_runtime::{AutosavePlugin, ResumeOffer};
use cf_show::load::LoadedShow;
use cf_show::persist::{ShowSave, read_save_file};

use crate::cli::Cli;
use crate::supervisor;

/// Fichier de la sauvegarde d'état : `<données>/cyber-funk/reprise.ron`. `None` sans dossier de données.
fn save_path() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("cyber-funk").join("reprise.ron"))
}

/// Ce qu'il faut faire d'une sauvegarde lue au lancement (pur, testé sans disque).
#[derive(Debug, Clone, PartialEq)]
enum Decision {
    /// Reprendre (d'office si `auto`).
    Offer(ResumeOffer),
    /// Partir du début ; `Some(raison)` à consigner au journal.
    Fresh(Option<String>),
}

fn decide(read: Result<Option<ShowSave>, String>, event_name: &str, wall_now_s: f64, restarted: bool) -> Decision {
    let save = match read {
        Ok(Some(save)) => save,
        // Un premier lancement sans sauvegarde est la norme : on ne le consigne qu'après une relance.
        Ok(None) => return Decision::Fresh(restarted.then(|| "aucune sauvegarde".to_owned())),
        Err(error) => return Decision::Fresh(Some(error)),
    };
    match save.check(event_name, wall_now_s) {
        Ok(_) => Decision::Offer(ResumeOffer { save, auto: restarted }),
        Err(refused) => Decision::Fresh(Some(refused.to_string())),
    }
}

/// Le plugin de sauvegarde continue, avec la reprise trouvée au lancement. `None` sans show, sans dossier de données,
/// ou pour une mesure (`--soak`, `--rehearse`, `--self-check`), qui ne doit ni reprendre ni écraser le set de
/// l'opérateur.
pub fn autosave_plugin(cli: &Cli, show: Option<&LoadedShow>, log: Option<&Recorder>) -> Option<AutosavePlugin> {
    // Un rejeu ne doit ni proposer ni écraser la sauvegarde de l'opérateur.
    if cli.soak.is_some() || cli.rehearse.is_some() || cli.self_check || cli.replay.is_some() {
        return None;
    }
    let show = show?;
    let Some(path) = save_path() else {
        tracing::warn!("pas de dossier de données : pas de sauvegarde continue ni de reprise après plantage");
        return None;
    };
    let wall_now_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let read = read_save_file(&path).map_err(|error| error.to_string());
    let restarted = supervisor::current_restart().is_some();
    let offer = match decide(read, &show.event().settings.name, wall_now_s, restarted) {
        Decision::Offer(offer) => {
            tracing::info!(
                slot = offer.save.slot,
                cue = offer.save.cue,
                auto = offer.auto,
                "set à reprendre"
            );
            Some(offer)
        }
        Decision::Fresh(reason) => {
            if let (Some(reason), Some(log)) = (reason, log) {
                tracing::warn!(%reason, "pas de reprise du set");
                log.point(
                    Level::Warn,
                    "show.resume",
                    None,
                    Some("pas de reprise"),
                    refusal(&reason),
                );
            }
            None
        }
    };
    Some(AutosavePlugin { path, offer })
}

#[cfg(test)]
mod tests {
    use cf_show::persist::{RESUME_WINDOW_S, SAVE_VERSION};

    use super::*;

    const NOW: f64 = 1_800_000_000.0;

    fn save(event: &str, saved_at_s: f64) -> ShowSave {
        ShowSave {
            version: SAVE_VERSION,
            event_name: event.to_owned(),
            saved_at_s,
            seed: 1,
            slot: 1,
            cue: 2,
            cue_elapsed_s: 10.0,
            elapsed_s: 100.0,
            armed_slot: None,
            macros: Vec::new(),
        }
    }

    #[test]
    fn a_restart_resumes_at_once_a_manual_launch_only_offers() {
        let fresh = save("Soirée", NOW - 20.0);
        assert_eq!(
            decide(Ok(Some(fresh.clone())), "Soirée", NOW, true),
            Decision::Offer(ResumeOffer {
                save: fresh.clone(),
                auto: true
            })
        );
        assert_eq!(
            decide(Ok(Some(fresh.clone())), "Soirée", NOW, false),
            Decision::Offer(ResumeOffer {
                save: fresh,
                auto: false
            })
        );
    }

    #[test]
    fn another_event_a_stale_save_or_a_broken_file_start_fresh_with_a_reason() {
        let other = decide(Ok(Some(save("Autre", NOW - 20.0))), "Soirée", NOW, true);
        assert!(
            matches!(&other, Decision::Fresh(Some(reason)) if reason.contains("Autre")),
            "{other:?}"
        );
        let stale = save("Soirée", NOW - RESUME_WINDOW_S - 1.0);
        assert!(matches!(
            decide(Ok(Some(stale)), "Soirée", NOW, true),
            Decision::Fresh(Some(_))
        ));
        assert!(matches!(
            decide(Err("illisible".into()), "Soirée", NOW, false),
            Decision::Fresh(Some(_))
        ));
        assert_eq!(
            decide(Ok(None), "Soirée", NOW, false),
            Decision::Fresh(None),
            "premier lancement : rien à dire"
        );
        assert!(matches!(
            decide(Ok(None), "Soirée", NOW, true),
            Decision::Fresh(Some(_))
        ));
    }
}

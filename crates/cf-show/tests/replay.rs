//! Rejeu déterministe (étape 5) : un set simulé, enregistré puis rejoué, donne la même trace image par image ; un
//! écart injecté est trouvé à la bonne image ; trous, troncature et version future sont signalés proprement.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "fichier de test : les aides hors #[test] peuvent échouer bruyamment"
)]

mod director_rig;
mod replay_rig;

use cf_control::{Action, DjIndex, Switch};
use cf_show::load::LoadedShow;
use cf_show::persist::ShowSave;
use cf_show::replay::{Gap, Outcome, Recording, ReplayError, ReplayReport, SegmentStart, replay};
use director_rig::{assets, cue, event, library, slot, titles};
use rand_core::SeedableRng;
use rand_pcg::Pcg32;
use replay_rig::{Live, any_action};

const SEED: u64 = 77;

fn montee_auto() -> LoadedShow {
    LoadedShow::load(&assets().join("shows/montee-auto.ron"), &library()).unwrap()
}

fn two_slots() -> LoadedShow {
    let a = [
        cue("a0", "niveau-1-ville", "Cut", "After(seconds: 40.0)"),
        cue("a1", "niveau-3-envol", "OnDrop", "Bars(bars: 16)"),
        cue("a2", "niveau-5-cosmos", "OnPhrase", "Manual"),
    ]
    .concat();
    let b = [
        cue("b0", "niveau-2-rues", "Cut", "After(seconds: 30.0)"),
        cue("b1", "niveau-4-meteores", "Fade(bars: 2)", "Manual"),
    ]
    .concat();
    event(&format!("{}{}", slot("a", "Semi", "", &a), slot("b", "Auto", "", &b)))
}

fn replayed(bytes: Vec<u8>, show: &LoadedShow) -> ReplayReport {
    let recording = Recording::from_bytes(bytes).unwrap();
    replay::<Pcg32>(&recording, show.clone(), titles())
}

/// Dix minutes de montée automatique avec un opérateur et un monde actifs.
fn ten_minutes(show: &LoadedShow) -> Vec<u8> {
    let mut live = Live::new(show, titles(), SEED);
    let mut rng = Pcg32::seed_from_u64(5);
    for i in 0..36_000u64 {
        let actions: Vec<Action> = if i % 97 == 0 {
            vec![any_action(&mut rng)]
        } else {
            Vec::new()
        };
        live.frame(&actions, &[]);
    }
    live.finish()
}

#[test]
fn a_simulated_set_replays_identically() {
    let show = montee_auto();
    let bytes = ten_minutes(&show);
    let report = replayed(bytes, &show);
    assert!(report.complete, "marque de fin présente");
    assert_eq!(report.frames, 36_000);
    assert_eq!(report.segments.len(), 1);
    let segment = &report.segments[0];
    assert_eq!(segment.outcome, Outcome::Identical, "{:?}", report.first_divergence());
    assert_eq!(segment.replayed, 36_000);
    assert!(report.identical());
}

#[test]
fn the_budget_holds_about_15_mb_per_hour() {
    let show = montee_auto();
    let bytes = ten_minutes(&show);
    let per_hour_mb = bytes.len() as f64 * 6.0 / 1e6;
    assert!(per_hour_mb < 20.0, "{per_hour_mb:.1} Mo/h");
}

#[test]
fn reset_and_resume_start_replayable_segments() {
    let show = two_slots();
    let mut live = Live::new(&show, titles(), SEED);
    for _ in 0..3_000 {
        live.frame(&[], &[]);
    }
    live.reset(1);
    for i in 0..3_000 {
        let actions = if i == 100 {
            vec![Action::ArmDj(DjIndex(0)), Action::Hold(Switch::On)]
        } else {
            vec![]
        };
        live.frame(&actions, &[]);
    }
    let save = ShowSave::capture("Banc d'essai", live.director.state(), SEED, 0.0);
    live.resume(&save);
    for _ in 0..3_000 {
        live.frame(&[Action::Go], &[]);
    }
    let report = replayed(live.finish(), &show);
    let starts: Vec<_> = report.segments.iter().map(|s| s.start.clone()).collect();
    assert!(matches!(
        starts.as_slice(),
        [
            SegmentStart::Open { slot: 0 },
            SegmentStart::Open { slot: 1 },
            SegmentStart::Resume(_)
        ]
    ));
    for segment in &report.segments {
        assert_eq!(segment.outcome, Outcome::Identical, "{segment:?}");
        assert_eq!(segment.replayed, 3_000);
    }
}

#[test]
fn an_injected_divergence_is_found_at_its_frame() {
    let show = two_slots();
    let mut live = Live::new(&show, titles(), SEED);
    for i in 0..2_000u64 {
        // L'action donnée au chef à l'image 1 234 n'est pas enregistrée.
        let hidden = if i == 1_234 { vec![Action::Go] } else { vec![] };
        live.frame(&[], &hidden);
    }
    let report = replayed(live.finish(), &show);
    let divergence = report.first_divergence().expect("écart trouvé");
    assert_eq!(divergence.frame, 1_234);
    assert_eq!(divergence.global_frame, 1_234);
    assert!((divergence.now - 1_235.0 / 60.0).abs() < 1e-3, "{}", divergence.now);
    assert!(
        divergence.fields.iter().any(|f| f.starts_with("cue ")),
        "le cue appelé diverge : {divergence:?}"
    );
    assert!(divergence.detail.contains("pending"), "{}", divergence.detail);
    assert_eq!(report.segments[0].replayed, 1_235, "le rejeu s'arrête au premier écart");
}

#[test]
fn a_future_version_is_refused_cleanly() {
    let show = two_slots();
    let mut live = Live::new(&show, titles(), SEED);
    live.frame(&[], &[]);
    let mut bytes = live.finish();
    bytes[8..10].copy_from_slice(&(cf_show::replay::FORMAT_VERSION + 1).to_le_bytes());
    let error = Recording::from_bytes(bytes).unwrap_err();
    assert_eq!(
        error,
        ReplayError::FutureVersion {
            found: cf_show::replay::FORMAT_VERSION + 1,
            supported: cf_show::replay::FORMAT_VERSION
        }
    );
    assert!(error.to_string().contains("plus récent"));
    assert_eq!(
        Recording::from_bytes(b"pas un enregistrement".to_vec()).unwrap_err(),
        ReplayError::NotARecording
    );
}

#[test]
fn a_skipped_block_stops_the_segment_where_it_was() {
    let show = two_slots();
    let mut live = Live::new(&show, titles(), SEED);
    live.drop_blocks = vec![3];
    for _ in 0..3_000 {
        live.frame(&[], &[]);
    }
    let report = replayed(live.finish(), &show);
    assert_eq!(report.segments.len(), 2);
    let first = &report.segments[0];
    assert_eq!(first.outcome, Outcome::Identical);
    assert_eq!(first.gap, Some(Gap::Skipped { blocks: 1 }));
    assert!(first.replayed > 100 && first.replayed < 3_000);
    assert!(matches!(report.segments[1].outcome, Outcome::NotReplayable(_)));
    assert!(report.identical(), "un trou n'est pas un écart");
}

#[test]
fn a_truncated_recording_replays_what_it_has() {
    let show = two_slots();
    let mut live = Live::new(&show, titles(), SEED);
    for _ in 0..2_000 {
        live.frame(&[], &[]);
    }
    let mut bytes = live.finish();
    bytes.truncate(bytes.len() - 50);
    let report = replayed(bytes, &show);
    assert!(!report.complete);
    assert_eq!(report.segments[0].outcome, Outcome::Identical);
    assert_eq!(report.segments[0].gap, Some(Gap::Truncated));
}

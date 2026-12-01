//! L'enregistreur des entrées dans une application Bevy sans GPU (60 i/s, temps manuel) : le fichier écrit se rejoue
//! à l'identique (actions, reset), et un canal bouché fait sauter des blocs sans jamais bloquer une image.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use cf_control::{Action, Level, MacroIndex, TimedAction};
use cf_show::load::{LoadedShow, LookLibrary};
use cf_show::replay::{FORMAT_VERSION, InputRecorder, Outcome, RecordStats, Recording, SegmentStart, replay};
use rand_pcg::Pcg32;

use super::*;
use crate::controls::tests::controls_app_with;
use crate::controls::{ControlAction, ControllerLibrary, ControlsConfig, MidiChoice};
use crate::show::ShowPlugin;
use crate::sim::SimReset;

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn demo() -> LoadedShow {
    let library = LookLibrary::load_dir(&assets().join("looks")).expect("looks livrés");
    LoadedShow::load(&assets().join("shows/demo.ron"), &library).expect("show de démonstration")
}

fn app(install: impl FnOnce(&mut App)) -> App {
    let config = ControlsConfig {
        user_profile_path: None,
        midi: MidiChoice::Off,
        library: ControllerLibrary::default(),
    };
    let mut app = controls_app_with(config, |app| {
        app.add_plugins(ShowPlugin::new(demo()));
        install(app);
    });
    app.update();
    app
}

fn act(app: &mut App, action: Action) {
    app.world_mut()
        .write_message(ControlAction(TimedAction { time_s: 0.0, action }));
}

#[test]
fn a_recorded_app_session_replays_identically() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let path = dir.path().join("inputs.cfrec");
    let header = RecordingHeader {
        version: FORMAT_VERSION,
        app_version: "test".to_owned(),
        started_utc: String::new(),
        show_path: None,
        event_name: "Démo".to_owned(),
        event_hash: 0,
        assets_hash: 0,
        seed: 0,
    };
    let plugin = InputRecordPlugin {
        path: path.clone(),
        header,
    };
    let mut app = app(|app| {
        app.add_plugins(plugin);
    });
    for i in 0..600u32 {
        match i {
            120 => act(&mut app, Action::Go),
            200 => act(&mut app, Action::ForceDrop),
            250..=300 => act(
                &mut app,
                Action::Macro {
                    index: MacroIndex(2),
                    value: Level::Shift(0.01),
                },
            ),
            360 => {
                app.world_mut().write_message(SimReset);
            }
            _ => {}
        }
        app.update();
    }
    let frames = app.world().resource::<RecordStatus>().snapshot().frames;
    app.world_mut().write_message(AppExit::Success);
    app.update();
    drop(app); // attend le fil d'écriture
    let recording = Recording::open(&path).expect("fichier écrit");
    let report = replay::<Pcg32>(&recording, demo(), cf_show::drop::DropTitles::empty());
    assert!(report.complete, "marque de fin écrite à la fermeture");
    assert_eq!(report.frames, frames + 1, "plus l'image de la fermeture");
    assert!(frames >= 590, "{frames} images enregistrées");
    let starts: Vec<_> = report.segments.iter().map(|s| s.start.clone()).collect();
    assert_eq!(starts, [SegmentStart::Open { slot: 0 }, SegmentStart::Open { slot: 0 }]);
    for segment in &report.segments {
        assert_eq!(segment.outcome, Outcome::Identical, "{segment:?}");
    }
}

#[test]
fn a_clogged_channel_skips_blocks_without_blocking_a_frame() {
    // Personne ne lit le canal : le disque « ne suit pas ».
    let (tx, _rx) = crossbeam_channel::bounded(4);
    let (_back_tx, back) = crossbeam_channel::bounded(8);
    let stats = Arc::new(RecordStats::default());
    let recorder = InputRecorder::new(tx, back, Arc::clone(&stats));
    let mut app = app(|app| install_recorder(app, recorder));
    for _ in 0..3_600 {
        app.update();
    }
    assert!(stats.blocks_skipped.load(Ordering::Relaxed) > 5);
    assert!(stats.frames.load(Ordering::Relaxed) >= 3_590);
}

//! Sauvegarde continue et reprise dans une application Bevy minimale (60 i/s, temps manuel).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use cf_show::load::{LoadedShow, LookLibrary};
use cf_show::persist::{SAVE_VERSION, read_save_file};

use super::*;
use crate::controls::tests::controls_app_with;
use crate::controls::{ControllerLibrary, ControlsConfig, MidiChoice};
use crate::show::ShowPlugin;

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn demo() -> LoadedShow {
    let library = LookLibrary::load_dir(&assets().join("looks")).expect("looks livrés");
    LoadedShow::load(&assets().join("shows/demo.ron"), &library).expect("show de démonstration")
}

#[derive(Resource, Default)]
struct Runs(Vec<RunOrder>);

fn collect_runs(mut orders: MessageReader<RunOrder>, mut runs: ResMut<Runs>) {
    runs.0.extend(orders.read().copied());
}

/// Ce qu'a reçu le fil d'écriture, et sur quel fil.
type Seen = Receiver<(Option<String>, SaveJob)>;

fn observed_writer() -> (SaveWriter, Seen) {
    let (tx, rx) = mpsc::channel();
    let writer = SaveWriter::with_sink(move |job| {
        let name = std::thread::current().name().map(str::to_owned);
        let _ = tx.send((name, job));
    })
    .expect("fil d'écriture");
    (writer, rx)
}

fn app_with(writer: SaveWriter, offer: Option<ResumeOffer>, sequenced: bool) -> App {
    let config = ControlsConfig {
        user_profile_path: None,
        midi: MidiChoice::Off,
        library: ControllerLibrary::default(),
    };
    let mut app = controls_app_with(config, |app| {
        app.add_plugins(ShowPlugin::new(demo()))
            .init_resource::<Runs>()
            .add_systems(Update, collect_runs.after(CfSet::Show));
        if sequenced {
            app.insert_resource(RunSequenced).insert_resource(RunPhase {
                phase: Phase::Waiting,
                progress: 0.0,
            });
        }
        install(app, writer, offer);
    });
    app.update();
    app
}

fn save_at(slot: usize, cue: usize) -> ShowSave {
    ShowSave {
        version: SAVE_VERSION,
        event_name: demo().event().settings.name.clone(),
        saved_at_s: wall_now_s() - 30.0,
        seed: 7,
        slot,
        cue,
        cue_elapsed_s: 12.0,
        elapsed_s: 40.0,
        armed_slot: None,
        macros: Vec::new(),
    }
}

fn run_seconds(app: &mut App, seconds: f32) {
    for _ in 0..(seconds * 60.0).round() as u32 {
        app.update();
    }
}

fn shown(app: &App) -> (usize, usize) {
    let show = &app.world().resource::<CurrentShow>().0;
    (show.slot, show.cue)
}

#[test]
fn the_show_is_saved_every_five_seconds_and_never_on_the_frame_thread() {
    let (writer, seen) = observed_writer();
    let mut app = app_with(writer, None, false);
    run_seconds(&mut app, 11.0);
    drop(app); // attend le fil : tous les ordres postés sont exécutés
    let jobs: Vec<_> = seen.try_iter().collect();
    let writes = jobs.iter().filter(|(_, job)| matches!(job, SaveJob::Write(_))).count();
    assert_eq!(writes, 2, "une sauvegarde toutes les 5 s : {jobs:?}");
    for (thread, _) in &jobs {
        assert_eq!(thread.as_deref(), Some(WRITER_THREAD), "toute l'I/O sur le fil dédié");
    }
    let names: Vec<_> = jobs
        .iter()
        .filter_map(|(_, job)| match job {
            SaveJob::Write(save) => Some(save.event_name.as_str()),
            SaveJob::Clear => None,
        })
        .collect();
    assert_eq!(names, ["Démo cyber-funk"; 2]);
}

#[test]
fn nothing_is_saved_before_the_show_is_armed_and_a_stop_clears_the_save() {
    let (writer, seen) = observed_writer();
    let mut app = app_with(writer, None, true);
    run_seconds(&mut app, 6.0);
    assert!(seen.try_recv().is_err(), "attente : rien à sauvegarder");
    app.world_mut().resource_mut::<RunPhase>().phase = Phase::Running;
    run_seconds(&mut app, 5.5);
    app.world_mut().resource_mut::<RunPhase>().phase = Phase::Stopping;
    run_seconds(&mut app, 6.0);
    drop(app);
    let jobs: Vec<_> = seen.try_iter().map(|(_, job)| job).collect();
    assert!(
        matches!(jobs.as_slice(), [SaveJob::Write(_), SaveJob::Clear]),
        "{jobs:?}"
    );
}

#[test]
fn a_clean_exit_clears_the_save_but_an_error_exit_keeps_it() {
    let (writer, seen) = observed_writer();
    let mut app = app_with(writer, None, false);
    app.world_mut().write_message(AppExit::from_code(75));
    app.update();
    app.world_mut().write_message(AppExit::Success);
    app.update();
    drop(app);
    let jobs: Vec<_> = seen.try_iter().map(|(_, job)| job).collect();
    assert_eq!(
        jobs,
        vec![SaveJob::Clear],
        "une seule demande, celle de la sortie propre"
    );
}

#[test]
fn after_a_supervisor_restart_the_set_resumes_at_once_at_the_saved_cue() {
    let (writer, _seen) = observed_writer();
    let offer = ResumeOffer {
        save: save_at(1, 1),
        auto: true,
    };
    let app = app_with(writer, Some(offer), true);
    assert_eq!(shown(&app), (1, 1));
    assert_eq!(
        app.world().resource::<Runs>().0,
        vec![RunOrder::Resume],
        "le monde saute l'ouverture"
    );
    assert!(!app.world().contains_resource::<ResumeOffer>());
    let director = app.world().resource::<ShowRuntime>().director();
    assert_eq!(director.seed(), 7, "graine de la sauvegarde");
}

#[test]
fn a_manual_launch_only_offers_the_resume_until_the_operator_clicks() {
    let (writer, _seen) = observed_writer();
    let offer = ResumeOffer {
        save: save_at(1, 0),
        auto: false,
    };
    let mut app = app_with(writer, Some(offer), true);
    run_seconds(&mut app, 1.0);
    assert_eq!(shown(&app), (0, 0), "proposée, pas imposée");
    assert!(app.world().contains_resource::<ResumeOffer>());
    app.world_mut().write_message(ResumeRequest);
    app.update();
    assert_eq!(shown(&app), (1, 0));
    assert_eq!(app.world().resource::<Runs>().0, vec![RunOrder::Resume]);
}

#[test]
fn a_declined_stale_offer_or_a_missing_cue_leaves_the_show_from_the_start() {
    let (writer, _seen) = observed_writer();
    let offer = ResumeOffer {
        save: save_at(1, 0),
        auto: false,
    };
    let mut app = app_with(writer, Some(offer), true);
    app.world_mut().write_message(ResumeDecline);
    app.update();
    assert!(!app.world().contains_resource::<ResumeOffer>());
    assert_eq!(shown(&app), (0, 0));

    // L'opérateur démarre normalement : la proposition devient caduque.
    let (writer, _seen) = observed_writer();
    let offer = ResumeOffer {
        save: save_at(1, 0),
        auto: false,
    };
    let mut app = app_with(writer, Some(offer), true);
    app.world_mut().resource_mut::<RunPhase>().phase = Phase::Starting;
    app.update();
    assert!(!app.world().contains_resource::<ResumeOffer>());

    // Événement modifié depuis : le cue sauvegardé n'existe plus, la reprise est refusée sans rien casser.
    let (writer, _seen) = observed_writer();
    let offer = ResumeOffer {
        save: save_at(1, 99),
        auto: true,
    };
    let app = app_with(writer, Some(offer), true);
    assert_eq!(shown(&app), (0, 0));
    assert_eq!(app.world().resource::<Runs>().0, Vec::<RunOrder>::new());
    assert!(!app.world().contains_resource::<ResumeOffer>());
}

#[test]
fn capture_write_read_and_resume_land_on_the_same_slot_and_cue() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let path = dir.path().join("sous-dossier").join("reprise.ron");
    let mut app = app_with(SaveWriter::spawn(path.clone()).expect("fil"), None, false);
    // Un DJ plus loin, pour que la reprise ait quelque chose à retrouver.
    app.world_mut()
        .resource_mut::<ShowRuntime>()
        .director_mut()
        .resume(1, 1, 3.0);
    run_seconds(&mut app, 5.5);
    let before = shown(&app);
    drop(app);
    let save = read_save_file(&path).expect("lecture").expect("sauvegarde écrite");
    assert_eq!((save.slot, save.cue), before);
    save.check(&save.event_name, wall_now_s()).expect("reprenable");

    let (writer, _seen) = observed_writer();
    let app = app_with(writer, Some(ResumeOffer { save, auto: true }), true);
    assert_eq!(shown(&app), before);
}

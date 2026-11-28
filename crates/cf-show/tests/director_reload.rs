//! Rechargement à chaud d'un look (J8-03) : le cue en cours reste le même, ses portes prennent la version éditée,
//! une forme différente de l'événement est refusée sans rien changer.

#![allow(clippy::expect_used, clippy::panic, reason = "fichier de test")]

use std::path::Path;

use cf_analysis::AudioFeatures;
use cf_show::director::{DirectorError, ShowDirector, ShowInput};
use cf_show::drop::DropTitles;
use cf_show::load::{LoadedShow, LookLibrary};
use cf_show::model::{Look, LookId};
use rand_pcg::Pcg32;

fn library() -> LookLibrary {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    LookLibrary::load_dir(&assets.join("looks")).expect("looks")
}

fn demo() -> LoadedShow {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    LoadedShow::load(&assets.join("shows/demo.ron"), &library()).expect("show")
}

fn run(director: &mut ShowDirector<Pcg32>, seconds: f32) {
    let audio = AudioFeatures::NEUTRAL;
    let mut now = 0.0_f64;
    while now < f64::from(seconds) {
        let input = ShowInput {
            dt: 1.0 / 60.0,
            now,
            local_time_s: 0.0,
            audio: &audio,
            real_drop: false,
            actions: &[],
        };
        director.update(&input);
        now += 1.0 / 60.0;
    }
}

fn first_look(show: &LoadedShow) -> Look {
    let cue = &show.event().slots[0].cues[0];
    show.look(&cue.look).expect("look du cue").look.clone()
}

#[test]
fn an_edited_look_reaches_the_gates_without_leaving_the_cue() {
    let mut show = demo();
    let mut director = ShowDirector::<Pcg32>::new(&show, DropTitles::empty(), 1).expect("chef");
    run(&mut director, 5.0);
    let (slot, cue) = (director.state().slot, director.state().cue);

    let mut edited = first_look(&show);
    edited.gates.stunt_gap_scale = if (edited.gates.stunt_gap_scale - 3.0).abs() < 0.5 {
        0.5
    } else {
        3.0
    };
    let wanted = edited.gates.stunt_gap_scale;
    show.replace_look(edited).expect("look valide");
    director.reload_looks(&show).expect("même forme");
    // Publié tout de suite, avant la moindre image : en Préparation le show ne tourne pas.
    let at_once = director.state().gates().stunt_gap_scale;
    assert!((at_once - wanted).abs() < 0.05, "porte à {at_once}, attendu {wanted}");
    run(&mut director, 20.0);

    assert_eq!(
        (director.state().slot, director.state().cue),
        (slot, cue),
        "le cue ne change pas"
    );
    let got = director.state().gates().stunt_gap_scale;
    assert!((got - wanted).abs() < 0.05, "porte à {got}, attendu {wanted}");
}

#[test]
fn an_invalid_look_is_refused_with_its_path_and_changes_nothing() {
    let mut show = demo();
    let before = first_look(&show);
    let mut bad = before.clone();
    bad.gates.flight_rate = 99.0;
    let issues = show.replace_look(bad).expect_err("hors plage");
    assert!(issues.iter().any(|i| i.path.contains("flight_rate")), "{issues:?}");
    assert_eq!(first_look(&show), before);
}

#[test]
fn a_look_the_event_does_not_know_cannot_be_added_by_editing() {
    let mut show = demo();
    let mut stranger = first_look(&show);
    stranger.id = LookId::new("inconnu").expect("identifiant valide");
    assert!(show.replace_look(stranger).is_err());
}

#[test]
fn a_changed_shape_is_refused() {
    let show = demo();
    let mut director = ShowDirector::<Pcg32>::new(&show, DropTitles::empty(), 1).expect("chef");
    let mut event = show.event().clone();
    event.slots[0].cues.pop();
    let smaller = LoadedShow::new(event, &library(), "test").expect("valide");
    assert_eq!(director.reload_looks(&smaller), Err(DirectorError::ShapeChanged));
}

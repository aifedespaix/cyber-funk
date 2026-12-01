//! Coût de l'enregistrement sur le fil d'image (mesure, pas un critère : `#[ignore]`) :
//! `cargo test -p cf-show --release --test replay_cost -- --ignored --nocapture`.
//! Compare 30 min de show simulé (60 i/s, actions, monde) avec et sans enregistreur, et donne la taille en Mo/h.

#![allow(
    clippy::unwrap_used,
    clippy::print_stderr,
    reason = "mesure manuelle : les chiffres vont sur la console"
)]

mod director_rig;
mod replay_rig;

use std::time::Instant;

use cf_analysis::AudioFeatures;
use cf_show::director::{ShowDirector, ShowEvent, ShowInput};
use cf_show::load::LoadedShow;
use cf_show::replay::{Fingerprint, ShowAudio};
use director_rig::{assets, library, titles};
use rand_pcg::Pcg32;
use replay_rig::{DT, Live};

const FRAMES: u64 = 108_000;

#[test]
#[ignore = "mesure manuelle"]
fn recording_cost_per_frame() {
    let show = LoadedShow::load(&assets().join("shows/montee-auto.ron"), &library()).unwrap();
    // Sans enregistreur : le chef seul.
    let mut director: ShowDirector<Pcg32> = ShowDirector::new(&show, titles(), 1).unwrap();
    let mut music = cf_show::sim::SyntheticMusic::club(126.0, true);
    let mut events: Vec<ShowEvent> = Vec::new();
    let start = Instant::now();
    for i in 0..FRAMES {
        let heard = music.frame(DT);
        director.update(&ShowInput {
            dt: DT,
            now: i as f64 / 60.0,
            local_time_s: 80_000.0,
            audio: &heard.audio,
            real_drop: false,
            actions: &[],
        });
        events.clear();
        events.extend(director.drain_events());
    }
    let bare = start.elapsed().as_secs_f64() / FRAMES as f64;
    // L'empreinte seule (le gros du coût).
    let start = Instant::now();
    let mut sink = 0u64;
    for _ in 0..FRAMES {
        sink ^= Fingerprint::of(director.state(), &events).total;
        sink ^= u64::from(ShowAudio::capture(&AudioFeatures::NEUTRAL).intensity_q);
    }
    let fingerprint = start.elapsed().as_secs_f64() / FRAMES as f64;
    // Avec enregistreur complet (banc : monde, guichet, encodage, blocs).
    let mut live = Live::new(&show, titles(), 1);
    let start = Instant::now();
    for _ in 0..FRAMES {
        live.frame(&[], &[]);
    }
    let recorded = start.elapsed().as_secs_f64() / FRAMES as f64;
    let bytes = live.finish().len();
    eprintln!(
        "chef seul {:.1} µs/image ; empreinte {:.1} µs/image ; chef + monde simulé + enregistrement {:.1} µs/image ; \
         {:.2} Mo pour 30 min → {:.1} Mo/h ({sink:x})",
        bare * 1e6,
        fingerprint * 1e6,
        recorded * 1e6,
        bytes as f64 / 1e6,
        bytes as f64 * 2.0 / 1e6
    );
}

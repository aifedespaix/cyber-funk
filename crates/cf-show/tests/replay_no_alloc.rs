//! L'enregistrement des entrées n'alloue pas par image en régime établi (règle 4) : capture de l'audio, lecture de la
//! bande, encodage, empreinte et expédition des blocs pleins tournent sous `assert_no_alloc`. Et un canal plein fait
//! sauter un bloc (compté), jamais attendre.

#![allow(
    clippy::unwrap_used,
    reason = "fichier de test : les aides hors #[test] peuvent échouer bruyamment"
)]

mod director_rig;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use cf_analysis::AudioFeatures;
use cf_control::{Action, Level, MacroIndex};
use cf_show::director::{Order, ShowDirector, ShowEvent, ShowInput};
use cf_show::replay::{Fingerprint, FrameInput, InputRecorder, RecordStats, SegmentStart, ShowAudio, local_ms};
use director_rig::{DT, cue, event, slot, titles};
use rand_pcg::Pcg32;

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn recording_frames_never_allocate_and_a_full_channel_skips_a_block() {
    let cues = [
        cue("c0", "ville-qui-monte", "Cut", "After(seconds: 10000.0)"),
        cue("c1", "niveau-5-cosmos", "Cut", "Manual"),
    ]
    .concat();
    let show = event(&slot("a", "Semi", "", &cues));
    let mut director: ShowDirector<Pcg32> = ShowDirector::new(&show, titles(), 3).unwrap();
    // Personne ne lit le canal (disque bloqué) : il se remplit, puis les blocs sont sautés.
    let (tx, _rx) = crossbeam_channel::bounded(4);
    let (_back_tx, back) = crossbeam_channel::bounded(8);
    let stats = Arc::new(RecordStats::default());
    let mut recorder = InputRecorder::new(tx, back, Arc::clone(&stats));
    recorder.segment(&SegmentStart::Open { slot: 0 });
    let knob = [Action::Macro {
        index: MacroIndex(1),
        value: Level::Shift(0.01),
    }];
    let mut audio = AudioFeatures {
        live: true,
        bpm: Some(128.0),
        intensity: 0.5,
        ..AudioFeatures::NEUTRAL
    };
    let mut events: Vec<ShowEvent> = Vec::with_capacity(64);
    let mut now = 0.0;
    let mut frame = |i: u64, guarded: bool| {
        now += f64::from(DT);
        audio.kick = i.is_multiple_of(28);
        audio.count += u32::from(audio.kick);
        audio.beat = f64::from(audio.count) + (i % 28) as f64 / 28.0;
        // Un potard tourné en continu : une action par image.
        let actions: &[Action] = &knob;
        let mut step = || {
            let compact = ShowAudio::capture(&audio);
            let seen = compact.apply_to(&audio);
            let local = local_ms(80_000.0 + now);
            recorder.begin_frame(&FrameInput {
                dt: DT,
                now,
                local_ms: local,
                audio: compact,
                real_drop: false,
                actions,
                tape: director.tape(),
            });
            director.update(&ShowInput {
                dt: DT,
                now,
                local_time_s: f64::from(local) / 1000.0,
                audio: &seen,
                real_drop: false,
                actions,
            });
            events.clear();
            events.extend(director.drain_events());
            let fp = Fingerprint::of(director.state(), &events);
            recorder.end_frame(director.density_gate(), &fp);
            director.take(Order::SkipShot);
            director.freshness_mut().mark("shot:poursuite", now);
        };
        if guarded {
            assert_no_alloc(&mut step);
        } else {
            step();
        }
    };
    for i in 0..600 {
        frame(i, false);
    }
    for i in 600..18_600 {
        frame(i, true);
    }
    assert!(
        stats.blocks_skipped.load(Ordering::Relaxed) > 10,
        "canal plein : blocs sautés"
    );
    assert_eq!(stats.frames.load(Ordering::Relaxed), 18_600);
}

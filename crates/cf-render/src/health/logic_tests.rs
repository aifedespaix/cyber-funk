//! Golden des états du voyant : une soirée qui va bien, puis chaque panne seule, puis un cumul.

use std::fmt::Write as _;

use super::*;

/// Une soirée qui va bien : 60 i/s, audio vivant, un contrôleur, sauvegarde fraîche, image mesurée, enregistrement actif.
fn healthy() -> HealthInputs {
    HealthInputs {
        frames: Some(FrameInputs {
            fps: 60.0,
            p99_ms: 22.0,
        }),
        audio: Some(AudioInputs {
            analysis_running: true,
            capture_lost: false,
            live: true,
            show_running: true,
            recent_underruns: 0,
            recent_device_errors: 0,
        }),
        midi: Some(MidiInputs {
            wanted: true,
            running: true,
            connected: 1,
            max_connected: 1,
        }),
        last_stall_s: None,
        autosave: Some(AutosaveInputs {
            armed: true,
            age_s: Some(3.0),
            skipped: 0,
            write_errors: 0,
        }),
        lock: Some(LockInputs {
            measuring: true,
            engaged: false,
            blind: false,
        }),
        record: Some(RecordInputs::default()),
    }
}

#[allow(
    clippy::too_many_lines,
    clippy::semicolon_if_nothing_returned,
    reason = "table de scénarios : une ligne par panne, chaque fermeture est une affectation"
)]
fn scenarios() -> Vec<(&'static str, HealthInputs)> {
    let h = healthy();
    let mut out = vec![("tout va bien", h)];
    let mut push = |name, edit: &dyn Fn(&mut HealthInputs)| {
        let mut inputs = healthy();
        edit(&mut inputs);
        out.push((name, inputs));
    };
    push("images lentes (45 i/s)", &|i| {
        i.frames = Some(FrameInputs {
            fps: 45.0,
            p99_ms: 30.0,
        })
    });
    push("à-coups (p99 120 ms)", &|i| {
        i.frames = Some(FrameInputs {
            fps: 58.0,
            p99_ms: 120.0,
        })
    });
    push("mesure des images pas prête", &|i| i.frames = None);
    push("analyse arrêtée", &|i| {
        i.audio = i.audio.map(|a| AudioInputs {
            analysis_running: false,
            ..a
        });
    });
    push("micro perdu", &|i| {
        i.audio = i.audio.map(|a| AudioInputs {
            capture_lost: true,
            live: false,
            ..a
        });
    });
    push("sous-alimentations", &|i| {
        i.audio = i.audio.map(|a| AudioInputs {
            recent_underruns: 3,
            recent_device_errors: 1,
            ..a
        });
    });
    push("silence pendant le show", &|i| {
        i.audio = i.audio.map(|a| AudioInputs { live: false, ..a })
    });
    push("silence en attente (normal)", &|i| {
        i.audio = i.audio.map(|a| AudioInputs {
            live: false,
            show_running: false,
            ..a
        });
    });
    push("contrôleur débranché", &|i| {
        i.midi = i.midi.map(|m| MidiInputs { connected: 0, ..m })
    });
    push("clavier seul (--no-midi)", &|i| {
        i.midi = Some(MidiInputs {
            wanted: false,
            running: false,
            connected: 0,
            max_connected: 0,
        });
    });
    push("MIDI impossible", &|i| {
        i.midi = i.midi.map(|m| MidiInputs {
            running: false,
            connected: 0,
            ..m
        })
    });
    push("gel il y a 40 s", &|i| i.last_stall_s = Some(40.0));
    push("gel il y a 10 min (oublié)", &|i| i.last_stall_s = Some(600.0));
    push("sauvegarde en retard (20 s)", &|i| {
        i.autosave = i.autosave.map(|a| AutosaveInputs { age_s: Some(20.0), ..a });
    });
    push("sauvegarde perdue (90 s, échecs)", &|i| {
        i.autosave = i.autosave.map(|a| AutosaveInputs {
            age_s: Some(90.0),
            write_errors: 2,
            ..a
        });
    });
    push("sauvegarde au repos (show en attente)", &|i| {
        i.autosave = i.autosave.map(|a| AutosaveInputs {
            armed: false,
            age_s: None,
            ..a
        });
    });
    push("répétition (pas de sauvegarde)", &|i| i.autosave = None);
    push("plafond engagé", &|i| {
        i.lock = i.lock.map(|l| LockInputs { engaged: true, ..l })
    });
    push("verrou aveugle", &|i| {
        i.lock = i.lock.map(|l| LockInputs {
            blind: true,
            engaged: true,
            ..l
        })
    });
    push("enregistrement : blocs sautés", &|i| {
        i.record = Some(RecordInputs {
            recent_skipped: 2,
            skipped: 2,
            ..RecordInputs::default()
        });
    });
    push("enregistrement en échec", &|i| {
        i.record = Some(RecordInputs {
            write_errors: 1,
            stopped: true,
            ..RecordInputs::default()
        });
    });
    push("pas d'enregistrement", &|i| i.record = None);
    push("soirée difficile (cumul)", &|i| {
        i.frames = Some(FrameInputs {
            fps: 25.0,
            p99_ms: 140.0,
        });
        i.audio = i.audio.map(|a| AudioInputs {
            recent_underruns: 1,
            ..a
        });
        i.lock = i.lock.map(|l| LockInputs { engaged: true, ..l });
        i.last_stall_s = Some(5.0);
    });
    out
}

#[test]
fn golden_states() {
    let mut text = String::new();
    for (name, inputs) in scenarios() {
        let _ = writeln!(text, "## {name}\n{}\n", assess(&inputs));
    }
    insta::assert_snapshot!(text);
}

#[test]
fn the_worst_cause_wins_and_comes_first() {
    for (name, inputs) in scenarios() {
        let health = assess(&inputs);
        let worst = health.causes.iter().map(|c| c.light).max().unwrap_or_default();
        assert_eq!(health.light, worst, "{name}");
        assert!(health.causes.windows(2).all(|w| w[0].light >= w[1].light), "{name}");
    }
}

#[test]
fn the_tracker_shows_red_at_once_and_waits_for_the_rest() {
    let mut tracker = HealthTracker::default();
    let orange = assess(&HealthInputs {
        last_stall_s: Some(1.0),
        ..healthy()
    });
    let red = assess(&HealthInputs {
        frames: Some(FrameInputs {
            fps: 10.0,
            p99_ms: 300.0,
        }),
        ..healthy()
    });
    let green = assess(&healthy());
    assert_eq!(tracker.update(0.0, green.clone()), None);
    // Orange : attend 2 s de tenue.
    assert_eq!(tracker.update(1.0, orange.clone()), None);
    assert_eq!(tracker.shown().light, Light::Green);
    assert_eq!(tracker.update(2.5, orange.clone()), None);
    assert_eq!(tracker.update(3.0, orange), Some(Light::Green));
    assert_eq!(tracker.shown().light, Light::Orange);
    // Rouge : tout de suite.
    assert_eq!(tracker.update(3.25, red), Some(Light::Orange));
    assert_eq!(tracker.shown().light, Light::Red);
    // Retour au vert : un vert fugace ne suffit pas.
    assert_eq!(tracker.update(3.5, green.clone()), None);
    assert_eq!(tracker.shown().light, Light::Red);
    assert_eq!(tracker.update(6.0, green), Some(Light::Red));
    assert_eq!(tracker.shown().light, Light::Green);
}

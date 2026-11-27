//! Ableton Link réel (J3-04, feature `link`) : la session démarre sans réseau ; deux sessions du même processus se
//! trouvent et partagent leur tempo (test ignoré par défaut : il demande le multicast du réseau local).

#![cfg(feature = "link")]
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "fichier de test")]

use std::time::{Duration, Instant};

use cf_control::{AblLinkSource, LinkClock, LinkSource};

#[test]
fn a_lone_session_starts_reports_its_tempo_and_is_not_a_source() {
    let mut clock = LinkClock::new(Box::new(AblLinkSource::new(120.0)));
    assert!(clock.is_enabled());
    assert_eq!(clock.peers(), 0);
    assert_eq!(clock.estimate(0.0), None, "sans pair, Link n'est pas une source");
    clock.set_enabled(false);
    assert!(!clock.is_enabled());
}

/// Protocole : deux sessions dans ce processus ; l'une propose 132 BPM, l'autre doit voir un pair et suivre le tempo, et
/// sa phase de mesure doit avancer au rythme de 132 BPM. `cargo test -p cf-control --features link -- --ignored`.
#[test]
#[ignore = "demande le multicast du réseau local"]
fn two_sessions_find_each_other_and_share_tempo_and_phase() {
    let mut leader = AblLinkSource::new(120.0);
    let mut follower = LinkClock::new(Box::new(AblLinkSource::new(90.0)));
    leader.set_enabled(true);
    let deadline = Instant::now() + Duration::from_secs(10);
    while follower.peers() == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(follower.peers() >= 1, "les deux sessions ne se sont pas trouvées");
    leader.propose_tempo(132.0);
    let mut seen = None;
    while Instant::now() < deadline {
        if let Some(estimate) = follower.estimate(0.0).filter(|e| (e.bpm - 132.0).abs() < 0.5) {
            seen = Some(estimate);
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let first = seen.expect("le tempo proposé n'est pas arrivé");
    std::thread::sleep(Duration::from_millis(1000));
    let second = follower.estimate(1.0).expect("estimation");
    // 132 BPM : 2,2 temps par seconde.
    assert!(
        (second.beat - first.beat - 2.2).abs() < 0.3,
        "{} -> {}",
        first.beat,
        second.beat
    );
}

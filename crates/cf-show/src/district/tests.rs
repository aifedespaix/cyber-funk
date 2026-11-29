//! Tests du gouverneur sur des séquences d'instantanés écrites à la main.

use super::{
    AFTER_DROP_BEATS, AFTER_DROP_BPM_RANGE, AFTER_DROP_FALLBACK_S, Decision, DistrictId, DistrictKind, Governor,
    GovernorSnapshot, MAX_DWELL_S, MIN_DWELL_S, StayReason, TRANSITION_MAX_S, TransitionKind,
};
use cf_analysis::Section;

const VARIANTS: [u8; DistrictKind::COUNT] = [6, 7, 8, 6, 6, 6, 6];

fn snap(now_s: f64) -> GovernorSnapshot {
    GovernorSnapshot {
        now_s,
        section: Section::Groove,
        section_changed: false,
        intensity: 0.5,
        bass: 0.5,
        high: 0.5,
        bpm: None,
        drop_imminent: false,
        drop_now: false,
        event_ended: false,
        show_present: true,
    }
}

fn calm(now_s: f64) -> GovernorSnapshot {
    GovernorSnapshot {
        section: Section::Calm,
        ..snap(now_s)
    }
}

fn is_change(d: Decision) -> bool {
    matches!(d, Decision::Change { .. })
}

/// Fait tourner le gouverneur une image par seconde et renvoie les (temps, décision) de changement.
fn run(gov: &mut Governor, secs: u32, make: impl Fn(f64) -> GovernorSnapshot) -> Vec<(f64, DistrictId)> {
    let mut out = Vec::new();
    for s in 0..secs {
        let t = f64::from(s);
        if let Decision::Change { to, .. } = gov.tick(&make(t)) {
            out.push((t, to));
        }
    }
    out
}

#[test]
fn jamais_en_peak() {
    let mut gov = Governor::new(1, VARIANTS);
    let changes = run(&mut gov, 20 * 60, |t| GovernorSnapshot {
        section: Section::Peak,
        ..snap(t)
    });
    assert_eq!(changes.len(), 0);
}

#[test]
fn jamais_avec_drop_imminent() {
    let mut gov = Governor::new(1, VARIANTS);
    let changes = run(&mut gov, 20 * 60, |t| GovernorSnapshot {
        drop_imminent: true,
        ..calm(t)
    });
    assert_eq!(changes.len(), 0);
}

#[test]
fn jamais_apres_un_drop() {
    // À 128 BPM, 8 mesures de 4 temps = 32 temps = 15 s (le brief écrit 30 s par erreur de calcul).
    let mut gov = Governor::new(1, VARIANTS);
    let drop_t = 200.0;
    for s in 0..200 {
        let _ = gov.tick(&GovernorSnapshot {
            bpm: Some(128.0),
            ..snap(f64::from(s))
        });
    }
    let first = (0..200u32)
        .map(|k| {
            let t = drop_t + f64::from(k) * 0.5;
            gov.tick(&GovernorSnapshot {
                drop_now: k == 0,
                bpm: Some(128.0),
                ..calm(t)
            })
        })
        .position(is_change)
        .map(|k| drop_t + k as f64 * 0.5);
    let first = first.expect("un changement finit par arriver");
    assert!(first - drop_t >= 15.0, "changement trop tôt : {first}");
    assert!(first - drop_t < 16.0, "changement trop tard : {first}");

    // Sans BPM : 16 s.
    let mut gov = Governor::new(2, VARIANTS);
    for s in 0..200 {
        let _ = gov.tick(&snap(f64::from(s)));
    }
    let first = (0..100u32)
        .map(|k| {
            gov.tick(&GovernorSnapshot {
                drop_now: k == 0,
                ..calm(drop_t + f64::from(k))
            })
        })
        .position(is_change)
        .map(|k| k as f64)
        .expect("un changement finit par arriver");
    assert!(first >= AFTER_DROP_FALLBACK_S);
    assert!(first < AFTER_DROP_FALLBACK_S + 1.0);
}

#[test]
fn temps_minimum_respecte() {
    let mut gov = Governor::new(3, VARIANTS);
    let changes = run(&mut gov, 200, calm);
    let first = changes.first().expect("un changement").0;
    assert!(first >= MIN_DWELL_S);
    assert!(first < MIN_DWELL_S + 1.0);
    let mut gov = Governor::new(3, VARIANTS);
    assert_eq!(
        gov.tick(&calm(0.0)),
        Decision::Stay {
            reason: StayReason::TooSoon
        }
    );
}

#[test]
fn temps_maximum() {
    let mut gov = Governor::new(4, VARIANTS);
    let changes = run(&mut gov, 600, snap);
    let first = changes.first().expect("un changement").0;
    assert!((MAX_DWELL_S..MAX_DWELL_S + 1.0).contains(&first), "{first}");
    // Avant, la fenêtre reste fermée.
    let mut gov = Governor::new(4, VARIANTS);
    assert_eq!(run(&mut gov, 470, snap).len(), 0, "pas de fenêtre avant le maximum");
}

#[test]
fn jamais_deux_fois_le_meme() {
    let mut gov = Governor::new(5, VARIANTS);
    let mut count = 0;
    let mut t = 0.0;
    let mut last_variant = [None; DistrictKind::COUNT];
    last_variant[0] = Some(0u8);
    while count < 200 {
        let before = gov.current();
        if let Decision::Change { to, .. } = gov.tick(&calm(t)) {
            assert_ne!(to.kind, before.kind);
            assert_ne!(to, before);
            assert_eq!(gov.current(), to);
            assert_ne!(last_variant[to.kind.index()], Some(to.variant));
            last_variant[to.kind.index()] = Some(to.variant);
            count += 1;
        }
        t += 1.0;
    }
}

#[test]
fn reproductible() {
    let seq = |seed| {
        let mut gov = Governor::new(seed, VARIANTS);
        run(&mut gov, 4 * 3600, calm)
    };
    assert_eq!(seq(42), seq(42));
    assert_ne!(seq(42), seq(43));
}

#[test]
fn sans_show_ne_propose_rien() {
    let mut gov = Governor::new(7, VARIANTS);
    let d = gov.tick(&GovernorSnapshot {
        show_present: false,
        ..calm(1000.0)
    });
    assert_eq!(
        d,
        Decision::Stay {
            reason: StayReason::NoShow
        }
    );
}

#[test]
fn force_remplace_la_transition() {
    let mut gov = Governor::new(8, VARIANTS);
    let a = DistrictId {
        kind: DistrictKind::Suburb,
        variant: 2,
    };
    let b = DistrictId {
        kind: DistrictKind::Residential,
        variant: 1,
    };
    gov.force(a, TransitionKind::Fog, 10.0);
    assert_eq!(gov.current(), a);
    assert_eq!(
        gov.tick(&calm(11.0)),
        Decision::Stay {
            reason: StayReason::Transitioning
        }
    );
    gov.force(b, TransitionKind::Gradient, 12.0);
    assert_eq!(gov.current(), b);
    assert_eq!(gov.history().last(), Some(&b));
    // La nouvelle transition repart de 12 s : encore en cours à 21 s, finie à 22 s.
    assert_eq!(
        gov.tick(&calm(21.0)),
        Decision::Stay {
            reason: StayReason::Transitioning
        }
    );
    assert!(!matches!(
        gov.tick(&calm(22.0)),
        Decision::Stay {
            reason: StayReason::Transitioning
        }
    ));
}

#[test]
fn gel_bloque_l_automatique_pas_le_force() {
    let mut gov = Governor::new(9, VARIANTS);
    gov.set_frozen(true);
    assert_eq!(run(&mut gov, 1000, calm).len(), 0);
    assert_eq!(
        gov.tick(&calm(2000.0)),
        Decision::Stay {
            reason: StayReason::Frozen
        }
    );
    let to = DistrictId {
        kind: DistrictKind::Residential,
        variant: 3,
    };
    gov.force(to, TransitionKind::Gradient, 2001.0);
    assert_eq!(gov.current(), to);
    gov.set_frozen(false);
    assert!(is_change(gov.tick(&calm(3000.0))));
}

#[test]
fn penchant_sonore() {
    let share = |s: GovernorSnapshot| {
        let mut gov = Governor::new(11, VARIANTS);
        let mut counts = [0u32; DistrictKind::COUNT];
        for _ in 0..2000 {
            let kind = gov.pick_kind(&s, &[], None).expect("types disponibles");
            counts[kind.index()] += 1;
        }
        counts.map(|c| f64::from(c) / 2000.0)
    };
    let high = share(GovernorSnapshot {
        intensity: 0.9,
        bass: 0.4,
        high: 0.6,
        ..snap(0.0)
    });
    let bass = share(GovernorSnapshot {
        intensity: 0.5,
        bass: 1.0,
        high: 0.0,
        ..snap(0.0)
    });
    let quiet = share(GovernorSnapshot {
        intensity: 0.1,
        bass: 0.3,
        high: 0.5,
        ..snap(0.0)
    });
    // Six types : le favori est le plus tiré et dépasse la part uniforme ; aucun autre n'est exclu.
    for (probs, favored) in [(high, 0), (bass, 1), (quiet, 2)] {
        assert!(probs[favored] > 1.0 / DistrictKind::COUNT as f64, "{probs:?}");
        for (i, p) in probs.iter().enumerate() {
            if i != favored {
                assert!(*p < probs[favored] && *p >= 0.04, "{probs:?}");
            }
        }
    }
}

#[test]
fn transition_dure_au_plus_dix_secondes() {
    let mut gov = Governor::new(12, VARIANTS);
    let mut t = 0.0;
    let start = loop {
        if is_change(gov.tick(&calm(t))) {
            break t;
        }
        t += 1.0;
    };
    assert_eq!(
        gov.tick(&calm(start + TRANSITION_MAX_S - 1.0)),
        Decision::Stay {
            reason: StayReason::Transitioning
        }
    );
    // Sans `transition_done`, l'état stable revient à `TRANSITION_MAX_S` (ici : trop tôt pour rechanger).
    assert_eq!(
        gov.tick(&calm(start + TRANSITION_MAX_S)),
        Decision::Stay {
            reason: StayReason::TooSoon
        }
    );
}

#[test]
fn transition_done_libere_avant_le_delai() {
    let mut gov = Governor::new(13, VARIANTS);
    gov.force(
        DistrictId {
            kind: DistrictKind::Suburb,
            variant: 0,
        },
        TransitionKind::Gradient,
        0.0,
    );
    gov.transition_done();
    assert_eq!(
        gov.tick(&calm(4.0)),
        Decision::Stay {
            reason: StayReason::TooSoon
        }
    );
}

#[test]
fn penchant_sonore_via_tick_sur_de_nombreux_changements() {
    let scenarios = [(0, 0.9, 0.4, 0.6), (1, 0.5, 1.0, 0.0), (2, 0.1, 0.3, 0.5)];
    for (favored, intensity, bass, high) in scenarios {
        let mut gov = Governor::new(77, VARIANTS);
        let mut counts = [0u32; DistrictKind::COUNT];
        let mut t = 0.0;
        let mut changes = 0;
        while changes < 600 {
            let before = gov.current();
            let s = GovernorSnapshot {
                intensity,
                bass,
                high,
                ..calm(t)
            };
            if let Decision::Change { to, .. } = gov.tick(&s) {
                assert_ne!(to.kind, before.kind);
                counts[to.kind.index()] += 1;
                changes += 1;
            }
            t += 1.0;
        }
        let probs = counts.map(|c| f64::from(c) / 600.0);
        // Six types : le favori est le plus tiré et dépasse la part uniforme ; aucun autre n'est exclu.
        assert!(
            probs[favored] > 1.0 / DistrictKind::COUNT as f64,
            "{favored}: {probs:?}"
        );
        for (i, p) in probs.iter().enumerate() {
            if i != favored {
                assert!(*p < probs[favored], "{favored}: {probs:?}");
                assert!(*p >= 0.04, "{favored}: {probs:?}");
            }
        }
    }
}

#[test]
fn horloge_qui_recule_ne_bloque_pas() {
    let mut gov = Governor::new(21, VARIANTS);
    // Une transition et un drop récents dans l'ancienne horloge.
    let _ = gov.tick(&GovernorSnapshot {
        drop_now: true,
        ..calm(5000.0)
    });
    gov.force(
        DistrictId {
            kind: DistrictKind::Suburb,
            variant: 1,
        },
        TransitionKind::Gradient,
        5001.0,
    );
    // L'horloge repart à 0 : tout est rebasé sur ce nouveau temps.
    assert_eq!(
        gov.tick(&calm(0.0)),
        Decision::Stay {
            reason: StayReason::Transitioning
        }
    );
    let changes = run(&mut gov, 400, |t| calm(t + 1.0));
    let first = changes.first().expect("un changement").0 + 1.0;
    assert!((MIN_DWELL_S..MIN_DWELL_S + 20.0).contains(&first), "{first}");
}

#[test]
fn force_memorise_la_transition() {
    let mut gov = Governor::new(22, VARIANTS);
    assert_eq!(gov.current_transition(), TransitionKind::Gradient);
    gov.force(
        DistrictId {
            kind: DistrictKind::Residential,
            variant: 0,
        },
        TransitionKind::Fog,
        0.0,
    );
    assert_eq!(gov.current_transition(), TransitionKind::Fog);
}

#[test]
fn maintien_de_transition() {
    let mut gov = Governor::new(4, VARIANTS);
    let to = DistrictId {
        kind: DistrictKind::Suburb,
        variant: 2,
    };
    gov.tick(&calm(0.0));
    gov.force(to, TransitionKind::Gradient, 0.0);
    // Maintenue chaque seconde pendant 60 s : jamais relâchée, même en Calm bien après le temps maximum de transition.
    for s in 1..=60 {
        let t = f64::from(s);
        gov.hold_transition(t);
        assert_eq!(
            gov.tick(&calm(t)),
            Decision::Stay {
                reason: StayReason::Transitioning
            },
            "{t}"
        );
    }
    // Plus de maintien : relâchée TRANSITION_MAX_S après le dernier.
    let last = 60.0;
    let held = gov.tick(&calm(last + TRANSITION_MAX_S - 0.5));
    assert_eq!(
        held,
        Decision::Stay {
            reason: StayReason::Transitioning
        }
    );
    let released = gov.tick(&calm(last + TRANSITION_MAX_S));
    assert_ne!(
        released,
        Decision::Stay {
            reason: StayReason::Transitioning
        }
    );
}

#[test]
fn la_duree_dans_le_quartier_repart_a_l_entree_de_zone() {
    let mut gov = Governor::new(4, VARIANTS);
    let to = DistrictId {
        kind: DistrictKind::Residential,
        variant: 1,
    };
    gov.tick(&calm(0.0));
    gov.force(to, TransitionKind::Gradient, 0.0);
    // La voiture entre dans la zone 30 s après la décision ; la transition finit à 40 s.
    gov.restart_dwell(30.0);
    gov.transition_done();
    // 150 s après la décision mais pas après l'entrée : trop tôt.
    assert_eq!(
        gov.tick(&calm(MIN_DWELL_S + 1.0)),
        Decision::Stay {
            reason: StayReason::TooSoon
        }
    );
    assert!(is_change(gov.tick(&calm(30.0 + MIN_DWELL_S + 1.0))));
}

#[test]
fn music_blocks_reprend_les_gardes_de_tick() {
    let mut gov = Governor::new(9, VARIANTS);
    assert_eq!(gov.music_blocks(&calm(0.0)), None);
    let peak = GovernorSnapshot {
        section: Section::Peak,
        drop_imminent: true,
        ..calm(1.0)
    };
    // Même ordre que `tick` : Peak d'abord.
    assert_eq!(gov.music_blocks(&peak), Some(StayReason::PeakSection));
    let imminent = GovernorSnapshot {
        drop_imminent: true,
        ..calm(1.0)
    };
    assert_eq!(gov.music_blocks(&imminent), Some(StayReason::DropImminent));
    let hit = GovernorSnapshot {
        drop_now: true,
        ..calm(2.0)
    };
    // Le drop qui frappe bloque avant même que `tick` l'ait vu.
    assert_eq!(gov.music_blocks(&hit), Some(StayReason::AfterDrop));
    gov.tick(&hit);
    assert_eq!(
        gov.music_blocks(&calm(2.0 + AFTER_DROP_FALLBACK_S - 0.5)),
        Some(StayReason::AfterDrop)
    );
    assert_eq!(gov.music_blocks(&calm(2.0 + AFTER_DROP_FALLBACK_S + 0.5)), None);
    // `tick` rend la même raison que `music_blocks` après le temps minimum.
    let late = MIN_DWELL_S + 10.0;
    gov.tick(&GovernorSnapshot {
        drop_now: true,
        ..calm(late)
    });
    let snap = calm(late + 1.0);
    assert_eq!(gov.music_blocks(&snap), Some(StayReason::AfterDrop));
    assert_eq!(
        gov.tick(&snap),
        Decision::Stay {
            reason: StayReason::AfterDrop
        }
    );
}

#[test]
fn un_tempo_aberrant_ne_bloque_pas_des_minutes() {
    let mut gov = Governor::new(9, VARIANTS);
    let with_bpm = |t: f64, bpm: f32| GovernorSnapshot {
        bpm: Some(bpm),
        ..calm(t)
    };
    gov.tick(&GovernorSnapshot {
        drop_now: true,
        ..with_bpm(0.0, 2.0)
    });
    // À 2 BPM, 8 mesures dureraient 960 s ; borné à 60 BPM : 32 s.
    let slowest = f64::from(AFTER_DROP_BEATS) * 4.0 * 60.0 / f64::from(AFTER_DROP_BPM_RANGE.0);
    assert_eq!(
        gov.music_blocks(&with_bpm(slowest - 0.5, 2.0)),
        Some(StayReason::AfterDrop)
    );
    assert_eq!(gov.music_blocks(&with_bpm(slowest + 0.5, 2.0)), None);
    // À 1 000 BPM, la fenêtre ne tombe pas sous celle de 200 BPM (9,6 s).
    let mut fast = Governor::new(9, VARIANTS);
    fast.tick(&GovernorSnapshot {
        drop_now: true,
        ..with_bpm(0.0, 1000.0)
    });
    let quickest = f64::from(AFTER_DROP_BEATS) * 4.0 * 60.0 / f64::from(AFTER_DROP_BPM_RANGE.1);
    assert_eq!(
        fast.music_blocks(&with_bpm(quickest - 0.5, 1000.0)),
        Some(StayReason::AfterDrop)
    );
    assert_eq!(fast.music_blocks(&with_bpm(quickest + 0.5, 1000.0)), None);
}

//! Tests des cinq événements sur signaux synthétiques : déclenchement, cooldown, limiteur.

use cf_show::limiter::MAX_FLASHES_PER_SECOND;

use super::*;

const DT: f32 = 1.0 / 60.0;
const SHOW: Option<(bool, bool)> = Some((true, false));

type Frame = (f64, f64, HyperFx);

/// Rejoue `seconds` s à `bpm` ; `signal(t, beat)` donne les signaux de l'image (sans le temps). Rend les sorties.
fn run(
    events: &mut HyperEvents,
    bpm: f32,
    seconds: f32,
    policy: Option<(bool, bool)>,
    signal: impl Fn(f64, f64) -> HyperInput,
) -> Vec<Frame> {
    (0..(seconds / DT) as usize)
        .map(|i| {
            let t = f64::from(DT) * i as f64;
            let beat = t * f64::from(bpm) / 60.0;
            let input = HyperInput {
                dt_s: DT,
                now_s: t,
                beat,
                bpm,
                policy,
                ..signal(t, beat)
            };
            (t, beat, *events.update(&input))
        })
        .collect()
}

/// Un kick à chaque temps : `z(F_B)` saute sur quelques images, les basses tiennent.
fn kicks(_t: f64, beat: f64) -> HyperInput {
    HyperInput {
        bass: 0.8,
        loud: 0.6,
        z_bass: if beat.fract() < 0.05 { 4.0 } else { 0.0 },
        ..HyperInput::default()
    }
}

/// Instants des fronts montants d'un niveau.
fn starts(out: &[Frame], pick: impl Fn(&HyperFx) -> f32) -> Vec<f64> {
    let mut last = 0.0;
    let mut v = Vec::new();
    for (t, _, fx) in out {
        let x = pick(fx);
        if x > last + 0.02 && last < 0.05 {
            v.push(*t);
        }
        last = x;
    }
    v
}

fn at_most_three_per_second(times: &[f64]) {
    for (i, &t) in times.iter().enumerate() {
        let n = times[i..].iter().take_while(|&&u| u < t + 1.0).count();
        assert!(n <= MAX_FLASHES_PER_SECOND, "{n} départs dans la seconde qui suit {t}");
    }
}

#[test]
fn ev1_cascade_sur_chaque_kick_et_par_le_limiteur() {
    for bpm in [90.0, 128.0, 174.0] {
        let mut ev = HyperEvents::default();
        let out = run(&mut ev, bpm, 10.0, SHOW, kicks);
        let waves = starts(&out, |fx| fx.cascade);
        let expected = (10.0 * bpm / 60.0) as usize;
        assert!(
            waves.len() + 3 >= expected,
            "{bpm} BPM : {} ondes pour {expected} kicks",
            waves.len()
        );
        at_most_three_per_second(&waves);
        assert!(out.iter().all(|(_, _, fx)| fx.cascade <= 1.0 + 1e-6));
    }
    // Sans spectacle, flashs coupés ou en respiration : aucune onde.
    for policy in [None, Some((false, false)), Some((true, true))] {
        let mut ev = HyperEvents::default();
        let out = run(&mut ev, 128.0, 5.0, policy, kicks);
        assert!(
            out.iter()
                .all(|(_, _, fx)| fx.cascade == 0.0 && fx.cascade_age[0] >= NEVER_S - 1e-3),
            "{policy:?}"
        );
    }
}

#[test]
fn ev1_cooldown_d_un_demi_temps() {
    // Deux attaques par temps, à un quart de temps d'écart : la seconde tombe dans le cooldown.
    let mut ev = HyperEvents::default();
    let out = run(&mut ev, 100.0, 6.0, SHOW, |_, beat| {
        let f = beat.fract();
        HyperInput {
            bass: 0.8,
            z_bass: if f < 0.04 || (0.25..0.29).contains(&f) {
                4.0
            } else {
                0.0
            },
            ..HyperInput::default()
        }
    });
    let waves = starts(&out, |fx| fx.cascade);
    let beats = 6.0 * 100.0 / 60.0;
    assert!(waves.len() >= 6, "{waves:?}");
    assert!(
        waves.len() as f64 <= beats + 1.0,
        "{} ondes pour {beats} temps",
        waves.len()
    );
    for pair in waves.windows(2) {
        assert!(pair[1] - pair[0] >= 0.5 * 0.6 - 1e-6, "{pair:?}");
    }
}

/// Montée (centroïde qui monte, basses retenues) jusqu'au temps `drop_at`, puis frappe tenue.
fn build_then_drop(drop_at: f64) -> impl Fn(f64, f64) -> HyperInput {
    move |_t, beat| {
        if beat < drop_at {
            HyperInput {
                bass: 0.15,
                loud: 0.3,
                brightness: (beat / drop_at.max(1.0)) as f32,
                ..HyperInput::default()
            }
        } else {
            HyperInput {
                bass: 0.9,
                loud: 1.0,
                brightness: 0.9,
                ..HyperInput::default()
            }
        }
    }
}

#[test]
fn ev2_hyperdrive_arme_par_la_montee_tire_sur_la_mesure() {
    let bpm = 128.0;
    let mut ev = HyperEvents::default();
    // 26 mesures de montée, puis le drop à mi-mesure : le tir attend une mesure.
    let out = run(&mut ev, bpm, 70.0, SHOW, build_then_drop(26.0 * 4.0 + 2.0));
    let fire = out.iter().find(|(_, _, fx)| fx.hyper > 0.99).map(|(_, b, _)| *b);
    let fire = fire.expect("l'hyperdrive ne tire pas");
    assert!(fire >= 106.0 && (fire / 4.0).fract() < 0.02, "tir à {fire}");
    assert!(out.iter().any(|(_, _, fx)| fx.hyper_flash > 0.5), "pas d'éclair de tir");
    let later = out
        .iter()
        .filter(|(_, b, fx)| *b > fire + 1.0 && fx.hyper > 0.99)
        .count();
    assert_eq!(later, 0, "un seul tir (cooldown de 16 mesures)");
    // Le stroboscope et l'éclair partagent le limiteur du tube.
    at_most_three_per_second(&starts(&out, |fx| fx.strobe.max(fx.hyper_flash).max(fx.cascade)));
    // Sans montée, la frappe seule ne tire pas.
    let mut cold = HyperEvents::default();
    let out = run(&mut cold, bpm, 20.0, SHOW, build_then_drop(0.0));
    assert!(out.iter().all(|(_, _, fx)| fx.hyper == 0.0));
}

#[test]
fn ev3_orage_d_arcs_soutenu_par_les_aigus() {
    let bpm = 128.0;
    let mut ev = HyperEvents::default();
    let out = run(&mut ev, bpm, 12.0, SHOW, |t, _| HyperInput {
        high: 0.7,
        z_high: if t < 6.0 { 3.0 } else { 0.0 },
        ..HyperInput::default()
    });
    let salvos = starts(&out, |fx| fx.arcs);
    assert!(salvos.len() >= 4, "{salvos:?}");
    assert!(
        salvos[0] > 2.0 * 60.0 / f64::from(bpm),
        "trop tôt, il faut 3 temps sur 4 : {salvos:?}"
    );
    at_most_three_per_second(&salvos);
    assert!(out.iter().any(|(_, _, fx)| fx.arc_count == 5), "ceil(6·0,7) = 5 arcs");
    // Un seul temps chaud ne déclenche rien.
    let mut ev = HyperEvents::default();
    let out = run(&mut ev, bpm, 6.0, SHOW, |t, _| HyperInput {
        z_high: if (1.0..1.4).contains(&t) { 3.0 } else { 0.0 },
        ..HyperInput::default()
    });
    assert!(out.iter().all(|(_, _, fx)| fx.arcs == 0.0));
}

#[test]
fn ev4_apnee_rampe_bornee_et_fin_au_retour_de_l_energie() {
    let bpm = 120.0;
    let mut ev = HyperEvents::default();
    let out = run(&mut ev, bpm, 40.0, SHOW, |t, _| HyperInput {
        loud: if t < 20.0 { 0.05 } else { 0.9 },
        ..HyperInput::default()
    });
    let onset = out
        .iter()
        .find(|(_, _, fx)| fx.apnea)
        .map(|(t, _, _)| *t)
        .expect("pas d'apnée");
    assert!(onset >= 4.0, "l'apnée attend 2 mesures sous 0,25 : {onset}");
    assert!(
        out.iter().any(|(_, _, fx)| (fx.light - 0.2).abs() < 1e-3),
        "l'extinction descend à 20 %"
    );
    let bar_s = 240.0 / bpm;
    for pair in out.windows(2) {
        let slope = (pair[1].2.light - pair[0].2.light).abs() / DT;
        assert!(slope <= 0.8 / bar_s.max(1.0) + 1e-3, "pente {slope}/s");
    }
    let (_, _, last) = out.last().expect("vide");
    assert!(
        !last.apnea && (last.light - 1.0).abs() < 1e-3,
        "l'apnée finit quand E_s > 0,4"
    );
}

#[test]
fn ev5_surcharge_quantifiee_puis_cooldown() {
    let bpm = 128.0;
    let mut ev = HyperEvents::default();
    let out = run(&mut ev, bpm, 60.0, SHOW, |_, _| HyperInput {
        bass: 0.9,
        ..HyperInput::default()
    });
    let shocks: Vec<f64> = out
        .windows(2)
        .filter(|w| w[1].2.shock_age < w[0].2.shock_age)
        .map(|w| w[1].1)
        .collect();
    assert!(!shocks.is_empty(), "aucune décharge");
    for b in &shocks {
        assert!((b / 4.0).fract() < 0.02, "décharge hors mesure : {b}");
    }
    for pair in shocks.windows(2) {
        assert!(pair[1] - pair[0] >= 32.0 - 1e-6, "cooldown de 8 mesures : {pair:?}");
    }
    assert!(
        out.iter().any(|(_, _, fx)| fx.shock > 0.5),
        "l'anneau de choc a son éclat"
    );
    // Flashs coupés : la décharge a lieu, sans éclat.
    let mut off = HyperEvents::default();
    let out = run(&mut off, bpm, 30.0, Some((false, false)), |_, _| HyperInput {
        bass: 0.9,
        ..HyperInput::default()
    });
    assert!(out.iter().any(|(_, _, fx)| fx.shock_age < 1.0));
    assert!(out.iter().all(|(_, _, fx)| fx.shock == 0.0));
}

#[test]
fn forcer_un_evenement_reste_limite() {
    let mut ev = HyperEvents::default();
    let input = HyperInput {
        dt_s: DT,
        bpm: 128.0,
        policy: None,
        ..HyperInput::default()
    };
    ev.force(1, &input);
    ev.update(&input);
    assert_eq!(ev.fx().cascade, 0.0, "sans spectacle, même forcée, l'onde reste sombre");
}

#[test]
fn ev2_refuse_par_le_budget_de_mise_en_scene_ne_tire_pas() {
    // Une autre idée tient la phrase (C9, DA §4.2) : la frappe passe sans hyperdrive, et l'idée a bien été demandée.
    let bpm = 128.0;
    let mut ev = HyperEvents::default();
    let signal = build_then_drop(26.0 * 4.0 + 2.0);
    let mut asked = Vec::new();
    for i in 0..(70.0 / DT) as usize {
        let t = f64::from(DT) * i as f64;
        let beat = t * f64::from(bpm) / 60.0;
        let input = HyperInput {
            dt_s: DT,
            now_s: t,
            beat,
            bpm,
            policy: SHOW,
            ..signal(t, beat)
        };
        let fx = *ev.update_with(&input, &mut |id, seconds| {
            asked.push((id, seconds));
            false
        });
        assert!(
            fx.hyper == 0.0 && fx.hyper_flash == 0.0,
            "hyperdrive malgré le refus à {beat}"
        );
    }
    assert!(
        asked.iter().any(|(id, s)| *id == IDEA_HYPERDRIVE && *s > 10.0),
        "{asked:?}"
    );
}

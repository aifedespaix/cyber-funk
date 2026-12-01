#![allow(clippy::unwrap_used, clippy::panic)]

use super::*;

const FREE: CeilingPolicy = CeilingPolicy {
    flashes: true,
    breathing: false,
};
const KILLED: CeilingPolicy = CeilingPolicy {
    flashes: false,
    breathing: false,
};

/// Un stroboscope plein écran mesuré sans retard, image par image, jusqu'à l'engagement.
fn engage(ceiling: &mut FlashCeiling, policy: CeilingPolicy) -> (u64, CeilingOutput) {
    for i in 1..120_u64 {
        let t = i as f64 / 60.0;
        ceiling.observe(&LumaFrame::uniform(i, t, if i % 2 == 0 { 0.0 } else { 1.0 }, 0.0));
        let out = ceiling.update(i, t, policy);
        if out.level > 0.0 {
            return (i, out);
        }
    }
    panic!("jamais engagé");
}

#[test]
fn libre_sans_mesure() {
    let mut c = FlashCeiling::new();
    let out = c.update(1, 0.0, FREE);
    assert_eq!(out.slew_per_s, None);
    assert!(!out.hold_starts && out.event.is_none());
}

#[test]
fn s_engage_a_cinq_transitions() {
    let mut c = FlashCeiling::new();
    let (frame, out) = engage(&mut c, FREE);
    assert_eq!(c.meter().reading().transitions, ENGAGE_TRANSITIONS);
    // Mesure sans retard : la dernière image libre est déjà vue, aucun gel ; pente de plafond plein.
    assert_eq!(out.slew_per_s, Some(DUCK_SLEW));
    assert!(out.hold_starts);
    assert!(matches!(
        out.event,
        Some(DuckEvent::Start {
            reason: DuckReason::Measured,
            ..
        })
    ));
    // Une image calme après le gel : pente de plafond plein (la mesure dit encore ≥ 5, mais < 7).
    let t = (frame + 1) as f64 / 60.0;
    c.observe(&LumaFrame::uniform(frame + 1, t, 0.0, 0.0));
    let out = c.update(frame + 1, t, FREE);
    assert_eq!(out.slew_per_s, Some(DUCK_SLEW));
}

#[test]
fn flashkill_engage_plus_tot_et_lisse_plus_fort() {
    let mut c = FlashCeiling::new();
    let (frame, _) = engage(&mut c, KILLED);
    assert_eq!(c.meter().reading().transitions, ENGAGE_TRANSITIONS_STRICT);
    let f = frame + 1;
    c.observe(&LumaFrame::uniform(f, f as f64 / 60.0, 0.0, 0.0));
    let out = c.update(f, f as f64 / 60.0, KILLED);
    assert_eq!(out.slew_per_s, Some(DUCK_SLEW * STRICT_FACTOR));
}

#[test]
fn relache_en_fondu_apres_la_tenue() {
    let mut c = FlashCeiling::new();
    let (mut frame, _) = engage(&mut c, FREE);
    let mut slews = Vec::new();
    let mut ended = None;
    // Image noire fixe pendant 5 s : les transitions sortent de la fenêtre, tenue, puis relâchement.
    for _ in 0..300 {
        frame += 1;
        let t = frame as f64 / 60.0;
        c.observe(&LumaFrame::uniform(frame, t, 0.0, 0.0));
        let out = c.update(frame, t, FREE);
        if let Some(DuckEvent::End { duration_s, .. }) = out.event {
            ended = Some(duration_s);
        }
        slews.push(out.slew_per_s);
    }
    let duration = ended.unwrap();
    assert!(duration >= HOLD_S + RELEASE_S - 0.05, "{duration}");
    // Pendant le relâchement la pente ne fait que croître (fondu), jusqu'à la sortie libre.
    let ramp: Vec<f32> = slews.iter().flatten().copied().filter(|r| *r > 0.0).collect();
    assert!(ramp.windows(2).all(|w| w[1] >= w[0]), "pente monotone");
    assert_eq!(*slews.last().unwrap(), None);
}

#[test]
fn mesure_aveugle_engage() {
    let mut c = FlashCeiling::new();
    c.observe(&LumaFrame::uniform(1, 0.0, 0.2, 0.0));
    assert!(c.update(2, 0.016, FREE).slew_per_s.is_none());
    let out = c.update(1 + BLIND_LAG_FRAMES + 1, 0.15, FREE);
    assert!(matches!(
        out.event,
        Some(DuckEvent::Start {
            reason: DuckReason::Blind,
            ..
        })
    ));
}

#[test]
fn le_seuil_se_resserre_quand_la_mesure_prend_du_retard() {
    // Quatre transitions mesurées : libre avec 2 images de retard (4 + 2 ≤ 7), engagé avec 4 (4 + 4 > 7).
    for (lag, engaged) in [(2_u64, false), (4, true)] {
        let mut c = FlashCeiling::new();
        let mut frame = 0;
        for i in 1..=5_u64 {
            frame = i;
            c.observe(&LumaFrame::uniform(
                i,
                i as f64 / 60.0,
                if i % 2 == 0 { 0.0 } else { 1.0 },
                0.0,
            ));
        }
        assert_eq!(c.meter().reading().transitions, 4);
        let now = frame as f64 / 60.0 + lag as f64 / 60.0;
        let out = c.update(frame + lag, now, FREE);
        assert_eq!(out.level > 0.0, engaged, "retard {lag}");
        if engaged {
            // Gel tant que la mesure de l'image d'avant l'engagement n'est pas arrivée.
            assert_eq!(out.slew_per_s, Some(0.0));
            let f = frame + lag - 1;
            c.observe(&LumaFrame::uniform(f, f as f64 / 60.0, 0.0, 0.0));
            let out = c.update(frame + lag + 1, now + 1.0 / 60.0, FREE);
            assert_eq!(out.slew_per_s, Some(DUCK_SLEW), "gel levé");
        }
    }
}

#[test]
fn mesure_aveugle_sans_gel() {
    let mut c = FlashCeiling::new();
    c.observe(&LumaFrame::uniform(1, 0.0, 0.2, 0.0));
    // 0,3 s sans mesure : aveugle, pente de plafond plein, jamais une image tenue.
    let out = c.update(10, 0.3, FREE);
    assert_eq!(out.slew_per_s, Some(DUCK_SLEW));
}

#[test]
fn bilan_par_seconde_seulement_s_il_y_a_eu_un_flash() {
    let mut c = FlashCeiling::new();
    let mut reports = Vec::new();
    for i in 1..=240_u64 {
        let t = i as f64 / 60.0;
        // Un seul flash (montée + descente) au début, puis calme.
        let y = if (10..14).contains(&i) { 1.0 } else { 0.0 };
        c.observe(&LumaFrame::uniform(i, t, y, 0.0));
        if let Some(r) = c.update(i, t, FREE).report {
            reports.push(r);
        }
    }
    assert_eq!(reports.len(), 1, "{reports:?}");
    let r = reports[0];
    assert_eq!(r.flashes, 1);
    assert!(!r.ducked && !r.red);
    assert!((r.peak_delta - 1.0).abs() < 1e-6 && (r.share - 1.0).abs() < 1e-6);
}

#[test]
fn la_part_gardee_ramene_la_moyenne_a_la_pente() {
    assert_eq!(cell_hold([1.0, 0.0], [0.0, 0.0], None), 0.0, "libre");
    // Moyenne 0 → 1 avec 0,01 permis : on garde 99 % de l'image précédente.
    let hold = cell_hold([1.0, 0.0], [0.0, 0.0], Some(0.01));
    assert!((hold - 0.99).abs() < 1e-6);
    let out = ceiling_pixel([0.0; 3], [1.0; 3], hold);
    assert!((out[0] - 0.01).abs() < 1e-6, "{out:?}");
    // Variation sous la pente : rien n'est gardé, l'image passe.
    assert_eq!(cell_hold([0.505, 0.0], [0.5, 0.0], Some(0.01)), 0.0);
    // Pente nulle : tenue.
    assert_eq!(cell_hold([0.6, 0.0], [0.5, 0.0], Some(0.0)), 1.0);
    // Rouge saturé : c'est sa pente (plus serrée) qui décide.
    let red = cell_hold([0.0, 0.1], [0.0, 0.0], Some(0.1));
    assert!((red - (1.0 - 0.1 * RED_SLEW_RATIO / 0.1)).abs() < 1e-6, "{red}");
}

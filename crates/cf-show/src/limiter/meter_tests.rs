#![allow(clippy::unwrap_used)]

use super::*;

fn zig(series: &[f32]) -> usize {
    let mut z = Zigzag::new();
    series
        .iter()
        .filter(|&&y| z.push(y, FLASH_DELTA, Some(DARK_LIMIT)).is_some())
        .count()
}

#[test]
fn une_alternance_noir_blanc_compte_une_transition_par_changement() {
    assert_eq!(zig(&[0.0, 1.0, 0.0, 1.0, 0.0]), 4);
}

#[test]
fn une_variation_sous_dix_pour_cent_ne_compte_pas() {
    assert_eq!(zig(&[0.2, 0.29, 0.2, 0.29, 0.2]), 0);
}

#[test]
fn deux_clairs_au_dessus_de_0_8_ne_comptent_pas() {
    // 0,85 ↔ 1,0 : 15 % d'écart, mais le plus sombre est au-dessus de 0,8.
    assert_eq!(zig(&[0.85, 1.0, 0.85, 1.0, 0.85]), 0);
}

#[test]
fn une_descente_comptee_des_qu_elle_passe_sous_le_seuil_sombre() {
    // Monte de 0,85 à 1 (pas comptée : rien sous 0,8), puis descend jusqu'à 0,7 : comptée à 0,7.
    let mut z = Zigzag::new();
    assert!(z.push(0.85, FLASH_DELTA, Some(DARK_LIMIT)).is_none());
    assert!(z.push(1.0, FLASH_DELTA, Some(DARK_LIMIT)).is_none());
    assert!(z.push(0.85, FLASH_DELTA, Some(DARK_LIMIT)).is_none());
    let d = z.push(0.7, FLASH_DELTA, Some(DARK_LIMIT)).unwrap();
    assert!((d - 0.3).abs() < 1e-6);
}

#[test]
fn un_fondu_lent_compte_aussi() {
    // WCAG compte entre extrêmes, quelle que soit la vitesse : une montée de 0 à 0,5 en 100 pas est une transition.
    let series: Vec<f32> = (0..=100).map(|i| i as f32 * 0.005).collect();
    assert_eq!(zig(&series), 1);
}

#[test]
fn le_compte_de_surface_exige_trois_cases_dans_un_champ() {
    let mut counts = [0_u8; CELLS];
    counts[0] = 6;
    counts[1] = 6;
    assert_eq!(area_count(&counts), 0, "deux cases : sous la surface");
    counts[GRID_W] = 4;
    assert_eq!(area_count(&counts), 4, "la troisième case limite le compte");
    // Trois cases éloignées (pas dans un même champ) ne comptent pas.
    let mut far = [0_u8; CELLS];
    far[0] = 6;
    far[GRID_W - 1] = 6;
    far[CELLS - 1] = 6;
    assert_eq!(area_count(&far), 0);
}

#[test]
fn un_stroboscope_plein_ecran_est_compte() {
    let mut meter = FlashMeter::new();
    let mut last = MeterReading::default();
    for i in 0..60_u64 {
        let y = if i % 2 == 0 { 0.0 } else { 1.0 };
        if let Some(r) = meter.observe(&LumaFrame::uniform(i, i as f64 / 60.0, y, 0.0)) {
            last = *r;
        }
    }
    assert_eq!(last.transitions, RING as u8, "le compte sature");
    assert!(last.flashes >= 4 && (last.share - 1.0).abs() < 1e-6);
}

#[test]
fn le_rouge_sature_est_suivi_a_part() {
    let mut meter = FlashMeter::new();
    let mut last = MeterReading::default();
    // Luminance constante, rouge saturé qui bat : (R − G − B) passe de 0 à 0,2 (× 320 = 64 > 20).
    for i in 0..30_u64 {
        let red = if i % 4 < 2 { 0.0 } else { 0.2 };
        last = *meter
            .observe(&LumaFrame::uniform(i, i as f64 / 30.0, 0.3, red))
            .unwrap();
    }
    assert_eq!(last.luma_transitions, 0);
    assert!(last.red_transitions >= 6, "{last:?}");
}

#[test]
fn une_image_en_retard_est_ignoree() {
    let mut meter = FlashMeter::new();
    assert!(meter.observe(&LumaFrame::uniform(5, 0.1, 0.0, 0.0)).is_some());
    assert!(meter.observe(&LumaFrame::uniform(4, 0.2, 1.0, 0.0)).is_none());
    assert!(meter.observe(&LumaFrame::uniform(6, f64::NAN, 1.0, 0.0)).is_none());
    assert_eq!(meter.last_frame(), Some(5));
}

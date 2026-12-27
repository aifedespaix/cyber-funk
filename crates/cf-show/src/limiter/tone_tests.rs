use super::*;

#[test]
fn la_retouche_ramene_la_moyenne_a_la_pente() {
    assert_eq!(cell_tone([1.0, 0.0], [0.0, 0.0], None), CellTone::FREE, "libre");
    // Moyenne 0 → 1 avec 0,01 permis : l'image est assombrie jusqu'à 0,01.
    let up = cell_tone([1.0, 0.0], [0.0, 0.0], Some(0.01));
    assert!((ceiling_pixel([1.0; 3], up, [0.0; 3])[0] - 0.01).abs() < 1e-6, "{up:?}");
    // Moyenne 1 → 0 : l'image est éclaircie jusqu'à 0,99.
    let down = cell_tone([0.0, 0.0], [1.0, 0.0], Some(0.01));
    assert!(
        (ceiling_pixel([0.0; 3], down, [1.0; 3])[0] - 0.99).abs() < 1e-6,
        "{down:?}"
    );
    // Variation sous la pente : l'image passe.
    assert_eq!(cell_tone([0.505, 0.0], [0.5, 0.0], Some(0.01)), CellTone::FREE);
}

#[test]
fn les_details_restent_et_rien_de_l_image_precedente_ne_revient() {
    // Deux pixels d'une case qui s'allume : leur rapport est conservé, la sortie précédente ne pèse rien.
    let tone = cell_tone([0.6, 0.0], [0.2, 0.0], Some(0.0));
    let a = ceiling_pixel([0.9; 3], tone, [0.7; 3])[0];
    let b = ceiling_pixel([0.3; 3], tone, [0.7; 3])[0];
    assert!((a / b - 3.0).abs() < 1e-5, "{a} {b}");
}

#[test]
fn le_rouge_sature_est_retenu_par_la_couleur_moyenne() {
    // Un rouge franc qui disparaît : sa pente (plus serrée) décide de la part de la couleur précédente.
    let tone = cell_tone([0.0, 0.0], [0.0, 0.1], Some(0.08));
    let expected = 1.0 - 0.08 * RED_SLEW_RATIO / 0.1;
    assert!((tone.red_hold - expected).abs() < 1e-6, "{tone:?}");
    // Un rouge négligeable ne fait rien.
    assert_eq!(cell_tone([0.0, 0.005], [0.0, 0.0], Some(0.0)).red_hold, 0.0);
}

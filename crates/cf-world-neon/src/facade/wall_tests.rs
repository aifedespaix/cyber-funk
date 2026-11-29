//! Le texte du shader de façade : la peinture murale n'est appelée que pour une pièce marquée, sans jamais suivre l'audio.
//! Pas de banc GPU (les shaders ne se compilent qu'avec un rendu) : on vérifie le texte assemblé.

use super::material::FACADE_SOURCE;

#[test]
fn le_shader_ne_peint_que_les_pieces_marquees() {
    assert!(
        FACADE_SOURCE.contains("fn paint_wall("),
        "facade_paint.wesl n'est pas concaténé"
    );
    assert!(
        FACADE_SOURCE.contains("if in.graffiti != 0u && !far && (in.arch & 2u) == 0u {"),
        "la peinture doit être gardée par le tag, exclure les immeubles lointains et les panneaux d'habillage (C6)"
    );
    assert!(FACADE_SOURCE.contains("out.graffiti = tag >> 27u;"));
}

#[test]
fn la_peinture_ne_suit_pas_l_audio() {
    // Règle 7 : ni pouls, ni basses, ni flash, ni transitoire dans la fonction de peinture.
    let paint = FACADE_SOURCE.split("fn paint_wall(").nth(1).unwrap_or_default();
    assert!(!paint.is_empty(), "paint_wall absent");
    for forbidden in ["pulse", "bass", "flash", "onset", "hat", "beat", "facade."] {
        assert!(!paint.contains(forbidden), "paint_wall lit « {forbidden} »");
    }
}

#[test]
fn les_visuels_de_l_habillage_ne_lisent_que_des_niveaux_limites() {
    // C6 : les panneaux (bit 23 et bits 27..31) vont aux visuels, jamais au graffiti mural.
    assert!(FACADE_SOURCE.contains("if (in.arch & 2u) != 0u && in.graffiti != 0u && !far {"));
    assert!(FACADE_SOURCE.contains("fn visual_panel(") && FACADE_SOURCE.contains("fn vis_graffiti("));
    // Règle 7 : les visuels ne lisent ni le pouls brut (`facade.frame.y`), ni l'éclair d'orage (`facade.audio.w`) ; les
    // extinctions et l'éclat des balises viennent de `facade.signs` (limiteur, `signs.rs`).
    let visuals = FACADE_SOURCE
        .split("const VIS_BEACON")
        .nth(1)
        .and_then(|s| s.split("fn paint_wall(").next())
        .unwrap_or_default();
    assert!(!visuals.is_empty(), "facade_visual.wesl absent");
    for forbidden in ["facade.frame.y", "facade.audio.w", "pulse * ", "facade.frame.y * "] {
        assert!(!visuals.contains(forbidden), "les visuels lisent « {forbidden} »");
    }
    assert!(visuals.contains("facade.signs[k / 4u]") && visuals.contains("facade.signs[2].z"));
}

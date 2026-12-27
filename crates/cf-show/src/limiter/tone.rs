//! Ce que la passe de plafonnement fait à l'image (**miroir de référence** du shader `ceiling.wgsl`).
//!
//! La passe ne retouche que **l'image en cours** : jamais un pixel d'une image passée, qui laisserait des copies décalées
//! derrière tout ce qui bouge. Chaque case de la grille est assombrie (gain) ou éclaircie (remontée vers le blanc) juste
//! assez pour que sa luminance moyenne ne varie que de la pente permise ; les détails restent. Seul le rouge saturé, que
//! ni l'un ni l'autre ne sait retenir quand il disparaît, fait appel à la **couleur moyenne** de la case à l'image
//! précédente (16 × 9 cases : aucune forme à recopier).

use super::ceiling::RED_SLEW_RATIO;

/// Sous ce rouge saturé moyen (avant et après), une case n'est pas retouchée pour le rouge : l'écart est trop petit
/// pour faire une transition (seuil `RED_DELTA / RED_SCALE` = 0,0625).
pub const RED_FLOOR: f32 = 0.01;

/// La retouche d'une case.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellTone {
    /// Facteur appliqué à l'image (1 : intacte).
    pub gain: f32,
    /// Part de blanc ajoutée après le gain (0 : aucune).
    pub lift: f32,
    /// Part de la couleur moyenne précédente de la case (rouge saturé seulement ; gain et remontée sont alors neutres).
    pub red_hold: f32,
}

impl CellTone {
    /// Sortie libre : l'image passe telle quelle.
    pub const FREE: Self = Self {
        gain: 1.0,
        lift: 0.0,
        red_hold: 0.0,
    };
}

/// La retouche d'une case : `input` et `prev` sont ses moyennes (luminance relative, rouge saturé) dans l'image du rendu
/// et dans la sortie précédente ; `max_step` la variation permise à la luminance moyenne dans cette image (`R · dt` ;
/// `None` : sortie libre). Le rouge a sa propre variation, `max_step · RED_SLEW_RATIO`.
#[must_use]
pub fn cell_tone(input: [f32; 2], prev: [f32; 2], max_step: Option<f32>) -> CellTone {
    let Some(step) = max_step else {
        return CellTone::FREE;
    };
    let step = step.max(0.0);
    let [y, red] = input;
    let target = prev[0] + (y - prev[0]).clamp(-step, step);
    let gain = if y > target { (target / y).clamp(0.0, 1.0) } else { 1.0 };
    let lift = if y < target && y < 1.0 {
        ((target - y) / (1.0 - y)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let allowed = step * RED_SLEW_RATIO;
    let toned = red * gain * (1.0 - lift);
    if red.max(prev[1]) < RED_FLOOR || (lift <= 0.0 && (toned - prev[1]).abs() <= allowed) {
        return CellTone {
            gain,
            lift,
            red_hold: 0.0,
        };
    }
    // Le gain et la remontée ne retiendraient pas ce rouge : la case entière se mêle à sa couleur moyenne précédente,
    // dans la part qui borne à la fois la luminance et le rouge.
    let part = |delta: f32, allowed: f32| if delta > allowed { 1.0 - allowed / delta } else { 0.0 };
    CellTone {
        gain: 1.0,
        lift: 0.0,
        red_hold: part((y - prev[0]).abs(), step).max(part((red - prev[1]).abs(), allowed)),
    }
}

/// Un pixel de la passe (miroir du shader) : l'image en cours retouchée, et pour le rouge seulement, mêlée à la couleur
/// moyenne précédente de sa case.
#[must_use]
pub fn ceiling_pixel(input: [f32; 3], tone: CellTone, prev_mean: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let toned = input[i] * tone.gain;
        let lifted = toned + (1.0 - toned) * tone.lift;
        lifted + (prev_mean[i] - lifted) * tone.red_hold
    })
}

#[cfg(test)]
#[path = "tone_tests.rs"]
mod tests;

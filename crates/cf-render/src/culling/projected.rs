//! Niveaux de détail par **taille projetée** (P2 §3.4) : `px = R_sphère·h_écran / (d·tan(fov_y/2))`.
//!
//! | LOD | `px` | Contenu |
//! |---|---|---|
//! | 0 | `> 250` | tout |
//! | 1 | `60–250` | simplifié |
//! | 2 | `8–60` | boîte émissive |
//! | 3 | `< 8` | supprimé (sauf la silhouette d'horizon) |
//!
//! Hystérésis de 15 % sur chaque seuil (un objet qui oscille autour d'un seuil ne bascule pas à chaque image) et bascule
//! en fondu tramé sur 0,3 s, jamais sur un kick : un changement demandé pendant l'impulsion d'un kick attend qu'elle
//! retombe. Pur, de taille fixe : le monde garde un [`LodState`] par objet (ou par tronçon) et lit [`LodState::fade`]
//! pour son seuil de tramage.

/// Seuils de taille projetée (px) entre les niveaux 0|1, 1|2 et 2|3.
pub const LOD_PX: [f32; 3] = [250.0, 60.0, 8.0];
/// Taille sous laquelle câbles, antennes et particules sortent (px).
pub const THIN_OUT_PX: f32 = 2.0;
/// Hystérésis relative de chaque seuil.
pub const HYSTERESIS: f32 = 0.15;
/// Durée du fondu tramé (s).
pub const FADE_S: f32 = 0.3;
/// Impulsion de kick au-dessus de laquelle aucun fondu ne démarre.
pub const KICK_HOLD: f32 = 0.5;

/// Taille projetée (px) d'une sphère de rayon `radius_m` à `distance_m`, pour un écran de `screen_h_px` et un champ
/// vertical `fov_y_rad`. Infinie au contact.
#[must_use]
pub fn projected_px(radius_m: f32, distance_m: f32, screen_h_px: f32, fov_y_rad: f32) -> f32 {
    let t = (fov_y_rad * 0.5).tan().max(1e-4);
    if distance_m <= 1e-3 {
        return f32::INFINITY;
    }
    radius_m.max(0.0) * screen_h_px / (distance_m * t)
}

/// Le niveau d'une taille `px`, sans hystérésis.
#[must_use]
pub fn raw_level(px: f32) -> u8 {
    LOD_PX.iter().filter(|&&edge| px <= edge).count() as u8
}

/// Le niveau d'une taille `px` en partant de `current` : un seuil n'est franchi que dépassé de 15 % (vers le détail) ou
/// manqué de 15 % (vers la simplification).
#[must_use]
pub fn level_with_hysteresis(current: u8, px: f32) -> u8 {
    let mut level = current.min(3);
    // Vers le détail : il faut dépasser le seuil supérieur du niveau de 15 %.
    while level > 0 && px > LOD_PX[usize::from(level) - 1] * (1.0 + HYSTERESIS) {
        level -= 1;
    }
    // Vers la simplification : il faut passer 15 % sous le seuil inférieur.
    while level < 3 && px < LOD_PX[usize::from(level)] * (1.0 - HYSTERESIS) {
        level += 1;
    }
    level
}

/// L'état de LOD d'un objet : le niveau affiché, le niveau visé et l'avancée du fondu.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LodState {
    /// Niveau affiché (celui d'où part le fondu).
    pub level: u8,
    /// Niveau visé.
    pub target: u8,
    /// Avancée du fondu, 0 (tout `level`) → 1 (tout `target`).
    pub fade: f32,
}

impl LodState {
    /// Un objet posé directement au niveau de `px`, sans fondu (à l'activation d'un tronçon).
    #[must_use]
    pub fn at(px: f32) -> Self {
        let level = raw_level(px);
        Self {
            level,
            target: level,
            fade: 0.0,
        }
    }

    /// Avance d'une image : `px` la taille projetée, `kick` l'impulsion du dernier kick (0..1). Rend vrai si quelque
    /// chose a changé (le monde réécrit alors le tramage de l'objet).
    pub fn update(&mut self, px: f32, dt_s: f32, kick: f32) -> bool {
        if self.fade > 0.0 {
            self.fade = (self.fade + dt_s / FADE_S).min(1.0);
            if self.fade >= 1.0 {
                self.level = self.target;
                self.fade = 0.0;
            }
            return true;
        }
        let want = level_with_hysteresis(self.level, px);
        if want != self.level && kick < KICK_HOLD {
            self.target = want;
            self.fade = (dt_s / FADE_S).max(f32::EPSILON);
            return true;
        }
        false
    }

    /// Le niveau `level` est-il dessiné (entièrement ou en partie du fondu) ?
    #[must_use]
    pub fn shows(&self, level: u8) -> bool {
        self.level == level || (self.fade > 0.0 && self.target == level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formule_de_la_taille_projetee() {
        // 1 m à 1 m, écran de 1 000 px, champ de 90° : tan(45°) = 1 → 1 000 px.
        let px = projected_px(1.0, 1.0, 1000.0, std::f32::consts::FRAC_PI_2);
        assert!((px - 1000.0).abs() < 0.1);
        assert!((projected_px(1.0, 2.0, 1000.0, std::f32::consts::FRAC_PI_2) - 500.0).abs() < 0.1);
        assert_eq!(raw_level(300.0), 0);
        assert_eq!(raw_level(100.0), 1);
        assert_eq!(raw_level(30.0), 2);
        assert_eq!(raw_level(3.0), 3);
    }

    #[test]
    fn hysteresis_de_quinze_pour_cent() {
        // Autour du seuil 60 : à 55 px on reste en 1, à 50 on passe en 2 ; à 65 on reste en 2, à 70 on revient en 1.
        assert_eq!(level_with_hysteresis(1, 55.0), 1);
        assert_eq!(level_with_hysteresis(1, 50.0), 2);
        assert_eq!(level_with_hysteresis(2, 65.0), 2);
        assert_eq!(level_with_hysteresis(2, 70.0), 1);
        // Un objet qui oscille de ±10 % autour du seuil ne bascule jamais.
        let mut lod = LodState::at(66.0);
        for i in 0..600 {
            let px = if i % 2 == 0 { 54.5 } else { 65.5 };
            lod.update(px, 1.0 / 60.0, 0.0);
        }
        assert_eq!((lod.level, lod.fade), (1, 0.0));
    }

    #[test]
    fn fondu_de_trois_dixiemes_jamais_sur_un_kick() {
        let mut lod = LodState::at(300.0);
        // Pendant le kick, la bascule attend.
        assert!(!lod.update(100.0, 1.0 / 60.0, 0.9));
        assert_eq!(lod.fade, 0.0);
        let mut frames = 0;
        while lod.update(100.0, 1.0 / 60.0, 0.1) {
            frames += 1;
            assert!(lod.shows(0) && lod.shows(1) || lod.level == 1);
            if lod.level == 1 && lod.fade == 0.0 {
                break;
            }
        }
        assert!((17..=19).contains(&frames), "{frames} images pour 0,3 s");
        assert_eq!(lod.level, 1);
    }
}

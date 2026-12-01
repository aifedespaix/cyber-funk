//! Les coupes sombre ↔ clair comptent comme des flashs (règle 7, WCAG 2.3.1).
//!
//! Une coupe franche entre un plan dominé par le ciel de nuit et un plan plein de néons change d'un coup la luminance de
//! tout l'écran : c'est un flash plein écran. Le réalisateur **estime** donc la luminance moyenne de chaque plan, sans
//! lecture GPU (la mesure de l'image finale vient à l'étape suivante) : part de ciel du cadrage ([`sky_share`], par
//! plan) × luminance du ciel de la palette, plus le reste × luminance de la ville (néons sur le noir). Au-delà de
//! [`CUT_FLASH_DELTA`], la coupe demande un départ au budget de flashs unique de l'écran
//! ([`cf_show::limiter::FlashGate`], source `CameraCut`, rang du look, rang du drop quand le drop frappe). Refusée
//! (budget épuisé, flashs coupés, respiration), elle devient un fondu de mouvement (`Blend`, ou `Swoop` pour un long
//! trajet), bien plus lent que `MIN_FADE`.
//!
//! Les sauts qu'un plan s'inflige (angles de `strobe`) et les coupes de la finition restent dans le même plan : même
//! cadrage, même luminance estimée, ils ne sont pas comptés ici (leur cadence reste plafonnée par `CutLimiter`).

use std::sync::Arc;

use cf_render::{SceneColor, ScenePalette};
use cf_show::limiter::{FlashGate, FlashPriority, FlashSource};

use super::CinemaDirector;
use crate::transition::SWOOP_DISTANCE;
use crate::types::TransitionKind;

/// Écart de luminance relative (0 → 1) au-delà duquel une coupe est un flash : le seuil d'une paire de variations de
/// WCAG 2.3.1 (10 % de la luminance maximale).
pub const CUT_FLASH_DELTA: f32 = 0.1;
/// Part de l'image couverte par les néons dans un plan de ville (le reste est le noir des façades et de la route).
const NEON_COVER: f32 = 0.35;
/// Part de ciel d'un plan ordinaire (au ras de la route, derrière ou à côté de la voiture).
const DEFAULT_SKY: f32 = 0.35;

/// Part de ciel (0 → 1) du cadrage d'un plan, par identifiant : les plans d'espace et les contre-plongées regardent la
/// nuit, les vues plongeantes regardent la ville.
#[must_use]
pub fn sky_share(id: &str) -> f32 {
    match id {
        "moon-pass" | "ringworld" | "meteor-ride" | "meteor-impact-watch" | "sky-tilt" | "ascension-cam" => 0.8,
        "takeoff" | "touchdown" | "crane" => 0.55,
        "god-view" | "top-down" | "city-wide" | "drone-pov" | "fpv-dive" => 0.1,
        "cockpit" | "bumper" | "wheel" | "dj-sign" | "landmark-reveal" | "ad-glance" => 0.2,
        _ => DEFAULT_SKY,
    }
}

/// Luminance relative d'une couleur linéaire (Rec. 709).
fn luma(c: cf_render::palette::LinearRgb) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// Luminances estimées du ciel et de la ville pour une palette : `(ciel, ville)`, 0 → 1.
#[must_use]
pub fn palette_lumas(palette: &ScenePalette) -> (f32, f32) {
    let ink = luma(palette.get(SceneColor::Ink));
    let sky = 0.6 * luma(palette.get(SceneColor::Velvet)) + 0.4 * ink;
    let neons = [
        SceneColor::Mint,
        SceneColor::Azure,
        SceneColor::Violet,
        SceneColor::Rose,
        SceneColor::Ice,
        SceneColor::Lime,
        SceneColor::Amber,
    ];
    let neon = neons.iter().map(|c| luma(palette.get(*c))).sum::<f32>() / neons.len() as f32;
    let city = NEON_COVER * neon + (1.0 - NEON_COVER) * ink;
    (sky.clamp(0.0, 1.0), city.clamp(0.0, 1.0))
}

/// Luminance moyenne estimée d'un plan.
#[must_use]
pub fn shot_luma(id: &str, (sky, city): (f32, f32)) -> f32 {
    let share = sky_share(id);
    share * sky + (1.0 - share) * city
}

/// Le lien du réalisateur au budget de flashs : guichet, luminances de la palette, compteurs.
#[derive(Debug, Default)]
pub(super) struct LumaGate {
    gate: Option<Arc<FlashGate>>,
    lumas: (f32, f32),
    /// Coupes sombre ↔ clair accordées par le budget.
    pub(super) counted: u64,
    /// Coupes sombre ↔ clair refusées, jouées en fondu.
    pub(super) softened: u64,
}

impl CinemaDirector {
    /// Relie le réalisateur au budget de flashs unique de l'écran et lui donne les luminances de la palette en vigueur
    /// ([`palette_lumas`]). Sans guichet, les coupes ne sont pas comptées (tests, réalisateur seul).
    pub fn link_flashes(&mut self, gate: Option<&Arc<FlashGate>>, lumas: (f32, f32)) {
        match (gate, &self.luma.gate) {
            (Some(g), Some(have)) if Arc::ptr_eq(g, have) => {}
            (g, _) => self.luma.gate = g.cloned(),
        }
        self.luma.lumas = lumas;
    }

    /// `(accordées, adoucies)` : les coupes sombre ↔ clair comptées comme flashs, et celles jouées en fondu faute de
    /// budget.
    #[must_use]
    pub fn luma_cuts(&self) -> (u64, u64) {
        (self.luma.counted, self.luma.softened)
    }

    /// Une transition vers le plan `to` (indice du catalogue) : une coupe sombre ↔ clair demande un départ au budget de
    /// l'écran ; refusée, elle devient un fondu. À appeler avant `cap_cut` : une coupe que le plafond de cadence
    /// refuserait ne consomme pas de départ.
    pub(super) fn gate_luma(
        &mut self,
        kind: TransitionKind,
        to: usize,
        now: f64,
        distance: f64,
        drop: bool,
    ) -> TransitionKind {
        if kind != TransitionKind::Cut || !self.limiter.allows(now) {
            return kind;
        }
        let Some(gate) = &self.luma.gate else {
            return kind;
        };
        let (Some(from), Some(to)) = (
            self.current.spec.and_then(|i| self.catalog.get(i)),
            self.catalog.get(to),
        ) else {
            return kind;
        };
        let delta = (shot_luma(from.id(), self.luma.lumas) - shot_luma(to.id(), self.luma.lumas)).abs();
        if delta.is_nan() || delta < CUT_FLASH_DELTA {
            return kind;
        }
        let rank = if drop { FlashPriority::Drop } else { FlashPriority::Look };
        if gate.take(FlashSource::CameraCut, rank) {
            self.luma.counted += 1;
            return kind;
        }
        self.luma.softened += 1;
        tracing::debug!(target: "cinema", from = from.id(), to = to.id(), delta, "coupe sombre ↔ clair adoucie");
        if distance > SWOOP_DISTANCE {
            TransitionKind::Swoop
        } else {
            TransitionKind::Blend
        }
    }
}

impl std::fmt::Debug for CinemaDirector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CinemaDirector")
            .field("shots", &self.catalog.len())
            .field("running", &self.running)
            .field("shot", &self.shot_id())
            .field("transition", &self.transition.active.then_some(self.transition.kind))
            .field("stats", &self.stats)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    /// Le thème par défaut (Velours).
    pub(super) fn velvet() -> ScenePalette {
        let library = cf_render::ThemeLibrary::builtin().expect("thèmes livrés");
        *library.preset(cf_show::model::PresetTheme::Velvet)
    }

    #[test]
    fn un_plan_de_ciel_est_plus_sombre_qu_une_vue_de_ville() {
        let lumas = palette_lumas(&velvet());
        let sky = shot_luma("moon-pass", lumas);
        let city = shot_luma("god-view", lumas);
        assert!(city - sky >= CUT_FLASH_DELTA, "ville {city} ciel {sky} ({lumas:?})");
        // Deux plans au ras de la route : pas de flash.
        assert!((shot_luma("chase", lumas) - shot_luma("orbit", lumas)).abs() < CUT_FLASH_DELTA);
    }
}

#[cfg(test)]
mod gate_tests {
    use std::sync::Arc;

    use cf_show::limiter::{FlashBudget, FlashGate};

    use super::*;
    use crate::shots::{Chase, GodView, MoonPass};

    /// Réalisateur à trois plans, `moon-pass` à l'antenne, relié à un budget servi à `now`.
    fn director(gate: &Arc<FlashGate>) -> CinemaDirector {
        let mut director = CinemaDirector::new(vec![Box::new(MoonPass), Box::new(GodView), Box::new(Chase)], false, 7);
        director.current.spec = Some(0);
        director.link_flashes(Some(gate), palette_lumas(&tests::velvet()));
        director
    }

    #[test]
    fn une_coupe_sombre_vers_clair_est_comptee_comme_un_flash() {
        let gate = Arc::new(FlashGate::new());
        let mut budget = FlashBudget::new();
        let mut director = director(&gate);
        budget.serve(&gate, 10.0, false);
        assert_eq!(
            director.gate_luma(TransitionKind::Cut, 1, 10.0, 5.0, false),
            TransitionKind::Cut
        );
        assert_eq!(director.luma_cuts(), (1, 0));
        // Le départ est compté par le budget : un deuxième flash de l'écran attend l'écart de 0,25 s.
        let served = budget.serve(&gate, 10.016, false);
        assert_eq!(served.started, Some(FlashSource::CameraCut));
        assert_eq!(served.issued, None);
        // Budget sans jeton : la coupe suivante devient un fondu.
        assert_eq!(
            director.gate_luma(TransitionKind::Cut, 1, 10.02, 5.0, false),
            TransitionKind::Blend
        );
        assert_eq!(
            director.gate_luma(TransitionKind::Cut, 1, 10.02, 500.0, false),
            TransitionKind::Swoop
        );
        assert_eq!(director.luma_cuts(), (1, 2));
    }

    #[test]
    fn une_coupe_sans_saut_de_luminance_ne_consomme_rien() {
        let gate = Arc::new(FlashGate::new());
        let mut director = director(&gate);
        director.current.spec = Some(2);
        // Aucun jeton servi : une coupe qui compterait serait adoucie ; celle-ci (rue → rue) passe telle quelle.
        let chase_to_chase = director.gate_luma(TransitionKind::Cut, 2, 1.0, 5.0, false);
        assert_eq!(chase_to_chase, TransitionKind::Cut);
        assert_eq!(director.luma_cuts(), (0, 0));
    }

    #[test]
    fn flashs_coupes_toute_coupe_sombre_clair_devient_un_fondu() {
        let gate = Arc::new(FlashGate::new());
        let mut budget = FlashBudget::new();
        budget.set_policy(false, false);
        let mut director = director(&gate);
        for k in 0..20 {
            let now = f64::from(k) * 0.5;
            budget.serve(&gate, now, false);
            assert_eq!(
                director.gate_luma(TransitionKind::Cut, 1, now, 5.0, false),
                TransitionKind::Blend
            );
        }
    }
}

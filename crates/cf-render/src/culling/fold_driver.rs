//! Qui plie le monde, et quand (DA §5, idée n° 3) : pendant la montée (`Δ` dans la bande « Montée »), la courbure suit
//! `κ = κ_max·easeInOutCubic(progression)` sur 8 mesures ; à la frappe (fin de la montée et du creux d'avant-drop), elle
//! retombe par un ressort sous-amorti `ζ = 0,4` (un léger rebond sous zéro, que le culling couvre aussi).
//!
//! C'est une idée de rupture : elle passe par le budget de mise en scène (`Stage`, une idée par phrase, famille
//! géométrie). Pas de variation de luminance : seule la géométrie bouge.

use bevy::prelude::*;
use cf_show::density::DensityBand;
use cf_show::stage::FxFamily;

use super::fold::{FoldTuning, WorldFold};
use cf_runtime::{audio::BeatClock, audio::FilteredSignals, audio::Stage, audio::VisualDensity};

/// Identifiant d'idée du pli.
pub const IDEA_FOLD: &str = "rupture:fold";
/// Bail de l'idée auprès du budget de mise en scène (s), renouvelé à chaque image.
const IDEA_LEASE_S: f64 = 1.0;
/// Temps de montée jusqu'à `κ_max`.
pub const RISE_BEATS: f64 = 32.0;
/// Ressort du retour : fréquence (Hz) et amortissement (DA §4.1, impact).
const RETURN_HZ: f32 = 1.0;
const RETURN_ZETA: f32 = 0.4;
/// Le retour est fini sous ces seuils (part de `κ_max`, et par seconde).
const REST: f32 = 2e-3;
/// Pas d'intégration maximal (s), « stable aux pas de 50 ms ».
const MAX_DT_S: f32 = 0.05;

/// Phase du pli.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Flat,
    Rising {
        since: f64,
    },
    Returning,
}

/// Ce que le pli lit de l'image.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FoldInput {
    /// Pas (s).
    pub dt: f32,
    /// Temps musical (4 par mesure, croissant).
    pub beat: f64,
    /// La densité est dans la bande « Montée ».
    pub rising: bool,
    /// Creux d'avant-drop en cours : le pli tient jusqu'à la frappe.
    pub predrop: bool,
    /// Permis (pas en respiration).
    pub allowed: bool,
}

/// Le meneur du pli : sans état caché, une phase, une valeur et sa vitesse.
#[derive(Debug, Clone, Copy, Default)]
pub struct FoldDriver {
    phase: Phase,
    amount: f32,
    velocity: f32,
}

impl FoldDriver {
    /// Part de `κ_max` (−0,3..1).
    #[must_use]
    pub const fn amount(&self) -> f32 {
        self.amount
    }

    /// Le pli est-il en cours (montée ou retour) ?
    #[must_use]
    pub fn busy(&self) -> bool {
        self.phase != Phase::Flat
    }

    /// Avance d'une image. `may_start(secondes)` est consulté au début d'une montée ; `on_end` est appelé quand le
    /// monde est revenu à plat.
    pub fn update(&mut self, input: &FoldInput, may_start: &mut dyn FnMut(f64) -> bool) -> bool {
        // Le ressort semi-implicite n'est stable que sous `dt < 2/ω ≈ 0,32 s` : une suite d'images longues (gel, capture
        // de répétition) faisait croître la vitesse sans borne jusqu'au NaN. Au-delà de `MAX_DT_S`, le pli ralentit.
        let dt = if input.dt.is_finite() {
            input.dt.clamp(0.0, MAX_DT_S)
        } else {
            0.0
        };
        let mut ended = false;
        match self.phase {
            Phase::Flat => {
                if input.rising && input.allowed && may_start(0.0) {
                    self.phase = Phase::Rising { since: input.beat };
                }
            }
            Phase::Rising { since } => {
                let u = ((input.beat - since) / RISE_BEATS).clamp(0.0, 1.0) as f32;
                let target = ease_in_out_cubic(u);
                if dt > 1e-4 {
                    self.velocity = (target - self.amount) / dt;
                }
                self.amount = target;
                if !(input.rising || input.predrop) || !input.allowed {
                    self.phase = Phase::Returning;
                }
            }
            Phase::Returning => {
                let w = std::f32::consts::TAU * RETURN_HZ;
                // Semi-implicite, stable aux pas de 50 ms.
                self.velocity += (-w * w * self.amount - 2.0 * RETURN_ZETA * w * self.velocity) * dt;
                self.amount += self.velocity * dt;
                self.amount = self.amount.clamp(-0.3, 1.0);
                if self.amount.abs() < REST && self.velocity.abs() < REST * 10.0 {
                    *self = Self::default();
                    ended = true;
                }
            }
        }
        ended
    }
}

/// `easeInOutCubic` (DA §4.1).
#[must_use]
pub fn ease_in_out_cubic(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    if u < 0.5 {
        4.0 * u * u * u
    } else {
        1.0 - (-2.0 * u + 2.0).powi(3) / 2.0
    }
}

/// `CfSet::Simulate` : avance le pli et publie [`WorldFold`].
pub fn drive_fold(
    time: Res<Time<Real>>,
    density: Option<Res<VisualDensity>>,
    signals: Option<Res<FilteredSignals>>,
    show: Option<Res<cf_runtime::CurrentShowFx>>,
    (mut stage, forced): (Option<ResMut<Stage>>, Option<Res<cf_runtime::audio::RuptureOverride>>),
    (mut driver, mut clock): (Local<FoldDriver>, Local<BeatClock>),
    mut fold: ResMut<WorldFold>,
) {
    let density = density.map_or_else(Default::default, |d| d.0);
    // L'horloge continue : lire la grille ou les kicks selon le seuil de confiance faisait sauter la montée (revue C8-C9).
    let beat = match signals.as_deref() {
        Some(s) => clock.step_signals(s),
        None => clock.beat(),
    };
    let input = FoldInput {
        dt: time.delta_secs(),
        beat,
        rising: density.band == DensityBand::Rise,
        predrop: density.predrop,
        allowed: show.as_deref().is_none_or(|s| !s.0.breathing),
    };
    // Bail de l'idée : renouvelé à chaque image tant que le pli vit, sa durée n'a pas besoin du tempo.
    let bar_s = IDEA_LEASE_S;
    let busy = driver.busy();
    let ended = driver.update(&input, &mut |_| {
        stage
            .as_deref_mut()
            .is_none_or(|s| s.try_idea(IDEA_FOLD, &[FxFamily::Geometry], 2.0 * bar_s))
    });
    // L'idée se prolonge tant que le pli vit ; elle se libère au retour à plat.
    if let Some(stage) = stage.as_deref_mut() {
        if busy && driver.busy() {
            let _ = stage.try_idea(IDEA_FOLD, &[FxFamily::Geometry], 2.0 * bar_s);
        }
        if ended {
            let now = stage.now;
            stage.budget.end_idea(IDEA_FOLD, &[FxFamily::Geometry], now);
        }
    }
    let amount = forced.and_then(|f| f.fold).unwrap_or(driver.amount());
    let next = WorldFold::at(amount, &FoldTuning::default());
    if *fold != next {
        *fold = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn run(driver: &mut FoldDriver, frames: usize, from: usize, rising: bool, predrop: bool) -> Vec<f32> {
        (from..from + frames)
            .map(|i| {
                let input = FoldInput {
                    dt: DT,
                    beat: i as f64 * f64::from(DT) * 2.0,
                    rising,
                    predrop,
                    allowed: true,
                };
                driver.update(&input, &mut |_| true);
                driver.amount()
            })
            .collect()
    }

    #[test]
    fn monte_en_huit_mesures_tient_le_creux_puis_retombe_par_un_ressort() {
        let mut d = FoldDriver::default();
        // 32 temps à 120 BPM = 16 s.
        let up = run(&mut d, 1000, 0, true, false);
        assert!(up.windows(2).all(|w| w[1] >= w[0] - 1e-6), "montée non monotone");
        assert!((up[up.len() - 1] - 1.0).abs() < 1e-3);
        let hold = run(&mut d, 30, 1000, false, true);
        assert!(
            hold.iter().all(|a| (*a - 1.0).abs() < 1e-3),
            "le creux d'avant-drop tient le pli"
        );
        let down = run(&mut d, 600, 1030, false, false);
        let min = down.iter().copied().fold(f32::MAX, f32::min);
        assert!((-0.3..-0.05).contains(&min), "rebond sous-amorti attendu : {min}");
        assert!(!d.busy() && d.amount() == 0.0, "le pli revient à plat");
    }

    /// Revue C8-C9 : à 2 images par seconde (gel, capture de répétition), le ressort du retour divergeait jusqu'au NaN.
    #[test]
    fn des_images_longues_ne_font_pas_diverger_le_retour() {
        let mut d = FoldDriver::default();
        run(&mut d, 1000, 0, true, false);
        for i in 0..400 {
            let input = FoldInput {
                dt: 0.5,
                beat: 100.0 + f64::from(i),
                ..FoldInput::default()
            };
            d.update(&input, &mut |_| true);
            assert!(d.amount().is_finite() && d.velocity.is_finite(), "image {i}");
            assert!((-0.3..=1.0).contains(&d.amount()));
        }
        assert!(!d.busy(), "le pli revient à plat");
    }

    #[test]
    fn refuse_par_le_budget_le_monde_reste_plat() {
        let mut d = FoldDriver::default();
        for i in 0..300 {
            let input = FoldInput {
                dt: DT,
                beat: f64::from(i) * 0.03,
                rising: true,
                predrop: false,
                allowed: true,
            };
            d.update(&input, &mut |_| false);
            assert_eq!(d.amount(), 0.0);
        }
    }
}

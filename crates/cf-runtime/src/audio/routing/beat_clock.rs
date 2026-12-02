//! L'horloge musicale des idées de rupture (revue C8-C9) : continue, croissante et lisse.
//!
//! Le pli, le balayage et le colosse lisaient `grid_beat` quand la confiance dans la grille passait 0,5, `kick_beat`
//! sinon. Ces deux compteurs ne parlent pas la même langue (la grille compte les mesures depuis le début, silences
//! compris ; les kicks ne comptent que les kicks) : à chaque passage du seuil, la valeur lue sautait de plusieurs
//! dizaines de temps, sans hystérésis. Un épisode daté dans l'une restait alors coincé (un balayage « en cours » pour
//! des centaines de temps) ou s'arrêtait net (le monde déplié d'un coup), et le colosse sautait de pose.
//!
//! [`BeatClock`] n'avance que de l'écart de la source suivie entre deux images, mesuré dans sa propre langue : changer
//! de source ne fait plus sauter l'horloge. `dance_beat` règle la même question pour les mesures, mais par kicks
//! entiers ; les ruptures veulent une rampe lisse (la montée du pli, la marche du colosse), d'où cette horloge.

use super::FilteredSignals;

/// Au plus ce nombre de temps par image (une image de 0,5 s à 240 BPM) : au-delà, c'est un recalage, pas du temps.
pub const MAX_STEP_BEATS: f64 = 2.0;

/// L'horloge musicale continue des idées de rupture.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BeatClock {
    last: Option<(f64, f64)>,
    beat: f64,
}

impl BeatClock {
    /// Horloge à zéro.
    #[must_use]
    pub const fn new() -> Self {
        Self { last: None, beat: 0.0 }
    }

    /// Temps (croissant, continu).
    #[must_use]
    pub const fn beat(&self) -> f64 {
        self.beat
    }

    /// Avance d'une image : `grid` et `kicks` sont les deux compteurs bruts, `on_grid` dit lequel suivre.
    pub fn step(&mut self, grid: f64, kicks: f64, on_grid: bool) -> f64 {
        if let Some((g, k)) = self.last {
            let d = if on_grid { grid - g } else { kicks - k };
            if d.is_finite() {
                self.beat += d.clamp(0.0, MAX_STEP_BEATS);
            }
        }
        if grid.is_finite() && kicks.is_finite() {
            self.last = Some((grid, kicks));
        }
        self.beat
    }

    /// Avance d'une image depuis les signaux filtrés (la grille si sa confiance atteint 0,5).
    pub fn step_signals(&mut self, signals: &FilteredSignals) -> f64 {
        self.step(signals.grid_beat, signals.kick_beat, signals.grid_trust >= 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La grille est loin devant les kicks (silences, intro sans kick) : la confiance qui oscille autour du seuil ne
    /// fait ni sauter ni reculer l'horloge.
    #[test]
    fn changer_de_source_ne_fait_pas_sauter_l_horloge() {
        let mut c = BeatClock::new();
        let mut last = c.beat();
        for i in 0..2000 {
            let t = f64::from(i) / 60.0;
            let grid = 500.0 + t * 2.0;
            let kicks = 40.0 + t * 2.1;
            let beat = c.step(grid, kicks, i % 3 == 0);
            assert!(
                beat >= last && beat - last <= 0.04,
                "saut de {} à l'image {i}",
                beat - last
            );
            last = beat;
        }
        // Entre le débit de la grille (2 temps/s) et celui des kicks (2,1), sur 1999 images.
        let span = 1999.0 / 60.0;
        assert!((span * 2.0 - 1e-6..=span * 2.1 + 1e-6).contains(&last), "{last}");
    }

    #[test]
    fn un_compteur_non_fini_ou_qui_recule_n_avance_pas() {
        let mut c = BeatClock::new();
        c.step(10.0, 10.0, true);
        c.step(f64::NAN, 10.0, true);
        c.step(5.0, 10.0, true);
        assert!(c.beat().abs() < 1e-12 && c.beat().is_finite());
        c.step(5.5, 10.0, true);
        assert!((c.beat() - 0.5).abs() < 1e-12);
    }
}

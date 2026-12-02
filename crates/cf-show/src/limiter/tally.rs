//! Le bilan du verrou final sur une répétition ou une soirée (journal `flash.summary`) : le verrou est-il un filet, ou
//! lisse-t-il l'image en permanence ?
//!
//! Deux chiffres le disent : la **part du temps plafonné** (cible < 5 %) et les **flashs mesurés par seconde hors
//! drop** (cible ≤ 1). Les drops, qui ont la priorité du budget, sont comptés à part : un drop doit rester lisible,
//! ses flashs ne sont pas une dérive du contenu. Une seconde de bilan est « en drop » si un drop a frappé moins de
//! [`DROP_WINDOW_S`] avant sa fin.
//!
//! Sans Bevy ni allocation : quelques compteurs mis à jour à chaque image et à chaque bilan `flash.measured`.

use super::ceiling::MeasuredReport;

/// Durée (s) pendant laquelle un drop compte comme tel : le flash, la rupture et la retombée.
pub const DROP_WINDOW_S: f64 = 4.0;

/// Les compteurs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlashTally {
    elapsed_s: f64,
    ducked_s: f64,
    drop_s: f64,
    last_drop: Option<f64>,
    calm_flashes: u32,
    drop_flashes: u32,
    calm_peak: u8,
    drop_peak: u8,
    calm_over_one: u32,
}

/// Le bilan à un instant.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TallySummary {
    /// Temps compté (s).
    pub elapsed_s: f64,
    /// Part du temps où le plafond était engagé (0..1).
    pub ducked_share: f64,
    /// Temps passé en drop (s).
    pub drop_s: f64,
    /// Flashs mesurés par seconde, en moyenne hors drop.
    pub calm_flashes_per_s: f64,
    /// Flashs mesurés par seconde, en moyenne pendant les drops.
    pub drop_flashes_per_s: f64,
    /// Plus grand nombre de flashs sur une seconde glissante, hors drop.
    pub calm_peak: u8,
    /// Plus grand nombre de flashs sur une seconde glissante, en drop.
    pub drop_peak: u8,
    /// Secondes hors drop qui ont mesuré plus d'un flash.
    pub calm_seconds_over_one: u32,
}

impl FlashTally {
    /// Compteurs à zéro.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Un drop frappe à `now` (s, même horloge que les images).
    pub fn drop_hit(&mut self, now: f64) {
        if now.is_finite() {
            self.last_drop = Some(now);
        }
    }

    fn in_drop(&self, now: f64) -> bool {
        self.last_drop.is_some_and(|t| now >= t && now - t < DROP_WINDOW_S)
    }

    /// Une image de `dt` secondes finit à `now` ; `ducked` : le plafond était engagé.
    pub fn frame(&mut self, now: f64, dt: f64, ducked: bool) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.elapsed_s += dt;
        if ducked {
            self.ducked_s += dt;
        }
        if self.in_drop(now) {
            self.drop_s += dt;
        }
    }

    /// Un bilan `flash.measured` (une seconde avec au moins un flash), clos à `now`.
    pub fn report(&mut self, now: f64, report: &MeasuredReport) {
        if self.in_drop(now) {
            self.drop_flashes += u32::from(report.flashes);
            self.drop_peak = self.drop_peak.max(report.flashes);
        } else {
            self.calm_flashes += u32::from(report.flashes);
            self.calm_peak = self.calm_peak.max(report.flashes);
            if report.flashes > 1 {
                self.calm_over_one += 1;
            }
        }
    }

    /// Le bilan courant.
    #[must_use]
    pub fn summary(&self) -> TallySummary {
        let calm_s = self.elapsed_s - self.drop_s;
        let per_s = |n: u32, s: f64| if s >= 1.0 { f64::from(n) / s } else { 0.0 };
        TallySummary {
            elapsed_s: self.elapsed_s,
            ducked_share: if self.elapsed_s > 0.0 {
                self.ducked_s / self.elapsed_s
            } else {
                0.0
            },
            drop_s: self.drop_s,
            calm_flashes_per_s: per_s(self.calm_flashes, calm_s),
            drop_flashes_per_s: per_s(self.drop_flashes, self.drop_s),
            calm_peak: self.calm_peak,
            drop_peak: self.drop_peak,
            calm_seconds_over_one: self.calm_over_one,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limiter::CellMask;

    fn report(flashes: u8) -> MeasuredReport {
        MeasuredReport {
            at_s: 0.0,
            flashes,
            transitions: flashes * 2,
            red: false,
            peak_delta: 0.2,
            share: 0.1,
            ducked: false,
            cells: CellMask::EMPTY,
        }
    }

    #[test]
    fn le_bilan_separe_les_drops_et_compte_le_temps_plafonne() {
        let mut t = FlashTally::new();
        let dt = 0.05;
        // 20 s à 20 i/s ; plafonné de 5 à 6 s ; un drop à 10 s ; un flash par seconde de 0 à 9 s, 3 en drop.
        for i in 1..=400 {
            let now = f64::from(i) * dt;
            if (i - 1) == 200 {
                t.drop_hit(now - dt);
            }
            t.frame(now, dt, (5.0..6.0).contains(&now));
            if i % 20 == 0 && now <= 9.0 {
                t.report(now, &report(1));
            }
            if i % 20 == 0 && (11.0..=13.0).contains(&now) {
                t.report(now, &report(3));
            }
        }
        let s = t.summary();
        assert!((s.elapsed_s - 20.0).abs() < 1e-9);
        assert!((s.ducked_share - 0.05).abs() < 1e-3, "{s:?}");
        assert!((s.drop_s - DROP_WINDOW_S).abs() < 0.06, "{s:?}");
        assert!((s.calm_flashes_per_s - 9.0 / 16.0).abs() < 0.01, "{s:?}");
        assert!((s.drop_flashes_per_s - 9.0 / 4.0).abs() < 0.05, "{s:?}");
        assert_eq!((s.calm_peak, s.drop_peak, s.calm_seconds_over_one), (1, 3, 0));
    }

    #[test]
    fn un_bilan_vide_ne_divise_pas_par_zero() {
        let mut t = FlashTally::new();
        t.frame(0.0, f64::NAN, true);
        t.frame(0.0, -1.0, true);
        let s = t.summary();
        assert_eq!(s, TallySummary::default());
    }
}

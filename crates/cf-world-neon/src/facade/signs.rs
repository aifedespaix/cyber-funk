//! Les variations de lumière de l'habillage (C6) passées par le limiteur photosensible (règle 7 de `CLAUDE.md`, WCAG
//! 2.3.1) : les motifs de 16 pas des dix enseignes (P1 §3.2) et l'éclat des balises d'antenne.
//!
//! - **Enseignes.** Une enseigne est allumée par défaut ; chaque pas éteint de son motif (`motif_step`) devient une
//!   *extinction* demandée à un [`FlashLimiter`] propre à l'enseigne (une enseigne est une zone locale de l'image : les
//!   flashs de WCAG se comptent par zone). Le limiteur rend au plus 3 extinctions par seconde glissante, 0,25 s au moins
//!   entre deux, des fondus d'au moins `MIN_FADE`, et rien sans spectacle, flashs coupés ou en respiration : l'enseigne
//!   reste alors fixe. Un motif plus rapide que ce que tolère le limiteur perd des pas, il ne clignote jamais plus vite.
//! - **Balises.** `step(0,9, fract(t/1,6 + h))` de P2 §2.3 devient un éclat commun à toutes les balises (comme les feux
//!   d'un parc d'éoliennes) : une seule voie du limiteur, partant à chaque passage de `fract(t/1,6)` au-dessus de 0,9.
//!   Écart : la phase `h` par antenne n'est pas gardée (une voie par antenne ne serait plus bornée globalement).
//!
//! Le shader (`facade_visual*.wesl`) lit ces niveaux dans `facade.signs` et ne voit jamais le motif brut.

use bevy::math::Vec4;
use cf_show::limiter::{Channel, FlashLimiter, FlashRequest, MIN_FADE};

use crate::scenery::city::dressing::{CATALOG, motif_step};

/// Nombre d'enseignes (N01..N10).
pub const SIGN_COUNT: usize = 10;
/// Rang de la première enseigne dans le catalogue.
const FIRST_SIGN: usize = 10;
/// Période des balises (s) et seuil de leur éclat (P2 §2.3).
pub const BEACON_PERIOD_S: f64 = 1.6;
const BEACON_ON: f64 = 0.9;
/// Descente d'une extinction d'enseigne (s) : à peu près un pas de 16 à 128 BPM.
const DIP_DECAY_S: f32 = 0.12;
/// Descente de l'éclat d'une balise (s) : le dixième de sa période.
const BEACON_DECAY_S: f32 = 0.16;

/// Le motif de 16 pas d'une enseigne tel que le limiteur le lit. N10 (allumage lettre par lettre, P1 §3.2) s'éteint sur
/// le 1 : son premier pas est éteint ; l'allumage progressif est dans le shader.
#[must_use]
pub fn sign_motif(k: usize) -> u16 {
    if k == SIGN_COUNT - 1 {
        0x7FFF
    } else {
        CATALOG[FIRST_SIGN + k].motif
    }
}

/// La voie d'une enseigne et celle des balises.
#[derive(Debug, Clone, Default)]
struct Lane {
    limiter: FlashLimiter,
    last: bool,
}

impl Lane {
    /// Avance d'une image ; `start` vrai sur le front qui demande un départ.
    fn update(&mut self, dt_s: f32, now_s: f64, (flashes, breathing): (bool, bool), on: bool, decay_s: f32) {
        self.limiter.set_policy(flashes, breathing);
        if on && !self.last {
            self.limiter.trigger(
                FlashRequest {
                    channel: Channel::Flash,
                    peak: Channel::Flash.cap(),
                    attack_s: MIN_FADE,
                    decay_s,
                },
                now_s,
            );
        }
        self.last = on;
        self.limiter.step(dt_s);
    }

    /// Le niveau rendu, 0 → 1 (ramené au plafond de la voie).
    fn level(&self) -> f32 {
        self.limiter.value(Channel::Flash) / Channel::Flash.cap()
    }
}

/// Les onze voies de l'habillage : dix enseignes, une pour les balises.
#[derive(Debug, Clone, Default)]
pub struct SignFlash {
    signs: [Lane; SIGN_COUNT],
    beacon: Lane,
}

impl SignFlash {
    /// Relie les onze voies au budget de flashs unique de l'écran.
    pub fn link(&mut self, gate: &std::sync::Arc<cf_show::limiter::FlashGate>) {
        for lane in self.signs.iter_mut().chain(std::iter::once(&mut self.beacon)) {
            lane.limiter.link(gate, cf_show::limiter::FlashSource::Facade);
        }
    }

    /// Avance d'une image et rend les uniformes `facade.signs`. `policy` : `(flashes, breathing)` du spectacle, `None`
    /// sans spectacle ; `now_s` : horloge de la scène (s) ; `beat` : temps musical continu (la mesure en vaut 4).
    pub fn update(&mut self, dt_s: f32, now_s: f64, policy: Option<(bool, bool)>, beat: f64) -> [Vec4; 3] {
        let policy = policy.unwrap_or((false, true));
        let phase_bar = (beat / 4.0).rem_euclid(1.0) as f32;
        for (k, lane) in self.signs.iter_mut().enumerate() {
            // Un départ = le premier pas éteint d'une série.
            let off = !motif_step(sign_motif(k), phase_bar);
            lane.update(dt_s, now_s, policy, off, DIP_DECAY_S);
        }
        let blink = (now_s / BEACON_PERIOD_S).rem_euclid(1.0) >= BEACON_ON;
        self.beacon.update(dt_s, now_s, policy, blink, BEACON_DECAY_S);
        let d = |k: usize| self.signs[k].level();
        [
            Vec4::new(d(0), d(1), d(2), d(3)),
            Vec4::new(d(4), d(5), d(6), d(7)),
            Vec4::new(d(8), d(9), self.beacon.level(), 0.0),
        ]
    }
}

#[cfg(test)]
mod tests {
    use cf_show::limiter::{MAX_FLASHES_PER_SECOND, MIN_FADE};

    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// Rejoue `seconds` s à `bpm` ; rend les onze niveaux de chaque image.
    fn run(policy: Option<(bool, bool)>, bpm: f64, seconds: f32) -> Vec<[f32; 11]> {
        let mut flash = SignFlash::default();
        (0..(seconds / DT) as usize)
            .map(|i| {
                let t = f64::from(DT) * i as f64;
                let u = flash.update(DT, t, policy, t * bpm / 60.0);
                let mut out = [0.0; 11];
                for (k, o) in out.iter_mut().enumerate() {
                    *o = u[k / 4][k % 4];
                }
                out
            })
            .collect()
    }

    #[test]
    fn sans_spectacle_flashs_coupes_ou_respiration_rien_ne_bouge() {
        for policy in [None, Some((false, false)), Some((false, true)), Some((true, true))] {
            assert!(
                run(policy, 128.0, 6.0).iter().all(|l| l.iter().all(|&v| v == 0.0)),
                "{policy:?} : une extinction ou une balise malgré la politique"
            );
        }
    }

    #[test]
    fn motifs_et_balises_tenus_par_le_limiteur() {
        // 174 BPM : le pire cas courant, des pas de 86 ms (N05 demande 4 extinctions par demi-mesure).
        for bpm in [90.0, 128.0, 174.0] {
            let levels = run(Some((true, false)), bpm, 12.0);
            let window = (1.0 / DT) as usize;
            for lane in 0..11 {
                let l: Vec<f32> = levels.iter().map(|v| v[lane]).collect();
                let starts: Vec<usize> = (1..l.len()).filter(|&i| l[i] > 0.0 && l[i - 1] == 0.0).collect();
                // Toutes les enseignes à motif et les balises partent ; N08 (toujours allumée) jamais.
                if lane == 7 {
                    assert!(starts.is_empty(), "N08 s'éteint à {bpm} BPM");
                } else {
                    assert!(starts.len() >= 4, "voie {lane} à {bpm} BPM : {} départs", starts.len());
                }
                for &s in &starts {
                    let n = starts.iter().filter(|&&t| t >= s && t < s + window).count();
                    assert!(
                        n <= MAX_FLASHES_PER_SECOND,
                        "voie {lane} à {bpm} BPM : {n} départs en 1 s"
                    );
                }
                let max_step = DT / MIN_FADE + 1e-3;
                for pair in l.windows(2) {
                    let jump = (pair[0] - pair[1]).abs();
                    assert!(jump <= max_step, "voie {lane} à {bpm} BPM : saut de {jump}");
                }
                assert!(l.iter().all(|&v| (0.0..=1.0 + 1e-6).contains(&v)));
            }
        }
    }

    #[test]
    fn les_motifs_lents_passent_entiers() {
        // N02 (un pas sur quatre allumé : une extinction par temps) à 90 BPM : 1,5 extinction par seconde, aucune perdue.
        let levels = run(Some((true, false)), 90.0, 8.0);
        let starts = (1..levels.len())
            .filter(|&i| levels[i][1] > 0.0 && levels[i - 1][1] == 0.0)
            .count();
        assert!((11..=13).contains(&starts), "{starts} extinctions de N02 en 8 s");
        // Les balises : une par période de 1,6 s.
        let beacons = (1..levels.len())
            .filter(|&i| levels[i][10] > 0.0 && levels[i - 1][10] == 0.0)
            .count();
        assert!((4..=5).contains(&beacons), "{beacons} éclats de balise en 8 s");
    }

    #[test]
    fn n10_s_eteint_sur_le_un() {
        assert!(!motif_step(sign_motif(9), 0.01));
        assert!((1..16).all(|s| motif_step(sign_motif(9), (s as f32 + 0.5) / 16.0)));
    }
}

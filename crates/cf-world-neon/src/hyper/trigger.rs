//! Le déclencheur générique des événements de quartier (P1 §0) : bascule de Schmitt (`θ_on > θ_off`), maintien,
//! quantification au prochain temps ou à la prochaine mesure (`φ → 0`), puis cooldown en temps musicaux.
//!
//! Une condition à plusieurs clauses (`z(F_B) > 2 ∧ B > 0,6`) se lit comme un **score** : le minimum des clauses
//! normalisées ([`above`], [`below`]), qui vaut 1 au seuil exact. La bascule monte au-dessus de `on` (1 par défaut) et ne
//! retombe que sous `off` (0,85 : 15 % d'hystérésis) ; un signal qui hésite autour du seuil ne déclenche qu'une fois.
//!
//! Le temps est musical (`beat`, en temps, 4 par mesure, croissant) : le cooldown et le maintien suivent le tempo.

/// La clause `x > v`, normalisée : `x / v` (1 au seuil).
#[must_use]
pub fn above(x: f32, v: f32) -> f32 {
    if v.abs() < f32::EPSILON { x + 1.0 } else { x / v }
}

/// La clause `x < v` pour un signal de 0 à 1, normalisée : `(1 − x) / (1 − v)` (1 au seuil).
#[must_use]
pub fn below(x: f32, v: f32) -> f32 {
    (1.0 - x) / (1.0 - v).max(f32::EPSILON)
}

/// Où tombe le départ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantize {
    /// Tout de suite (l'attaque elle-même est le temps : un kick).
    Now,
    /// Au prochain temps.
    Beat,
    /// À la prochaine mesure.
    Bar,
}

impl Quantize {
    /// Une frontière est-elle franchie entre `from` et `to` (temps) ?
    #[must_use]
    pub fn crossed(self, from: f64, to: f64) -> bool {
        match self {
            Self::Now => true,
            Self::Beat => to.floor() > from.floor(),
            Self::Bar => (to / 4.0).floor() > (from / 4.0).floor(),
        }
    }
}

/// Le réglage d'un déclencheur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriggerSpec {
    /// Seuil de montée du score.
    pub on: f32,
    /// Seuil de descente (`< on`).
    pub off: f32,
    /// Maintien au-dessus de `on` exigé avant d'armer, en temps.
    pub hold_beats: f64,
    /// Où tombe le départ.
    pub quantize: Quantize,
    /// Cooldown après un départ, en temps.
    pub cooldown_beats: f64,
}

impl TriggerSpec {
    /// Seuil à 1, 15 % d'hystérésis, sans maintien.
    #[must_use]
    pub const fn new(quantize: Quantize, cooldown_beats: f64) -> Self {
        Self {
            on: 1.0,
            off: 0.85,
            hold_beats: 0.0,
            quantize,
            cooldown_beats,
        }
    }

    /// Le même, avec un maintien de `beats` temps.
    #[must_use]
    pub const fn hold(mut self, beats: f64) -> Self {
        self.hold_beats = beats;
        self
    }
}

/// Un déclencheur : la bascule, l'attente de la frontière, le cooldown. Taille fixe, sans allocation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trigger {
    spec: TriggerSpec,
    high: bool,
    high_since: f64,
    /// Un front a été vu et pas encore tiré : une bascule tire une fois par montée.
    pending: bool,
    used: bool,
    ready_at: f64,
    last_beat: f64,
    last_fire: Option<f64>,
}

impl Trigger {
    /// Un déclencheur au repos.
    #[must_use]
    pub const fn new(spec: TriggerSpec) -> Self {
        Self {
            spec,
            high: false,
            high_since: 0.0,
            pending: false,
            used: false,
            ready_at: f64::NEG_INFINITY,
            last_beat: f64::NEG_INFINITY,
            last_fire: None,
        }
    }

    /// La bascule est-elle haute ?
    #[must_use]
    pub fn high(&self) -> bool {
        self.high
    }

    /// La bascule est-elle haute depuis le maintien exigé ?
    #[must_use]
    pub fn held(&self, beat: f64) -> bool {
        self.high && beat - self.high_since >= self.spec.hold_beats
    }

    /// Temps musical du dernier départ.
    #[must_use]
    pub fn last_fire(&self) -> Option<f64> {
        self.last_fire
    }

    /// Avance d'une image. `score` : la condition normalisée ; `beat` : le temps musical. Vrai sur l'image du départ.
    pub fn update(&mut self, score: f32, beat: f64) -> bool {
        let score = if score.is_finite() { score } else { 0.0 };
        if self.high {
            if score < self.spec.off {
                self.high = false;
                self.pending = false;
                self.used = false;
            }
        } else if score > self.spec.on {
            self.high = true;
            self.high_since = beat;
        }
        if self.held(beat) && !self.used && beat >= self.ready_at {
            self.pending = true;
        }
        let from = if self.last_beat.is_finite() {
            self.last_beat
        } else {
            beat
        };
        self.last_beat = beat;
        if self.pending && self.spec.quantize.crossed(from, beat) {
            self.pending = false;
            self.used = true;
            self.ready_at = beat + self.spec.cooldown_beats;
            self.last_fire = Some(beat);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bascule_de_schmitt_un_seul_depart_par_montee() {
        let mut t = Trigger::new(TriggerSpec::new(Quantize::Now, 0.0));
        let mut fired = 0;
        // Le score hésite entre 0,9 et 1,1 : il ne repasse jamais sous 0,85.
        for i in 0..200 {
            let score = if i % 2 == 0 { 1.1 } else { 0.9 };
            fired += usize::from(t.update(score, f64::from(i) * 0.1));
        }
        assert_eq!(fired, 1);
        // Il retombe franchement puis remonte : un second départ.
        t.update(0.5, 30.0);
        assert!(t.update(1.2, 30.1));
    }

    #[test]
    fn quantifie_sur_la_mesure_et_tient_le_cooldown() {
        let mut t = Trigger::new(TriggerSpec::new(Quantize::Bar, 16.0 * 4.0));
        let mut fires = Vec::new();
        let mut beat: f64 = 0.3;
        while beat < 200.0 {
            // La condition monte et retombe toutes les deux mesures.
            let score = if (beat / 8.0).fract() < 0.5 { 2.0 } else { 0.0 };
            if t.update(score, beat) {
                fires.push(beat);
            }
            beat += 0.05;
        }
        assert_ne!(fires.len(), 0, "aucun départ");
        for f in &fires {
            assert!((f / 4.0).fract() < 0.05 / 4.0 + 1e-9, "départ hors de la mesure : {f}");
        }
        for pair in fires.windows(2) {
            assert!(pair[1] - pair[0] >= 64.0 - 1e-9, "cooldown non tenu : {pair:?}");
        }
    }

    #[test]
    fn maintien_exige() {
        let mut t = Trigger::new(TriggerSpec::new(Quantize::Now, 0.0).hold(8.0));
        let mut first = None;
        for i in 0..400 {
            let beat = f64::from(i) * 0.05;
            if t.update(1.5, beat) && first.is_none() {
                first = Some(beat);
            }
        }
        assert!(first.is_some_and(|b| (8.0..8.1).contains(&b)), "{first:?}");
    }

    #[test]
    fn clauses_normalisees() {
        assert!((above(2.0, 2.0) - 1.0).abs() < 1e-6);
        assert!(below(0.2, 0.3) > 1.0 && below(0.4, 0.3) < 1.0);
    }
}

//! Le budget de mise en scène (DA §4.2, règles 2 et 4 du contraste temporel).
//!
//! - **Budget de simultanéité** : trois familles d'effets au plus en même temps, parmi géométrie, émissif, caméra,
//!   post-process, particules, brume. Quand plusieurs effets se disputent la place, la priorité va à la famille la
//!   moins utilisée depuis 16 mesures : c'est la [`Freshness`] de `cf-show`, avec une récupération de 16 mesures.
//! - **Une idée par phrase** : un événement de quartier ou une idée de rupture à la fois ; une idée qui finit ne laisse
//!   pas sa place à une autre dans la même phrase.
//!
//! Sans Bevy, sans allocation après la construction (la fraîcheur connaît les six familles d'avance). Le temps est
//! injecté (`now`, s) ; la phrase est un numéro (16 temps de la grille).

use crate::freshness::Freshness;

/// Une famille d'effets (DA §4.2, règle 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FxFamily {
    /// Déformation du monde (pli, macro-géométrie).
    Geometry,
    /// Lumière émise (néons, hologrammes, colosse).
    Emissive,
    /// Mouvement de caméra imposé (hors réalisateur ordinaire).
    Camera,
    /// Post-process (balayage temporel, persistance poussée).
    PostFx,
    /// Particules.
    Particles,
    /// Brume.
    Fog,
}

impl FxFamily {
    /// Les six familles.
    pub const ALL: [Self; 6] = [
        Self::Geometry,
        Self::Emissive,
        Self::Camera,
        Self::PostFx,
        Self::Particles,
        Self::Fog,
    ];

    const fn index(self) -> usize {
        self as usize
    }

    /// Identifiant de fraîcheur.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Geometry => "family:geometry",
            Self::Emissive => "family:emissive",
            Self::Camera => "family:camera",
            Self::PostFx => "family:postfx",
            Self::Particles => "family:particles",
            Self::Fog => "family:fog",
        }
    }
}

/// Familles en même temps, au plus.
pub const MAX_FAMILIES: usize = 3;
/// Mesures de récupération de la fraîcheur des familles.
pub const RECOVERY_BARS: f64 = 16.0;

/// Refus d'une demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageRefusal {
    /// Une autre idée est en cours.
    IdeaBusy,
    /// Une autre idée a déjà eu cette phrase.
    PhraseTaken,
    /// Trois familles sont déjà prises.
    Budget,
}

/// Le budget de mise en scène.
#[derive(Debug, Clone)]
pub struct StageBudget {
    until: [f64; 6],
    freshness: Freshness,
    idea: Option<&'static str>,
    idea_until: f64,
    idea_phrase: Option<u64>,
}

impl Default for StageBudget {
    fn default() -> Self {
        Self::new(120.0)
    }
}

impl StageBudget {
    /// Budget vide ; `bpm` fixe la récupération de la fraîcheur (16 mesures).
    #[must_use]
    pub fn new(bpm: f64) -> Self {
        let bar_s = 240.0 / bpm.max(30.0);
        let ids = FxFamily::ALL.map(FxFamily::id);
        Self {
            until: [f64::NEG_INFINITY; 6],
            freshness: Freshness::with_recovery(&ids, RECOVERY_BARS * bar_s),
            idea: None,
            idea_until: f64::NEG_INFINITY,
            idea_phrase: None,
        }
    }

    /// La famille est-elle occupée à `now` ?
    #[must_use]
    pub fn busy(&self, family: FxFamily, now: f64) -> bool {
        now < self.until[family.index()]
    }

    /// Nombre de familles occupées à `now`.
    #[must_use]
    pub fn active(&self, now: f64) -> usize {
        FxFamily::ALL.iter().filter(|f| self.busy(**f, now)).count()
    }

    /// Priorité d'une famille (plus grand : moins utilisée depuis 16 mesures).
    #[must_use]
    pub fn priority(&self, family: FxFamily, now: f64) -> f64 {
        self.freshness.weight(family.id(), now)
    }

    /// Parmi `candidates`, la famille à servir d'abord (la moins utilisée), ou `None` si la liste est vide.
    #[must_use]
    pub fn first(&self, candidates: &[FxFamily], now: f64) -> Option<FxFamily> {
        candidates
            .iter()
            .copied()
            .max_by(|a, b| self.priority(*a, now).total_cmp(&self.priority(*b, now)))
    }

    /// Demande `families` de `now` à `until` : admise si le total reste ≤ [`MAX_FAMILIES`] (une famille déjà prise
    /// ne compte qu'une fois, et voit son échéance prolongée).
    ///
    /// # Errors
    ///
    /// [`StageRefusal::Budget`] si le budget serait dépassé.
    pub fn request(&mut self, families: &[FxFamily], now: f64, until: f64) -> Result<(), StageRefusal> {
        let fresh = FxFamily::ALL
            .iter()
            .filter(|f| families.contains(f) && !self.busy(**f, now))
            .count();
        if self.active(now) + fresh > MAX_FAMILIES {
            return Err(StageRefusal::Budget);
        }
        for family in families {
            let slot = &mut self.until[family.index()];
            if *slot <= now {
                self.freshness.mark(family.id(), now);
            }
            *slot = slot.max(until);
        }
        Ok(())
    }

    /// Libère `families` à `now` (un effet fini plus tôt que prévu).
    pub fn release(&mut self, families: &[FxFamily], now: f64) {
        for family in families {
            let slot = &mut self.until[family.index()];
            *slot = slot.min(now);
        }
    }

    /// L'idée en cours à `now`.
    #[must_use]
    pub fn idea(&self, now: f64) -> Option<&'static str> {
        self.idea.filter(|_| now < self.idea_until)
    }

    /// Demande l'idée `id` (événement de quartier ou idée de rupture) pendant la phrase `phrase`, de `now` à `until`,
    /// avec ses familles. La même idée en cours se prolonge.
    ///
    /// # Errors
    ///
    /// [`StageRefusal::IdeaBusy`] si une autre idée tourne, [`StageRefusal::PhraseTaken`] si une autre idée a déjà
    /// commencé dans cette phrase, [`StageRefusal::Budget`] si ses familles dépassent le budget.
    pub fn request_idea(
        &mut self,
        id: &'static str,
        families: &[FxFamily],
        phrase: u64,
        now: f64,
        until: f64,
    ) -> Result<(), StageRefusal> {
        let same = self.idea == Some(id);
        if let Some(current) = self.idea(now)
            && current != id
        {
            return Err(StageRefusal::IdeaBusy);
        }
        if !same && self.idea_phrase == Some(phrase) {
            return Err(StageRefusal::PhraseTaken);
        }
        self.request(families, now, until)?;
        if same && now < self.idea_until {
            self.idea_until = self.idea_until.max(until);
        } else {
            self.idea = Some(id);
            self.idea_until = until;
            self.idea_phrase = Some(phrase);
        }
        Ok(())
    }

    /// Termine l'idée `id` à `now` et libère ses familles.
    pub fn end_idea(&mut self, id: &'static str, families: &[FxFamily], now: f64) {
        if self.idea == Some(id) {
            self.idea_until = self.idea_until.min(now);
            self.release(families, now);
        }
    }

    /// Repart de zéro (nouveau set).
    pub fn reset(&mut self) {
        self.until = [f64::NEG_INFINITY; 6];
        self.freshness.reset();
        self.freshness.known(&FxFamily::ALL.map(FxFamily::id));
        self.idea = None;
        self.idea_until = f64::NEG_INFINITY;
        self.idea_phrase = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FxFamily::{Camera, Emissive, Fog, Geometry, Particles, PostFx};

    #[test]
    fn trois_familles_au_plus() {
        let mut b = StageBudget::default();
        assert!(b.request(&[Geometry, Emissive], 0.0, 10.0).is_ok());
        assert!(b.request(&[Camera], 1.0, 5.0).is_ok());
        assert_eq!(b.request(&[PostFx], 2.0, 4.0), Err(StageRefusal::Budget));
        // Une famille déjà prise ne compte pas deux fois.
        assert!(b.request(&[Emissive], 2.0, 12.0).is_ok());
        // La caméra se libère à 5 s : la place revient.
        assert!(b.request(&[PostFx], 5.0, 8.0).is_ok());
        assert_eq!(b.active(6.0), 3);
        b.release(&[PostFx], 7.0);
        assert_eq!(b.active(7.0), 2);
    }

    #[test]
    fn la_famille_la_moins_utilisee_passe_d_abord() {
        let mut b = StageBudget::new(120.0);
        for i in 0..4 {
            let t = f64::from(i) * 3.0;
            assert!(b.request(&[Fog], t, t + 1.0).is_ok());
        }
        assert!(b.request(&[Particles], 12.0, 13.0).is_ok());
        assert_eq!(b.first(&[Fog, Particles, Geometry], 14.0), Some(Geometry));
        assert_eq!(b.first(&[Fog, Particles], 14.0), Some(Particles));
    }

    #[test]
    fn une_idee_par_phrase() {
        let mut b = StageBudget::default();
        assert!(b.request_idea("fold", &[Geometry], 3, 0.0, 8.0).is_ok());
        assert_eq!(
            b.request_idea("slit", &[PostFx], 3, 1.0, 4.0),
            Err(StageRefusal::IdeaBusy)
        );
        // La même idée se prolonge.
        assert!(b.request_idea("fold", &[Geometry], 3, 2.0, 9.0).is_ok());
        b.end_idea("fold", &[Geometry], 9.0);
        // Finie, elle ne cède pas sa phrase.
        assert_eq!(
            b.request_idea("slit", &[PostFx], 3, 9.5, 12.0),
            Err(StageRefusal::PhraseTaken)
        );
        assert!(b.request_idea("slit", &[PostFx], 4, 10.0, 12.0).is_ok());
        assert_eq!(b.idea(11.0), Some("slit"));
        assert_eq!(b.idea(12.5), None);
    }

    #[test]
    fn une_idee_refusee_par_le_budget_ne_prend_pas_la_phrase() {
        let mut b = StageBudget::default();
        assert!(b.request(&[Fog, Particles, Camera], 0.0, 30.0).is_ok());
        assert_eq!(
            b.request_idea("colossus", &[Emissive], 1, 1.0, 20.0),
            Err(StageRefusal::Budget)
        );
        assert_eq!(b.idea(2.0), None);
        b.release(&[Camera], 2.0);
        assert!(b.request_idea("colossus", &[Emissive], 1, 3.0, 20.0).is_ok());
        b.reset();
        assert_eq!(b.active(4.0), 0);
    }
}

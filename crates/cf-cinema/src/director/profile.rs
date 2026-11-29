//! Accesseurs du réalisateur : coupes, transition, bilan, secousse, et ce que la finition de la caméra (`crate::camera`)
//! en lit (mode calme, longueur du plan).

use super::{CinemaDirector, DirectorStats};
use crate::types::TransitionKind;

impl CinemaDirector {
    /// Mode calme (transitions lentes, pas de coupe « waouh ») : la finition de la caméra n'y ajoute aucun accent.
    #[must_use]
    pub const fn calm(&self) -> bool {
        self.calm
    }

    /// Le plan à l'antenne est un plan long (durée maximale ≥ [`crate::camera::LONG_SHOT_S`]) : pas de tremblement.
    #[must_use]
    pub fn long_shot(&self) -> bool {
        let slot = if self.transition.active {
            &self.incoming
        } else {
            &self.current
        };
        slot.spec
            .and_then(|i| self.catalog.get(i))
            .is_some_and(|s| s.max_seconds() >= crate::camera::LONG_SHOT_S)
    }

    /// Nombre de coupes franches depuis le début (voir `cf_render::ShotCuts`).
    #[must_use]
    pub const fn cut_count(&self) -> u64 {
        self.cut_count
    }

    /// Une transition est en cours (son genre).
    #[must_use]
    pub fn transition(&self) -> Option<TransitionKind> {
        self.transition.active.then_some(self.transition.kind)
    }

    /// Ce que le réalisateur a fait depuis son démarrage.
    #[must_use]
    pub fn stats(&self) -> DirectorStats {
        self.stats
    }

    /// Secousse (0 → 1) que la voiture inflige à l'écran cette image (atterrissage, déploiement) ; lue une fois.
    pub fn take_shake(&mut self) -> f32 {
        self.sync.take_shake()
    }
}

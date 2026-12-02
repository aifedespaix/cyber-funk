//! L'extrait du spectacle que lisent les effets (post-process, monde) : contrat entre le chef du spectacle (runtime) et
//! le rendu. Le pont du spectacle l'écrit ; les effets le lisent sans dépendre du chef.

use bevy::prelude::*;
use cf_show::director::ShowState;
use cf_show::drop::{DropFxPackage, DropPlan};

/// Ce que les effets lisent du spectacle à chaque image : un extrait du `ShowState` (et du drop préparé), copiable,
/// pour que la logique se teste sans chef du spectacle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShowFxInput {
    /// Flashs permis (`FlashKill` les coupe).
    pub flashes: bool,
    /// Mode respiration : aucun flash, séparation RVB presque nulle.
    pub breathing: bool,
    /// Escalade lissée, 0 → 1.
    pub heat: f32,
    /// Facteur de temps du monde (1 normal) : en dessous de 0,6, rendu de bullet-time.
    pub time_scale: f32,
    /// Monte à chaque entrée de cue (`levelSeq` de Sillage) : déclenche la vague de lumière.
    pub cue_seq: u32,
    /// `gates.fx.rgb_split` du look : dosage de la séparation RVB du kick, 0 → 1.
    pub fx_rgb_split: f32,
    /// `gates.fx.flash` du look : dosage des flashs de kick, 0 → 1.
    pub fx_flash: f32,
    /// Effets du drop qui frappe **dans cette image** (`dropNow ? drop.fx`), sinon `None`.
    pub drop: Option<DropFxPackage>,
}

impl ShowFxInput {
    /// Extrait de l'état du spectacle de l'image ; `drop` est le drop préparé (`ShowDirector::drop_plan`).
    #[must_use]
    pub fn from_show(state: &ShowState, drop: Option<&DropPlan>) -> Self {
        let gates = state.gates();
        Self {
            flashes: state.flashes,
            breathing: state.breathing,
            heat: state.heat,
            time_scale: state.time_scale,
            cue_seq: state.cue_seq,
            fx_rgb_split: gates.fx.rgb_split,
            fx_flash: gates.fx.flash,
            drop: if state.drop_now { drop.map(|plan| plan.fx) } else { None },
        }
    }
}

/// L'extrait du spectacle de l'image pour les effets. Écrite par un seul système, le pont du spectacle.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Deref)]
pub struct CurrentShowFx(pub ShowFxInput);

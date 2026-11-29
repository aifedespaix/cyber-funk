//! Le branchement Bevy du moteur de routage : signaux filtrés, onde de kick et densité visuelle.

use bevy::prelude::*;
use cf_show::density::DensityState;

use super::engine::RoutingEngine;
use super::matrix::RoutingMatrix;
use super::signals::FilteredSignals;
use crate::CfSet;
use crate::audio::{AudioFeatures, Kick, VisualLatency};
use crate::show::CurrentShow;

/// La densité visuelle `Δ` (DA §4.2), publiée à côté de l'état du show : une copie de `ShowState::density` qui existe
/// aussi sans show chargé (valeur d'ouverture).
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct VisualDensity(pub DensityState);

/// Ajoute [`FilteredSignals`], [`RoutingEngine`] et [`VisualDensity`], et les met à jour en `CfSet::Show`, après le
/// chef du spectacle (la politique de flashs et `Δ` sont les siens).
#[derive(Debug, Default)]
pub struct RoutingPlugin;

impl Plugin for RoutingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FilteredSignals>()
            .init_resource::<VisualDensity>()
            .init_resource::<Stage>()
            .init_resource::<RuptureOverride>()
            .insert_resource(RoutingEngine::new(&RoutingMatrix::default_matrix()))
            .add_systems(
                Update,
                (route_signals, publish_density, update_stage)
                    .chain()
                    .in_set(CfSet::Show)
                    .after(crate::show::run_show),
            );
    }
}

fn route_signals(
    mut engine: ResMut<RoutingEngine>,
    mut signals: ResMut<FilteredSignals>,
    mut kicks: MessageReader<Kick>,
    features: Res<AudioFeatures>,
    latency: Res<VisualLatency>,
    time: Res<Time<Real>>,
    show: Option<Res<CurrentShow>>,
) {
    let (flashes, breathing) = show.map_or((true, false), |s| (s.flashes, s.breathing));
    signals.begin_frame();
    engine.update(
        &mut signals,
        &features.0,
        time.delta_secs(),
        time.elapsed_secs_f64(),
        latency.seconds() as f32,
        (flashes, breathing),
    );
    // Les kicks s'enregistrent APRÈS `update` : l'onde vieillit de `dt` dans `update`, donc un kick posé avant verrait
    // son accent déjà entamé à l'image où il naît (sous ~41 i/s il passerait sous le seuil 0,8 des détecteurs de front
    // et le flash n'aurait jamais lieu).
    for _ in kicks.read() {
        signals.register_kick();
    }
}

/// Le budget de mise en scène de l'image (DA §4.2, règles 2 et 4 : trois familles d'effets au plus, une idée par
/// phrase), partagé par les événements de quartier et les idées de rupture (C9). Écrit en `CfSet::Show` (l'heure et la
/// phrase), consulté par ceux qui veulent commencer un effet ; sans grille, la phrase suit les kicks.
#[derive(Resource, Debug, Clone, Default)]
pub struct Stage {
    /// Le budget (`cf-show`).
    pub budget: cf_show::stage::StageBudget,
    /// Horloge (s) de l'image.
    pub now: f64,
    /// Numéro de la phrase (16 temps) de l'image.
    pub phrase: u64,
}

impl Stage {
    /// Demande l'idée `id` pendant `seconds`, avec ses familles : vrai si elle peut commencer (ou continuer).
    pub fn try_idea(&mut self, id: &'static str, families: &[cf_show::stage::FxFamily], seconds: f64) -> bool {
        let (now, phrase) = (self.now, self.phrase);
        self.budget
            .request_idea(id, families, phrase, now, now + seconds.max(0.0))
            .is_ok()
    }
}

/// Forçage des idées de rupture (démos, captures, débogage de l'opérateur) : `Some(part)` impose l'idée à cette part
/// (0..1) sans passer par son déclencheur ni par le budget. `None` partout en show.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct RuptureOverride {
    /// Pli du monde (part de `κ_max`).
    pub fold: Option<f32>,
    /// Balayage temporel (part du mélange).
    pub slit: Option<f32>,
    /// Colosse (lumière).
    pub colossus: Option<f32>,
}

/// Avance l'horloge et la phrase du budget de mise en scène.
fn update_stage(time: Res<Time<Real>>, signals: Res<FilteredSignals>, mut stage: ResMut<Stage>) {
    stage.now = time.elapsed_secs_f64();
    let beat = if signals.grid_trust >= 0.5 {
        signals.grid_beat
    } else {
        f64::from(signals.kick_count)
    };
    stage.phrase = (beat.max(0.0) / 16.0).floor() as u64;
}

fn publish_density(show: Option<Res<CurrentShow>>, mut density: ResMut<VisualDensity>) {
    if let Some(show) = show {
        density.0 = show.0.density;
    }
}

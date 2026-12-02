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

/// Interrupteurs de calibration (développement) : coupent une famille de pulsations ou un élément du monde pour mesurer
/// sa part dans les flashs mesurés par le verrou final, par élimination. Lus une fois au lancement dans `CF_MUTE` (liste
/// séparée par des virgules : `kick` pour l'onde de kick, `targets` pour les cibles routées, `bloom` pour la respiration
/// du bloom, `facades`, `beams`, `signs` pour cacher ces éléments du monde, `drops` pour les gouttes sur l'objectif,
/// `facade_audio` pour des façades qui ne réagissent plus au son), et
/// `CF_GLOW_PEAK` (sommet de l'accent lumineux du kick, au lieu de `GLOW_PEAK`). Tout à faux en show : aucune interface
/// d'opérateur ne les touche.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "interrupteurs de calibration indépendants, lus un à un"
)]
pub struct CalibrationMute {
    /// Aucun kick n'est enregistré : l'onde et l'impulsion restent éteintes.
    pub kick: bool,
    /// Toutes les cibles routées restent à zéro.
    pub targets: bool,
    /// Le bloom ne respire plus sur le kick.
    pub bloom: bool,
    /// Façades cachées (`cf-world-neon`).
    pub facades: bool,
    /// Faisceaux cachés (`cf-world-neon`).
    pub beams: bool,
    /// Enseignes cachées (`cf-world-neon`).
    pub signs: bool,
    /// Pas de gouttes sur l'objectif.
    pub drops: bool,
    /// Façades visibles mais sourdes : ni pouls, ni bandes, ni charleston, ni attaques (`cf-world-neon`).
    pub facade_audio: bool,
    /// Sommet de l'accent lumineux imposé (calibration), `None` : [`GLOW_PEAK`](super::GLOW_PEAK).
    pub glow_peak: Option<f32>,
    /// L'accent lumineux rend l'impulsion brute (le contenu d'avant l'étape 6) : la mesure « avant » avec le même binaire
    /// (`CF_GLOW_RAW=1`).
    pub glow_raw: bool,
}

impl CalibrationMute {
    /// Depuis une liste `kick,targets,bloom` (mots inconnus ignorés).
    #[must_use]
    pub fn parse(list: &str) -> Self {
        let has = |word: &str| list.split(',').any(|w| w.trim() == word);
        Self {
            kick: has("kick"),
            targets: has("targets"),
            bloom: has("bloom"),
            facades: has("facades"),
            beams: has("beams"),
            signs: has("signs"),
            drops: has("drops"),
            facade_audio: has("facade_audio"),
            glow_peak: None,
            glow_raw: false,
        }
    }

    fn from_env() -> Self {
        let mut mute = std::env::var("CF_MUTE").map_or_else(|_| Self::default(), |v| Self::parse(&v));
        mute.glow_peak = std::env::var("CF_GLOW_PEAK")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0);
        mute.glow_raw = std::env::var("CF_GLOW_RAW").is_ok_and(|v| v == "1");
        if mute != Self::default() {
            tracing::warn!(?mute, "calibration : pulsations coupées (CF_MUTE)");
        }
        mute
    }
}

impl Plugin for RoutingPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CalibrationMute::from_env())
            .init_resource::<FilteredSignals>()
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

#[allow(
    clippy::too_many_arguments,
    reason = "système Bevy : chaque paramètre est une ressource lue"
)]
fn route_signals(
    mut engine: ResMut<RoutingEngine>,
    mut signals: ResMut<FilteredSignals>,
    mut kicks: MessageReader<Kick>,
    features: Res<AudioFeatures>,
    latency: Res<VisualLatency>,
    time: Res<Time<Real>>,
    show: Option<Res<CurrentShow>>,
    flash: Option<Res<crate::FlashBudget>>,
    mute: Res<CalibrationMute>,
) {
    let (flashes, breathing) = show.map_or((true, false), |s| (s.flashes, s.breathing));
    if let Some(flash) = flash.as_deref() {
        engine.link_flashes(flash.gate());
    }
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
    if mute.targets {
        signals.clear_targets();
    }
    if mute.kick {
        kicks.clear();
    }
    for _ in kicks.read() {
        signals.register_kick();
    }
    // Après les kicks de l'image : l'accent lumineux commence à monter dès l'image du kick.
    if let Some(peak) = mute.glow_peak {
        signals.set_glow_scale(peak / super::GLOW_PEAK);
    }
    signals.step_glow(time.delta_secs());
    if mute.glow_raw {
        signals.set_glow_raw();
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
///
/// À chaque changement de créneau DJ (`slot_seq`), le budget repart de zéro : un nouveau DJ ouvre un nouveau set, sa
/// fraîcheur des familles et sa phrase ne doivent rien devoir au précédent. Le premier créneau vu ne remet rien à zéro.
fn update_stage(
    time: Res<Time<Real>>,
    signals: Res<FilteredSignals>,
    show: Option<Res<CurrentShow>>,
    mut last_slot: Local<Option<u32>>,
    mut stage: ResMut<Stage>,
) {
    stage.now = time.elapsed_secs_f64();
    stage.phrase = phrase(&signals);
    if let Some(show) = show {
        let seq = show.0.slot_seq;
        if last_slot.is_some_and(|prev| prev != seq) {
            stage.budget.reset();
        }
        *last_slot = Some(seq);
    }
}

/// Numéro de la phrase (16 temps) : sur l'horloge de danse, qui ne saute ni ne recule quand la confiance dans la
/// grille passe le seuil. Lire la grille ou les kicks selon `grid_trust ≥ 0,5` faisait sauter la phrase (la grille
/// compte les silences, pas les kicks) : « une idée par phrase » ne tenait plus quand la confiance hésitait.
fn phrase(signals: &FilteredSignals) -> u64 {
    let beat = signals.dance_beat();
    if beat.is_finite() {
        (beat.max(0.0) / 16.0).floor() as u64
    } else {
        0
    }
}

fn publish_density(show: Option<Res<CurrentShow>>, mut density: ResMut<VisualDensity>) {
    if let Some(show) = show {
        density.0 = show.0.density;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cf_show::stage::FxFamily;

    #[test]
    fn le_budget_repart_de_zero_a_la_passation_de_dj() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let looks = cf_show::load::LookLibrary::load_dir(&assets.join("looks")).expect("looks");
        let loaded = cf_show::load::LoadedShow::load(&assets.join("shows/demo.ron"), &looks).expect("show");
        let director =
            cf_show::director::ShowDirector::<rand_pcg::Pcg32>::new(&loaded, cf_show::drop::DropTitles::empty(), 1)
                .expect("chef");
        let mut app = App::new();
        app.init_resource::<Stage>()
            .init_resource::<FilteredSignals>()
            .init_resource::<Time<Real>>()
            .insert_resource(CurrentShow(director.state().clone()))
            .add_systems(Update, update_stage);
        app.update();
        {
            let mut stage = app.world_mut().resource_mut::<Stage>();
            assert!(stage.try_idea("fold", &[FxFamily::Geometry], 1000.0));
        }
        // Même créneau : rien ne bouge.
        app.update();
        assert_eq!(app.world().resource::<Stage>().budget.active(0.0), 1);
        // Passation : le budget est vide et la phrase est libre.
        app.world_mut().resource_mut::<CurrentShow>().0.slot_seq += 1;
        app.update();
        let stage = app.world().resource::<Stage>();
        assert_eq!(stage.budget.active(0.0), 0);
        assert_eq!(stage.budget.idea(0.0), None);
    }

    /// La grille compte 500 temps, les kicks 40 : une confiance qui hésite autour de 0,5 ne change pas de phrase.
    #[test]
    fn la_phrase_ne_saute_pas_quand_la_confiance_hesite() {
        let mut s = FilteredSignals::default();
        s.grid_beat = 500.0;
        s.kick_count = 40;
        s.dance = 100.0;
        let mut seen = Vec::new();
        for trust in [0.49, 0.51, 0.2, 0.9] {
            s.grid_trust = trust;
            seen.push(phrase(&s));
        }
        assert!(seen.iter().all(|p| *p == 6), "{seen:?}");
        s.dance = f64::NAN;
        assert_eq!(phrase(&s), 0);
    }

    #[test]
    fn les_interrupteurs_de_calibration_se_lisent_dans_une_liste() {
        let m = CalibrationMute::parse("kick, facades,inconnu,drops");
        assert!(m.kick && m.facades && m.drops);
        assert!(!m.targets && !m.bloom && !m.beams && !m.signs && !m.facade_audio && !m.glow_raw);
        assert_eq!(CalibrationMute::parse(""), CalibrationMute::default());
    }
}

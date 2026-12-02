//! Les systèmes d'Hyper-Transit : les événements et l'horizon avancent, les matériaux reçoivent leurs uniformes.
//!
//! `CfSet::Simulate`, après les tronçons. Rien n'est créé ni alloué en régime établi : l'état est une ressource de
//! taille fixe, les matériaux sont réécrits sur place.

use bevy::math::{DVec3, Vec4};
use bevy::prelude::*;
use cf_render::{CameraPose, FloatingOrigin, SceneColor, ScenePalette};
use cf_runtime::audio::FilteredSignals;
use cf_runtime::{CurrentShowFx, ShowRuntime};

use super::events::{HyperEvents, HyperFx, HyperInput};
use super::layout::nearest_mouth_m;
use super::layout::{RING_SPACING_M, TUBE_CENTER_Y_M, TUBE_RADIUS_M, Zone, zone_at};
use super::material::{HyperHistory, HyperMaterial, HyperParams, vec4};
use super::plan::{generator_position, has_generator};
use super::sight::KAPPA0;
use super::sight::cut_m;
use super::spectrogram::{HISTORY_VEC4, Spectrogram};
use super::speed::{SpeedTuning, TempoSpeed};
use crate::atmosphere::{AtmosphereLook, FogReach};
use crate::world::{AHEAD, BEHIND, CHUNK_LENGTH_M, NeonWorld};

/// Les déclencheurs du catalogue (`Action::Trigger`), dans l'ordre EV1..EV5.
pub const TRIGGERS: [&str; 5] = [
    "hyper:cascade",
    "hyper:hyperdrive",
    "hyper:arcs",
    "hyper:apnea",
    "hyper:overload",
];
/// Montée et descente de la présence du quartier (horizon), en s.
const PRESENCE_FADE_S: f32 = 3.0;
/// Le temps du shader repart de zéro toutes les 40 min (précision des `f32`, comme les façades).
const TIME_WRAP_S: f64 = 2400.0;
/// Le temps musical envoyé au shader repart de zéro tous les 1 024 temps (multiple de 32, la période de la courbure).
const BEAT_WRAP: f64 = 1024.0;

/// Les matériaux du quartier, créés par `NeonWorld::setup`.
#[derive(Resource, Debug, Clone)]
pub struct HyperAssets {
    /// Tube et plaine (opaque).
    pub opaque: Handle<HyperMaterial>,
    /// Arcs et carte de bouche (additif).
    pub additive: Handle<HyperMaterial>,
    /// Horizon (additif, couche de fond).
    pub horizon: Handle<HyperMaterial>,
    /// L'entité de l'horizon, cachée hors du quartier.
    pub horizon_entity: Entity,
}

/// L'état du quartier. Taille fixe.
#[derive(Resource, Debug, Clone, Default)]
pub struct HyperState {
    /// Les cinq événements.
    pub events: HyperEvents,
    /// Le réseau d'anneaux de lumière.
    pub speed: TempoSpeed,
    /// La ville-spectrogramme.
    pub spectro: Spectrogram,
    /// Présence du quartier autour de la caméra, 0..1 (horizon).
    pub presence: f32,
    /// Zone de la rangée de la caméra.
    pub cam_zone: Option<Zone>,
    /// Uniforme du colosse (C9), écrit par `colossus_sys` avant ce système.
    pub colossus: Vec4,
    /// Le dernier temps vu (le temps musical de la grille).
    last_beat: f64,
    /// Rangée de la caméra à l'image précédente : un saut (coupe de plan, téléportation) pose la présence d'un coup.
    last_index: Option<i64>,
}

/// Lit les déclencheurs `hyper:*` du spectacle (catalogue « Hyper-Transit », MIDI).
fn take_trigger(runtime: Option<ResMut<'_, ShowRuntime>>) -> Option<u8> {
    let mut runtime = runtime?;
    let id = runtime
        .director_mut()
        .take_trigger_where(|id| TRIGGERS.contains(&&*id.0))?;
    TRIGGERS.iter().position(|t| **t == *id.0).map(|k| k as u8 + 1)
}

/// La position absolue de la caméra : la pose du réalisateur, sinon le point suivi du streaming.
fn camera(pose: Option<&CameraPose>, focus: DVec3) -> DVec3 {
    pose.map_or(focus, |p| p.position)
}

/// La brume, l'accent de focale et le budget de mise en scène (regroupés : seize paramètres au plus).
type StageParams<'w> = (
    Option<Res<'w, FogReach>>,
    Option<ResMut<'w, cf_cinema::camera::CameraAccents>>,
    Option<ResMut<'w, cf_runtime::audio::Stage>>,
);

/// Les familles d'effets d'une idée du quartier (DA §4.2).
fn idea_families(id: &str) -> &'static [cf_show::stage::FxFamily] {
    use cf_show::stage::FxFamily::{Camera, Emissive, Geometry};
    if id == super::events::IDEA_HYPERDRIVE {
        &[Geometry, Camera]
    } else {
        &[Emissive]
    }
}

/// Coup de FOV de l'hyperdrive (P1 §1, EV2, `Δ ≤ 6°`, laissé par C7) : c'est un mouvement de focale, la finition de la
/// caméra le borne à 20°/s (C9). `amount` : enveloppe d'EV2 × présence du quartier.
fn publish_fov_accent(accents: Option<ResMut<cf_cinema::camera::CameraAccents>>, amount: f32) {
    if let Some(mut accents) = accents {
        let fov_deg = cf_cinema::camera::ACCENT_FOV_MAX_DEG * amount.clamp(0.0, 1.0);
        if (accents.fov_deg - fov_deg).abs() > 1e-4 {
            accents.fov_deg = fov_deg;
        }
    }
}

/// `CfSet::Simulate` : avance les événements, la vitesse des anneaux, la ville-spectrogramme, et remplit les matériaux.
#[allow(clippy::too_many_arguments)] // Les paramètres d'un système Bevy : ressources.
pub fn update_hyper(
    time: Res<Time<Real>>,
    analysis: super::input::Analysis,
    signals: Option<Res<FilteredSignals>>,
    show_fx: Option<Res<CurrentShowFx>>,
    runtime: Option<ResMut<ShowRuntime>>,
    palette: Option<Res<ScenePalette>>,
    origin: Option<Res<FloatingOrigin>>,
    pose: Option<Res<CameraPose>>,
    world: Res<NeonWorld>,
    stream: Res<cf_render::ChunkStream<NeonWorld>>,
    assets: Option<Res<HyperAssets>>,
    mut materials: Option<ResMut<Assets<HyperMaterial>>>,
    mut atmosphere: Option<ResMut<AtmosphereLook>>,
    // Regroupés : un système Bevy a seize paramètres au plus.
    (fog, accents, mut stage): StageParams,
    mut state: ResMut<HyperState>,
    mut visibility: Query<&mut Visibility>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs_f64();
    let signals = signals.as_deref().copied().unwrap_or_default();
    let f = analysis.levels();
    let beat = signals.dance;
    let input = HyperInput {
        dt_s: dt,
        now_s: now,
        beat,
        bpm: f.bpm.unwrap_or(0.0),
        bass: f.bass,
        mid: f.mid,
        high: f.high,
        loud: f.loud,
        brightness: f.brightness,
        z_bass: f.z_pb,
        z_high: f.z_tr,
        policy: show_fx.as_deref().map(|s| (s.0.flashes, s.0.breathing)),
    };
    let state = &mut *state;
    if let Some(k) = take_trigger(runtime) {
        state.events.force(k, &input);
    }
    // EV2 et EV3 sont des idées : elles passent par le budget de mise en scène (une idée par phrase, C9).
    let fx = *state.events.update_with(&input, &mut |id, seconds| {
        stage
            .as_deref_mut()
            .is_none_or(|s| s.try_idea(id, idea_families(id), seconds))
    });
    if show_fx.as_deref().is_some_and(|s| s.0.drop.is_some()) {
        state.spectro.clear();
    }
    state.spectro.update(&signals.spectrum, beat, dt);
    let bpm = f64::from(f.bpm.unwrap_or(0.0));
    state.speed.update(
        &SpeedTuning::default(),
        f64::from(dt),
        bpm,
        beat,
        0.0,
        1.0 + f64::from(fx.hyper),
    );
    state.last_beat = beat;

    // Où est la caméra : la zone de sa rangée, la présence du quartier (horizon), le générateur le plus proche.
    let cam = camera(pose.as_deref(), stream.focus());
    let plan = world.scenery().districts();
    let index = (-cam.z / f64::from(CHUNK_LENGTH_M)).floor() as i64;
    let zone = zone_at(plan, index);
    state.cam_zone = Some(zone);
    // Au cœur du tube (aucune bouche en vue), l'horizon n'a rien à montrer : la présence retombe, le trou lointain du tube
    // ne laisse voir que la voûte sombre.
    let kappa_mul = 1.0 + 2.0 * f64::from(fx.hyper);
    let reach = fog
        .as_deref()
        .map_or(f64::from(cf_render::FOG_FULL_M), |f| f64::from(f.0));
    let cut = cut_m(kappa_mul, reach);
    let mouth = nearest_mouth_m(plan, index - i64::from(BEHIND), index + i64::from(AHEAD), -cam.z);
    let deep = zone.is_tube() && mouth.is_none_or(|d| d >= cut);
    let target = if zone.is_hyper() && !deep { 1.0 } else { 0.0 };
    let step = dt / PRESENCE_FADE_S;
    state.presence += (target - state.presence).clamp(-step, step);
    publish_fov_accent(accents, fx.hyper * state.presence);
    if state.last_index.is_some_and(|last| (last - index).abs() > 4) {
        state.presence = target;
    }
    state.last_index = Some(index);
    if let Some(look) = atmosphere.as_deref_mut() {
        // L'apnée épaissit la brume (C3) seulement dans le quartier.
        let apnea = fx.apnea && state.presence > 0.5;
        if look.apnea != apnea {
            look.apnea = apnea;
        }
    }

    let (Some(assets), Some(materials)) = (assets, materials.as_deref_mut()) else {
        return;
    };
    if let Ok(mut v) = visibility.get_mut(assets.horizon_entity) {
        v.set_if_neq(if state.presence > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let origin = origin.as_deref().map_or(DVec3::ZERO, FloatingOrigin::origin);
    let generator = (index - 24..=index + 24)
        .filter(|&i| has_generator(i) && zone_at(plan, i) == Zone::Plain)
        .min_by_key(|&i| (i - index).abs())
        .map_or(Vec3::new(0.0, -1.0e4, 0.0), |i| {
            (generator_position(i).as_dvec3() - origin).as_vec3()
        });
    let palette = palette.as_deref();
    let color = |c: SceneColor, fallback: Vec4| palette.map_or(fallback, |p| vec4(p.get(c)));
    // Le réseau d'anneaux de lumière : `u = (s_rendu + décalage)/L`, avec `s_rendu = −z_rendu` et le décalage qui porte
    // l'origine flottante et l'écart entre les anneaux (`s` intégré) et la voiture.
    let lattice = f64::from(RING_SPACING_M) * 64.0;
    let drift = (-origin.z + state.speed.s - (-cam.z)).rem_euclid(lattice) as f32;
    let slow = state.events.energies().1;
    let mut params = params(
        &fx,
        &input,
        &signals,
        (state.presence, drift, generator),
        &color,
        origin,
        slow,
    );
    params.tube.x = cut as f32;
    params.colossus = state.colossus;
    let mut history = HyperHistory::default();
    let mut rows = [[0.0; 4]; HISTORY_VEC4];
    state.spectro.write_uniform(&mut rows);
    for (out, row) in history.rows.iter_mut().zip(rows) {
        *out = Vec4::from_array(row);
    }
    for handle in [&assets.opaque, &assets.additive] {
        if let Some(mut m) = materials.get_mut(handle) {
            m.params = params;
        }
    }
    if let Some(mut m) = materials.get_mut(&assets.horizon) {
        m.params = params;
        m.history = history;
    }
}

fn params(
    fx: &HyperFx,
    input: &HyperInput,
    signals: &FilteredSignals,
    (presence, drift, generator): (f32, f32, Vec3),
    color: &dyn Fn(SceneColor, Vec4) -> Vec4,
    origin: DVec3,
    slow: f32,
) -> HyperParams {
    let tuning = super::events::EventTuning::default();
    HyperParams {
        frame: Vec4::new(
            (input.now_s % TIME_WRAP_S) as f32,
            (input.beat % BEAT_WRAP) as f32,
            signals.bar_phase,
            signals.beat_phase,
        ),
        audio: Vec4::new(input.bass, input.mid, input.high, slow.clamp(0.0, 1.0)),
        tube: Vec4::new(
            TUBE_RADIUS_M,
            TUBE_CENTER_Y_M,
            (KAPPA0 * (1.0 + 2.0 * f64::from(fx.hyper))) as f32,
            fx.hyper,
        ),
        // Le sens du chenillard s'inverse à chaque phrase (16 temps) ; netteté 4 → 16 avec les aigus.
        chase: Vec4::new(
            drift,
            if (input.beat / 16.0).floor() as i64 % 2 == 0 {
                1.0
            } else {
                -1.0
            },
            4.0 + 12.0 * input.high.clamp(0.0, 1.0),
            RING_SPACING_M,
        ),
        cascade_age: Vec4::from_array(fx.cascade_age),
        fx: Vec4::new(fx.cascade, fx.hyper_flash, fx.strobe, fx.arcs),
        fx2: Vec4::new(fx.light, fx.charge, fx.shock_age, fx.shock),
        arcs: Vec4::new(
            fx.arc_count as f32,
            (fx.arc_beat % 4096) as f32,
            tuning.cascade_speed,
            tuning.shock_speed,
        ),
        source: generator.extend(presence),
        // Cyan : la glace tirée vers l'azur (la glace seule est presque blanche) ; magenta : le rose tiré vers le violet.
        cyan: color(SceneColor::Ice, Vec4::new(0.1, 0.8, 1.0, 1.0)).lerp(color(SceneColor::Azure, Vec4::ONE), 0.5),
        magenta: color(SceneColor::Rose, Vec4::new(1.0, 0.1, 0.6, 1.0)).lerp(color(SceneColor::Violet, Vec4::ONE), 0.3),
        ink: color(SceneColor::Ink, Vec4::new(0.01, 0.01, 0.02, 1.0)),
        sun: color(SceneColor::Sun, Vec4::new(1.0, 0.7, 0.2, 1.0)),
        // L'origine flottante ramenée à la maille de la grille de sol (8 m) : une grille fixe dans le monde.
        origin: Vec4::new(
            origin.x.rem_euclid(8.0) as f32,
            origin.z.rem_euclid(8.0) as f32,
            0.0,
            0.0,
        ),
        colossus: Vec4::ZERO,
    }
}

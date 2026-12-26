//! Les boutons du garage ([`Bench`]) et les systèmes qui les reportent sur les ressources du show : pilotage manuel,
//! allure du pilote, commandes de la voiture, météo, palette, choix de la voiture, rythme simulé.
//!
//! Les touches et le script de vérification n'écrivent que [`Bench`] : ce que le script vérifie est ce que les touches
//! font.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cf_render::palette::PRESETS;
use cf_render::{PaletteRequest, PaletteTiming};
use cf_runtime::{
    AudioFeatures, CurrentShowFx, DebugSandbox, ManualDrive, ManualOrder, RainMode, ShowFxInput, WeatherControl,
};
use cf_show::model::Theme;
use cf_world_neon::car::{CarChoiceRequest, CarControls, CarVariant};
use cf_world_neon::pilot::PilotSettings;
use cf_world_neon::rider::driver::Driver;

/// Allures proposées : nom et vitesse demandée au pilote (m/s ; la route défile à 85 % de cette valeur).
pub(crate) const SPEEDS: [(&str, f64); 5] = [
    ("à l'arrêt", 0.0),
    ("au pas", 10.0),
    ("en ville", 25.0),
    ("croisière", 40.0),
    // Au-delà de 1,3 fois la croisière, mesurés sur la route : les feux de route s'allument.
    ("à fond", 66.0),
];
/// Bornes du tempo, battements par minute.
const BPM_RANGE: (f32, f32) = (60.0, 180.0);
/// Retombée du pouls (s), comme dans `AudioFeatures`.
const PULSE_DECAY_S: f32 = 0.12;
/// Voie visée quand le volant est tenu, part de la demi-route : la voiture dérive sans mordre le bord.
const HELD_LANE: f32 = 0.6;
/// Durée d'un volant qui va en butée, s.
const STEER_S: f32 = 0.35;
/// Durée d'extinction des phares et d'arrivée de la voiture, s : lentes, donc rien à demander au limiteur (règle 7).
const LIGHTS_S: f32 = 0.8;
const PRESENCE_S: f32 = 3.0;

/// Le fond derrière la voiture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decor {
    /// Sol et fond gris : la voiture seule.
    Studio,
    /// La route du show, sans immeubles.
    Road,
    /// La ville du show.
    City,
}

/// Les boutons du garage.
#[allow(
    clippy::struct_excessive_bools,
    reason = "des interrupteurs indépendants, un par touche"
)]
#[derive(Resource, Debug, Clone, PartialEq)]
pub(crate) struct Bench {
    pub(crate) decor: Decor,
    /// Lampe neutre du studio (n'existe pas dans le show).
    pub(crate) lamp: bool,
    pub(crate) variant: CarVariant,
    pub(crate) driver: bool,
    /// Le pilote automatique conduit (danse, envols) au lieu des touches.
    pub(crate) autopilot: bool,
    /// Indice dans [`SPEEDS`].
    pub(crate) speed: usize,
    /// Volant tenu : −1 à gauche, 1 à droite, 0 rendu au pilote.
    pub(crate) steer: f32,
    pub(crate) brake: bool,
    pub(crate) headlights: bool,
    /// La voiture traverse un faisceau : sa lueur migre vers la couleur du faisceau.
    pub(crate) beam: bool,
    pub(crate) present: bool,
    pub(crate) rain: bool,
    /// Un kick simulé bat ; sinon, silence.
    pub(crate) kick: bool,
    pub(crate) bpm: f32,
    pub(crate) flashes: bool,
    /// Indice dans [`PRESETS`].
    pub(crate) theme: usize,
    pub(crate) help: bool,
}

impl Default for Bench {
    fn default() -> Self {
        Self {
            decor: Decor::Studio,
            lamp: true,
            variant: CarVariant::Dirty,
            driver: true,
            autopilot: false,
            speed: 3,
            steer: 0.0,
            brake: false,
            headlights: true,
            beam: false,
            present: true,
            rain: false,
            kick: true,
            bpm: 128.0,
            flashes: true,
            theme: 0,
            help: true,
        }
    }
}

impl Bench {
    pub(crate) fn nudge_bpm(&mut self, step: f32) {
        self.bpm = (self.bpm + step).clamp(BPM_RANGE.0, BPM_RANGE.1);
    }
}

/// L'extrait du spectacle : flashs permis ou non, effets plein écran du look à zéro.
const fn show_fx(flashes: bool) -> ShowFxInput {
    ShowFxInput {
        flashes,
        breathing: false,
        heat: 0.5,
        time_scale: 1.0,
        cue_seq: 0,
        fx_rgb_split: 0.0,
        fx_flash: 0.0,
        drop: None,
    }
}

/// Pose les ressources que l'application ou l'interface de l'opérateur posent d'habitude.
pub(crate) fn build(app: &mut App) {
    app.init_resource::<Bench>()
        .insert_resource(AudioFeatures(cf_analysis::AudioFeatures::NEUTRAL))
        .insert_resource(CurrentShowFx(show_fx(true)))
        .init_resource::<ManualDrive>()
        .init_resource::<WeatherControl>()
        .init_resource::<DebugSandbox>();
}

/// Les ressources du show que les boutons règlent.
#[derive(SystemParam)]
pub(crate) struct Settings<'w> {
    manual: ResMut<'w, ManualDrive>,
    pilot: ResMut<'w, PilotSettings>,
    weather: ResMut<'w, WeatherControl>,
    sandbox: ResMut<'w, DebugSandbox>,
    choice: ResMut<'w, CarChoiceRequest>,
    fx: ResMut<'w, CurrentShowFx>,
    palettes: MessageWriter<'w, PaletteRequest>,
}

/// `CfSet::Input`, après les touches : reporte les boutons sur les ressources du show, seulement quand ils changent.
pub(crate) fn apply_settings(bench: Res<Bench>, mut out: Settings, mut theme: Local<usize>) {
    if out.manual.engaged() == bench.autopilot {
        out.manual.set_engaged(!bench.autopilot);
    }
    let lane = bench.steer.signum() * HELD_LANE * f32::from(u8::from(bench.steer.abs() > 0.0));
    // `ManualDrive` ne se règle que par pas, comme les boutons de l'opérateur.
    if !bench.autopilot && (out.manual.lane() - lane).abs() > cf_runtime::LANE_STEP * 0.5 {
        let direction = if lane > out.manual.lane() { 1 } else { -1 };
        out.manual.nudge(direction);
    }
    let speed = (!bench.autopilot).then(|| SPEEDS.get(bench.speed).map_or(0.0, |s| s.1));
    if out.pilot.speed_forced_mps.map(f64::to_bits) != speed.map(f64::to_bits) {
        out.pilot.speed_forced_mps = speed;
    }
    let rain = if bench.rain { RainMode::Forced } else { RainMode::Off };
    if out.weather.rain != rain {
        out.weather.rain = rain;
    }
    let empty = bench.decor != Decor::City;
    if out.sandbox.empty() != empty {
        out.sandbox.set_empty(empty);
    }
    out.choice.set_if_neq(CarChoiceRequest(bench.variant));
    if out.fx.0.flashes != bench.flashes {
        out.fx.0 = show_fx(bench.flashes);
    }
    if *theme != bench.theme
        && let Some(preset) = PRESETS.get(bench.theme)
    {
        *theme = bench.theme;
        out.palettes.write(PaletteRequest {
            theme: Theme::Preset(*preset),
            timing: PaletteTiming::Now,
        });
    }
}

/// Décolle ou se pose, selon ce que le pilote dit de la voiture.
pub(crate) fn toggle_flight(manual: &mut ManualDrive) {
    let order = if manual.status().airborne {
        ManualOrder::Land
    } else {
        ManualOrder::TakeOff
    };
    manual.push(order);
}

/// Où en sont le volant, les phares et l'arrivée de la voiture (lissés d'une image à l'autre).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Held {
    steer: f32,
    /// Le volant est tenu, ou revient vers celui du pilote.
    holding: bool,
    lights: f32,
    presence: f32,
}

impl Default for Held {
    fn default() -> Self {
        Self {
            steer: 0.0,
            holding: false,
            lights: 1.0,
            presence: 1.0,
        }
    }
}

fn toward(value: f32, target: f32, step: f32) -> f32 {
    value + (target - value).clamp(-step, step)
}

/// `CfSet::Simulate`, entre le pilote et la voiture : le volant et le frein tenus remplacent ceux du pilote ; phares,
/// présence et faisceau traversé, que la mise en scène règle d'habitude.
pub(crate) fn hold_controls(
    time: Res<Time>,
    bench: Res<Bench>,
    mut held: Local<Held>,
    mut controls: ResMut<CarControls>,
) {
    let dt = time.delta_secs();
    let on = |lit: bool| f32::from(u8::from(lit));
    // Volant rendu : il rejoint celui du pilote sans saut, puis le pilote le tient seul (son geste n'est pas retouché).
    let step = dt / STEER_S;
    let taken = bench.steer.abs() > 0.0;
    held.holding = taken || (held.holding && (held.steer - controls.steer).abs() > step);
    held.steer = if held.holding {
        toward(held.steer, if taken { bench.steer } else { controls.steer }, step)
    } else {
        controls.steer
    };
    held.lights = toward(held.lights, on(bench.headlights), dt / LIGHTS_S);
    held.presence = toward(held.presence, on(bench.present), dt / PRESENCE_S);
    let next = CarControls {
        steer: held.steer,
        brake: if bench.brake { 1.0 } else { controls.brake },
        light_scale: held.lights,
        presence: held.presence,
        lit: bench.beam.then_some(LinearRgba::rgb(1.0, 0.35, 0.02)),
        ..*controls
    };
    controls.set_if_neq(next);
}

/// `CfSet::Simulate` : montre ou cache le conducteur. Il reste animé : le levier et le volant bougent sans lui.
pub(crate) fn show_driver(bench: Res<Bench>, mut drivers: Query<&mut Visibility, With<Driver>>) {
    for mut visibility in &mut drivers {
        visibility.set_if_neq(if bench.driver {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Phase du kick simulé, 0 → 1 entre deux temps, et nombre de kicks.
#[derive(Debug, Default)]
pub(crate) struct Clock {
    phase: f32,
    count: u32,
    pulse: f32,
}

/// `CfSet::Input` : le rythme simulé. Kick coupé : silence, comme une source audio absente.
pub(crate) fn beat(time: Res<Time>, bench: Res<Bench>, mut clock: Local<Clock>, mut audio: ResMut<AudioFeatures>) {
    if !bench.kick {
        *clock = Clock {
            count: clock.count,
            ..Clock::default()
        };
        audio.0 = cf_analysis::AudioFeatures::NEUTRAL;
        return;
    }
    let dt = time.delta_secs();
    clock.phase += dt * bench.bpm / 60.0;
    let kick = clock.phase >= 1.0;
    if kick {
        clock.phase = clock.phase.fract();
        clock.count = clock.count.wrapping_add(1);
        clock.pulse = 1.0;
    } else {
        clock.pulse *= (-dt / PULSE_DECAY_S).exp();
    }
    let f = &mut audio.0;
    f.live = true;
    f.kick = kick;
    f.count = clock.count;
    f.phase = clock.phase;
    f.pulse = clock.pulse;
    f.bass = 0.5 * clock.pulse + 0.3;
    f.loud = 0.55;
    f.bpm = Some(bench.bpm);
    f.intensity = 0.6;
}

//! Le branchement de Neon City sur le réalisateur (J6-01) : la ville répond aux questions de collision
//! ([`Obstacles`]) et recompose à chaque image le [`CinemaWorld`] (voiture du pilote, audio, spectacle, ciel), comme
//! `CinemaWorldSource` de `cinema/world.ts`.
//!
//! [`NeonCinemaPlugin`] remplace la caméra de poursuite provisoire ([`crate::ChaseCameraPlugin`]) : un seul écrivain de
//! `CameraPose`. À utiliser avec [`crate::NeonWorldPlugin::embedded`], le pilote et `cf_cinema::CinemaPlugin`.

use std::f32::consts::TAU;

use bevy::math::DVec3;
use bevy::prelude::*;
use cf_cinema::{
    BeatView, Cabin, CinemaWorld, CinemaWorldPlugin, FlightPhase as CinemaPhase, MAX_DT, Obstacles,
    RingPlanet as CinemaRing, ShowView, Trick, TrickKind as CinemaTrick,
};
use cf_render::{AbsolutePosition, StreamFocus, WorldSet};
use cf_runtime::WorldEnergy as Features;
use cf_runtime::{CfSet, CurrentShow, ShowRuntime};
use cf_runtime::{audio::FilteredSignals, audio::KICK_PULSE_TAU_S, audio::RhythmInputs};
use cf_show::director::ShowState;

use crate::meteors::{MeteorSet, Meteors};
use crate::pilot::{CarAnimation, DodgeSide, FlightPhase, PilotBrain, PilotSet, TrickKind};
use crate::sky::RingPlanet;
use crate::stunts::{StuntOrders, StuntSet};
use crate::world::NeonWorld;

/// Les yeux du conducteur, relatifs à la voiture (m) : au-dessus du siège, un peu en arrière du centre.
const CABIN_OFFSET: Vec3 = Vec3::new(0.0, 1.05, 0.3);

impl Obstacles for NeonWorld {
    fn collides(&self, at: DVec3, radius: f64) -> bool {
        NeonWorld::collides(self, at, radius)
    }
}

/// Ce que la scène sait de l'image en cours (`WorldFrame` de Sillage).
#[derive(Debug, Clone, Copy)]
pub struct CinemaInput<'a> {
    /// Horloge de la scène (s).
    pub time: f64,
    /// Pas de l'image (s).
    pub dt: f64,
    /// Position de la voiture, altitude comprise (absolue, m).
    pub car: DVec3,
    /// Vitesse le long de la route (m/s).
    pub speed: f64,
    /// L'animation de vol publiée par le pilote.
    pub animation: &'a CarAnimation,
    /// L'audio de l'image.
    pub features: &'a Features,
    /// Les signaux filtrés de l'image : accents (kick, pouls, compteur) lus par le contrat rythmique.
    pub signals: &'a FilteredSignals,
    /// Le spectacle de l'image, s'il y en a un.
    pub show: Option<&'a ShowState>,
    /// La géante à anneau du ciel, si elle est affichée.
    pub ring: Option<&'a RingPlanet>,
}

/// Recompose `world` pour cette image. Aucune allocation : tout est copié en place.
pub fn fill_cinema_world(world: &mut CinemaWorld, input: &CinemaInput<'_>) {
    let dt = (input.dt as f32).clamp(0.0, MAX_DT);
    let previous = world.car;
    let had_previous = world.time > 0.0;
    let section = input.features.section;
    world.section_changed = (had_previous && section != world.section).then_some(section);
    world.time = input.time;
    world.dt = dt;
    world.car = input.car;
    world.car_velocity = if had_previous && input.dt > 0.0 {
        ((input.car - previous) / input.dt).as_vec3()
    } else {
        Vec3::new(0.0, 0.0, -(input.speed as f32))
    };
    let a = input.animation;
    let v = world.car_velocity;
    // Lacet de la voiture d'après sa trajectoire (la route file vers −z), puis l'assiette de vol.
    let yaw = if v.x.abs() + v.z.abs() > 0.1 {
        (-v.x).atan2(-v.z)
    } else {
        0.0
    };
    world.car_rotation = Quat::from_rotation_y(yaw) * a.orientation();
    world.cabin = Cabin {
        position: input.car + (world.car_rotation * CABIN_OFFSET).as_dvec3(),
        forward: world.car_rotation * Vec3::NEG_Z,
        up: world.car_rotation * Vec3::Y,
    };
    world.speed = input.speed as f32;
    world.altitude = a.altitude;
    world.animation = cf_cinema::CarAnimation {
        phase: match a.phase {
            FlightPhase::Ground => CinemaPhase::Ground,
            FlightPhase::Deploying => CinemaPhase::Deploying,
            FlightPhase::Flying => CinemaPhase::Flying,
            FlightPhase::Retracting => CinemaPhase::Retracting,
        },
        hover: a.hover_amount,
        climb: a.climb,
        pitch: a.pitch,
        roll: a.roll,
        bounce: a.bounce,
        dodge: match a.dodge {
            DodgeSide::None => 0,
            DodgeSide::Under => -1,
            DodgeSide::Over => 1,
        },
    };
    world.trick = a.trick.map(|kind| Trick {
        kind: match kind {
            TrickKind::RollLeft | TrickKind::RollRight | TrickKind::SpinLeft | TrickKind::SpinRight => {
                CinemaTrick::Roll
            }
            TrickKind::Backflip | TrickKind::Frontflip => CinemaTrick::Flip,
        },
        progress: (a.trick_roll.abs().max(a.trick_pitch.abs()).max(a.trick_yaw.abs()) / TAU).clamp(0.0, 1.0),
    });
    let f = input.features;
    world.beat = BeatView {
        count: input.signals.kick_count,
        bpm: f.bpm,
        pulse: input.signals.kick_wave.pulse(KICK_PULSE_TAU_S),
        bass: f.bass,
        grid_beat: input.signals.grid_beat,
        grid_trust: input.signals.grid_trust,
    };
    world.section = section;
    world.intensity = f.intensity;
    world.live = f.live;
    world.show = input.show.map_or_else(ShowView::default, ShowView::of);
    // Le drop de Sillage était le boost du jeu ; ici c'est la frappe du chef du spectacle.
    world.drop = world.show.drop_now;
    world.ring_planet = input.ring.map(|r| CinemaRing {
        center: r.center,
        radius: r.radius,
        ring_inner: r.ring_inner,
        ring_outer: r.ring_outer,
        ring_normal: r.ring_normal,
    });
    // Les cascades (J7-06) et le dernier impact d'astre (J7-10) sont écrits par `build_cinema_world`.
    world.stunt = None;
    world.last_blast = None;
}

/// Branche Neon City sur le réalisateur.
#[derive(Debug, Default, Clone, Copy)]
pub struct NeonCinemaPlugin;

impl Plugin for NeonCinemaPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(CinemaWorldPlugin::<NeonWorld>::default()).add_systems(
            Update,
            build_cinema_world
                .in_set(CfSet::Simulate)
                .after(WorldSet::Chunks)
                .after(PilotSet)
                .after(StuntSet)
                .after(MeteorSet),
        );
    }
}

/// `CfSet::Simulate`, après le pilote et les tronçons : le monde du réalisateur pour cette image.
#[allow(clippy::too_many_arguments)] // Les paramètres d'un système Bevy : ressources et requêtes.
fn build_cinema_world(
    time: Res<Time>,
    rhythm: RhythmInputs,
    show: Option<Res<CurrentShow>>,
    runtime: Option<Res<ShowRuntime>>,
    brain: Option<Res<PilotBrain>>,
    animation: Option<Res<CarAnimation>>,
    ring: Option<Res<RingPlanet>>,
    stunts: Option<Res<StuntOrders>>,
    meteors: Option<Res<Meteors>>,
    sheet: Option<Res<cf_runtime::ShowSheet>>,
    driver: Option<Res<crate::rider::driver::DriverView>>,
    dj_sign: Option<Res<crate::djsign::DjSignSettings>>,
    handover: Option<Res<cf_runtime::HandoverFeed>>,
    staging: Option<Res<cf_runtime::StagingFeed>>,
    car: Query<&AbsolutePosition, With<StreamFocus>>,
    mut world: ResMut<CinemaWorld>,
) {
    let Ok(car) = car.single() else { return };
    let neutral = CarAnimation::default();
    let speed = brain.as_deref().map_or(0.0, |b| b.0.frame().speed);
    let signals = rhythm.signals();
    let features = rhythm.features.energy_or_neutral();
    fill_cinema_world(
        &mut world,
        &CinemaInput {
            time: time.elapsed_secs_f64(),
            dt: time.delta_secs_f64(),
            car: car.0,
            speed,
            animation: animation.as_deref().unwrap_or(&neutral),
            features: &features,
            signals: &signals,
            show: show.as_deref().map(|s| &s.0),
            ring: ring.as_deref(),
        },
    );
    // Au volant de la dirty car, la vue est celle des yeux du conducteur (bras et volant dans le champ, tête qui hoche sur le
    // tempo), pas un point générique au-dessus du siège.
    if let Some(view) = driver.as_deref().filter(|v| v.active) {
        let rotation = world.car_rotation;
        world.cabin = Cabin {
            position: car.0 + (rotation * view.eye).as_dvec3(),
            forward: rotation * view.tilt * Vec3::NEG_Z,
            up: rotation * view.tilt * Vec3::Y,
        };
    }
    // Le drop préparé vit dans le chef du spectacle, pas dans `ShowState` : sans cette lecture, le plan `dolly-zoom`
    // (qui se cale sur un drop annoncé) ne serait jamais jouable.
    // La cascade en cours (J7-06) : le plan `stunt-cam` la cadre.
    world.stunt = stunts
        .as_deref()
        .and_then(|orders| orders.view)
        .map(|view| cf_cinema::Stunt {
            kind: view.kind.as_str(),
            progress: view.progress,
            focus: view.focus,
        });
    // Le dernier astre écrasé contre un immeuble (J7-10) : les plans `meteor-ride` et `meteor-impact-watch` tiennent
    // jusqu'à l'explosion, puis la regardent.
    world.last_blast = meteors
        .as_deref()
        .and_then(Meteors::last_blast)
        .map(|b| cf_cinema::MeteorBlast {
            at: b.at,
            radius: b.radius,
            time: b.time_s,
            meteor_id: b.meteor_id,
        });
    world.show.drop_planned = runtime.is_some_and(|runtime| runtime.director().drop_plan().is_some());
    // L'enseigne du DJ est permise (`show.djSign`) : le plan `dj-sign` ne joue que si elle l'est, et il lui faut en plus le
    // sujet que `NeonWorld` publie quand l'enseigne est posée (J7-02).
    // La passation de DJ : la voiture qui roule seule et le cadrage tiré pour cette passation (plan `handover`).
    world.handover = handover.as_deref().and_then(|h| h.0);
    // L'ouverture et la clôture : la séquence que suivent les plans `opening` et `closing`.
    world.staging = staging.as_deref().and_then(|s| s.0);
    world.show.dj_sign = sheet.is_some_and(|s| s.dj_sign) && dj_sign.is_none_or(|s| s.enabled);
}

#[cfg(test)]
mod tests;

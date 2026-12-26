//! Ce que la voiture fait vraiment, lu sur ses composants : l'aide à l'écran l'affiche, la vérification le juge.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cf_render::PaletteDriver;
use cf_world_neon::car::{ActiveCar, Car, CarModels, CarRig, CarState, CarVariant};
use cf_world_neon::rider::driver::{Driver, DriverRig, Gearshift};
use cf_world_neon::rider::gearbox::Gear;
use cf_world_neon::{CarAnimation, WeatherState};

/// L'état mesuré d'une image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Facts {
    pub(crate) variant: CarVariant,
    /// L'autre voiture est décodée : on peut en changer.
    pub(crate) both_ready: bool,
    pub(crate) speed_mps: f32,
    /// Angle du volant, rad.
    pub(crate) wheel_rad: f32,
    /// Rotation du levier de vitesses.
    pub(crate) lever: Quat,
    /// Rotation du bras droit et du bras gauche (celle de l'épaule).
    pub(crate) arms: [Quat; 2],
    pub(crate) gear: Option<Gear>,
    /// Part de la main droite sur le levier, 0 à 1.
    pub(crate) hand_on_lever: f32,
    /// Un conducteur est posé sur la voiture, et il se voit.
    pub(crate) driver_shown: bool,
    /// Ce que montrent les lumières : niveaux accordés par les limiteurs, 0 à 1.
    pub(crate) pulse: f32,
    pub(crate) blink: f32,
    pub(crate) brake: f32,
    pub(crate) altitude_m: f32,
    /// Déploiement des roues, 0 au sol à 1 en vol.
    pub(crate) hover: f32,
    pub(crate) rain: f32,
    pub(crate) wet: f32,
    /// Un fondu de palette est en cours.
    pub(crate) fading: bool,
}

/// Le conducteur : ses bras, sa boîte, sa visibilité.
type DriverParts = (&'static DriverRig, &'static Gearshift, &'static InheritedVisibility);

/// Les composants lus.
#[derive(SystemParam)]
pub(crate) struct Probe<'w, 's> {
    cars: Query<'w, 's, (&'static CarRig, &'static CarState), With<Car>>,
    drivers: Query<'w, 's, DriverParts, With<Driver>>,
    transforms: Query<'w, 's, &'static Transform>,
    active: Res<'w, ActiveCar>,
    models: Res<'w, CarModels>,
    animation: Res<'w, CarAnimation>,
    weather: Res<'w, WeatherState>,
    palette: Res<'w, PaletteDriver>,
}

impl Probe<'_, '_> {
    /// L'état de la voiture, ou `None` tant qu'elle n'est pas posée.
    pub(crate) fn read(&self) -> Option<Facts> {
        let (rig, state) = self.cars.single().ok()?;
        let rotation = |entity: Option<Entity>| {
            entity
                .and_then(|e| self.transforms.get(e).ok())
                .map_or(Quat::IDENTITY, |t| t.rotation)
        };
        let driver = self.drivers.single().ok();
        let arm = |right: bool| {
            rotation(
                driver
                    .and_then(|(d, ..)| if right { d.0.right } else { d.0.left })
                    .map(|a| a.up),
            )
        };
        let wheel = rotation(rig.steering);
        Some(Facts {
            variant: self.active.0,
            both_ready: CarVariant::ALL.into_iter().all(|v| self.models.has(v)),
            speed_mps: state.speed_mps,
            wheel_rad: 2.0 * wheel.y.atan2(wheel.w),
            lever: rotation(rig.gear_lever),
            arms: [arm(true), arm(false)],
            gear: driver.and_then(|(_, gearshift, _)| gearshift.gear),
            hand_on_lever: driver.map_or(0.0, |(_, gearshift, _)| gearshift.knob_and_hand().1),
            driver_shown: driver.is_some_and(|(.., visible)| visible.get()),
            pulse: state.look.map_or(0.0, |l| l.pulse),
            blink: state.look.map_or(0.0, |l| l.blink),
            brake: state.look.map_or(0.0, |l| l.brake),
            altitude_m: self.animation.altitude,
            hover: self.animation.hover_amount,
            rain: self.weather.weather.rain,
            wet: self.weather.weather.wet,
            fading: self.palette.busy(),
        })
    }
}

//! Les lumières de la voiture dans Bevy : néons, émissifs, halos et flaques, logo, peinture. Appliquent ce que
//! [`super::systems::advance_look`] a décidé pour l'image (`CarState::look`).

use bevy::asset::{Assets, Handle};
use bevy::color::{LinearRgba, Mix};
use bevy::light::{PointLight, SpotLight};
use bevy::math::{DVec3, Quat, Vec3, Vec4};
use bevy::pbr::StandardMaterial;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use cf_render::warmup::StepId;
use cf_render::{AbsolutePosition, LoadTracker, SceneColor, ScenePalette};
use cf_runtime::CurrentShowFx;
use cf_runtime::audio::FilteredSignals;
use super::effects;
use super::glb::CarModelError;
use super::glow::{
    CarPalette, HEADLIGHT_LEVEL, HIGH_BEAMS_LEVEL, HIGH_BEAMS_RATIO, LightInputs, LightLevels, NEON_INTENSITY, Tinted,
};
use super::materials::{CarLightMaterial, CarPaintMaterial};
use super::model::{CarModelAsset, NEON_GRAD_COUNT, Side};
use super::motion::{MotionInput, MotionPose};
use super::paint::paint_scales;
use super::rig::{Car, CarRig, CarState, Emissive, Look};
use super::spawn::{CarAssets, spawn_car};
use super::switch::{ActiveCar, CarModels};
use crate::RoadLook;
use crate::chase::Runner;

/// Vitesse du ventilateur de toit, rad/s (~1 tour par seconde).
const FAN_RATE_RAD_S: f32 = 6.0;
/// Vitesse de l'hologramme du capot, rad/s (un tour en ~8 s).
const HOLO_RATE_RAD_S: f32 = 0.8;

/// Niveau d'une lumière qui bat : `rest` au repos, `rest + gain` au pic du kick (`pulse` de 0 à 1).
fn beat_level(rest: f32, gain: f32, pulse: f32) -> f32 {
    rest + gain * pulse.clamp(0.0, 1.0)
}

fn scale_color(color: LinearRgba, k: f32) -> LinearRgba {
    LinearRgba::rgb(color.red * k, color.green * k, color.blue * k)
}

/// Règle un néon : couleur de base au quart, émission pleine (`paintNeon` de `CyberCar.ts`).
fn neon(assets: &mut Assets<StandardMaterial>, neon: Option<&Emissive>, glow: LinearRgba) {
    let Some(neon) = neon else { return };
    let emissive = LinearRgba::rgb(
        glow.red * neon.strength * NEON_INTENSITY,
        glow.green * neon.strength * NEON_INTENSITY,
        glow.blue * neon.strength * NEON_INTENSITY,
    );
    let base = Color::LinearRgba(LinearRgba::rgb(glow.red * 0.25, glow.green * 0.25, glow.blue * 0.25));
    set_if_different(
        assets,
        &neon.handle,
        |m| m.emissive != emissive,
        |m| {
            m.emissive = emissive;
            m.base_color = base;
        },
    );
}

fn emit(assets: &mut Assets<StandardMaterial>, emissive: &Emissive, level: f32) {
    let value = emissive.at(level);
    set_if_different(
        assets,
        &emissive.handle,
        |m| m.emissive != value,
        |m| m.emissive = value,
    );
}

/// Allume ou éteint un halo ou une flaque : teinte et visibilité (`sprite.visible = level > 0.02`).
fn glow_material(
    lights: &mut Assets<CarLightMaterial>,
    visibility: &mut Query<&mut Visibility>,
    handle: &Handle<CarLightMaterial>,
    entity: Entity,
    color: LinearRgba,
) {
    let on = color.red + color.green + color.blue > 0.02;
    let value = Vec4::new(color.red, color.green, color.blue, 1.0);
    set_if_different(lights, handle, |m| m.params.color != value, |m| m.params.color = value);
    if let Ok(mut v) = visibility.get_mut(entity) {
        v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// `CfSet::Simulate` : décide de la lumière de l'image (teinte du moment, clignotant, logo, niveaux des optiques) et la
/// range dans [`CarState::look`] ; écrit aussi la lueur et le freinage que lit la route (`RoadLook`).

pub(super) fn apply_model_lights(
    time: Res<Time>,
    controls: Res<CarControls>,
    mut cars: Query<(&CarRig, &CarState)>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut paint: ResMut<Assets<CarPaintMaterial>>,
    mut lights: ResMut<Assets<CarLightMaterial>>,
    mut visibility: Query<&mut Visibility>,
    mut transforms: Query<&mut Transform, Without<Car>>,
) {
    for (rig, state) in &mut cars {
        let Some(look) = state.look else { continue };
        // Synchronisation en cours (`sync.rs`) : les néons n'arrivent qu'avec les lumières, la tôle avec sa couleur.
        let sync = state.sync;
        let look = Look {
            glow: scale_color(look.glow, sync.lights),
            secondary: scale_color(look.secondary, sync.lights),
            ..look
        };
        let m = &rig.materials;
        // Néons : la lueur du moment, et la même mêlée de corail pour les accents.
        neon(&mut standard, m.neon_primary.as_ref(), look.glow);
        neon(&mut standard, m.neon_secondary.as_ref(), look.secondary);
        // Néon de caisse : un dégradé qui voyage autour de la voiture. Seule la teinte change (la luminance reste celle
        // du néon), et lentement (un tour en ~12 s) : rien n'y clignote, le limiteur n'a rien à borner.
        let phase = time.elapsed_secs() * 0.08;
        for (index, sector) in &m.neon_grad {
            let wave =
                0.5 + 0.5 * (std::f32::consts::TAU * (f32::from(*index) / f32::from(NEON_GRAD_COUNT) - phase)).sin();
            neon(&mut standard, Some(sector), mix_color(look.glow, look.secondary, wave));
        }
        // Réactions au kick : `look.pulse` est déjà le niveau du limiteur (règle 7), donc la montée est bornée.
        let beat = |rest: f32, gain: f32| beat_level(rest, gain, look.pulse);
        neon(
            &mut standard,
            m.neon_beat.as_ref(),
            scale_color(look.glow, beat(0.55, 0.9)),
        );
        neon(
            &mut standard,
            m.neon_beat_alt.as_ref(),
            scale_color(look.secondary, beat(0.55, 0.9)),
        );
        if let Some(bar) = &m.light_bar {
            emit(
                &mut standard,
                bar,
                LightLevels::brake_light_factor(look.brake, true) + 0.35 * look.pulse,
            );
        }
        if let Some(sensor) = &m.light_sensor {
            // Respiration lente (une période de ~3 s, amplitude faible) : rien n'y clignote.
            let breath = 0.5 + 0.5 * (time.elapsed_secs() * 2.1).sin();
            emit(&mut standard, sensor, beat(0.65 + 0.15 * breath, 0.5));
        }
        // Optiques du modèle : phares allumés (plus fort en feux de route), feux stop au freinage.
        if let Some(head) = &m.head {
            emit(&mut standard, head, if look.high_beams { 1.35 } else { 1.0 });
        }
        if let Some(tail) = &m.brake {
            emit(&mut standard, tail, LightLevels::brake_light_factor(look.brake, true));
        }
        // Clignotants : un seul côté, celui où le volant tourne. La lentille, son halo et sa flaque battent ensemble.
        let side = state.blinker.side;
        let amber = look.palette.amber;
        let scale = |k: f32| LinearRgba::rgb(amber.red * k, amber.green * k, amber.blue * k);
        for signal in &rig.signals {
            let mine = (signal.side == Side::Left && side < 0) || (signal.side == Side::Right && side > 0);
            // Le battement est le niveau du limiteur (0 → 1), jamais un créneau.
            let beat = if mine { look.blink } else { 0.0 };
            emit(&mut standard, &signal.material, 0.03 + 0.97 * beat);
            let (halo, pool) = (scale(2.2 * beat), scale(0.9 * beat));
            glow_material(&mut lights, &mut visibility, &signal.halo, signal.halo_entity, halo);
            glow_material(&mut lights, &mut visibility, &signal.pool, signal.pool_entity, pool);
        }
        // Ventilateur de toit et hologramme : rotation continue, sans état (l'angle se déduit de l'horloge).
        let t = time.elapsed_secs();
        for (pivot, rate) in [(rig.fan, FAN_RATE_RAD_S), (rig.holo, HOLO_RATE_RAD_S)] {
            if let Some(mut transform) = pivot.and_then(|e| transforms.get_mut(e).ok()) {
                transform.rotation = Quat::from_rotation_y(t * rate);
            }
        }
        apply_logo(rig, state, &look, &mut standard, &mut transforms);
        apply_paint(rig, &look, controls.wet, sync.body, &mut paint);
    }
}

/// Logo arrière : plus lumineux que les néons, il pulse avec les basses et les kicks.
fn apply_logo(
    rig: &CarRig,
    state: &CarState,
    look: &Look,
    standard: &mut Assets<StandardMaterial>,
    transforms: &mut Query<&mut Transform, Without<Car>>,
) {
    let glow = look.glow;
    if let Some(logo) = &rig.materials.logo {
        let k = state.logo.emissive_strength();
        let emissive = LinearRgba::rgb(glow.red * k, glow.green * k, glow.blue * k);
        let base = Color::LinearRgba(LinearRgba::rgb(glow.red * 0.25, glow.green * 0.25, glow.blue * 0.25));
        set_if_different(
            standard,
            &logo.handle,
            |x| x.emissive != emissive,
            |x| {
                x.emissive = emissive;
                x.base_color = base;
            },
        );
    }
    if let Some((entity, rest)) = rig.logo
        && let Ok(mut transform) = transforms.get_mut(entity)
    {
        transform.scale = rest * state.logo.scale();
    }
}

/// Peinture : teinte du thème, liseré néon qui pulse sur les kicks.
/// Mélange linéaire de deux lueurs.
fn mix_color(a: LinearRgba, b: LinearRgba, t: f32) -> LinearRgba {
    LinearRgba::rgb(
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
    )
}

/// Rugosité de la peinture sèche (`finish.x` de la finition « metallic »).
const PAINT_ROUGHNESS: f32 = 0.32;

fn apply_paint(rig: &CarRig, look: &Look, wet: f32, body: f32, paint: &mut Assets<CarPaintMaterial>) {
    let Some(handle) = &rig.materials.paint else { return };
    let (hue, sat, val) = paint_scales(look.palette.violet);
    // Carrosserie pas encore là : noire, sans liseré (`body` = 0) ; elle reprend sa teinte en fondu.
    let val = val * body;
    let rim = Vec4::new(look.glow.red, look.glow.green, look.glow.blue, 1.0);
    let rim_b = Vec4::new(look.secondary.red, look.secondary.green, look.secondary.blue, 1.0);
    // Mouillée, la tôle est plus lisse (rugosité −60 %) et le liseré néon s'y reflète plus fort (+80 %).
    let wet = wet.clamp(0.0, 1.0);
    let roughness = PAINT_ROUGHNESS * (1.0 - 0.6 * wet);
    let strength = 0.35 * (1.0 + look.pulse * 1.6) * (1.0 + 0.8 * wet) * body;
    let wanted = Vec3::new(hue, sat, val);
    let differs = |x: &CarPaintMaterial| {
        let p = &x.extension.params;
        p.paint.truncate() != wanted
            || p.rim_a != rim
            || p.rim_b != rim_b
            || (p.finish.w - strength).abs() > 1e-4
            || (p.finish.x - roughness).abs() > 1e-4
    };
    set_if_different(paint, handle, differs, |x| {
        let p = &mut x.extension.params;
        p.paint = Vec4::new(hue, sat, val, p.paint.w);
        p.rim_a = rim;
        p.rim_b = rim_b;
        p.finish.w = strength;
        p.finish.x = roughness;
    });
}

/// `CfSet::Simulate` : applique la lumière de l'image à ce que le code a ajouté : volumes de phares, flaques, halos,
/// lueur sous la caisse, projecteurs.
pub(super) fn apply_rig_lights(
    mut cars: Query<(&CarRig, &CarState)>,
    mut lights: ResMut<Assets<CarLightMaterial>>,
    mut visibility: Query<&mut Visibility>,
    mut transforms: Query<&mut Transform, Without<Car>>,
    mut spots: Query<&mut SpotLight>,
    mut points: Query<&mut PointLight, Without<SpotLight>>,
) {
    for (rig, state) in &mut cars {
        let Some(look) = state.look else { continue };
        let levels = &look.levels;
        let tinted = |t: &Tinted| Vec4::new(t.color.red, t.color.green, t.color.blue, t.k);
        for (handle, value) in [
            (&rig.lights.beam, tinted(&levels.beam)),
            (&rig.lights.front_pool, tinted(&levels.front_pool)),
            (&rig.lights.rear_pool, tinted(&levels.rear_pool)),
        ] {
            set_if_different(
                &mut lights,
                handle,
                |x| x.params.color != value,
                |x| x.params.color = value,
            );
        }
        for halo in &rig.lights.heads {
            glow_material(
                &mut lights,
                &mut visibility,
                &halo.material,
                halo.entity,
                levels.head_halo,
            );
        }
        for halo in &rig.lights.tails {
            glow_material(
                &mut lights,
                &mut visibility,
                &halo.material,
                halo.entity,
                levels.tail_halo,
            );
        }
        let under = &rig.lights.under;
        glow_material(
            &mut lights,
            &mut visibility,
            &under.material,
            under.entity,
            levels.under,
        );
        if let Ok(mut transform) = transforms.get_mut(under.entity) {
            transform.scale = Vec3::new(3.2, 1.0, levels.under_length_m);
        }

        // Projecteurs de Bevy : feux de croisement ou de route.
        for &entity in &rig.lights.spots {
            let Ok(mut spot) = spots.get_mut(entity) else { continue };
            let (cd, angle, range) = if look.high_beams {
                (150.0, 0.3, 100.0)
            } else {
                (60.0, 0.5, 55.0)
            };
            let wanted = cd * 4.0 * std::f32::consts::PI;
            if (spot.intensity - wanted).abs() > f32::EPSILON {
                spot.intensity = wanted;
                spot.outer_angle = angle;
                spot.inner_angle = angle * if look.high_beams { 0.5 } else { 0.3 };
                spot.range = range;
            }
        }
        if let Some(entity) = rig.lights.under_light
            && let Ok(mut light) = points.get_mut(entity)
        {
            light.color = Color::LinearRgba(look.glow);
        }
        if let Some(entity) = rig.lights.cabin_light
            && let Ok(mut light) = points.get_mut(entity)
        {
            // Douce mais vivante : respire, dérive du néon au second néon, rougit au freinage, monte un peu au kick
            // (déjà limité) et dans les virages (`CabinLight`).
            light.color = Color::LinearRgba(state.cabin.color(look.glow, look.secondary, look.palette.alarm));
            light.intensity = state.cabin.intensity_cd() * 4.0 * std::f32::consts::PI;
        }
        if let Some(entity) = rig.lights.logo_light
            && let Ok(mut light) = points.get_mut(entity)
        {
            light.color = Color::LinearRgba(look.glow);
            // `0,7 × (0,5 + 3,2 × niveau × min(1,5 ; boost))` candelas, boost du logo à 1,6.
            light.intensity = 0.7 * (0.5 + 3.2 * state.logo.level() * 1.5) * 4.0 * std::f32::consts::PI;
        }
    }
}

#[cfg(test)]
mod beat_tests {
    use super::*;

    /// Les lumières qui battent restent entre leur niveau de repos et `repos + gain`, même si le pouls sort de [0, 1].
    #[test]
    fn le_niveau_qui_bat_reste_borne() {
        assert!((beat_level(0.55, 0.9, 0.0) - 0.55).abs() < 1e-6);
        assert!((beat_level(0.55, 0.9, 1.0) - 1.45).abs() < 1e-6);
        assert!((beat_level(0.55, 0.9, 7.0) - 1.45).abs() < 1e-6);
        assert!((beat_level(0.55, 0.9, -3.0) - 0.55).abs() < 1e-6);
    }
}

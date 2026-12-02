//! Ce que le trafic publie après son image : événements au registre des événements en cours, zones dégagées pour la
//! ville, flash du trafic (relié au budget de l'écran) et effets de ville des événements.

use bevy::color::LinearRgba;
use bevy::ecs::system::SystemParam;
use bevy::math::{DVec3, Vec4};
use bevy::prelude::*;
use cf_render::{
    AbsolutePosition, ChunkStream, FloatingOrigin, QualityLevers, SceneColor, ScenePalette, SimulationLod, StreamFocus,
};
use cf_runtime::{CurrentShow, CurrentShowFx, ShowRuntime};
use cf_runtime::{audio::FilteredSignals, audio::KICK_PULSE_TAU_S, audio::RhythmInputs};
use cf_show::director::Order;
use cf_show::limiter::MAX_FLASH_PEAK;
use super::director::TrafficDirector;
use super::event::{EventRegistry, SignLender};
use super::flash::TrafficFlash;
use super::fleet::FleetStats;
use super::frame::{TrafficBeat, TrafficDrive, TrafficFrame, TrafficShow};
use super::names::EventName;
use super::render::TrafficEntities;
use super::scheduler::{NoShow, ShowLink};
use crate::automation::Automation;
use crate::facade::{FacadeLook, NO_BLACKOUT};
use crate::pilot::{CarAnimation, PilotTraffic};
use crate::route::floor_altitude;
use crate::signs::{SignRoadRes, SignShow};
use crate::world::NeonWorld;

/// `CfSet::Simulate`, juste après `drive_traffic` : les événements que le directeur a acceptés à cette image sont inscrits
/// au registre des événements en cours, ceux qui ont fini en sortent. `listed` garde l'entrée de chaque événement
/// (identifiant unique du directeur → entrée), réservée au départ : aucune allocation par image.
pub(crate) fn publish_traffic_events(
    mut director: ResMut<TrafficDirector>,
    mut automation: Automation,
    mut listed: Local<Vec<(u32, cf_runtime::ActiveId)>>,
) {
    for (name, reason) in director.take_refusals() {
        automation.refuse(name.as_str(), reason);
    }
    if !automation.publishing() {
        return;
    }
    let mut i = listed.len();
    while i > 0 {
        i -= 1;
        let uid = listed[i].0;
        if director.active_entries().all(|(running, _, _)| running != uid) {
            let (_, id) = listed.swap_remove(i);
            automation.end(id);
        }
    }
    for (uid, name, origin) in director.active_entries() {
        if listed.iter().any(|(known, _)| *known == uid) {
            continue;
        }
        let category = super::catalog::category(name);
        if let Some(id) = automation.begin(name.as_str(), super::catalog::label(name), category, origin, None) {
            if listed.capacity() == 0 {
                listed.reserve(super::names::MAX_PARALLEL + 1);
            }
            listed.push((uid, id));
        }
    }
}

/// `CfSet::Simulate`, après le pas : transmet à la ville les zones que les événements réclament, quand elles changent.
pub(crate) fn apply_clearings(
    mut director: ResMut<TrafficDirector>,
    world: Option<ResMut<NeonWorld>>,
    stream: Option<ResMut<ChunkStream<NeonWorld>>>,
) {
    let Some(clearings) = director.take_clearings() else {
        return;
    };
    let (Some(mut world), Some(mut stream)) = (world, stream) else {
        return;
    };
    if world.set_clearings(clearings) {
        stream.replan_all();
    }
}

/// `CfSet::Present` : les limiteurs de flashs du trafic (règle 7), avec la même politique que la voiture. Ils reçoivent
/// aussi les demandes des événements (éclair, salve, variation de lumière de la ville) et rendent les niveaux accordés.
pub(crate) fn update_flash(
    time: Res<Time>,
    signals: Option<Res<FilteredSignals>>,
    show: Option<Res<CurrentShowFx>>,
    mut flash: ResMut<TrafficFlash>,
    mut director: ResMut<TrafficDirector>,
    budget: Option<Res<cf_runtime::FlashBudget>>,
) {
    if let Some(budget) = budget.as_deref() {
        flash.link(budget.gate());
    }
    let policy = show.map(|s| (s.0.flashes, s.0.breathing));
    let pulse = signals.map_or(0.0, |s| s.kick_wave.pulse(KICK_PULSE_TAU_S));
    let now = time.elapsed_secs_f64();
    flash.update(time.delta_secs(), now, policy, pulse);
    flash.serve(now, &mut director.scene.fx);
}

/// `CfSet::Present`, après les limiteurs : ce que les événements font de la ville (éclair, panne, pouls des fenêtres),
/// écrit dans `FacadeLook`. L'éclair est le niveau que le limiteur accorde, jamais la demande de l'événement.
pub(crate) fn publish_city_fx(
    director: Res<TrafficDirector>,
    origin: Option<Res<FloatingOrigin>>,
    mut look: ResMut<FacadeLook>,
) {
    let fx = director.scene.fx;
    let car_z = director.scene.panels.origin().z;
    // Le front est relatif à la voiture ; la façade le lit en coordonnées du monde rendu.
    let power = if fx.power.depth > 0.0 {
        let front = DVec3::new(0.0, 0.0, car_z + f64::from(fx.power.front_rel_m));
        let render_z = origin.as_deref().map_or(front.z, |o| f64::from(o.to_render(front).z));
        Vec4::new(render_z as f32, fx.power.edge_m, fx.power.depth, -1.0)
    } else {
        NO_BLACKOUT
    };
    look.set_if_neq(FacadeLook {
        // Le niveau accordé, en lumière ajoutée : au plus `MAX_FLASH_PEAK` (0,4), là où Sillage montait à 0,9.
        flash: (fx.lightning * MAX_FLASH_PEAK).clamp(0.0, MAX_FLASH_PEAK),
        win_pulse: fx.win_pulse.clamp(0.0, 1.0),
        power,
        ..*look
    });
}

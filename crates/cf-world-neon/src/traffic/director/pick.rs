//! Le tirage du directeur : ce qui démarre à cette image (événement spontané du planificateur ou demande forcée de
//! l'opérateur), et la file des demandes forcées qui attendent leur tour.

use bevy::ecs::resource::Resource;
use bevy::math::Vec3;
use cf_render::{Subject, SubjectKind};
use cf_runtime::{EventOrigin, RefusalReason};
use super::super::air_lanes::AirLanes;
use super::super::event::{EventCtx, EventRegistry, SignLender, TrafficEvent};
use super::super::fleet::{Craft, Fleet};
use super::super::frame::TrafficFrame;
use super::super::glints::Glints;
use super::super::ground::GroundTraffic;
use super::super::names::{EventName, MAX_PARALLEL};
use super::super::scene::Scene;
use super::super::scheduler::{Running, Scheduler, ShowLink};
use super::super::variant::{BIKE, CRAFT_LENGTH, HEAVY, POLICE};
use super::super::walls::LightWalls;
use crate::pilot::flight::{Band, Obstruction};
use crate::pilot::rand::Rand;
use crate::route::is_near_bridge;
use crate::scenery::Clearing;

impl TrafficDirector {
    #[allow(clippy::too_many_arguments)] // Les morceaux disjoints du directeur : les passer ensemble évite d'emprunter `self`.
    pub(super) fn schedule(
        scheduler: &mut Scheduler,
        active: &mut Vec<ActiveEvent>,
        uids: &mut u32,
        (forced, refusals): (&mut Vec<Forced>, &mut Vec<(EventName, RefusalReason)>),
        registry: &mut EventRegistry,
        link: &mut dyn ShowLink,
        (bar_started, spontaneous): (bool, bool),
        ctx: &mut EventCtx<'_>,
    ) {
        let frame = ctx.frame;
        let mut running = [Running {
            name: EventName::Chase,
            structure: false,
        }; MAX_PARALLEL];
        let n = active.len().min(MAX_PARALLEL);
        for (slot, a) in running.iter_mut().zip(active.iter()) {
            *slot = Running {
                name: a.name,
                structure: a.event.structure(),
            };
        }
        let running = &running[..n];
        // Le forçage (déclencheur, outil) et l'ordre de l'opérateur passent les portes et le hasard, jamais la règle de
        // cohabitation : un refus est dit (journal), jamais avalé.
        let forced_now = Self::next_forced(forced, refusals, running, frame);
        let next = forced_now
            .or_else(|| scheduler.ordered(frame, running, registry, link, ctx.rng))
            .map(|name| (name, EventOrigin::Manual))
            .or_else(|| {
                spontaneous
                    .then(|| scheduler.drawn(frame, running, registry, link, bar_started, ctx.rng))
                    .flatten()
                    .map(|name| (name, EventOrigin::Auto))
            });
        let Some((name, origin)) = next else { return };
        // Une structure tirée ne se pose pas sur une arche-immeuble : on retente un peu plus tard. (Le forçage a déjà
        // patienté dans `next_forced`.)
        if forced_now.is_none()
            && name.is_structure_kind()
            && is_near_bridge(frame.car.z - BRIDGE_BACK_M, BRIDGE_MARGIN_M)
        {
            scheduler.postponed();
            return;
        }
        let Some(event) = registry.create(name, ctx) else {
            if origin == EventOrigin::Manual {
                refusals.push((name, RefusalReason::NotBuildable));
            }
            return;
        };
        scheduler.started(name, frame, link, ctx.rng);
        *uids += 1;
        active.push(ActiveEvent {
            name,
            event,
            uid: *uids,
            origin,
        });
    }

    /// Le prochain événement forcé qui peut partir maintenant, s'il y en a un. Un événement incompatible avec ce qui
    /// tourne est refusé avec sa raison ; une structure que l'arche voisine gêne patiente (la voiture avance), puis est
    /// refusée au bout de [`FORCED_WAIT_S`].
    pub(super) fn next_forced(
        forced: &mut Vec<Forced>,
        refusals: &mut Vec<(EventName, RefusalReason)>,
        running: &[Running],
        frame: &TrafficFrame<'_>,
    ) -> Option<EventName> {
        let mut i = 0;
        while i < forced.len() {
            let Forced { name, waited_s } = forced[i];
            if let Some(reason) = Scheduler::conflict(name, running) {
                forced.remove(i);
                refusals.push((name, reason));
                continue;
            }
            if name.is_structure_kind() && is_near_bridge(frame.car.z - BRIDGE_BACK_M, BRIDGE_MARGIN_M) {
                let waited_s = waited_s + frame.dt;
                if waited_s >= FORCED_WAIT_S {
                    forced.remove(i);
                    refusals.push((name, RefusalReason::NearBridge));
                    continue;
                }
                forced[i].waited_s = waited_s;
                i += 1;
                continue;
            }
            forced.remove(i);
            return Some(name);
        }
        None
    }
}

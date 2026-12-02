//! Ce que le directeur du trafic laisse voir et régler hors de l'image : ordres du bac à sable (nettoyage, blocage,
//! pause, lancement forcé), état des événements, espace aérien et sujets pour le réalisateur.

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
    /// Demande de tout nettoyer (bac à sable du Debug) : à la prochaine image, tous les événements finissent net et leurs
    /// véhicules sont rendus. Les demandes forcées déjà en file ne sont pas touchées (« lancer seul » nettoie puis lance).
    pub fn request_clear(&mut self) {
        self.clear_requested = true;
    }

    /// Les événements que le quartier courant n'accueille pas (bit `1 << EventName::index`) : le tirage spontané les écarte.
    pub fn set_blocked_events(&mut self, mask: u32) {
        self.scheduler.set_blocked(mask);
    }

    /// Suspend (ou reprend) le tirage des événements aléatoires : une cascade scénarisée a la ville pour elle.
    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    /// Mode manuel (`false`) : plus de tirage spontané ; `force` et l'ordre « événement au hasard » passent.
    pub fn set_spontaneous(&mut self, on: bool) {
        self.spontaneous = on;
    }

    /// Coupe (`false`) ou rend les naissances du trafic de fond. Les véhicules déjà en vol finissent leur trajet.
    pub fn set_background(&mut self, on: bool) {
        self.background = on;
    }

    /// Le trafic de fond naît.
    #[must_use]
    pub fn background(&self) -> bool {
        self.background
    }

    /// Le tirage spontané est permis.
    #[must_use]
    pub fn spontaneous(&self) -> bool {
        self.spontaneous
    }

    /// Les événements en cours : identifiant unique, nom, déclencheur.
    pub fn active_entries(&self) -> impl Iterator<Item = (u32, EventName, EventOrigin)> + '_ {
        self.active.iter().map(|a| (a.uid, a.name, a.origin))
    }

    /// Demande ce lancement de force : il passe les portes du look et le hasard, **pas** la règle de cohabitation
    /// (voir [`Scheduler::conflict`]). La file garde l'ordre des demandes ; pleine, la nouvelle demande est refusée.
    pub fn force(&mut self, name: EventName) {
        if self.forced.len() >= FORCED_QUEUE {
            self.refusals.push((name, RefusalReason::TooManyParallel));
        } else {
            self.forced.push(Forced { name, waited_s: 0.0 });
        }
    }

    /// Les demandes forcées qui attendent encore leur tour.
    #[must_use]
    pub fn forced_waiting(&self) -> usize {
        self.forced.len()
    }

    /// Vide les refus de l'image : l'événement et la raison. Le système Bevy les inscrit au journal.
    pub fn take_refusals(&mut self) -> std::vec::Drain<'_, (EventName, RefusalReason)> {
        self.refusals.drain(..)
    }

    /// Les événements en cours.
    pub fn active_names(&self) -> impl Iterator<Item = EventName> + '_ {
        self.active.iter().map(|a| a.name)
    }

    /// Nombre d'événements en cours.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Une structure (route croisée, méga-tour, immeuble-vitrine) occupe la route en ce moment.
    #[must_use]
    pub fn structure_busy(&self) -> bool {
        self.active.iter().any(|a| a.event.structure())
    }

    /// Vrai tant qu'une animation de véhicules volants (poursuite, convoi, nuée…) passe près de la voiture : on ne
    /// change pas d'étage.
    #[must_use]
    pub fn flyby_near(&self) -> bool {
        self.flyby
    }

    /// Points lumineux posés à la dernière image (outil de développement, compteurs).
    #[must_use]
    pub fn glint_count(&self) -> usize {
        self.last_glints
    }

    /// Les structures qui enjambent la route en ce moment (route croisée surélevée, arche de voxels, mecha…), telles
    /// que les événements les ont publiées à la dernière image.
    #[must_use]
    pub fn obstructions(&self) -> &[Obstruction] {
        &self.obstructions
    }

    /// Les zones sans immeuble que les événements en cours réclament, si elles ont changé depuis le dernier appel.
    pub fn take_clearings(&mut self) -> Option<&[Clearing]> {
        std::mem::take(&mut self.clearings_changed).then_some(self.clearings.as_slice())
    }

    /// Tranches d'altitude occupées près de la route, devant et derrière la voiture : les véhicules en vol et les
    /// réservations des événements. La voiture ne monte pas dans une tranche occupée.
    pub fn airspace(&self, out: &mut Vec<Band>, car_z: f64) {
        self.fleet.for_each_active(|craft| {
            let p = craft.position;
            if p.y < AIR_MIN_Y_M || p.x.abs() > AIR_MAX_X_M || p.z > car_z + AIR_AHEAD_M || p.z < car_z - AIR_BEHIND_M {
                return;
            }
            let half = f64::from(craft.scale) * 0.8 + 1.4;
            out.push(Band {
                lo: p.y - half,
                hi: p.y + half,
            });
        });
        out.extend_from_slice(&self.claims);
    }

    /// Les sujets filmables du mode cinéma : véhicules de la flotte (police, fuyard d'une poursuite, motos, gros
    /// porteurs, autres) puis structures d'événements.
    pub fn collect_subjects(&self, mut push: impl FnMut(Subject)) {
        let quarry = self.active.iter().find_map(|a| a.event.quarry());
        self.fleet.for_each_active(|craft| {
            push(Subject {
                id: u64::from(craft.id),
                kind: subject_kind(craft, quarry),
                position: craft.position,
                velocity: craft.velocity,
                size: craft.scale * CRAFT_LENGTH,
                facing: None,
            });
        });
        for a in &self.active {
            if let Some(pov) = a.event.pov() {
                push(Subject {
                    id: STRUCTURE_ID_BASE + u64::from(a.uid),
                    kind: SubjectKind::Drone,
                    position: pov.position,
                    velocity: pov.velocity,
                    size: pov.fov_deg,
                    facing: Some(pov.forward),
                });
            }
            if let Some(focus) = a.event.focus() {
                push(Subject {
                    id: STRUCTURE_ID_BASE + u64::from(a.uid),
                    kind: SubjectKind::Landmark,
                    position: focus.position,
                    velocity: Vec3::ZERO,
                    size: focus.size,
                    facing: None,
                });
            }
        }
    }
}

/// Le genre de sujet d'un véhicule : police, moto, fuyard, gros porteur ou ordinaire.
fn subject_kind(craft: &Craft, quarry: Option<u16>) -> SubjectKind {
    match craft.variant {
        POLICE => SubjectKind::Police,
        BIKE => SubjectKind::Bike,
        _ if quarry == Some(craft.id) => SubjectKind::Quarry,
        v if HEAVY.contains(&v) => SubjectKind::Heavy,
        _ => SubjectKind::Craft,
    }
}

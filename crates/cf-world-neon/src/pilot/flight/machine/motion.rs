//! Le mouvement continu du vol à chaque image : ressort vers l'altitude de l'étage, esquives latérales, figures.

use super::super::obstacles::{CLEARANCE, Dodge, DodgeSide, overlaps, resolve_dodge};
use super::super::types::{FlightEnv, FlightEvents, FlightFrame, FlightPhase, Refusal, TrickKind};
use crate::route::{FLOOR_COUNT, floor_altitude};

impl Flight {
    /// Ressort amorti vers l'altitude de l'étage : on ne monte qu'une fois les roues presque repliées.
    pub(super) fn spring(&mut self, dt: f64) {
        let climbing = matches!(self.phase, FlightPhase::Flying | FlightPhase::Retracting)
            || (self.phase == FlightPhase::Deploying && self.hover_progress >= CLIMB_AT);
        let target = if climbing { floor_altitude(self.floor) } else { 0.0 };
        let omega = 4.6;
        self.velocity += (omega * omega * (target - self.altitude) - 2.0 * 0.9 * omega * self.velocity) * dt;
        self.velocity = self.velocity.clamp(-11.0, 11.0);
        self.altitude = (self.altitude + self.velocity * dt).max(0.0);
    }

    /// Esquive : pour chaque structure à venir, la part d'esquive (0 → 1 avec la distance) est appliquée sur l'altitude
    /// visée. Un calcul, pas une collision : par dessus ou par dessous, selon ce qui est le plus court.
    pub(super) fn dodge(&mut self, env: &FlightEnv<'_>, dt: f64) {
        let mut plan = Dodge::default();
        if matches!(self.phase, FlightPhase::Flying | FlightPhase::Deploying) {
            plan = resolve_dodge(env.obstructions, floor_altitude(self.floor), env.car_z, env.speed);
            if plan.busy {
                self.dodge_side = plan.side;
            }
        }
        self.dodge_busy = plan.busy;
        // Le décalage suit sa consigne par un ressort : l'esquive est fluide même quand la consigne saute (deux obstacles
        // d'affilée).
        let omega = 7.0;
        self.dodge_velocity +=
            (omega * omega * (plan.offset - self.dodge_offset) - 2.0 * 0.95 * omega * self.dodge_velocity) * dt;
        self.dodge_offset += self.dodge_velocity * dt;
        if !plan.busy && self.dodge_offset.abs() < 0.01 && self.dodge_velocity.abs() < 0.02 {
            self.dodge_offset = 0.0;
            self.dodge_velocity = 0.0;
        }
    }

    /// Avance la figure en cours : rotation de tonneau, de salto, saut de la caisse.
    pub(super) fn step_trick(&mut self, dt: f64) -> (f64, f64, f64, f64) {
        let Some(mut trick) = self.trick else {
            return (0.0, 0.0, 0.0, 0.0);
        };
        trick.t += dt / trick.kind.seconds();
        let done = trick.t >= 1.0;
        let progress = trick.t.min(1.0);
        let turn = smoother(progress) * std::f64::consts::TAU;
        let wave = (progress * std::f64::consts::PI).sin();
        let (roll, pitch, yaw, hop) = match trick.kind {
            TrickKind::RollLeft => (-turn, 0.0, 0.0, wave * 0.25),
            TrickKind::RollRight => (turn, 0.0, 0.0, wave * 0.25),
            TrickKind::Backflip => (0.0, turn, 0.0, wave * 0.9),
            TrickKind::Frontflip => (0.0, -turn, 0.0, wave * 0.9),
            TrickKind::SpinLeft => (0.0, 0.0, -turn, wave * 0.15),
            TrickKind::SpinRight => (0.0, 0.0, turn, wave * 0.15),
        };
        if done {
            self.trick = None;
            self.trick_cooldown = TRICK_COOLDOWN;
            self.events.trick_done = Some(trick.kind);
            return (0.0, 0.0, 0.0, 0.0);
        }
        self.trick = Some(trick);
        (roll, pitch, yaw, hop)
    }
}

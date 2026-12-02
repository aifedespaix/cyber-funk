//! Les gestes du pilote à chaque image : inertie de la vitesse, cap latéral, braquage et vol (danse ou pilote,
//! étages, esquives). Appelés par [`Pilot::update`](super::Pilot::update) dans cet ordre.

use cf_analysis::Section;
use super::super::animation::CarAnimation;
use super::super::dance::{DanceClock, DanceStyle, dance_position};
use super::super::flight::{
    AutoContext, AutoFlight, DanceContext, DanceFlight, Flight, FlightCommand, FlightEnv, FlightEvents, FlightPhase,
    Obstruction, bridge_obstructions,
};
use super::super::input::{BeatInput, PilotTraffic, ShowInput};
use super::super::pace::{CRUISE, Pace, PaceState};
use super::super::steer::{Autopilot, SteerInput};
use crate::route::{FULL_RATE, LIMIT};

impl Pilot {
    /// Inertie : on prend de la vitesse mollement, on freine plus vite, on roule sur son erreur quand la musique s'arrête.
    /// Pré-intro (niveau 0) : la voiture roule lentement, plafonnée, même avant que la musique ne soit là.
    pub(super) fn advance_speed(
        &mut self,
        paced: &PaceState,
        playing: bool,
        (cap, forced, scale): (Option<f64>, Option<f64>, f64),
        dt: f64,
    ) {
        let target = match (forced, cap) {
            // Séquence scénarisée : la vitesse écrite, musique ou pas.
            (Some(forced), _) => forced.max(0.0),
            (None, Some(cap)) => (if playing { paced.speed } else { cap }).min(cap),
            (None, None) if playing => paced.speed,
            (None, None) => 0.0,
        } * scale.clamp(0.0, 1.0);
        let rate = if target >= self.speed {
            ACCEL_RATE + paced.surge * 3.0
        } else if playing {
            BRAKE_RATE
        } else {
            COAST_RATE
        };
        let before = self.speed;
        self.speed += (target - self.speed) * (1.0 - (-dt * rate).exp());
        let instant = if dt > 0.0 { (self.speed - before) / dt } else { 0.0 };
        self.accel += (instant - self.accel) * (1.0 - (-dt * 9.0).exp());
        let braking = ((-self.accel - 3.0) / 14.0).clamp(0.0, 1.0);
        self.brake += (braking - self.brake) * (1.0 - (-dt * if braking > self.brake { 14.0 } else { 4.0 }).exp());
    }

    /// Taux de rattrapage latéral réel : sans vitesse, le volant braque mais la voiture ne glisse pas ; très vite au-delà
    /// de la croisière, elle sous-vire.
    pub(super) fn lateral_rate(&self) -> f64 {
        let mut grip = (self.speed / (CRUISE * GRIP_SPEED_RATIO)).min(1.0);
        if self.manual_lane.is_some() {
            grip = grip.max(MANUAL_MIN_GRIP);
        }
        let understeer = 1.0 - 0.4 * ((self.speed - CRUISE) / (CRUISE * 0.6)).clamp(0.0, 1.0);
        FULL_RATE * grip * grip * (3.0 - 2.0 * grip) * understeer
    }

    pub(super) fn steer(
        &mut self,
        t: &PilotTick<'_>,
        show: Option<&ShowInput>,
        beat: f64,
        preferred: Option<f64>,
        dt: f64,
    ) -> f64 {
        // Pilotage manuel : la voie demandée, rien d'autre (même au niveau 0).
        if let Some(lane) = self.manual_lane {
            return lane;
        }
        // Niveau 0 (pré-intro) : la voiture file droit.
        if show.is_some_and(|s| s.level == 0) {
            return 0.0;
        }
        self.autopilot.steer(&SteerInput {
            car_x: self.car_x,
            car_z: self.car_z,
            altitude: self.last.animation.altitude.into(),
            ground: &t.traffic.ground,
            preferred,
            dt,
            lateral_rate: self.lateral_rate(),
            beat,
            kick: t.beat.kick,
            energy: t.beat.intensity,
            show,
        })
    }

    /// Vol : les ordres (danse ou pilote), les étages, les esquives → la pose de la voiture.
    pub(super) fn fly(&mut self, t: &PilotTick<'_>, show: Option<&ShowInput>, boosted: bool, beat: f64, dt: f64) -> CarAnimation {
        let b = &t.beat;
        self.obstructions.clear();
        bridge_obstructions(self.car_z, &mut self.obstructions);
        let room = MAX_OBSTRUCTIONS.saturating_sub(self.obstructions.len());
        self.obstructions.extend(t.traffic.obstructions.iter().take(room));
        let env = FlightEnv {
            dt,
            car_z: self.car_z,
            speed: self.speed,
            calm: t.settings.calm,
            obstructions: &self.obstructions,
            bands: &t.traffic.bands,
        };
        let command = match (t.settings.dance, show) {
            // Pilotage manuel : le pilote de la verticale se tait ; les ordres de l'opérateur passent plus bas.
            _ if self.manual_lane.is_some() => None,
            // La danse prime sur le pilote quand aucun spectacle ne tourne ; chaque kick fait rebondir la caisse.
            (Some(style), None) => {
                if b.kick && self.flight.phase() == FlightPhase::Flying {
                    self.flight.kick(0.1 + b.bass * 0.22);
                }
                self.dance_flight.think(
                    &self.flight,
                    &DanceContext {
                        dt,
                        kick: b.kick,
                        count: b.count,
                        section: b.section,
                        intensity: b.intensity,
                        outro: false,
                        drop: boosted || b.section == Section::Peak,
                        playing: b.live,
                        style,
                        dance_beat: beat,
                    },
                )
            }
            _ => self.auto_flight.think(
                &self.flight,
                &AutoContext {
                    dt,
                    playing: b.live,
                    show,
                },
            ),
        };
        if let Some(command) = command {
            command.apply(&mut self.flight, &env);
        }
        // Un ordre manuel par image : une figure refusée ne bloque pas les suivants, elle tressaute (voir `refusals`).
        if !self.manual_commands.is_empty() {
            self.manual_commands.remove(0).apply(&mut self.flight, &env);
        }
        let frame = self.flight.update(&env);
        if self.flight.refusals != self.refusals {
            self.refusals = self.flight.refusals;
            // Un ordre refusé : la caisse tressaute, comme sous un coup de répulseur.
            self.flight.kick(0.12);
        }
        CarAnimation::from(&frame)
    }
}
}

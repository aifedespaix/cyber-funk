//! Ce que la route des panneaux répond au reste du monde : panneaux lisibles (réalisateur, regards du pilote) et
//! obstacles pour le vol.

use bevy::math::{DVec3, Vec3};
use super::super::ads::{AdId, CAR_FRONT_AD, CAR_SIDE_AD, NEON_COUNT, NEON_FIRST, WATCH_AD};
use super::super::formats::{FormatId, Layout, Look, MAX_BEHIND, MAX_RANGE, Mount, format_at};
use super::super::show_signs::{LiveAd, LiveRole, SignShow, live_ad, live_allowed, slogan_index};
use super::super::structure::ROPE;
use super::super::ticker::Ticker;
use crate::pilot::flight::Obstruction;
use crate::rng::hash;
pub use types::{CamShot, Display, RoadFrame, SignAd, SignRoad, SignState, Unit};

impl SignRoad {
    /// Les panneaux visibles et assez opaques pour être lus : (identifiant, centre de la face, direction de la face
    /// lisible, largeur). La face lisible est le +Z local du panneau, tourné par son lacet (`collectSigns`).
    pub fn collect_signs(&self, mut sink: impl FnMut(u64, DVec3, Vec3, f32)) {
        for (i, unit) in self.units.iter().enumerate() {
            if unit.state.is_none() || !unit.visible || unit.opacity < 0.35 {
                continue;
            }
            let yaw = unit.layout.yaw;
            let id = match unit.slot {
                Some(k) if k >= 0 => k as u64,
                _ => 100_000 + i as u64,
            };
            sink(
                id,
                unit.position(),
                Vec3::new(yaw.sin(), 0.0, yaw.cos()),
                unit.height * 2.0,
            );
        }
    }

    /// Les panneaux qui barrent la route (portiques, potences, panneaux sous le vaisseau) : la tranche d'altitude qu'ils
    /// occupent, pour que la voiture volante passe dessus ou dessous. Les hologrammes et projections, posés hors des
    /// voies, ne comptent pas (`obstructions`).
    pub fn obstructions(&self, car_z: f64, out: &mut Vec<Obstruction>) {
        for unit in &self.units {
            let Some(format) = unit.format else { continue };
            let mount = format.format().mount;
            if !unit.visible || unit.slot.is_none() || unit.leased {
                continue;
            }
            if !matches!(mount, Mount::Gantry | Mount::Arm | Mount::Hang) {
                continue;
            }
            let z = unit.z;
            if z > car_z + 60.0 || z < car_z - 700.0 {
                continue;
            }
            let y = f64::from(unit.layout.y);
            let half = f64::from(unit.height) / 2.0;
            // Un panneau fantôme se traverse (son affichage s'éteint), mais sa poutre reste : seule elle est à esquiver.
            let phantom = unit.state.is_some_and(|s| s.phantom);
            let lo = if phantom { y + half + 0.3 } else { y - half - 0.5 };
            // Au-dessus du caisson : poutre ou palonnier (câbles et palonnier pour un panneau suspendu).
            let hi = if mount == Mount::Hang {
                y + half + f64::from(ROPE) + 1.2
            } else {
                y + half + 1.6
            };
            out.push(Obstruction {
                z_near: z + 1.6,
                z_far: z - 1.6,
                lo,
                hi,
            });
        }
    }
}

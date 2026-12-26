//! La ville reflétée par la carrosserie et les vitres (`car_reflect.wesl`) : ses couleurs et son intensité.
//!
//! La réflexion est analytique (rayon contre les plans des façades) : aucune sonde, aucune texture, aucun rendu de plus.
//! Elle suit la palette du moment et l'humidité, jamais le kick : un reflet qui bat couvrirait la voiture entière, le
//! sujet de l'image (skill `live-safety`).

use bevy::asset::Assets;
use bevy::color::{LinearRgba, Mix};
use bevy::math::Vec4;
use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;

use super::glass::CarGlassMaterial;
use super::lights::set_if_different;
use super::materials::CarPaintMaterial;
use super::rig::{CarRig, CarState};
use crate::RoadLook;

/// Intensité des reflets sur une voiture sèche.
const GAIN_DRY: f32 = 0.6;
/// Ce que l'eau y ajoute (tôle et verre lissés).
const GAIN_WET: f32 = 0.25;

/// Les uniformes de la ville reflétée. Même ordre que `City` dans `car_reflect.wesl`. Tout à zéro : aucun reflet.
#[derive(Debug, Clone, Copy, PartialEq, Default, ShaderType)]
pub struct CityParams {
    /// Bas des façades (lumière linéaire).
    pub low: Vec4,
    /// Haut des façades et filets d'étages.
    pub high: Vec4,
    /// `rgb` : ciel ; `w` : gain des reflets, 0 à 1.
    pub sky: Vec4,
    /// Liseré du bord de route.
    pub edge: Vec4,
}

/// Les reflets de l'image : palette et humidité de la route, présence de la carrosserie `body` (0 à 1, voir `sync.rs`).
#[must_use]
pub fn city_params(road: &RoadLook, body: f32) -> CityParams {
    let p = &road.palette;
    let rgb = |c: LinearRgba, w: f32| Vec4::new(c.red, c.green, c.blue, w);
    let gain = (GAIN_DRY + GAIN_WET * road.wet.clamp(0.0, 1.0)) * body.clamp(0.0, 1.0);
    CityParams {
        low: rgb(p.violet.mix(&p.rose, 0.45), 1.0),
        high: rgb(p.azure.mix(&p.ice, 0.4), 1.0),
        sky: rgb(p.ink.mix(&p.violet, 0.3), gain),
        edge: rgb(p.rose.mix(&p.ice, 0.25), 1.0),
    }
}

/// `CfSet::Simulate`, après `apply_model_lights` : règle les reflets de toutes les voitures (la réelle et son double).
/// N'écrit un matériau que si une valeur change.
pub(super) fn update_city(
    road: Res<RoadLook>,
    cars: Query<(&CarRig, &CarState)>,
    mut paint: ResMut<Assets<CarPaintMaterial>>,
    mut glass: ResMut<Assets<CarGlassMaterial>>,
) {
    for (rig, state) in &cars {
        let wanted = city_params(&road, state.sync.body);
        if let Some(handle) = &rig.materials.paint {
            set_if_different(
                &mut paint,
                handle,
                |m| m.extension.city != wanted,
                |m| m.extension.city = wanted,
            );
        }
        if let Some(handle) = &rig.materials.glass {
            set_if_different(
                &mut glass,
                handle,
                |m| m.extension.city != wanted,
                |m| m.extension.city = wanted,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFLECT_WESL: &str = include_str!("../../../../assets/shaders/cf-world-neon/car_reflect.wesl");

    #[test]
    fn le_gain_suit_l_humidite_et_la_presence_et_reste_borne() {
        let gain = |wet: f32, body: f32| {
            city_params(
                &RoadLook {
                    wet,
                    ..RoadLook::default()
                },
                body,
            )
            .sky
            .w
        };
        assert!((gain(0.0, 1.0) - GAIN_DRY).abs() < 1e-6);
        assert!((gain(1.0, 1.0) - GAIN_DRY - GAIN_WET).abs() < 1e-6);
        assert!(gain(1.0, 0.0).abs() < f32::EPSILON, "voiture absente : aucun reflet");
        assert!(gain(9.0, 9.0) <= 1.0);
    }

    /// Les ondes le long de la route reviennent à l'identique au recentrage de l'origine flottante.
    #[test]
    fn les_ondes_divisent_le_pas_de_l_origine() {
        for period in [32_u32, 96, 160] {
            assert_eq!(28_800 % period, 0);
            assert!(REFLECT_WESL.contains(&format!("CITY_TAU / {period}.0")), "{period}");
        }
    }
}

//! Ce que la pluie reçoit à chaque image : densité, vent, vitesse de la caméra, et les lumières que la route reflète déjà.

use bevy::ecs::system::SystemParam;
use bevy::math::{DVec3, Vec2, Vec3, Vec4};
use bevy::prelude::*;
use cf_render::{AbsolutePosition, CameraPose, FloatingOrigin, QualityLevers, SceneMood, ScenePalette, StreamFocus};

use super::{CURTAINS, EXPOSURE_S, Rain, RainMaterial, RainParams, RainRig, TIME_WRAP_S};
use crate::atmosphere::systems::kept_scene;
use crate::car::CarState;
use crate::landmarks::CityField;
use crate::road::{Road, RoadMaterial};
use crate::sky::SkyLook;
use crate::weather::systems::{CRUISE_MPS, WeatherState, write};

/// Densité de pluie en mode calme (`calm ? 0.45` de `sillage-scene.ts`).
pub const CALM_RAIN_DENSITY: f32 = 0.45;
/// Écart (m/s) au-delà duquel deux mesures de suite ne décrivent pas le même mouvement : le plan a changé.
const CUT_JUMP_MPS: f32 = 40.0;
/// Vitesse verticale gardée, m/s : une caméra qui plonge ne doit pas arrêter la pluie à l'image.
const MAX_CAM_VERTICAL_MPS: f32 = 6.0;
/// Part de la vitesse de la caméra gardée dans la traînée, et son plafond (m/s) : entière, à 40 m/s, la pluie ne tomberait
/// plus, elle deviendrait un tunnel de lumière.
const CAM_SHARE: f32 = 0.55;
/// Voir [`CAM_SHARE`].
const MAX_CAM_MPS: f32 = 18.0;
/// Temps de lissage de la vitesse de la caméra, s.
const CAM_SMOOTH_S: f32 = 0.12;

/// Densité de gouttes voulue : l'intensité de l'averse, réduite par la qualité adaptative (`rain_density`) ou le mode calme.
#[must_use]
pub fn rain_density(rain: f32, levers: Option<&QualityLevers>, calm: bool) -> f32 {
    let lever = levers.map_or(1.0, |l| l.rain_density);
    let lever = if calm { lever.min(CALM_RAIN_DENSITY) } else { lever };
    let density = rain * lever;
    if density.is_finite() {
        density.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Le vent (m/s, x et z) : une brise de côté et des rafales lentes. Toutes les périodes divisent [`TIME_WRAP_S`].
#[must_use]
pub fn rain_wind(time_s: f64) -> Vec2 {
    let wave = |period_s: f64| (std::f64::consts::TAU * time_s / period_s).sin() as f32;
    Vec2::new(
        1.4 + 1.6 * wave(40.0) + 0.7 * wave(12.5),
        0.8 * wave(30.0) + 0.5 * wave(15.0),
    )
}

/// La vitesse de la caméra du monde, lissée. Une coupe garde la vitesse d'avant : la traînée ne traverse pas l'écran.
#[derive(Debug, Default, Clone, Copy)]
pub struct CamSpeed {
    previous: Option<DVec3>,
    raw: Vec3,
    smoothed: Vec3,
}

impl CamSpeed {
    /// Avance d'une image ; rend la vitesse à donner aux traînées.
    pub fn update(&mut self, position: DVec3, dt_s: f32) -> Vec3 {
        if let Some(previous) = self.previous.replace(position)
            && dt_s > 0.0
        {
            let speed = (position - previous).as_vec3() / dt_s;
            let before = std::mem::replace(&mut self.raw, speed);
            if speed.is_finite() && (speed - before).length() < CUT_JUMP_MPS {
                self.smoothed += (speed - self.smoothed) * (1.0 - (-dt_s / CAM_SMOOTH_S).exp());
            }
        }
        let mut kept = (self.smoothed * CAM_SHARE).clamp_length_max(MAX_CAM_MPS);
        kept.y = kept.y.clamp(-MAX_CAM_VERTICAL_MPS, MAX_CAM_VERTICAL_MPS);
        kept
    }
}

/// Ce que la pluie lit du point suivi : sa position absolue, son orientation et, si c'est la voiture, son état.
type RainFocus = (&'static AbsolutePosition, &'static Transform, Option<&'static CarState>);
/// L'entité de la pluie (jamais le point suivi).
type RainEntity = (With<Rain>, Without<StreamFocus>);

/// Les couleurs et les lumières que la pluie prend au monde.
#[derive(SystemParam)]
pub(crate) struct RainLight<'w, 's> {
    palette: Res<'w, ScenePalette>,
    mood: Option<Res<'w, SceneMood>>,
    field: Option<Res<'w, CityField>>,
    road: Query<'w, 's, &'static MeshMaterial3d<RoadMaterial>, With<Road>>,
    roads: Option<Res<'w, Assets<RoadMaterial>>>,
}

/// `CfSet::Present`, après la route : remplit le matériau de la pluie, la place sur la caméra et la cache sans averse.
#[allow(clippy::too_many_arguments)] // Les paramètres d'un système Bevy : ressources et requêtes.
pub(crate) fn update_rain(
    time: Res<Time>,
    state: Res<WeatherState>,
    pose: Option<Res<CameraPose>>,
    origin: Res<FloatingOrigin>,
    levers: Option<Res<QualityLevers>>,
    sky: Option<Res<SkyLook>>,
    light: RainLight,
    car: Query<RainFocus, With<StreamFocus>>,
    rig: Res<RainRig>,
    mut cam_speed: Local<CamSpeed>,
    mut materials: ResMut<Assets<RainMaterial>>,
    mut rain: Query<(&mut AbsolutePosition, &mut Visibility), RainEntity>,
) {
    let calm = sky.is_some_and(|s| s.calm);
    let density = rain_density(state.weather.rain, levers.as_deref(), calm);
    let eye = pose.map(|p| p.position);
    let visible = density > 0.01 && eye.is_some();
    let cam = eye.map_or(Vec3::ZERO, |eye| cam_speed.update(eye, time.delta_secs()));
    for (mut position, mut visibility) in &mut rain {
        if let Some(eye) = eye {
            position.set_if_neq(AbsolutePosition(eye));
        }
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if density <= 0.01 {
        return;
    }
    let (car_render, heading, presence, speed) =
        car.single()
            .map_or((Vec3::ZERO, Vec3::Z, 0.0, 0.0), |(position, transform, state)| {
                (
                    origin.to_render(position.0),
                    transform.rotation * Vec3::Z,
                    state.map_or(0.0, |s| s.sync.body),
                    state.map_or(0.0, |s| (s.speed_mps / CRUISE_MPS).clamp(0.0, 1.0)),
                )
            });
    let heading = Vec2::new(heading.x, heading.z).normalize_or(Vec2::Y);
    let mood = light.mood.as_deref().map_or_else(
        || cf_render::palette::mood_color(&light.palette, cf_render::palette::NEUTRAL_INTENSITY),
        |m| m.color,
    );
    let ice = light.palette.get(cf_render::palette::SceneColor::Ice);
    let rgb = |c: cf_render::palette::LinearRgb| Vec4::new(c.r, c.g, c.b, 1.0);
    let seconds = time.elapsed_secs_f64() % TIME_WRAP_S;
    let wind = rain_wind(seconds);
    let params = RainParams {
        car: car_render.extend(density),
        frame: Vec4::new(seconds as f32, wind.x, wind.y, speed),
        cam: cam.extend(EXPOSURE_S),
        // Pas d'embruns à l'arrêt : c'est la roue qui arrache l'eau.
        heading: Vec4::new(heading.x, heading.y, presence, presence * density * speed),
        ice: rgb(ice),
        mood: rgb(mood),
        layers: CURTAINS.map(|c| c.box_m.extend(c.half_width_m)),
    };
    let field = light.field.as_deref().map_or_default(|f| f.params(origin.origin()));
    let scene = kept_scene(&materials, &rig.material);
    // La route a déjà choisi ses lampes et relu ses façades pour cette image : la pluie prend les mêmes.
    let road = light
        .road
        .iter()
        .next()
        .and_then(|handle| light.roads.as_deref()?.get(&handle.0));
    let (lamps, street) = road.map_or_default(|r| (r.lamps, r.street));
    write(
        &mut materials,
        &rig.material,
        RainMaterial {
            params,
            field,
            lamps,
            street,
            scene,
        },
    );
}

#[cfg(test)]
mod tests {
    use cf_render::MAX_LEVEL;
    use cf_render::quality::levers_for;

    use super::*;

    #[test]
    fn la_densite_suit_l_averse_et_la_qualite_adaptative() {
        let full = levers_for(0);
        let worst = levers_for(MAX_LEVEL);
        assert!((rain_density(1.0, Some(&full), false) - 1.0).abs() < 1e-6);
        assert!(
            (rain_density(1.0, Some(&worst), false) - 0.5).abs() < 1e-6,
            "pire cran : moitié des gouttes"
        );
        assert!((rain_density(0.5, Some(&worst), false) - 0.25).abs() < 1e-6);
        assert!(
            (rain_density(1.0, None, false) - 1.0).abs() < 1e-6,
            "sans qualité : plein"
        );
        assert!(
            (rain_density(1.0, Some(&full), true) - CALM_RAIN_DENSITY).abs() < 1e-6,
            "mode calme"
        );
        assert!(rain_density(f32::NAN, Some(&full), false).abs() < f32::EPSILON);
    }

    #[test]
    fn la_densite_decroit_avec_chaque_cran_de_qualite() {
        let densities: Vec<f32> = (0..=MAX_LEVEL)
            .map(|l| rain_density(1.0, Some(&levers_for(l)), false))
            .collect();
        assert!(densities.windows(2).all(|w| w[1] <= w[0]), "{densities:?}");
        assert!(densities[MAX_LEVEL] < densities[0], "le dernier cran allège la pluie");
    }

    #[test]
    fn le_vent_reste_leger_et_reboucle_sans_saut() {
        for i in 0..6000 {
            assert!(rain_wind(f64::from(i) * 0.1).length() < 4.5);
        }
        assert!((rain_wind(0.0) - rain_wind(TIME_WRAP_S)).length() < 1e-3);
    }

    #[test]
    fn une_coupe_ne_compte_pas_comme_une_vitesse() {
        let mut cam = CamSpeed::default();
        let mut at = DVec3::ZERO;
        let mut seen = Vec3::ZERO;
        for _ in 0..120 {
            at.z -= 20.0 / 60.0;
            seen = cam.update(at, 1.0 / 60.0);
        }
        assert!((seen.z + 20.0 * CAM_SHARE).abs() < 0.1, "{seen}");
        at += DVec3::new(40.0, 12.0, -90.0);
        assert!((cam.update(at, 1.0 / 60.0) - seen).length() < 1e-4, "coupe ignorée");
        // Une coupe courte (4 m) ne se voit pas à sa seule vitesse : elle se voit à ce qu'elle ne dure qu'une image.
        at += DVec3::new(0.0, -4.0, 0.0);
        assert!(
            (cam.update(at, 1.0 / 60.0) - seen).length() < 1e-4,
            "coupe courte ignorée"
        );
        assert!(cam.update(at, 0.0).is_finite());
    }
}

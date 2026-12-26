//! La caméra du garage : dix vues prédéfinies, une orbite libre, le regard libre depuis un siège, le plateau tournant.
//!
//! Les points de l'habitacle sont donnés dans le repère du **modèle** (nez vers +z, le même que `rider::driver`) et
//! ramenés dans celui de la voiture par `CarRig::frame` : ils tombent juste quelle que soit la voiture.

use bevy::math::DVec3;
use bevy::prelude::*;
use cf_render::{AbsolutePosition, CameraPose};
use cf_runtime::AudioFeatures;
use cf_world_neon::car::{Car, CarRig};
use cf_world_neon::rider::driver::{DriverView, EYE_MODEL, LEVER_PIVOT, WHEEL_CENTRE};
use cf_world_neon::{CarAnimation, chase_pose};

/// Vitesse du plateau tournant, rad/s (un tour en 20 s).
const TURNTABLE_RAD_S: f32 = std::f32::consts::TAU / 20.0;
/// Bornes du tangage : l'orbite ne passe jamais tout à fait à la verticale (le « haut » n'y a plus de sens).
const PITCH_LIMIT: f32 = 1.5;
/// Bornes de la distance d'orbite, m.
const DISTANCE: (f32, f32) = (0.6, 40.0);
/// Bornes du champ depuis un siège, degrés.
const SEAT_FOV: (f32, f32) = (20.0, 100.0);
/// Hauteur minimale de l'œil au-dessus de la route, m : l'orbite ne passe pas sous le sol.
const FLOOR_M: f64 = 0.08;

/// D'où l'on regarde.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mount {
    /// La caméra de poursuite provisoire des démos.
    Chase,
    /// Autour d'un point fixe de la voiture (repère de la voiture, m).
    Orbit(Vec3),
    /// Les yeux du conducteur, comme le plan « au volant » du réalisateur.
    Driver,
    /// Un point de l'habitacle et ce qu'il regarde (repère du modèle, m).
    Seat { eye: Vec3, look: Vec3 },
}

/// Une vue prédéfinie.
#[derive(Debug, Clone, Copy)]
pub(crate) struct View {
    pub(crate) name: &'static str,
    mount: Mount,
    /// Lacet et tangage de départ, degrés. Orbite : 0 derrière la voiture, 90 à sa droite, 180 devant.
    angles: (f32, f32),
    /// Distance d'orbite, m.
    distance: f32,
    fov_deg: f32,
}

/// Centre de la voiture, repère de la voiture.
const MIDDLE: Vec3 = Vec3::new(0.0, 0.6, 0.0);

const fn orbit(name: &'static str, target: Vec3, angles: (f32, f32), distance: f32) -> View {
    View {
        name,
        mount: Mount::Orbit(target),
        angles,
        distance,
        fov_deg: 40.0,
    }
}

const fn seat(name: &'static str, mount: Mount, fov_deg: f32) -> View {
    View {
        name,
        mount,
        angles: (0.0, 0.0),
        distance: 1.0,
        fov_deg,
    }
}

/// Les vues, dans l'ordre des touches `1` à `9` puis `0`.
pub(crate) const VIEWS: [View; 10] = [
    orbit("trois quarts avant", MIDDLE, (148.0, 10.0), 6.6),
    orbit("trois quarts arrière", MIDDLE, (32.0, 10.0), 6.6),
    orbit("profil", MIDDLE, (90.0, 4.0), 7.0),
    orbit("face", MIDDLE, (180.0, 5.0), 6.2),
    orbit("dessus", MIDDLE, (0.0, 80.0), 8.5),
    seat("poursuite", Mount::Chase, 75.0),
    seat("au volant", Mount::Driver, 79.0),
    seat(
        "passager, vers le conducteur",
        Mount::Seat {
            eye: Vec3::new(-0.42, 1.42, 0.55),
            look: Vec3::new(EYE_MODEL.x, 1.15, EYE_MODEL.z + 0.15),
        },
        70.0,
    ),
    seat(
        "mains, volant et levier",
        Mount::Seat {
            eye: Vec3::new(-0.12, 1.5, 0.0),
            look: Vec3::new(
                f32::midpoint(WHEEL_CENTRE.x, LEVER_PIVOT.x),
                f32::midpoint(WHEEL_CENTRE.y, LEVER_PIVOT.y) + 0.08,
                f32::midpoint(WHEEL_CENTRE.z, LEVER_PIVOT.z),
            ),
        },
        62.0,
    ),
    orbit("roue avant", Vec3::new(0.85, 0.35, -1.35), (125.0, 6.0), 2.4),
];

/// Numéros de vue lisibles dans le code.
pub(crate) mod view {
    pub(crate) const FRONT: usize = 0;
    pub(crate) const REAR: usize = 1;
    pub(crate) const SIDE: usize = 2;
    pub(crate) const CHASE: usize = 5;
    pub(crate) const DRIVER: usize = 6;
    pub(crate) const PASSENGER: usize = 7;
    pub(crate) const HANDS: usize = 8;
}

/// Où en est la caméra : la vue choisie et ce que la souris y a changé.
#[derive(Resource, Debug, Clone, Copy)]
pub(crate) struct Rig {
    view: usize,
    mount: Mount,
    /// Lacet et tangage ajoutés, rad.
    yaw: f32,
    pitch: f32,
    distance: f32,
    fov_deg: f32,
    pub(crate) turntable: bool,
}

impl Default for Rig {
    fn default() -> Self {
        let mut rig = Self {
            view: 0,
            mount: Mount::Chase,
            yaw: 0.0,
            pitch: 0.0,
            distance: 1.0,
            fov_deg: 40.0,
            turntable: false,
        };
        rig.select(view::FRONT);
        rig
    }
}

impl Rig {
    /// Pose la vue `index` telle qu'elle est prédéfinie (la souris repart de zéro).
    pub(crate) fn select(&mut self, index: usize) {
        let Some(view) = VIEWS.get(index) else { return };
        *self = Self {
            view: index,
            mount: view.mount,
            yaw: view.angles.0.to_radians(),
            pitch: view.angles.1.to_radians(),
            distance: view.distance,
            fov_deg: view.fov_deg,
            turntable: self.turntable && matches!(view.mount, Mount::Orbit(_)),
        };
    }

    pub(crate) fn name(&self) -> &'static str {
        VIEWS.get(self.view).map_or("", |v| v.name)
    }

    /// La poursuite n'a pas d'angle à régler : dès qu'on y touche, elle devient une orbite derrière la voiture.
    fn leave_chase(&mut self) {
        if self.mount == Mount::Chase {
            let turntable = self.turntable;
            self.select(view::REAR);
            self.yaw = 0.0;
            self.turntable = turntable;
        }
    }

    /// Tourne la vue de (`dx`, `dy`) radians.
    pub(crate) fn turn(&mut self, dx: f32, dy: f32) {
        self.leave_chase();
        self.yaw -= dx;
        let sign = if matches!(self.mount, Mount::Orbit(_)) {
            1.0
        } else {
            -1.0
        };
        self.pitch = (self.pitch + sign * dy).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Rapproche (`amount` > 0) ou éloigne la caméra ; depuis un siège, resserre ou ouvre le champ.
    pub(crate) fn zoom(&mut self, amount: f32) {
        self.leave_chase();
        let factor = (-amount * 0.12).exp();
        if matches!(self.mount, Mount::Orbit(_)) {
            self.distance = (self.distance * factor).clamp(DISTANCE.0, DISTANCE.1);
        } else {
            self.fov_deg = (self.fov_deg * factor).clamp(SEAT_FOV.0, SEAT_FOV.1);
        }
    }

    /// Déplace le point visé dans le plan de l'image, de (`dx`, `dy`) parts de la distance.
    pub(crate) fn pan(&mut self, dx: f32, dy: f32) {
        self.leave_chase();
        let turn = self.orbit_rotation();
        if let Mount::Orbit(target) = &mut self.mount {
            *target += turn * Vec3::new(-dx, dy, 0.0) * self.distance;
            *target = target.clamp(Vec3::new(-3.0, 0.0, -4.0), Vec3::new(3.0, 3.0, 4.0));
        }
    }

    /// Plateau tournant : depuis un siège, il ramène d'abord dehors.
    pub(crate) fn toggle_turntable(&mut self) {
        if !matches!(self.mount, Mount::Orbit(_)) {
            self.select(view::FRONT);
        }
        self.turntable = !self.turntable;
    }

    fn orbit_rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-self.pitch)
    }
}

/// Entre le réalisateur et le rendu : seul écrivain de [`CameraPose`] ici.
pub(crate) fn place_camera(
    time: Res<Time>,
    audio: Res<AudioFeatures>,
    animation: Res<CarAnimation>,
    driver: Res<DriverView>,
    mut rig: ResMut<Rig>,
    cars: Query<(&AbsolutePosition, &Transform, &CarRig), With<Car>>,
    mut pose: ResMut<CameraPose>,
) {
    let Ok((car, transform, parts)) = cars.single() else {
        return;
    };
    if rig.turntable {
        rig.yaw = (rig.yaw + TURNTABLE_RAD_S * time.delta_secs()) % std::f32::consts::TAU;
    }
    // L'inclinaison du vol n'est composée sur la voiture qu'en `CfSet::Present` : ici la racine ne porte que son lacet.
    let body = transform.rotation * animation.orientation();
    let turned = Quat::from_rotation_y(rig.yaw) * Quat::from_rotation_x(rig.pitch);
    let to_car = parts.frame.to_car;
    let next = match rig.mount {
        Mount::Chase => chase_pose(car.0, audio.0.pulse, audio.0.intensity),
        Mount::Orbit(target) => {
            let rotation = rig.orbit_rotation();
            let mut position = car.0 + (target + rotation * Vec3::Z * rig.distance).as_dvec3();
            position.y = position.y.max(FLOOR_M);
            CameraPose {
                position,
                rotation,
                ..CameraPose::default()
            }
        }
        Mount::Driver => {
            // Sans conducteur suivi (CyberCar), les yeux au repos de la dirty car.
            let (eye, tilt) = if driver.active {
                (driver.eye, driver.tilt)
            } else {
                (to_car.transform_point(EYE_MODEL), Quat::IDENTITY)
            };
            seated(car.0, body, eye, turned * tilt)
        }
        Mount::Seat { eye, look } => {
            let (eye, look) = (to_car.transform_point(eye), to_car.transform_point(look));
            let facing = Transform::IDENTITY.looking_to(look - eye, Vec3::Y).rotation;
            // Le lacet tourne autour de la verticale, le tangage autour de l'axe du regard.
            let rotation = Quat::from_rotation_y(rig.yaw) * facing * Quat::from_rotation_x(rig.pitch);
            seated(car.0, body, eye, rotation)
        }
    };
    *pose = if rig.mount == Mount::Chase {
        next
    } else {
        CameraPose {
            fov_deg: rig.fov_deg,
            ..next
        }
    };
}

/// Un œil posé dans la voiture, qui penche avec elle.
fn seated(car: DVec3, body: Quat, eye: Vec3, look: Quat) -> CameraPose {
    CameraPose {
        position: car + (body * eye).as_dvec3(),
        rotation: body * look,
        // Au volant, la pluie est sur la vitre, pas sur l'objectif.
        cabin: true,
        ..CameraPose::default()
    }
}

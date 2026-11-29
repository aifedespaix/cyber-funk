//! L'unique cape Verlet (P2 §4.2), portée par le pilote de moto le plus proche de la caméra si sa tenue en a une
//! (poncho du masque à gaz, manches du kimono). Une entité et un matériau posés à l'ouverture ; le changement de
//! porteur la rattache au corps du nouveau pilote et recommence la simulation drapée.
//!
//! Paliers de qualité : la cape aux niveaux 0 et 1, plus rien à partir de [`MAX_LEVEL`] (les rubans restent).

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::math::{Vec3, Vec4};
use bevy::prelude::*;
use cf_render::WorldLayer;

use super::cloth::{ClothMaterial, MODE_CAPE, cape_aabb, cape_mesh};
use super::signals::{OutfitDrive, OutfitInput};
use super::style::style;
use super::systems::OutfitRig;
use super::verlet::{Cape, CapeForces, MAX_POINTS};
use crate::rider::anim::MotoRig;

/// Un pilote plus loin que ça (m) n'est plus au premier plan.
pub const FOREGROUND_M: f32 = 35.0;
/// À partir de ce niveau de qualité, pas de cape.
pub const MAX_LEVEL: usize = 2;
/// Longueur de la cape, en part de la hauteur du pilote.
const LENGTH_PER_HEIGHT: f32 = 0.55;
/// Poussée des sous-basses et claque du kick (m/s²).
const F_BASS: f32 = 6.0;
const F_KICK: f32 = 10.0;

/// La cape et son entité.
#[derive(Resource, Debug)]
pub struct CapeState {
    entity: Entity,
    material: Handle<ClothMaterial>,
    meshes: Vec<((u8, u8), Handle<Mesh>)>,
    owner: Option<Entity>,
    /// Tenue du porteur quand la cape lui a été posée : une moto qui renaît garde son entité mais change de tenue.
    owner_style: Option<usize>,
    cape: Option<Cape>,
}

/// Pose l'entité de la cape (cachée) et les maillages des grilles des tenues.
pub(crate) fn setup_cape(commands: &mut Commands, meshes: &mut Assets<Mesh>, cloths: &mut Assets<ClothMaterial>) {
    let mut grids: Vec<((u8, u8), Handle<Mesh>)> = Vec::new();
    for s in &super::style::STYLES {
        if let Some(dims) = s.cloth.cape
            && !grids.iter().any(|(d, _)| *d == dims)
        {
            grids.push((dims, meshes.add(cape_mesh(usize::from(dims.0), usize::from(dims.1)))));
        }
    }
    let material = cloths.add(ClothMaterial::default());
    let entity = commands
        .spawn((
            Name::new("tenue : cape"),
            Transform::IDENTITY,
            Visibility::Hidden,
            WorldLayer,
            Mesh3d(Handle::default()),
            MeshMaterial3d(material.clone()),
            NoAutoAabb,
            Aabb::default(),
        ))
        .id();
    commands.insert_resource(CapeState {
        entity,
        material,
        meshes: grids,
        owner: None,
        owner_style: None,
        cape: None,
    });
}

pub(crate) type Rigs<'w, 's> = Query<'w, 's, (Entity, &'static mut OutfitRig, Option<&'static MotoRig>)>;
pub(crate) type Bodies<'w, 's> = Query<'w, 's, (&'static GlobalTransform, &'static InheritedVisibility)>;

/// Change de porteur si besoin, avance la simulation et écrit les points dans le matériau.
#[allow(clippy::too_many_arguments)] // Appelée par `update_outfits`, qui a déjà toutes ces ressources.
pub(crate) fn update_cape(
    commands: &mut Commands,
    state: &mut CapeState,
    candidate: Option<Entity>,
    rigs: &Rigs<'_, '_>,
    bodies: &Bodies<'_, '_>,
    drive: &OutfitDrive,
    input: &OutfitInput<'_>,
    cloths: &mut Assets<ClothMaterial>,
) {
    // Revue C8-C9 : le porteur seul ne suffit pas. Le parc recycle ses motos (même entité, nouvelle génération, nouvelle
    // tenue) : la cape gardait la grille et la longueur de l'ancienne tenue, (8, 8) sur un kimono à (6, 10).
    let style_of = |e: Entity| rigs.get(e).ok().map(|(_, rig, _)| rig.style);
    let candidate_style = candidate.and_then(style_of);
    if candidate != state.owner || candidate_style != state.owner_style {
        state.owner = candidate;
        state.owner_style = candidate_style;
        state.cape = None;
        let mut visibility = Visibility::Hidden;
        if let Some((_, rig, _)) = candidate.and_then(|e| rigs.get(e).ok())
            && let Some(dims) = style(rig.style).cloth.cape
            && let Some((_, mesh)) = state.meshes.iter().find(|(d, _)| *d == dims)
        {
            let f = &rig.frame;
            let back = Vec3::new(0.0, 0.0, -0.04);
            let length = LENGTH_PER_HEIGHT * f.height_m;
            let (left, right) = (f.shoulders.0 + back, f.shoulders.1 + back);
            state.cape = Some(Cape::new(
                usize::from(dims.0),
                usize::from(dims.1),
                (left, right),
                length,
                Vec3::NEG_Y,
                f.torso,
            ));
            let s = rig.body_scale.max(1e-3);
            commands.entity(state.entity).insert((
                ChildOf(rig.body),
                Transform::from_scale(Vec3::splat(1.0 / s)),
                Mesh3d(mesh.clone()),
                cape_aabb(0.5 * (left + right), length, 0.5 * left.distance(right)),
            ));
            visibility = Visibility::Inherited;
        }
        commands.entity(state.entity).insert(visibility);
    }
    let (Some(owner), Some(cape)) = (state.owner, state.cape.as_mut()) else {
        return;
    };
    let Ok((_, rig, _)) = rigs.get(owner) else {
        return;
    };
    let Ok((global, _)) = bodies.get(rig.body) else {
        return;
    };
    // Le repère corps : la rotation du nœud (l'échelle ne compte pas pour des directions).
    let to_body = global.compute_transform().rotation.inverse();
    let forces = CapeForces {
        gravity: to_body * Vec3::new(0.0, -9.81, 0.0),
        wind: to_body * -rig.motion.velocity,
        frame_accel: to_body * rig.motion.accel.clamp_length_max(30.0),
        outward: Vec3::NEG_Z,
        audio: F_BASS * drive.env[0] + F_KICK * drive.spring.max(0.0),
        noise_t: (input.now % 1000.0) as f32,
    };
    cape.advance(input.dt_s, &forces);
    let Some(mut material) = cloths.get_mut(&state.material) else {
        return;
    };
    let s = style(rig.style);
    let (columns, rows) = cape.size();
    let p = &mut material.params;
    for (slot, point) in p
        .points
        .iter_mut()
        .zip(cape.points().iter().chain(std::iter::repeat(&Vec3::ZERO)))
        .take(MAX_POINTS)
    {
        *slot = point.extend(1.0);
    }
    p.kappa = Vec4::new(0.0, 0.0, MODE_CAPE, columns as f32);
    p.accel = Vec4::new(0.0, 0.0, 0.0, rows as f32);
    p.base = Vec3::from(s.base).lerp(Vec3::from(s.accent), 0.3).extend(1.0);
    p.edge = (Vec3::from(s.accent) * 0.5).extend(0.12);
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::rider::outfit::frame::RiderFrame;
    use crate::rider::outfit::style::STYLES;

    #[derive(Resource)]
    struct Candidate(Entity);

    fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut cloths: ResMut<Assets<ClothMaterial>>) {
        setup_cape(&mut commands, &mut meshes, &mut cloths);
    }

    fn step(
        mut commands: Commands,
        candidate: Res<Candidate>,
        mut state: ResMut<CapeState>,
        rigs: Rigs,
        bodies: Bodies,
        mut cloths: ResMut<Assets<ClothMaterial>>,
    ) {
        let input = OutfitInput {
            dt_s: 1.0 / 60.0,
            ..OutfitInput::default()
        };
        update_cape(
            &mut commands,
            &mut state,
            Some(candidate.0),
            &rigs,
            &bodies,
            &OutfitDrive::default(),
            &input,
            &mut cloths,
        );
    }

    fn style_with(dims: (u8, u8)) -> usize {
        STYLES
            .iter()
            .position(|s| s.cloth.cape == Some(dims))
            .unwrap_or_else(|| unreachable!("aucune tenue à cape {dims:?}"))
    }

    /// Revue C8-C9 : une moto recyclée par le parc (même entité) qui passe du masque à gaz (8 × 8) au kimono (6 × 10)
    /// gardait la grille de l'ancienne tenue.
    #[test]
    fn une_moto_qui_change_de_tenue_change_de_cape() {
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<ClothMaterial>>();
        world.run_system_once(setup).expect("ouverture");
        let body = world
            .spawn((GlobalTransform::IDENTITY, InheritedVisibility::VISIBLE))
            .id();
        let frame = RiderFrame::measure(&[[0.0, 0.0, 0.0], [0.3, 1.6, 0.2], [-0.3, 0.8, -0.2]], 1.0)
            .expect("repère");
        let mut rig = OutfitRig::new(1, Handle::default(), (body, 1.0), frame, true);
        rig.style = style_with((8, 8));
        let rider = world.spawn(rig).id();
        world.insert_resource(Candidate(rider));
        world.run_system_once(step).expect("image 1");
        let size = |w: &World| w.resource::<CapeState>().cape.as_ref().map(Cape::size);
        assert_eq!(size(&world), Some((8, 8)));
        world.get_mut::<OutfitRig>(rider).expect("pilote").style = style_with((6, 10));
        world.run_system_once(step).expect("image 2");
        assert_eq!(size(&world), Some((6, 10)));
    }
}

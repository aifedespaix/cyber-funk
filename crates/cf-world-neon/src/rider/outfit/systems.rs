//! La couche Bevy des tenues, mince : poser les rubans d'un pilote une fois ([`dress_riders`]), puis à chaque image
//! ([`update_outfits`], après la propagation des transformations) écrire les uniformes de sa peinture et de ses tissus.
//!
//! Aucune entité n'est créée en régime établi : les rubans d'un pilote sont posés à sa naissance (le parc des motos à
//! l'ouverture, le conducteur avec sa voiture) ; une moto qui renaît change de tenue en changeant le maillage, la pose
//! et la visibilité de ses rubans. Les maillages des 10 tenues sont construits une fois ([`OutfitMeshes`]).

use std::f32::consts::TAU;

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::math::{Mat3, Mat4, Quat, Vec3, Vec4};
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use cf_render::{CameraPose, FloatingOrigin, QualityLevers, WorldLayer};

use super::cape::{self, CapeState};
use super::cloth::{ClothMaterial, MODE_RIBBON, ribbon_aabb, ribbon_mesh, ribbon_tag};
use super::frame::RiderFrame;
use super::seam::i_max;
use super::signals::OutfitSignals;
use super::style::{MAX_RIBBONS, STYLE_COUNT, Style, draw, style};
use super::wave::{amplitude, reach};
use crate::rider::tint::{OutfitParams, RiderPaintMaterial};
use crate::rng::lowbias32;

/// Un pilote habillé : sa peinture, son corps (`rider_mesh`), son repère et ses rubans.
#[derive(Component, Debug, Clone)]
pub struct OutfitRig {
    /// Graine du pilote (le tirage de sa tenue, avec la génération d'une moto).
    pub seed: u32,
    /// Tenue portée.
    pub style: usize,
    /// Le matériau de peinture du pilote.
    pub paint: Handle<RiderPaintMaterial>,
    /// Le nœud du corps.
    pub body: Entity,
    /// Échelle propre du nœud du corps (le repère corps est en mètres du modèle).
    pub body_scale: f32,
    /// Le repère du pilote.
    pub frame: RiderFrame,
    /// Rubans posés par [`dress_riders`].
    pub ribbons: [Option<Entity>; MAX_RIBBONS],
    /// Le matériau des rubans.
    pub cloth: Option<Handle<ClothMaterial>>,
    /// Génération de moto vue (une moto qui renaît change de tenue) ; `None` : le conducteur.
    generation: Option<u32>,
    /// La tenue est à reposer (naissance, changement).
    dirty: bool,
    /// Peut porter la cape (un motard : le conducteur est assis dans la caisse).
    pub wears_cape: bool,
    /// Mouvement du corps (repère rendu) : position, vitesse et accélération lissée.
    pub motion: Motion,
}

/// Le mouvement d'un corps, mesuré sur sa `GlobalTransform`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Motion {
    last: Option<Vec3>,
    /// Vitesse (m/s, repère rendu).
    pub velocity: Vec3,
    /// Accélération lissée (m/s²).
    pub accel: Vec3,
}

impl Motion {
    /// Avance d'une image ; un saut de plus de 20 m (recentrage d'origine, nouvelle moto) n'est pas un mouvement.
    pub fn step(&mut self, position: Vec3, dt_s: f32) {
        if dt_s <= 1e-4 {
            return;
        }
        if let Some(last) = self.last
            && last.distance(position) < 20.0
        {
            let v = (position - last) / dt_s;
            let a = ((v - self.velocity) / dt_s).clamp_length_max(60.0);
            self.accel += (a - self.accel) * (1.0 - (-dt_s / 0.1).exp());
            self.velocity = v;
        }
        self.last = Some(position);
    }
}

impl OutfitRig {
    /// Un pilote : `seed` tire sa tenue, `moto` dit s'il suit les générations d'un emplacement du trafic.
    #[must_use]
    pub fn new(
        seed: u32,
        paint: Handle<RiderPaintMaterial>,
        body: (Entity, f32),
        frame: RiderFrame,
        moto: bool,
    ) -> Self {
        Self {
            seed,
            style: draw(seed),
            paint,
            body: body.0,
            body_scale: body.1,
            frame,
            ribbons: [None; MAX_RIBBONS],
            cloth: None,
            generation: moto.then_some(u32::MAX),
            dirty: true,
            wears_cape: moto,
            motion: Motion::default(),
        }
    }
}

/// Les maillages des rubans des dix tenues, construits une fois.
#[derive(Resource, Debug, Clone, Default)]
pub struct OutfitMeshes {
    ribbons: Vec<[Option<Handle<Mesh>>; MAX_RIBBONS]>,
}

/// Réglages des tenues.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OutfitTuning {
    /// Graine du conducteur.
    pub driver_seed: u32,
    /// Impose une tenue à tous les pilotes (planche, captures).
    pub force_style: Option<usize>,
}

/// `Startup` : construit les maillages des rubans de toutes les tenues.
pub(crate) fn setup_outfits(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cloths: ResMut<Assets<ClothMaterial>>,
) {
    let ribbons = (0..STYLE_COUNT)
        .map(|s| {
            let mut slots: [Option<Handle<Mesh>>; MAX_RIBBONS] = Default::default();
            for (slot, r) in slots.iter_mut().zip(style(s).cloth.ribbons) {
                *slot = Some(meshes.add(ribbon_mesh(r.length_m, r.width_m)));
            }
            slots
        })
        .collect();
    commands.insert_resource(OutfitMeshes { ribbons });
    cape::setup_cape(&mut commands, &mut meshes, &mut cloths);
}

/// `Update` : pose les rubans des pilotes nouveaux (cachés jusqu'à leur tenue).
pub(crate) fn dress_riders(
    mut commands: Commands,
    mut rigs: Query<&mut OutfitRig, Added<OutfitRig>>,
    mut cloths: ResMut<Assets<ClothMaterial>>,
) {
    for mut rig in &mut rigs {
        let material = cloths.add(ClothMaterial::default());
        let body = rig.body;
        for slot in &mut rig.ribbons {
            let entity = commands
                .spawn((
                    Name::new("tenue : ruban"),
                    Transform::IDENTITY,
                    Visibility::Hidden,
                    WorldLayer,
                    Mesh3d(Handle::default()),
                    MeshMaterial3d(material.clone()),
                    MeshTag::new(0),
                    NoAutoAabb,
                    Aabb::default(),
                    ChildOf(body),
                ))
                .id();
            *slot = Some(entity);
        }
        rig.cloth = Some(material);
        rig.dirty = true;
    }
}

/// La pose d'un ruban sur le corps : repère du ruban (x en travers, −y le long, z normale) attaché à `anchor`, en
/// mètres du modèle sous un nœud d'échelle `scale`.
#[must_use]
pub fn ribbon_pose(frame: &RiderFrame, ribbon: &super::style::Ribbon, scale: f32) -> Transform {
    // Le long du ruban : vers l'arrière (−Z), penché vers le bas selon `droop`.
    let along = Vec3::new(0.0, -ribbon.droop, -(1.0 - ribbon.droop)).normalize_or(Vec3::NEG_Y);
    let y = -along;
    let x = Vec3::X;
    let z = x.cross(y).normalize_or(Vec3::Z);
    let rotation = Quat::from_mat3(&Mat3::from_cols(x, y.normalize(), z));
    let s = scale.max(1e-3);
    Transform {
        translation: frame.anchor(ribbon.anchor) / s,
        rotation,
        scale: Vec3::splat(1.0 / s),
    }
}

/// Les champs fixes d'une tenue dans la peinture.
fn static_params(style: &Style, frame: &RiderFrame, params: &mut OutfitParams) {
    let v = |c: [f32; 3], w: f32| Vec4::new(c[0], c[1], c[2], w);
    params.sternum = frame.sternum.extend(frame.seam_length_m);
    params.head = frame.head.extend(frame.height_m);
    params.seam = v(style.seam, 1.0);
    params.accent = v(style.accent, style.roughness);
    params.pattern = Vec4::new(style.pattern as u32 as f32, style.pitch_m, style.width_m, frame.waist.y);
    let g = style.gains;
    params.gains = Vec4::new(g.rest, g.kick, g.spectrum, g.chase);
    params.fibre = Vec4::new(g.loss, g.tip, style.chase_sigma_m, i_max(0));
    let e = style.extras;
    params.extras = Vec4::new(e.visor, e.sun_back, e.iridescence, e.rim);
    params.extras2 = Vec4::new(e.breath, e.meter, 0.0, 0.0);
}

/// Les champs de l'image.
fn frame_params(drive: &super::signals::OutfitDrive, body_from_world: Mat4, level: usize, params: &mut OutfitParams) {
    params.body_from_world = body_from_world;
    params.fibre.w = i_max(level);
    params.drive = Vec4::new(drive.chase.0, drive.kick_gain, drive.chase.1, drive.slow_energy);
    params.kick_ages = Vec4::from_array(drive.kick_ages);
    params.env = Vec4::new(drive.env[1], drive.env[2], drive.env[0], drive.bar_phase);
    params.fx = Vec4::new(drive.transient_gain, 0.0, 0.0, 0.0);
    for (k, chunk) in drive.spectrum.as_chunks::<4>().0.iter().enumerate() {
        params.spectrum[k] = Vec4::new(chunk[0], chunk[1], chunk[2], chunk[3]);
    }
}

type RibbonQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        &'static mut Visibility,
        &'static mut Aabb,
        &'static mut MeshTag,
        &'static mut Mesh3d,
    ),
    Without<OutfitRig>,
>;

/// Repose les rubans d'une tenue.
fn restyle_ribbons(rig: &OutfitRig, meshes: &OutfitMeshes, ribbons: &mut RibbonQuery<'_, '_>) {
    let s = style(rig.style);
    for (k, slot) in rig.ribbons.iter().enumerate() {
        let Some(entity) = *slot else { continue };
        let Ok((mut transform, mut visibility, mut aabb, mut tag, mut mesh3d)) = ribbons.get_mut(entity) else {
            continue;
        };
        match (
            s.cloth.ribbons.get(k),
            meshes.ribbons.get(rig.style).and_then(|m| m[k].clone()),
        ) {
            (Some(r), Some(mesh)) => {
                *transform = ribbon_pose(&rig.frame, r, rig.body_scale);
                *aabb = ribbon_aabb(r.length_m, r.width_m, reach(s.cloth.a0_m));
                *tag = MeshTag::new(ribbon_tag(r.length_m, r.phase));
                // Changer de maillage ne crée rien : la poignée est clonée, le maillage existe depuis l'ouverture.
                mesh3d.0 = mesh;
                *visibility = Visibility::Inherited;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
}

/// `PostUpdate`, après la propagation des transformations : tenues, coutures et tissus de l'image.
#[allow(clippy::too_many_arguments)] // Les paramètres d'un système Bevy : ressources et requêtes.
pub(crate) fn update_outfits(
    mut commands: Commands,
    time: Res<Time>,
    sources: super::input::Sources,
    quality: Option<Res<QualityLevers>>,
    camera: (Option<Res<CameraPose>>, Option<Res<FloatingOrigin>>),
    tuning: Res<OutfitTuning>,
    meshes: Res<OutfitMeshes>,
    mut state: ResMut<OutfitState>,
    mut cape_state: ResMut<CapeState>,
    mut rigs: cape::Rigs,
    bodies: cape::Bodies,
    mut ribbons: RibbonQuery,
    mut paints: ResMut<Assets<RiderPaintMaterial>>,
    mut cloths: ResMut<Assets<ClothMaterial>>,
    flash_budget: Option<Res<cf_runtime::FlashBudget>>,
) {
    let input = sources.read(&time);
    if let Some(flash) = flash_budget.as_deref() {
        state.signals.link(flash.gate());
    }
    let drive = *state.signals.update(&input);
    let level = quality.map_or(0, |q| q.level);
    let dt = input.dt_s;
    let cam = match camera {
        (Some(pose), Some(origin)) => Some(origin.to_render(pose.position)),
        _ => None,
    };
    let mut nearest: Option<(Entity, f32)> = None;
    for (entity, mut rig, moto) in &mut rigs {
        if let (Some(seen), Some(moto)) = (rig.generation, moto)
            && seen != moto.motion.generation
        {
            rig.generation = Some(moto.motion.generation);
            rig.style = draw(lowbias32(rig.seed ^ moto.motion.generation));
            rig.dirty = true;
            // Revue C8-C9 : la moto renaît ailleurs ; sa vitesse d'avant (et le saut, s'il fait moins de 20 m) ferait un
            // vent de plusieurs centaines de m/s sur la cape pendant une image.
            rig.motion = Motion::default();
        }
        if let Some(forced) = tuning.force_style
            && rig.style != forced % STYLE_COUNT
        {
            rig.style = forced % STYLE_COUNT;
            rig.dirty = true;
        }
        let s = style(rig.style);
        if rig.dirty && rig.cloth.is_some() {
            restyle_ribbons(&rig, &meshes, &mut ribbons);
            if let Some(mut paint) = paints.get_mut(&rig.paint) {
                paint
                    .extension
                    .set_color(LinearRgba::rgb(s.base[0], s.base[1], s.base[2]));
                paint.extension.params.params.y = 1.0;
                paint.extension.params.params.z = 1.0;
                static_params(s, &rig.frame, &mut paint.extension.outfit);
            }
            rig.dirty = false;
        }
        let Ok((global, visible)) = bodies.get(rig.body) else {
            continue;
        };
        let position = global.translation();
        rig.motion.step(position, dt);
        if !visible.get() {
            continue;
        }
        if rig.wears_cape
            && s.cloth.cape.is_some()
            && let Some(cam) = cam
        {
            let d = cam.distance(position);
            if nearest.is_none_or(|(_, best)| d < best) {
                nearest = Some((entity, d));
            }
        }
        let body_from_world = Mat4::from_scale(Vec3::splat(rig.body_scale)) * global.to_matrix().inverse();
        if let Some(mut paint) = paints.get_mut(&rig.paint) {
            frame_params(&drive, body_from_world, level, &mut paint.extension.outfit);
        }
        if let Some(handle) = rig.cloth.as_ref()
            && let Some(mut cloth) = cloths.get_mut(handle)
        {
            let p = &mut cloth.params;
            let a = amplitude(s.cloth.a0_m, drive.env[1], drive.spring);
            let phase = TAU * (f64::from(s.cloth.q) * drive.beat).fract() as f32;
            p.wave = Vec4::new(a, phase, s.cloth.a2, (input.now % 1000.0) as f32);
            p.kappa = Vec4::new(s.cloth.kappa.0, s.cloth.kappa.1, MODE_RIBBON, 0.0);
            p.accel = rig.motion.accel.extend(0.0);
            // Le tissu tire vers l'accent : un ruban noir sur une moto noire ne se lirait pas de loin.
            p.base = Vec3::from(s.base).lerp(Vec3::from(s.accent), 0.3).extend(1.0);
            // Le bord : l'accent, plus vif avec les sous-basses (enveloppe lissée) pour le voile du spectre.
            let edge = 0.5 + s.extras.rim * 0.6 * drive.env[0];
            p.edge = (Vec3::from(s.accent) * edge).extend(0.2);
        }
    }
    let candidate = nearest
        .filter(|&(_, d)| d < cape::FOREGROUND_M && level < cape::MAX_LEVEL)
        .map(|(e, _)| e);
    cape::update_cape(
        &mut commands,
        &mut cape_state,
        candidate,
        &rigs,
        &bodies,
        &drive,
        &input,
        &mut cloths,
    );
}

/// L'état commun des tenues : les signaux bornés.
#[derive(Resource, Debug, Clone, Default)]
pub struct OutfitState {
    /// Limiteurs et pentes.
    pub signals: OutfitSignals,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rider::outfit::style::STYLES;

    fn frame() -> RiderFrame {
        RiderFrame::measure(&[[0.0, 0.0, 0.0], [0.3, 1.6, 0.2], [-0.3, 0.8, -0.2]], 1.0)
            .unwrap_or_else(|| unreachable!())
    }

    /// Un ruban part de son attache et file vers l'arrière ou le bas, jamais vers l'avant du pilote.
    #[test]
    fn les_rubans_trainent_derriere_le_pilote() {
        let f = frame();
        for s in &STYLES {
            for r in s.cloth.ribbons {
                let pose = ribbon_pose(&f, r, 0.5);
                let tip = pose.transform_point(Vec3::new(0.0, -r.length_m, 0.0));
                let root = pose.transform_point(Vec3::ZERO);
                assert!(
                    tip.z <= root.z + 1e-4 && tip.y <= root.y + 1e-4,
                    "{} : {root} → {tip}",
                    s.name
                );
                // Sous un nœud d'échelle 0,5, le ruban garde sa longueur en mètres du modèle (×0,5 dans le repère du nœud).
                assert!((root.distance(tip) * 0.5 - r.length_m).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn un_recentrage_d_origine_n_est_pas_une_acceleration() {
        let mut m = Motion::default();
        for i in 0..10 {
            m.step(Vec3::new(0.0, 0.0, -0.5 * i as f32), 1.0 / 60.0);
        }
        let before = m.accel;
        m.step(Vec3::new(0.0, 0.0, 400.0), 1.0 / 60.0);
        assert!((m.accel - before).length() < 1e-4, "{:?}", m.accel);
    }
}

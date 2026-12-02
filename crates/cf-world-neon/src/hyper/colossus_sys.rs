//! Le colosse dans Bevy : pose les quinze capsules autour de la caméra et écrit son uniforme (logique :
//! [`super::colossus`]). Aucune entité créée en show : elles existent depuis l'ouverture (`setup`), cachées.

use bevy::math::Vec4;
use bevy::prelude::*;
use cf_render::{CameraPose, FloatingOrigin};
use cf_runtime::CurrentShowFx;
use cf_runtime::{audio::BeatClock, audio::FilteredSignals, audio::Stage, audio::VisualDensity};
use cf_show::stage::FxFamily;

use super::colossus::{BONES, ColossusDriver, DISTANCE_M, IDEA_COLOSSUS, SIDE, pose};
use super::systems::HyperState;

/// Les quinze capsules du colosse.
#[derive(Resource, Debug, Clone, Copy)]
pub struct ColossusRig {
    /// Une entité par os, dans l'ordre de [`pose`].
    pub bones: [Entity; BONES],
}

/// Le squelette, le budget et le forçage (regroupés : seize paramètres au plus).
type ColossusParams<'w> = (
    Option<Res<'w, ColossusRig>>,
    Option<ResMut<'w, Stage>>,
    Option<Res<'w, cf_runtime::audio::RuptureOverride>>,
);

/// Familles d'effets du colosse (DA §4.2) : de la lumière, qui éclaire la brume.
const FAMILIES: [FxFamily; 2] = [FxFamily::Emissive, FxFamily::Fog];

/// `CfSet::Simulate`, avant `update_hyper` : avance le meneur, pose les capsules, prépare l'uniforme.
#[allow(clippy::too_many_arguments)] // Les paramètres d'un système Bevy : ressources et requêtes.
pub fn update_colossus(
    density: Option<Res<VisualDensity>>,
    signals: Option<Res<FilteredSignals>>,
    show: Option<Res<CurrentShowFx>>,
    pose_res: Option<Res<CameraPose>>,
    origin: Option<Res<FloatingOrigin>>,
    (rig, mut stage, forced): ColossusParams,
    (mut driver, mut clock): (Local<ColossusDriver>, Local<BeatClock>),
    mut state: ResMut<HyperState>,
    mut bones: Query<(&mut Transform, &mut Visibility)>,
) {
    let (Some(rig), Some(camera), Some(origin)) = (rig, pose_res, origin) else {
        return;
    };
    // L'horloge continue (revue C8-C9) : lire la grille ou les kicks selon le seuil de confiance faisait sauter le temps
    // de dizaines de temps (le squelette changeait de pose d'une image, l'épisode restait coincé).
    let beat = match signals.as_deref() {
        Some(s) => clock.step_signals(s),
        None => clock.beat(),
    };
    let delta = density.map_or(0.5, |d| d.0.delta);
    let allowed = show.as_deref().is_none_or(|s| !s.0.breathing);
    // Le bail de l'idée est renouvelé à chaque image de présence ; un temps nominal suffit.
    let mut frame = driver.update(beat, delta, allowed, 0.5, &mut |seconds| {
        stage
            .as_deref_mut()
            .is_none_or(|s| s.try_idea(IDEA_COLOSSUS, &FAMILIES, seconds))
    });
    if let Some(glow) = forced.and_then(|f| f.colossus) {
        frame.shown = true;
        frame.slices = 1.0;
        frame.glow = glow.clamp(0.0, 1.0);
    }
    if let Some(stage) = stage.as_deref_mut() {
        if frame.shown {
            let _ = stage.try_idea(IDEA_COLOSSUS, &FAMILIES, 1.0);
        }
        if frame.ended {
            let now = stage.now;
            stage.budget.end_idea(IDEA_COLOSSUS, &FAMILIES, now);
        }
    }
    // Au fond, sur un côté de la route (−z), les pieds au sol du repère rendu.
    let cam = (camera.position - origin.origin()).as_vec3();
    let ground = (-origin.origin().y) as f32;
    let base = Vec3::new(cam.x + frame.side * SIDE * DISTANCE_M, ground, cam.z - DISTANCE_M);
    // De profil, il marche vers la route.
    let facing = Quat::from_rotation_y(if frame.side > 0.0 { std::f32::consts::PI } else { 0.0 });
    let skeleton = pose(driver.clock() / 2.0);
    for (entity, bone) in rig.bones.iter().zip(skeleton) {
        let Ok((mut transform, mut visibility)) = bones.get_mut(*entity) else {
            continue;
        };
        let want = if frame.shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(want);
        if frame.shown {
            *transform = Transform {
                translation: base + facing * bone.center,
                rotation: facing * bone.rotation,
                scale: bone.scale(),
            };
        }
    }
    state.colossus = Vec4::new(frame.slices, frame.glow, ground, 0.0);
}

//! Calibration du contenu sous le verrou final (développement) : cache un élément du monde pour mesurer sa part dans
//! les flashs mesurés, par élimination (`CF_MUTE=facades,beams,signs`, voir `cf_runtime::audio::CalibrationMute`). Sans
//! interrupteur, le système ne touche rien.

use bevy::camera::visibility::VisibilitySystems;
use bevy::prelude::*;
use cf_runtime::audio::CalibrationMute;

use crate::beams::BeamPart;
use crate::facade::FacadeMaterial;
use crate::signs::rig::SignUnitIndex;

/// Branche le masquage de calibration.
pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, hide_muted.before(VisibilitySystems::VisibilityPropagate));
}

/// Cache, à chaque image (les pools les réaffichent), les éléments coupés par la calibration.
#[allow(clippy::type_complexity, reason = "un filtre par élément du monde")]
fn hide_muted(
    mute: Option<Res<CalibrationMute>>,
    mut facades: Query<
        &mut Visibility,
        (
            With<MeshMaterial3d<FacadeMaterial>>,
            Without<BeamPart>,
            Without<SignUnitIndex>,
        ),
    >,
    mut beams: Query<&mut Visibility, (With<BeamPart>, Without<SignUnitIndex>)>,
    mut signs: Query<&mut Visibility, With<SignUnitIndex>>,
) {
    let Some(mute) = mute else { return };
    if mute.facades {
        facades.iter_mut().for_each(|mut v| *v = Visibility::Hidden);
    }
    if mute.beams {
        beams.iter_mut().for_each(|mut v| *v = Visibility::Hidden);
    }
    if mute.signs {
        signs.iter_mut().for_each(|mut v| *v = Visibility::Hidden);
    }
}

//! Recopie vers les couches ce que la régie demande : opacités du look, fondu de couche de l'opérateur et BLACKOUT.

use bevy::prelude::*;
use cf_runtime::CurrentShow;

use super::LayerOpacity;

/// `CfSet::Present`, avant l'application aux caméras : `ShowState::layers` (look × fondu de couche) atténué par le
/// fondu au noir. À fond, plus aucune couche n'est dessinée.
///
/// Le Master n'entre pas ici : la régie l'applique aux effets et laisse un monde calme qui roule encore. Le fondu au noir
/// est déjà lissé par la régie (`BLACKOUT_FADE`). Sans spectacle (démos, tests), [`LayerOpacity`] reste réglable à la
/// main.
pub(super) fn follow_show(show: Option<Res<CurrentShow>>, mut opacity: ResMut<LayerOpacity>) {
    let Some(show) = show else { return };
    let state = &show.0;
    // Une valeur non numérique éteint : pour un bouton de sécurité, le noir est le côté sûr (`sanitize`).
    let light = 1.0 - state.blackout;
    let mut mix = state.layers;
    mix.background *= light;
    mix.world *= light;
    mix.foreground *= light;
    mix.overlay *= light;
    opacity.set_if_neq(LayerOpacity::from_mix(mix));
}

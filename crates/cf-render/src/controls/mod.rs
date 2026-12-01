//! Le pont des contrôles (J3-06) : clavier de Bevy, threads MIDI, arbitrage du tempo, profils des créneaux.
//!
//! [`ControlsPlugin`] ne connaît que les `Action` de `cf-control`. Il tient, en `CfSet::Input` :
//! 1. le clavier des deux fenêtres (sauf quand egui écrit du texte, voir [`TextInputFocus`]) ;
//! 2. le flux MIDI (notes, CC, horloge), traduit par le `Mapper` ;
//! 3. l'arbitre de tempo, qui complète `Res<AudioFeatures>` (source, BPM, phase, mesure, phrase) ;
//!
//! et publie les actions en messages [`ControlAction`], que le chef du spectacle ([`ShowPlugin`](crate::ShowPlugin))
//! lit en `CfSet::Show`. Au chargement d'un créneau (`ShowEvent::SlotLoaded`), la pile de profils est rechargée.
//!
//! Ordre dans l'image : `AudioPump` (J1-06) ─▶ clavier ─▶ MIDI ─▶ tempo, tous dans `CfSet::Input`.

mod bridge;
mod keyboard;
mod library;
mod profiles;
mod status;
mod user;

use std::time::Instant;

use bevy::prelude::*;
use cf_control::{Action, DjIndex, FakeMidi, MidiConfig, MidiInput, Switch, TimedAction};

pub use bridge::{ControlBridge, submit_action};
pub use keyboard::{key_code, key_event, logical_char, modifiers};
pub use library::{ControllerLibrary, LibraryError};
pub(crate) use profiles::apply_slot_profiles;
pub use status::{ControlsStatus, LastInput, MidiEnabled};
pub use user::{LearnCommand, USER_PROFILE_NAME};

use crate::CfSet;
use crate::audio::{AudioCommand, AudioPump};

/// Une action produite par un contrôle (clavier, MIDI, OSC, interface), avec l'instant de l'entrée. Lue par le chef du
/// spectacle en `CfSet::Show`.
#[derive(Message, Debug, Clone, PartialEq, Deref)]
pub struct ControlAction(pub TimedAction);

impl ControlAction {
    /// Les deux actions qui mènent au DJ de ce rang par la passation prévue : arme le créneau, puis demande le suivant.
    /// `None` si le rang ne tient pas dans un indice de DJ.
    #[must_use]
    pub fn go_to_dj(time_s: f64, slot: usize) -> Option<[Self; 2]> {
        let index = DjIndex(u16::try_from(slot).ok()?);
        let at = |action| Self(TimedAction { time_s, action });
        Some([at(Action::ArmDj(index)), at(Action::NextDj)])
    }
}

#[cfg(test)]
mod go_to_dj_tests {
    use super::*;

    #[test]
    fn go_to_dj_arms_the_slot_then_asks_for_the_next_one() {
        let [arm, next] = ControlAction::go_to_dj(1.5, 2).expect("rang valable");
        assert_eq!(arm.0.action, Action::ArmDj(DjIndex(2)));
        assert_eq!(next.0.action, Action::NextDj);
        assert!((arm.0.time_s - 1.5).abs() < f64::EPSILON && (next.0.time_s - 1.5).abs() < f64::EPSILON);
    }

    #[test]
    fn go_to_dj_refuses_a_slot_that_does_not_fit_a_dj_index() {
        assert!(ControlAction::go_to_dj(0.0, usize::MAX).is_none());
    }
}

/// Vrai quand un champ texte d'egui a le focus : le clavier ne déclenche alors aucune action. Écrit par la fenêtre
/// opérateur (`cf-operator`), lu par le pont clavier.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextInputFocus(pub bool);

/// D'où vient le MIDI.
#[derive(Debug, Clone, Default)]
pub enum MidiChoice {
    /// Les ports de la machine (`midir`). Une machine sans MIDI lance quand même le show.
    #[default]
    System,
    /// Pas de MIDI (tests, `--no-midi`).
    Off,
    /// Un hôte factice, pour les tests sans matériel.
    Fake(FakeMidi),
}

/// Réglages des contrôles.
#[derive(Debug, Clone, Default)]
pub struct ControlsConfig {
    /// Source du MIDI.
    pub midi: MidiChoice,
    /// Profils de contrôle livrés (`assets/controllers`), pour ceux que l'événement et les créneaux désignent.
    pub library: ControllerLibrary,
    /// Fichier du profil de l'opérateur (MIDI learn), relu au démarrage et réécrit à chaque changement. `None` : le
    /// profil vit en mémoire seulement.
    pub user_profile_path: Option<std::path::PathBuf>,
}

/// Branche les contrôles. À ajouter après `CorePlugin` et `CfAudioPlugin` (qui déclarent `CfSet::Input` et
/// `AudioPump`), avant ou après `ShowPlugin` indifféremment.
#[derive(Debug, Default)]
pub struct ControlsPlugin {
    /// Réglages.
    pub config: ControlsConfig,
}

impl ControlsPlugin {
    /// Plugin avec ces réglages.
    #[must_use]
    pub fn new(config: ControlsConfig) -> Self {
        Self { config }
    }
}

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ControlAction>()
            .add_message::<AudioCommand>()
            .add_message::<LearnCommand>()
            .init_resource::<TextInputFocus>()
            .init_resource::<ControlsStatus>()
            .init_resource::<MidiEnabled>();
        // Même origine pour le MIDI et le reste : tous les `time_s` (MIDI, tap, arbitre) sont sur une seule horloge.
        let epoch = Instant::now();
        let midi_config = MidiConfig {
            epoch,
            ..MidiConfig::default()
        };
        app.world_mut().resource_mut::<ControlsStatus>().midi_requested = !matches!(self.config.midi, MidiChoice::Off);
        let started = match &self.config.midi {
            MidiChoice::Off => Ok(None),
            MidiChoice::System => MidiInput::open(midi_config).map(Some),
            MidiChoice::Fake(fake) => MidiInput::start(fake.backend(), midi_config).map(Some),
        };
        let midi = match started {
            Ok(input) => input,
            Err(error) => {
                tracing::error!(%error, "contrôles : MIDI désactivé");
                app.world_mut()
                    .resource_mut::<ControlsStatus>()
                    .notes
                    .push(error.to_string());
                None
            }
        };
        let (user, user_note) = user::UserControls::load(self.config.user_profile_path.as_deref());
        {
            let mut status = app.world_mut().resource_mut::<ControlsStatus>();
            status.notes.extend(user_note);
            status.user_profile = user.profile.clone();
            status.library_ids = self.config.library.ids();
        }
        match ControlBridge::new(midi, self.config.library.clone(), user, epoch) {
            Ok(bridge) => {
                app.insert_resource(bridge);
            }
            Err(error) => {
                // Le clavier par défaut est livré avec le code : il ne peut pas être invalide.
                tracing::error!(%error, "contrôles : clavier par défaut refusé, pont désactivé");
                return;
            }
        }
        #[cfg(feature = "osc")]
        app.add_systems(
            Update,
            bridge::read_osc
                .after(bridge::read_midi)
                .before(user::rebuild)
                .in_set(CfSet::Input),
        );
        app.add_systems(
            Update,
            (
                keyboard::read_keyboard,
                user::handle_commands,
                bridge::read_midi,
                user::rebuild,
                bridge::update_tempo,
                forward_playback,
            )
                .chain()
                .after(AudioPump)
                .in_set(CfSet::Input),
        );
    }
}

/// `Action::Playback` (famille App) pilote le lecteur de démo, comme le bouton du panneau audio.
fn forward_playback(mut actions: MessageReader<ControlAction>, mut commands: MessageWriter<AudioCommand>) {
    for action in actions.read() {
        if let Action::Playback(switch) = &action.0.action {
            commands.write(match switch {
                Switch::On => AudioCommand::DemoPlay,
                Switch::Off => AudioCommand::DemoPause,
                Switch::Toggle => AudioCommand::DemoToggle,
            });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

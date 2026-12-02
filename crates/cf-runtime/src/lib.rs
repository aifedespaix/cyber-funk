//! Le runtime de cyber-funk, branché sur Bevy mais sans rendu : ordre de l'image ([`CfSet`]), horloge de simulation,
//! pont audio et signaux filtrés, contrôles, chef du spectacle (séquence, sauvegarde continue, enregistrement des
//! entrées, rejeu), journal de session, voyant de santé et budget de flashs unique de l'écran.
//!
//! Tout ce qui est ici tourne sous `MinimalPlugins` : les tests, le rejeu logique et l'application complète partagent
//! le même code. Le rendu (`cf-render`) dépend de ce crate, jamais l'inverse ; ce qu'il doit renvoyer au runtime passe
//! par [`feedback`] (cadence des images, état du verrou final).
//!
//! ```text
//! cf-audio ─▶ cf-analysis ─┐
//! cf-control ──────────────┼─▶ cf-show ─▶ cf-runtime ─▶ cf-render ─▶ …
//! cf-debuglog ─────────────┘
//! ```

pub mod audio;
pub mod controls;
mod debuglog;
pub mod feedback;
mod flash_budget;
pub mod health;
pub mod run;
mod schedule;
pub mod show;
mod sim;
pub mod state;

pub use audio::{
    AudioCommand, AudioConfig, AudioFeatures, AudioSequenceGain, AudioSource, AudioStatus, CfAudioPlugin,
    InputBackendChoice, Kick, OutputChoice, SectionChanged, VisualLatency, WorldAudio, WorldEnergy,
};
pub use controls::{
    ControlAction, ControlBridge, ControllerLibrary, ControlsConfig, ControlsPlugin, ControlsStatus, LastInput,
    LearnCommand, LibraryError, MidiChoice, MidiEnabled, TextInputFocus, submit_action,
};
pub use debuglog::{DebugLog, DebugLogPlugin};
pub use feedback::{FrameFeedback, LockFeedback, MeasuredStatus};
pub use flash_budget::{FlashBudget, FlashServe, denied_data};
pub use run::{
    FRAMING_STYLES, Framing, HandoverFeed, HandoverView, Phase, RunHandover, RunOrder, RunPhase, RunPlugin,
    RunSequenced, SceneIdle, Staging, StagingFeed, StagingView, scene_settled, show_retouchable,
};
pub use schedule::{CfSet, CorePlugin};
pub use show::{
    AutosavePlugin, CurrentShow, CurrentShowFx, ResumeDecline, ResumeOffer, ResumeRequest, SheetCue, SheetSlot,
    ShowAdsPolicy, ShowControls, ShowEventMessage, ShowFxInput, ShowPlugin, ShowReload, ShowRuntime, ShowSheet,
    StartSlot,
};
pub use sim::{SimClock, SimControl, SimReset, sim_running};
pub use state::{AppState, show_may_run};

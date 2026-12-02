//! Le runtime de cyber-funk, branché sur Bevy mais sans rendu : ordre de l'image ([`CfSet`]), horloge de simulation,
//! pont audio et signaux filtrés, contrôles, chef du spectacle (séquence, sauvegarde continue, enregistrement des
//! entrées, rejeu), journal de session, voyant de santé, budget de flashs unique de l'écran, et l'état partagé du
//! monde qui ne touche ni la scène ni le GPU (registre et journal des événements, catalogue, timeline, quartiers,
//! conduite manuelle, météo, réglages de la ville, choix de la voiture, bac à sable, écrans, autocontrôle des
//! ordonnancements).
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

mod active_events;
mod affinity;
pub mod audio;
mod automation;
mod car_selection;
pub mod controls;
mod debuglog;
pub mod district;
mod event_journal;
mod events_catalog;
pub mod feedback;
mod flash_budget;
mod graffiti_tuning;
pub mod health;
mod manual_drive;
pub mod run;
mod sandbox;
mod schedule;
pub mod screens;
pub mod selfcheck;
pub mod show;
mod sign_debug;
mod sim;
pub mod state;
mod timeline;
mod tuning;
mod weather_control;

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

// État partagé du monde (étape 9) : écrit par le monde, le binaire ou l'opérateur, lu de l'autre côté, sans scène ni GPU.
pub use active_events::{
    ActiveEvent, ActiveEvents, ActiveEventsPlugin, ActiveId, EventCategory, EventOrigin, expire_active_events,
};
pub use affinity::DistrictAffinity;
pub use automation::WorldAutomation;
pub use car_selection::{CarOption, CarSelection};
pub use district::{DISTRICT_HISTORY, DistrictOrder, DistrictPhase, DistrictState};
pub use event_journal::{
    ARMED_MAX, ArmedTriggers, EventJournal, EventJournalPlugin, JournalEntry, JournalState, RefusalReason,
    UNCLAIMED_AFTER_S,
};
pub use events_catalog::{WorldEvent, WorldEventAppExt, WorldEventCatalog};
pub use graffiti_tuning::{GraffitiTuning, GraffitiWords, MAX_GRAFFITI_DENSITY};
pub use manual_drive::{FlightStatus, LANE_STEP, MAX_ORDERS, ManualDrive, ManualOrder};
pub use sandbox::{DebugSandbox, SPEED_PRESETS};
pub use screens::{ScreenInfo, ScreenList, ScreenOrder, describe_screens};
pub use selfcheck::{ScheduleReport, check_schedules};
pub use sign_debug::{SignAdInfo, SignCatalog, SignFormatInfo, SignGroup, SignOrder};
pub use timeline::{
    DebugTimeline, MAX_REQUESTS, MAX_SHOTS, MAX_SPANS, ShotSpan, TimelinePlugin, TimelineReplay, TimelineSet,
    TimelineSpan,
};
pub use tuning::{CAR_FOLLOW_KEY, FacadeTuning, WINDOW_LIFE_KEY, store_tuning, tuning_from_entries};
pub use weather_control::{RainMode, WeatherControl};

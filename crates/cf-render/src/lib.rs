//! Le rendu de cyber-funk : couches, post-process (dont le verrou final mesuré), streaming du monde, culling, qualité
//! adaptative, palettes, préchauffe, titres, et les ressources partagées du monde (événements, quartiers, réglages).
//!
//! L'ordre de l'image (`CfSet`), le chef du spectacle, l'audio et les signaux filtrés, le journal, la santé et le budget
//! de flashs vivent dans `cf-runtime`, dont ce crate dépend. Ce que le rendu renvoie au runtime passe par
//! `cf_runtime::feedback` (cadence des images, état du verrou final).

// Les tests lisent des maillages neufs, jamais extraits vers le monde de rendu (voir clippy.toml).
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod active_events;
mod affinity;
mod automation;
mod car_selection;
pub mod culling;
pub mod diagnostics;
pub mod district;
mod event_journal;
mod events_catalog;
mod graffiti_tuning;
pub mod layers;
mod manual_drive;
pub mod origin;
pub mod palette;
pub mod postfx;
pub mod quality;
mod sandbox;
pub mod screens;
pub mod selfcheck;
pub mod settings;
mod sign_debug;
pub mod streaming;
mod timeline;
pub mod titles;
mod tuning;
pub mod warmup;
mod weather_control;
pub mod world;

pub use active_events::{
    ActiveEvent, ActiveEvents, ActiveEventsPlugin, ActiveId, EventCategory, EventOrigin, expire_active_events,
};
pub use affinity::DistrictAffinity;
pub use automation::WorldAutomation;
pub use car_selection::{CarOption, CarSelection};
pub use culling::{
    Cadence, CullingPlugin, CullingSet, CullingSettings, CullingView, FOG_FULL_M, LodBands, LodClock, SimulationLod,
    aabb_encloses_mesh, displaced_bounds, follow_camera_bounds, lod_ranges, mesh_aabb, padded, until_fog,
};
pub use diagnostics::{
    DiagnosticsPlugin, DiagnosticsSnapshot, ExportError, MeasurementSession, PassTiming, RenderScale, SessionRow,
};
pub use district::{DISTRICT_HISTORY, DistrictOrder, DistrictPhase, DistrictState};
pub use event_journal::{
    ARMED_MAX, ArmedTriggers, EventJournal, EventJournalPlugin, JournalEntry, JournalState, RefusalReason,
    UNCLAIMED_AFTER_S,
};
pub use events_catalog::{WorldEvent, WorldEventAppExt, WorldEventCatalog};
pub use graffiti_tuning::{GraffitiTuning, GraffitiWords, MAX_GRAFFITI_DENSITY};
pub use layers::{
    BackgroundLayer, COMPOSITOR_ORDER, CameraPose, Compositor, ForegroundLayer, Layer, LayerCamera, LayerOpacity,
    LayerTargets, LayerWarmup, LayersPlugin, OFF_BELOW, OVERLAY_COMPOSITOR_ORDER, OverlayCompositor, OverlayLayer,
    WorldLayer,
};
pub use manual_drive::{FlightStatus, LANE_STEP, MAX_ORDERS, ManualDrive, ManualOrder};
pub use origin::{AbsolutePosition, FloatingOrigin, ORIGIN_STEP, OriginPlugin, OriginTracker, StreamFocus};
pub use palette::{
    DistrictGrade, DistrictGradeState, GradeLibrary, PaletteChanged, PaletteDriver, PaletteError, PalettePlugin,
    PaletteRequest, PaletteTiming, PaletteWave, SceneColor, SceneMood, ScenePalette, ThemeLibrary,
};
pub use postfx::{LensWeather, PostFxPlugin, PostFxSettings, PostFxState, ShotCuts};
pub use quality::{
    BLOOM_FADE_S, MAX_LEVEL, PIXEL_SCALE, Quality, QualityChanged, QualityIdle, QualityLevers, QualityMode,
    QualityPlugin, levers_for,
};
pub use sandbox::{DebugSandbox, SPEED_PRESETS};
pub use screens::{ScreenInfo, ScreenList, ScreenOrder, describe_screens};
pub use selfcheck::{ScheduleReport, check_schedules};
pub use settings::{Settings, SettingsPlugin};
pub use sign_debug::{SignAdInfo, SignCatalog, SignFormatInfo, SignGroup, SignOrder};
pub use streaming::{ChunkInfo, ChunkPlan, ChunkStream, EntityPool, PieceRegistry, StreamLayout, StreamStats};
pub use timeline::{
    DebugTimeline, MAX_REQUESTS, MAX_SHOTS, MAX_SPANS, ShotSpan, TimelinePlugin, TimelineReplay, TimelineSpan,
};
pub use titles::{ActiveTitle, TitleCard, TitleKind, TitleSettings, TitlesPlugin};
pub use tuning::{CAR_FOLLOW_KEY, FacadeTuning, WINDOW_LIFE_KEY, store_tuning, tuning_from_entries};
pub use warmup::{LatePipelines, LoadTracker, WarmupAppExt, WarmupPlugin, WarmupProgress, WarmupRegistry};
pub use weather_control::{RainMode, WeatherControl};
pub use world::{
    BoxWorld, CurrentGates, Replan, Subject, SubjectKind, Subjects, World, WorldCorePlugin, WorldError, WorldPlugin,
    WorldSet,
};

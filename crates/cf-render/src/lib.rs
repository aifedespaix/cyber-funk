//! Le rendu de cyber-funk : couches, post-process (dont le verrou final mesuré), streaming du monde, culling, qualité
//! adaptative, palettes, préchauffe, titres, diagnostics : tout ce qui touche la scène ou le GPU.
//!
//! L'ordre de l'image (`CfSet`), le chef du spectacle, l'audio et les signaux filtrés, le journal, la santé, le budget
//! de flashs et l'état partagé du monde (événements, quartiers, réglages, ordres de l'opérateur) vivent dans
//! `cf-runtime`, dont ce crate dépend. Ce que le rendu renvoie au runtime passe par
//! `cf_runtime::feedback` (cadence des images, état du verrou final).

// Les tests lisent des maillages neufs, jamais extraits vers le monde de rendu (voir clippy.toml).
#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub mod culling;
pub mod diagnostics;
pub mod layers;
pub mod origin;
pub mod palette;
pub mod postfx;
pub mod quality;
pub mod settings;
pub mod streaming;
pub mod titles;
pub mod warmup;
pub mod world;

pub use culling::{
    Cadence, CullingPlugin, CullingSet, CullingSettings, CullingView, FOG_FULL_M, LodBands, LodClock, SimulationLod,
    aabb_encloses_mesh, displaced_bounds, follow_camera_bounds, lod_ranges, mesh_aabb, padded, until_fog,
};
pub use diagnostics::{
    DiagnosticsPlugin, DiagnosticsSnapshot, ExportError, MeasurementSession, PassTiming, RenderScale, SessionRow,
};
pub use layers::{
    BackgroundLayer, COMPOSITOR_ORDER, CameraPose, Compositor, ForegroundLayer, Layer, LayerCamera, LayerOpacity,
    LayerTargets, LayerWarmup, LayersPlugin, OFF_BELOW, OVERLAY_COMPOSITOR_ORDER, OverlayCompositor, OverlayLayer,
    WorldLayer,
};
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
pub use settings::{Settings, SettingsPlugin};
pub use streaming::{ChunkInfo, ChunkPlan, ChunkStream, EntityPool, PieceRegistry, StreamLayout, StreamStats};
pub use titles::{ActiveTitle, TitleCard, TitleKind, TitleSettings, TitlesPlugin};
pub use warmup::{LatePipelines, LoadTracker, WarmupAppExt, WarmupPlugin, WarmupProgress, WarmupRegistry};
pub use world::{
    BoxWorld, CurrentGates, Replan, Subject, SubjectKind, Subjects, World, WorldCorePlugin, WorldError, WorldPlugin,
    WorldSet,
};

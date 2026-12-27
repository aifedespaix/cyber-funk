//! Le verrou final dans le rendu de Bevy : passe de plafonnement, réduction de l'image et lecture asynchrone.
//!
//! Dernières passes du post-process du compositeur, après le grain (donc après le tonemapping : on mesure et on borne
//! la luminance **affichée**, en composantes linéaires 0..1, ce que WCAG définit ; avant le tonemapping, le HDR ne dit
//! rien de ce que voit le public, un bloom qui s'emballe y est écrasé ou non selon l'opérateur) :
//!
//! 1. `cf_flash_measure_in` (compute, 16 × 9 groupes de 16 × 16 fils) : réduit l'image d'**entrée** à la grille
//!    (`flash_measure.wgsl`) ; ces moyennes servent à la passe suivante, dans la même image (aucun retard).
//! 2. `cf_flash_ceiling` (fragment) : sortie = image, assombrie ou éclaircie juste assez pour borner la variation de la
//!    moyenne de chaque case (`ceiling.wgsl`). Aucune image passée n'est rejouée.
//! 3. `cf_flash_measure` : réduit la **sortie** à la grille ; recopiée pour l'image suivante (moyennes « précédentes »)
//!    et lue par le processeur.
//! 4. Copie de la grille dans un tampon de lecture libre, lu sans attente aux images suivantes
//!    ([`super::ceiling_readback`]). Si tous sont en vol, l'image n'est pas mesurée (le retard grandit, le plafond
//!    resserre son seuil, puis passe en mesure aveugle au-delà de 0,2 s).
//!
//! **Aucune allocation en régime établi** : tampons créés une fois, groupes de liaison en cache (clés : vue, tampon
//! d'uniformes).

#![allow(
    clippy::type_complexity,
    reason = "requêtes Bevy génériques sur la passe : un alias ne les rendrait pas plus lisibles"
)]

use std::sync::Arc;

use bevy::asset::{Handle, uuid_handle};
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::diagnostic::{DiagnosticsRecorder, RecordDiagnostics};
use bevy::render::extract_component::{ComponentUniforms, DynamicUniformIndex};
use bevy::render::render_resource::binding_types::{
    storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, uniform_buffer,
};
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferDescriptor, BufferId,
    BufferUsages, CachedComputePipelineId, CachedRenderPipelineId, ColorTargetState, ColorWrites,
    ComputePassDescriptor, ComputePipeline, ComputePipelineDescriptor, FragmentState, Operations, PipelineCache,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, ShaderStages, TextureFormat,
    TextureSampleType, TextureView, TextureViewId,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::view::ViewTarget;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;
use cf_show::limiter::meter::{GRID_H, GRID_W};

use super::ceiling::{CeilingInbox, CeilingStamp, CeilingUniforms};

pub(crate) const CEILING_SHADER: Handle<Shader> = uuid_handle!("7c2e9b14-0d3a-4f58-b6a1-3e9f2c0d8a71");
pub(crate) const CEILING_SOURCE: &str = include_str!("../../../../assets/shaders/cf-render/ceiling.wgsl");
pub(crate) const MEASURE_SHADER: Handle<Shader> = uuid_handle!("e4a01f6b-9c27-4d83-a5e2-61b7f0c93d58");
pub(crate) const MEASURE_SOURCE: &str = include_str!("../../../../assets/shaders/cf-render/flash_measure.wgsl");
/// Nom de la passe de plafonnement (diagnostics `render/cf_flash_ceiling/elapsed_gpu`).
pub const CEILING_PASS_LABEL: &str = "cf_flash_ceiling";
/// Nom de la mesure de l'image d'entrée (diagnostics `render/cf_flash_measure_in/elapsed_gpu`).
pub const MEASURE_IN_PASS_LABEL: &str = "cf_flash_measure_in";
/// Nom de la mesure de la sortie (diagnostics `render/cf_flash_measure/elapsed_gpu`).
pub const MEASURE_PASS_LABEL: &str = "cf_flash_measure";
/// Format de l'image du compositeur (HDR).
pub(crate) const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
use super::ceiling_readback::{CELLS_BYTES, Readbacks};

/// Taille de la couleur moyenne par case : un `vec4<f32>`.
const COLORS_BYTES: u64 = (GRID_W * GRID_H * 16) as u64;

/// La boîte aux lettres partagée avec le monde principal, déposée dans le monde de rendu par le plugin.
#[derive(Resource, Clone)]
pub(crate) struct InboxHandle(pub(crate) Arc<CeilingInbox>);

pub(crate) fn build_render(app: &mut App, inbox: Arc<CeilingInbox>) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .insert_resource(InboxHandle(inbox))
        .add_systems(RenderStartup, init_gpu)
        .add_systems(Render, collect_readbacks.in_set(RenderSystems::Prepare))
        .add_systems(
            Core3d,
            run_ceiling
                .in_set(Core3dSystems::PostProcess)
                .after(super::node::run_pass::<super::node::GrainPass>),
        );
}

/// Les ressources GPU du verrou : pipelines, grille, tampons de lecture, groupes de liaison en cache.
#[derive(Resource)]
pub(crate) struct CeilingGpu {
    ceiling_layout: BindGroupLayoutDescriptor,
    measure_layout: BindGroupLayoutDescriptor,
    ceiling_pipeline: CachedRenderPipelineId,
    measure_pipeline: CachedComputePipelineId,
    /// Grille de l'image d'entrée (mesurée avant la passe), de la sortie, et de la sortie précédente.
    cells_in: Buffer,
    cells: Buffer,
    cells_prev: Buffer,
    /// Couleur moyenne par case : de l'image d'entrée (inutilisée), de la sortie, et de la sortie précédente.
    colors_in: Buffer,
    colors: Buffer,
    colors_prev: Buffer,
    readbacks: Readbacks,
    /// Groupes de la passe de plafonnement : (vue source, uniformes).
    ceiling_groups: [Option<((TextureViewId, BufferId), BindGroup)>; 4],
    /// Groupes de la mesure : vue mesurée (les deux textures principales de la vue).
    /// Groupes de la mesure : (vue mesurée, 0 entrée / 1 sortie) ; deux textures principales qui alternent.
    measure_groups: [Option<((TextureViewId, u8), BindGroup)>; 4],
    inbox: Arc<CeilingInbox>,
}

fn init_gpu(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
    pipeline_cache: Res<PipelineCache>,
    inbox: Res<InboxHandle>,
) {
    let ceiling_layout = BindGroupLayoutDescriptor::new(
        CEILING_PASS_LABEL,
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                uniform_buffer::<CeilingUniforms>(true),
                storage_buffer_read_only_sized(false, std::num::NonZeroU64::new(CELLS_BYTES)),
                storage_buffer_read_only_sized(false, std::num::NonZeroU64::new(CELLS_BYTES)),
                storage_buffer_read_only_sized(false, std::num::NonZeroU64::new(COLORS_BYTES)),
            ),
        ),
    );
    let measure_layout = BindGroupLayoutDescriptor::new(
        MEASURE_PASS_LABEL,
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                storage_buffer_sized(false, std::num::NonZeroU64::new(CELLS_BYTES)),
                storage_buffer_sized(false, std::num::NonZeroU64::new(COLORS_BYTES)),
            ),
        ),
    );
    let target = |format| {
        Some(ColorTargetState {
            format,
            blend: None,
            write_mask: ColorWrites::ALL,
        })
    };
    let ceiling_pipeline = pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some(CEILING_PASS_LABEL.into()),
        layout: vec![ceiling_layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: CEILING_SHADER,
            targets: vec![target(FORMAT)],
            ..default()
        }),
        ..default()
    });
    let measure_pipeline = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some(MEASURE_PASS_LABEL.into()),
        layout: vec![measure_layout.clone()],
        immediate_size: 0,
        shader: MEASURE_SHADER,
        shader_defs: Vec::new(),
        entry_point: Some("measure".into()),
        zero_initialize_workgroup_memory: false,
        constants: Vec::new(),
    });
    let sized = |label: &'static str, size, usage| {
        render_device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let buffer = |label, usage| sized(label, CELLS_BYTES, usage);
    commands.insert_resource(CeilingGpu {
        ceiling_layout,
        measure_layout,
        ceiling_pipeline,
        measure_pipeline,
        cells_in: buffer("cf_flash_cells_in", BufferUsages::STORAGE),
        cells: buffer("cf_flash_cells", BufferUsages::STORAGE | BufferUsages::COPY_SRC),
        cells_prev: buffer("cf_flash_cells_prev", BufferUsages::STORAGE | BufferUsages::COPY_DST),
        colors_in: sized("cf_flash_colors_in", COLORS_BYTES, BufferUsages::STORAGE),
        colors: sized(
            "cf_flash_colors",
            COLORS_BYTES,
            BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        ),
        colors_prev: sized(
            "cf_flash_colors_prev",
            COLORS_BYTES,
            BufferUsages::STORAGE | BufferUsages::COPY_DST,
        ),
        readbacks: Readbacks::new(&render_device),
        ceiling_groups: [const { None }; 4],
        measure_groups: [const { None }; 4],
        inbox: inbox.0.clone(),
    });
}

/// `RenderSystems::Prepare` : lit les grilles mappées depuis l'image précédente et les dépose dans la boîte.
fn collect_readbacks(gpu: Option<ResMut<CeilingGpu>>, render_device: Res<RenderDevice>) {
    let Some(mut gpu) = gpu else { return };
    let gpu = &mut *gpu;
    gpu.readbacks.collect(&render_device, &gpu.inbox);
}

/// Le groupe en cache pour `key`, créé au besoin dans une case libre (ou la plus ancienne).
fn cached<K: PartialEq + Copy, const N: usize>(
    cache: &mut [Option<(K, BindGroup)>; N],
    key: K,
    create: impl FnOnce() -> BindGroup,
) -> &BindGroup {
    let index = cache
        .iter()
        .position(|e| e.as_ref().is_some_and(|(k, _)| *k == key))
        .unwrap_or_else(|| {
            let free = cache.iter().position(Option::is_none).unwrap_or(0);
            if free == 0 && cache[0].is_some() {
                cache.rotate_left(1);
                cache[N - 1] = None;
                N - 1
            } else {
                free
            }
        });
    &cache[index].get_or_insert_with(|| (key, create())).1
}

/// `Core3d`, dernière passe du post-process (après le grain) : plafonnement, puis mesure de la sortie et copie vers un
/// tampon de lecture libre.
fn run_ceiling(
    view: ViewQuery<(&ViewTarget, &DynamicUniformIndex<CeilingUniforms>, &CeilingStamp), With<ExtractedCamera>>,
    gpu: Option<ResMut<CeilingGpu>>,
    uniforms: Res<ComponentUniforms<CeilingUniforms>>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (view_target, index, stamp) = view.into_inner();
    let Some(mut gpu) = gpu else { return };
    let (Some(binding), Some(uniform_buffer)) = (uniforms.uniforms().binding(), uniforms.uniforms().buffer()) else {
        return;
    };
    if view_target.main_texture_format() != FORMAT {
        return;
    }
    let (Some(ceiling), Some(measure)) = (
        pipeline_cache.get_render_pipeline(gpu.ceiling_pipeline),
        pipeline_cache.get_compute_pipeline(gpu.measure_pipeline),
    ) else {
        return;
    };
    let gpu = &mut *gpu;
    let post_process = view_target.post_process_write();
    let device = ctx.render_device().clone();
    let key = (post_process.source.id(), uniform_buffer.id());
    let (cells_in, cells, cells_prev) = (gpu.cells_in.clone(), gpu.cells.clone(), gpu.cells_prev.clone());
    let (colors_in, colors, colors_prev) = (gpu.colors_in.clone(), gpu.colors.clone(), gpu.colors_prev.clone());
    let ceiling_layout = pipeline_cache.get_bind_group_layout(&gpu.ceiling_layout);
    let ceiling_group = cached(&mut gpu.ceiling_groups, key, || {
        device.create_bind_group(
            CEILING_PASS_LABEL,
            &ceiling_layout,
            &BindGroupEntries::sequential((
                post_process.source,
                binding.clone(),
                cells_in.as_entire_binding(),
                cells_prev.as_entire_binding(),
                colors_prev.as_entire_binding(),
            )),
        )
    })
    .clone();
    let measure_layout = pipeline_cache.get_bind_group_layout(&gpu.measure_layout);
    let mut measure_group = |view: &TextureView, side: u8, out: &Buffer, mean: &Buffer| {
        cached(&mut gpu.measure_groups, (view.id(), side), || {
            device.create_bind_group(
                MEASURE_PASS_LABEL,
                &measure_layout,
                &BindGroupEntries::sequential((view, out.as_entire_binding(), mean.as_entire_binding())),
            )
        })
        .clone()
    };
    let input_group = measure_group(post_process.source, 0, &cells_in, &colors_in);
    let output_group = measure_group(post_process.destination, 1, &cells, &colors);
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    // 1. Moyennes de l'image d'entrée, lues par la passe de plafonnement dans la même image.
    measure_pass(&mut ctx, diagnostics, measure, &input_group, MEASURE_IN_PASS_LABEL);
    {
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some(CEILING_PASS_LABEL),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: post_process.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let span = diagnostics.pass_span(&mut pass, CEILING_PASS_LABEL);
        pass.set_pipeline(ceiling);
        pass.set_bind_group(0, &ceiling_group, &[index.index()]);
        pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
    // 3. Mesure de la sortie (ce que voit le public), gardée pour l'image suivante et lue si un tampon est libre (sinon
    // le retard grandit, le plafond le voit).
    measure_pass(&mut ctx, diagnostics, measure, &output_group, MEASURE_PASS_LABEL);
    ctx.command_encoder()
        .copy_buffer_to_buffer(&cells, 0, &cells_prev, 0, CELLS_BYTES);
    ctx.command_encoder()
        .copy_buffer_to_buffer(&colors, 0, &colors_prev, 0, COLORS_BYTES);
    if let Some(k) = gpu.readbacks.free() {
        gpu.readbacks.submit(k, ctx.command_encoder(), &cells, *stamp);
    }
}

/// Une réduction de l'image à la grille (16 × 9 groupes de 16 × 16 fils).
fn measure_pass(
    ctx: &mut RenderContext,
    diagnostics: Option<&DiagnosticsRecorder>,
    pipeline: &ComputePipeline,
    group: &BindGroup,
    label: &'static str,
) {
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor {
        label: Some(label),
        timestamp_writes: None,
    });
    let span = diagnostics.pass_span(&mut pass, label);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.dispatch_workgroups(GRID_W as u32, GRID_H as u32, 1);
    span.end(&mut pass);
}

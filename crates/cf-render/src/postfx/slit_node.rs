//! Les deux passes du balayage temporel dans le rendu de Bevy (logique : [`super::slit`]).
//!
//! L'anneau est **une** texture `Rgba16Float` demi-résolution à [`RING`] couches, créée à l'ouverture de la vue et
//! recréée seulement si la fenêtre change de taille : mémoire constante, aucune texture allouée en régime établi. Chaque
//! image où l'effet vit, `capture` écrit la scène réduite dans la couche `head`, puis `composite` mêle à l'image les
//! couches passées. Au repos, aucune passe ne tourne. La passe se place après la persistance et avant le bloom.

use bevy::asset::{Handle, uuid_handle};
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::post_process::bloom::bloom;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponent};
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_2d_array, uniform_buffer};
use bevy::render::render_resource::{
    AddressMode, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, Extent3d, FilterMode, FragmentState, Operations, PipelineCache,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType,
    SamplerDescriptor, ShaderStages, ShaderType, Texture, TextureDescriptor, TextureDimension, TextureFormat,
    TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::view::ViewTarget;
use bevy::render::{Render, RenderStartup, RenderSystems};
use bevy::shader::Shader;

use super::persist_node::run_persistence;
use super::slit::RING;

pub(crate) const SLIT_SHADER: Handle<Shader> = uuid_handle!("6d2f1a94-0c3b-4e7a-b8d5-91e47a2c3f60");
pub(crate) const SLIT_SOURCE: &str = include_str!("../../../../assets/shaders/cf-render/slit.wgsl");
/// Étiquette des passes du balayage temporel.
pub const SLIT_PASS_LABEL: &str = "cf_slit";
const RING_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// Uniformes du balayage temporel, portés par la caméra du compositeur.
#[derive(Component, ExtractComponent, ShaderType, Debug, Clone, Copy, PartialEq, Default)]
#[extract_app(RenderApp)]
pub struct SlitUniforms {
    /// Part du balayage, 0..1 (0 : pas de composition).
    pub amount: f32,
    /// Retard maximal, en images de l'anneau.
    pub max_delay: f32,
    /// Couche écrite cette image.
    pub head: u32,
    /// 1 : capturer l'image dans l'anneau.
    pub capture: u32,
}

pub(crate) fn build_render(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .add_systems(RenderStartup, init_pipelines)
        .add_systems(Render, prepare_ring.in_set(RenderSystems::PrepareResources))
        .add_systems(
            Core3d,
            run_slit
                .in_set(Core3dSystems::PostProcess)
                .after(run_persistence)
                .before(bloom),
        );
}

#[derive(Resource)]
struct SlitPipelines {
    capture_layout: BindGroupLayoutDescriptor,
    composite_layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    capture: CachedRenderPipelineId,
    composite: CachedRenderPipelineId,
}

fn init_pipelines(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
    pipeline_cache: Res<PipelineCache>,
) {
    let capture_layout = BindGroupLayoutDescriptor::new(
        "cf_slit_capture",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<SlitUniforms>(true),
            ),
        ),
    );
    let composite_layout = BindGroupLayoutDescriptor::new(
        "cf_slit_composite",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<SlitUniforms>(true),
                texture_2d_array(TextureSampleType::Float { filterable: true }),
            ),
        ),
    );
    let sampler = render_device.create_sampler(&SamplerDescriptor {
        label: Some(SLIT_PASS_LABEL),
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    // La passe de composition écrit dans la cible de la vue (HDR du compositeur), la capture dans l'anneau : même
    // format `Rgba16Float` des deux côtés.
    let queue = |entry: &'static str, layout: &BindGroupLayoutDescriptor| {
        pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("{SLIT_PASS_LABEL}_{entry}").into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SLIT_SHADER,
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState {
                    format: RING_FORMAT,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        })
    };
    commands.insert_resource(SlitPipelines {
        capture: queue("capture", &capture_layout),
        composite: queue("composite", &composite_layout),
        capture_layout,
        composite_layout,
        sampler,
    });
}

/// L'anneau d'une vue : une texture à `RING` couches, une vue par couche (écriture) et une vue tableau (lecture).
#[derive(Component)]
struct Ring {
    _texture: Texture,
    layers: Vec<TextureView>,
    array: TextureView,
    size: UVec2,
}

/// Crée l'anneau de chaque vue qui porte les uniformes ; ne recrée que si la taille de la vue change.
fn prepare_ring(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    views: Query<(Entity, &ViewTarget, Option<&Ring>), With<SlitUniforms>>,
) {
    for (entity, target, ring) in &views {
        let e = target.main_texture().size();
        let size = (UVec2::new(e.width, e.height) / 2).max(UVec2::ONE);
        if ring.is_some_and(|r| r.size == size) {
            continue;
        }
        let texture = render_device.create_texture(&TextureDescriptor {
            label: Some("cf_slit_ring"),
            size: Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: RING,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: RING_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let layers = (0..RING)
            .map(|layer| {
                texture.create_view(&TextureViewDescriptor {
                    label: Some("cf_slit_layer"),
                    dimension: Some(TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..default()
                })
            })
            .collect();
        let array = texture.create_view(&TextureViewDescriptor {
            label: Some("cf_slit_array"),
            dimension: Some(TextureViewDimension::D2Array),
            ..default()
        });
        commands.entity(entity).insert(Ring {
            _texture: texture,
            layers,
            array,
            size,
        });
    }
}

/// Une passe plein écran : `pipeline` et `group` dessinent un triangle dans `target`.
fn draw(
    ctx: &mut RenderContext,
    label: &'static str,
    target: &TextureView,
    pipeline: &bevy::render::render_resource::RenderPipeline,
    group: &bevy::render::render_resource::BindGroup,
    offset: u32,
) {
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[offset]);
    pass.draw(0..3, 0..1);
}

fn run_slit(
    view: ViewQuery<(&ViewTarget, &DynamicUniformIndex<SlitUniforms>, &SlitUniforms, &Ring), With<ExtractedCamera>>,
    pipelines: Option<Res<SlitPipelines>>,
    uniforms: Res<ComponentUniforms<SlitUniforms>>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (view_target, index, settings, ring) = view.into_inner();
    let (Some(pipelines), Some(binding)) = (pipelines, uniforms.uniforms().binding()) else {
        return;
    };
    if settings.capture == 0 {
        return;
    }
    let (Some(capture), Some(composite)) = (
        pipeline_cache.get_render_pipeline(pipelines.capture),
        pipeline_cache.get_render_pipeline(pipelines.composite),
    ) else {
        return;
    };
    let Some(layer) = ring.layers.get(settings.head as usize % ring.layers.len().max(1)) else {
        return;
    };
    let device = ctx.render_device().clone();
    let capture_layout = pipeline_cache.get_bind_group_layout(&pipelines.capture_layout);
    let compose = settings.amount > 0.0;
    // Sans composition, la capture lit la cible telle quelle (pas d'échange de tampons de post-process).
    let post_process = compose.then(|| view_target.post_process_write());
    let source = post_process
        .as_ref()
        .map_or(view_target.main_texture_view(), |p| p.source);
    let capture_group = device.create_bind_group(
        "cf_slit_capture",
        &capture_layout,
        &BindGroupEntries::sequential((source, &pipelines.sampler, binding.clone())),
    );
    draw(
        &mut ctx,
        "cf_slit_capture",
        layer,
        capture,
        &capture_group,
        index.index(),
    );
    let Some(post_process) = post_process else {
        return;
    };
    let composite_layout = pipeline_cache.get_bind_group_layout(&pipelines.composite_layout);
    let composite_group = device.create_bind_group(
        "cf_slit_composite",
        &composite_layout,
        &BindGroupEntries::sequential((post_process.source, &pipelines.sampler, binding, &ring.array)),
    );
    draw(
        &mut ctx,
        "cf_slit_composite",
        post_process.destination,
        composite,
        &composite_group,
        index.index(),
    );
}

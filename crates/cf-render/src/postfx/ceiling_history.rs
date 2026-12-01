//! L'historique du verrou final : la sortie de l'image précédente, en deux textures pleine résolution qui alternent
//! (lue par la passe de plafonnement, écrite par elle comme seconde cible).

use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, Texture, TextureDescriptor, TextureDimension, TextureUsages, TextureView, TextureViewDescriptor,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::view::ViewTarget;

use super::ceiling::CeilingUniforms;
use super::ceiling_node::FORMAT;

/// L'historique d'une vue : deux textures pleine résolution qui alternent, et leur génération.
#[derive(Component)]
pub(crate) struct CeilingHistory {
    _textures: [Texture; 2],
    pub(crate) views: [TextureView; 2],
    size: UVec2,
    pub(crate) generation: u32,
}

/// Crée l'historique de la vue qui porte les uniformes du verrou ; ne le recrée que si sa taille change. Une texture
/// neuve est noire (wgpu l'initialise) : plafonné à ce moment-là, l'image remonterait du noir en fondu, jamais d'un
/// coup ; libre, elle passe telle quelle.
pub(crate) fn prepare_history(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    views: Query<(Entity, &ViewTarget, Option<&CeilingHistory>), With<CeilingUniforms>>,
) {
    for (entity, target, history) in &views {
        let e = target.main_texture().size();
        let size = UVec2::new(e.width, e.height).max(UVec2::ONE);
        if history.is_some_and(|h| h.size == size) {
            continue;
        }
        let make = |label: &'static str| {
            render_device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: FORMAT,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let textures = [make("cf_flash_history_a"), make("cf_flash_history_b")];
        let views = [
            textures[0].create_view(&TextureViewDescriptor::default()),
            textures[1].create_view(&TextureViewDescriptor::default()),
        ];
        let generation = history.map_or(0, |h| h.generation.wrapping_add(1));
        commands.entity(entity).insert(CeilingHistory {
            _textures: textures,
            views,
            size,
            generation,
        });
    }
}

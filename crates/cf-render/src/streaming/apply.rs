//! Application d'un plan de tronçon aux entités : pièces réservées à l'emplacement ou prêtées par un réservoir partagé.

use bevy::mesh::MeshTag;
use bevy::prelude::*;

use super::super::plan::{ArchetypeId, Piece};
use super::{ChunkStream, Pieces, Region, StreamedPiece};

/// Applique le plan de travail aux pièces d'un emplacement ; cache les pièces non utilisées. Renvoie le nombre de
/// pièces affichées et celui des pièces qu'un réservoir partagé épuisé n'a pas pu fournir.
pub(super) fn apply_plan<W>(
    stream: &mut ChunkStream<W>,
    slot: usize,
    pieces: &mut Pieces<'_, '_>,
    commands: &mut Commands,
) -> (u32, u32) {
    let (mut used, mut short) = (0, 0);
    let block = slot * stream.per_chunk;
    for archetype in 0..stream.plan.archetype_count() {
        let id = ArchetypeId::from_index(archetype);
        let planned = stream.plan.pieces(id);
        match stream.regions.get(archetype).copied() {
            Some(Region::Own(offset, capacity)) => {
                let entities = stream
                    .pieces
                    .get(block + offset..block + offset + capacity)
                    .unwrap_or(&[]);
                for (rank, &entity) in entities.iter().enumerate() {
                    let Ok((transform, mut visibility, tag, _)) = pieces.get_mut(entity) else {
                        continue;
                    };
                    if let Some(piece) = planned.get(rank) {
                        show(piece, transform, visibility, tag);
                        used += 1;
                    } else {
                        visibility.set_if_neq(Visibility::Hidden);
                    }
                }
            }
            Some(Region::Shared(rank)) => {
                let (Some(family), Some(&root)) = (stream.shared.get_mut(rank), stream.roots.get(slot)) else {
                    continue;
                };
                // Les pièces de l'emplacement ont été rendues avant les remplissages : on emprunte ce que le plan place.
                for piece in planned {
                    let Some(entity) = family.acquire(slot) else {
                        short += 1;
                        continue;
                    };
                    let Ok((transform, visibility, tag, streamed)) = pieces.get_mut(entity) else {
                        continue;
                    };
                    if streamed.slot as usize != slot {
                        // Prêtée jusque-là à un autre emplacement : elle change de parent. Ni entité créée ni changement
                        // d'archétype (elle porte déjà `ChildOf` et `StreamedPiece`).
                        commands.entity(entity).insert((
                            ChildOf(root),
                            StreamedPiece {
                                slot: slot as u32,
                                archetype: id,
                            },
                        ));
                    }
                    show(piece, transform, visibility, tag);
                    used += 1;
                }
            }
            None => {}
        }
    }
    (used, short)
}

/// Affiche une pièce avec la pose et le tag du plan.
fn show(piece: &Piece, mut transform: Mut<Transform>, mut visibility: Mut<Visibility>, mut tag: Mut<MeshTag>) {
    *transform = piece.transform;
    visibility.set_if_neq(Visibility::Inherited);
    if tag.value != piece.tag {
        tag.value = piece.tag;
    }
}

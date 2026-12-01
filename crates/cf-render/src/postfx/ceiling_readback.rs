//! La lecture asynchrone de la grille mesurée (verrou final) : un anneau de [`SLOTS`] tampons `MAP_READ`.
//!
//! Chaque image mesurée copie la grille dans un tampon libre, mappé à la soumission (`map_buffer_on_submit`) ; à
//! l'image suivante (`RenderSystems::Prepare`), après une sonde **non bloquante** du périphérique, chaque tampon mappé
//! est lu, sa grille déposée dans la [`CeilingInbox`] avec le tampon de l'image qu'elle mesure, puis démappé. Jamais
//! d'attente : un tampon pas encore prêt est relu à l'image suivante.
//!
//! Zéro allocation : tampons créés une fois ; rappels de mappage sans capture (une fonction par tampon, état dans des
//! atomiques statiques : la boîte de la fermeture de wgpu est de taille nulle). Un seul verrou final par processus
//! (un projecteur).

use std::sync::atomic::{AtomicU8, Ordering};

use bevy::render::render_resource::{
    Buffer, BufferAsyncError, BufferDescriptor, BufferUsages, CommandEncoder, MapMode, PollType,
};
use bevy::render::renderer::RenderDevice;
use cf_show::limiter::meter::{CELLS, LumaFrame};

use super::ceiling::{CeilingInbox, CeilingStamp};

/// Tampons de lecture en vol au plus : de quoi couvrir un retard de 4 images sans sauter de mesure.
pub const SLOTS: usize = 4;
/// Taille de la grille : deux `f32` par case.
pub(crate) const CELLS_BYTES: u64 = (CELLS * 8) as u64;

const IDLE: u8 = 0;
const PENDING: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;

/// État de mappage de chaque tampon, écrit par le rappel de wgpu.
static MAPPED: [AtomicU8; SLOTS] = [const { AtomicU8::new(IDLE) }; SLOTS];

fn on_mapped<const I: usize>(result: Result<(), BufferAsyncError>) {
    MAPPED[I].store(if result.is_ok() { READY } else { FAILED }, Ordering::Release);
}

struct Slot {
    buffer: Buffer,
    /// L'image dont la grille est en vol ; `None` : tampon libre.
    stamp: Option<CeilingStamp>,
}

/// L'anneau des tampons de lecture.
pub(crate) struct Readbacks {
    slots: [Slot; SLOTS],
}

impl Readbacks {
    /// Crée les tampons (une fois, au démarrage du rendu).
    pub(crate) fn new(device: &RenderDevice) -> Self {
        let slot = || Slot {
            buffer: device.create_buffer(&BufferDescriptor {
                label: Some("cf_flash_readback"),
                size: CELLS_BYTES,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            stamp: None,
        };
        for state in &MAPPED {
            state.store(IDLE, Ordering::Release);
        }
        Self {
            slots: [slot(), slot(), slot(), slot()],
        }
    }

    /// Un tampon libre, s'il y en a un.
    pub(crate) fn free(&self) -> Option<usize> {
        self.slots.iter().position(|s| s.stamp.is_none())
    }

    /// Copie la grille `cells` dans le tampon `k` et le fait mapper à la soumission.
    pub(crate) fn submit(&mut self, k: usize, encoder: &mut CommandEncoder, cells: &Buffer, stamp: CeilingStamp) {
        let Some(slot) = self.slots.get_mut(k) else { return };
        encoder.copy_buffer_to_buffer(cells, 0, &slot.buffer, 0, CELLS_BYTES);
        MAPPED[k].store(PENDING, Ordering::Release);
        // Fonctions sans capture : la fermeture de wgpu est de taille nulle, aucune allocation.
        match k {
            0 => encoder.map_buffer_on_submit(&slot.buffer, MapMode::Read, .., on_mapped::<0>),
            1 => encoder.map_buffer_on_submit(&slot.buffer, MapMode::Read, .., on_mapped::<1>),
            2 => encoder.map_buffer_on_submit(&slot.buffer, MapMode::Read, .., on_mapped::<2>),
            _ => encoder.map_buffer_on_submit(&slot.buffer, MapMode::Read, .., on_mapped::<3>),
        }
        slot.stamp = Some(stamp);
    }

    /// Lit les tampons mappés et dépose leurs grilles dans `inbox`. Sonde d'abord le périphérique sans bloquer : sans
    /// elle, les rappels n'arrivent qu'à la soumission suivante (une image de retard en plus).
    pub(crate) fn collect(&mut self, device: &RenderDevice, inbox: &CeilingInbox) {
        if self.slots.iter().any(|s| s.stamp.is_some())
            && let Err(error) = device.poll(PollType::Poll)
        {
            tracing::warn!(%error, "sonde du périphérique refusée");
        }
        for (k, slot) in self.slots.iter_mut().enumerate() {
            match MAPPED[k].load(Ordering::Acquire) {
                READY => {
                    if let (Some(stamp), Ok(view)) = (slot.stamp, slot.buffer.slice(..).get_mapped_range()) {
                        let mut frame = LumaFrame::uniform(stamp.frame, stamp.t, 0.0, 0.0);
                        for (cell, pair) in view.as_chunks::<8>().0.iter().take(CELLS).enumerate() {
                            frame.luma[cell] = f32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]);
                            frame.red[cell] = f32::from_le_bytes([pair[4], pair[5], pair[6], pair[7]]);
                        }
                        drop(view);
                        inbox.push(&frame);
                    }
                    slot.buffer.unmap();
                }
                FAILED => {
                    // Mappage refusé (périphérique perdu…) : la mesure manque, le plafond la verra en retard.
                    tracing::warn!("lecture de la mesure de l'image refusée");
                }
                _ => continue,
            }
            slot.stamp = None;
            MAPPED[k].store(IDLE, Ordering::Release);
        }
    }
}

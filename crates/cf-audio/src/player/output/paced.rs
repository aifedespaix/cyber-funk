//! Sortie nulle cadencée par une horloge extérieure : la répétition filmée à pas de temps fixe.
//!
//! Sous `Xvfb` et rendu logiciel, l'application fait ~2 images réelles par seconde pour 20 images simulées (pas fixe de
//! 0,05 s). Une [`NullOutput`](super::NullOutput) suit l'horloge murale : la musique y défile dix fois plus vite que
//! l'image, les kicks arrivent à presque chaque image simulée et tout ce qui bat sur le kick devient un stroboscope
//! qui n'existe pas en salle. Ici, l'application **accorde** des trames à la sortie (`pas × fréquence` par image) et
//! le fil de rendu n'en consomme pas davantage : la musique avance au rythme de la simulation, quelle que soit la
//! vitesse de la machine.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use super::{ActiveOutput, OutputBackend};
use crate::player::error::{PlayerError, Result};
use crate::player::render::Renderer;

/// Taille d'un bloc (trames) : 256 trames à 48 kHz ≈ 5 ms, sous le pas d'une image même à 144 i/s.
const PACED_BLOCK_FRAMES: u64 = 256;
/// Attente du fil quand le crédit est épuisé.
const IDLE: Duration = Duration::from_millis(1);

/// Le crédit de trames accordé à une [`PacedOutput`] : partagé entre l'application (qui accorde) et le fil de rendu
/// (qui consomme). Un compteur atomique, aucun verrou.
#[derive(Debug, Clone, Default)]
pub struct AudioPace {
    granted: Arc<AtomicU64>,
    /// Reste fractionnaire du dernier octroi (trames), pour ne rien perdre sur un pas qui ne tombe pas juste.
    carry: f64,
}

impl AudioPace {
    /// Un crédit vide.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Accorde `seconds` de son à `sample_rate` Hz (une durée non finie ou négative n'accorde rien).
    pub fn grant(&mut self, seconds: f64, sample_rate: u32) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        let frames = seconds * f64::from(sample_rate) + self.carry;
        let whole = frames.floor();
        self.carry = frames - whole;
        self.granted.fetch_add(whole as u64, Ordering::Release);
    }

    /// Trames accordées depuis le début.
    #[must_use]
    pub fn granted(&self) -> u64 {
        self.granted.load(Ordering::Acquire)
    }
}

/// Sortie nulle stéréo qui ne rend que les trames accordées par un [`AudioPace`].
#[derive(Debug, Clone)]
pub struct PacedOutput {
    sample_rate: u32,
    pace: AudioPace,
}

impl PacedOutput {
    /// Sortie à `sample_rate` Hz, cadencée par `pace` (une copie de la poignée de l'application).
    #[must_use]
    pub fn new(sample_rate: u32, pace: AudioPace) -> Self {
        Self { sample_rate, pace }
    }
}

impl OutputBackend for PacedOutput {
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn start(self: Box<Self>, mut renderer: Renderer) -> Result<Box<dyn ActiveOutput>> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let granted = Arc::clone(&self.pace.granted);
        let channels = 2;
        let thread = std::thread::Builder::new()
            .name("cf-audio-paced-output".into())
            .spawn(move || {
                let mut buffer = vec![0.0_f32; PACED_BLOCK_FRAMES as usize * channels];
                let mut rendered = 0_u64;
                while !stop_thread.load(Ordering::Relaxed) {
                    if rendered + PACED_BLOCK_FRAMES <= granted.load(Ordering::Acquire) {
                        renderer.render(&mut buffer, channels);
                        rendered += PACED_BLOCK_FRAMES;
                    } else {
                        std::thread::sleep(IDLE);
                    }
                }
            })
            .map_err(PlayerError::Spawn)?;
        Ok(Box::new(PacedStream {
            stop,
            thread: Some(thread),
        }))
    }
}

#[derive(Debug)]
struct PacedStream {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ActiveOutput for PacedStream {}

impl Drop for PacedStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // Le fil ne fait que rendre et dormir : s'il a paniqué, il n'y a rien à récupérer.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_credit_suit_le_pas_sans_perdre_de_fraction() {
        let mut pace = AudioPace::new();
        // 0,05 s à 48 kHz = 2 400 trames ; un pas de 1/60 s = 800 trames ; 1/144 s = 333,33… trames.
        pace.grant(0.05, 48_000);
        assert_eq!(pace.granted(), 2_400);
        for _ in 0..144 {
            pace.grant(1.0 / 144.0, 48_000);
        }
        let total = pace.granted();
        assert!((2_400 + 48_000 - 1..=2_400 + 48_000).contains(&total), "{total}");
        pace.grant(f64::NAN, 48_000);
        pace.grant(-1.0, 48_000);
        assert_eq!(pace.granted(), total);
    }

    #[test]
    fn la_copie_partage_le_meme_credit() {
        let mut pace = AudioPace::new();
        let copy = pace.clone();
        pace.grant(0.01, 48_000);
        assert_eq!(copy.granted(), 480);
    }
}

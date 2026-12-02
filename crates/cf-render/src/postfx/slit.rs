//! Balayage temporel (slit-scan, DA §5 idée n° 4) : chaque colonne de l'image montre un instant différent ; un néon
//! qui passe s'étire comme une matière liquide.
//!
//! ```text
//! C(uv) = Hist[t − τ_max·g(uv)]     g = |uv.x − 0.5|·2     (interpolation entre deux images voisines)
//! ```
//!
//! L'historique est un anneau de [`RING`] images en demi-résolution, alloué à l'ouverture de la vue (et seulement
//! réalloué si la fenêtre change de taille) : la mémoire est constante, ≈ 33 Mo à 1080p. Le retard maximal est
//! `τ_max ≤ 130 ms`, borné aussi par l'anneau (7 images d'écart au plus).
//!
//! Ce module est la logique pure, testable sans GPU : déclenchement (transitoires soutenus, `z(F_TR) > 2` sur 2 temps,
//! pendant 1 ou 2 mesures), enveloppe (arrivée `easeOutExpo`, sortie `easeInCubic`), coupure à chaque coupe de plan,
//! paliers de qualité. Les passes GPU sont dans `slit_node`. Ce n'est pas une variation de luminance au sens du
//! limiteur : l'image montrée est la même scène, retardée de 130 ms au plus, et le flash du spectacle est ajouté après
//! (passe d'étalonnage), jamais retardé.

/// Images de l'anneau.
pub const RING: u32 = 8;
/// Format d'une image de l'anneau : `Rgba16Float`, 8 octets par pixel.
pub const BYTES_PER_PIXEL: u64 = 8;

/// Réglages du balayage (DA §5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlitTuning {
    /// Retard maximal (s).
    pub max_delay_s: f32,
    /// Seuil de `z(F_TR)`.
    pub z_threshold: f32,
    /// Temps de transitoires soutenus avant déclenchement.
    pub sustain_beats: f64,
    /// Au-delà de ce `z(F_TR)` au déclenchement, l'épisode dure 2 mesures (sinon 1).
    pub long_z: f32,
    /// Durée de l'arrivée (temps).
    pub fade_in_beats: f64,
    /// Durée de la sortie (temps).
    pub fade_out_beats: f64,
}

impl Default for SlitTuning {
    fn default() -> Self {
        Self {
            max_delay_s: 0.13,
            z_threshold: 2.0,
            sustain_beats: 2.0,
            long_z: 3.0,
            fade_in_beats: 1.0,
            fade_out_beats: 1.0,
        }
    }
}

/// Mémoire de l'anneau pour une image de `width × height` (pleine résolution), en octets.
#[must_use]
pub const fn ring_bytes(width: u32, height: u32) -> u64 {
    let w = if width / 2 == 0 { 1 } else { width / 2 };
    let h = if height / 2 == 0 { 1 } else { height / 2 };
    w as u64 * h as u64 * BYTES_PER_PIXEL * RING as u64
}

/// Ce que le balayage lit de l'image.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SlitInput {
    /// Pas de l'image (s).
    pub dt: f32,
    /// Temps musical (4 par mesure, croissant).
    pub beat: f64,
    /// `z(F_TR)`.
    pub z_tr: f32,
    /// Compteur de coupes du réalisateur (`ShotCuts`).
    pub cuts: u64,
    /// Palier de qualité (0 plein) : coupé à partir du palier 2.
    pub quality: u8,
    /// Permis par le spectacle (pas en respiration).
    pub allowed: bool,
    /// Forçage (démos, captures) : la part imposée, sans déclencheur ni budget.
    pub forced: Option<f32>,
}

/// Ce que les passes GPU reçoivent.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SlitFrame {
    /// Capturer l'image dans l'anneau.
    pub capture: bool,
    /// Couche de l'anneau écrite cette image (et la plus récente).
    pub head: u32,
    /// Part du balayage dans l'image, 0..1.
    pub amount: f32,
    /// Retard maximal, en images.
    pub max_delay: f32,
}

/// État du balayage temporel.
#[derive(Debug, Clone, Copy)]
pub struct SlitScan {
    tuning: SlitTuning,
    hot: f64,
    last_beat: Option<f64>,
    start: f64,
    until: f64,
    fill: u32,
    head: u32,
    cuts: Option<u64>,
    /// L'horloge des temps donnés à [`Self::update`] : continue au changement de source (revue C8-C9).
    pub(crate) clock: cf_runtime::audio::BeatClock,
}

impl Default for SlitScan {
    fn default() -> Self {
        Self::new(SlitTuning::default())
    }
}

impl SlitScan {
    /// Balayage au repos.
    #[must_use]
    pub const fn new(tuning: SlitTuning) -> Self {
        Self {
            tuning,
            hot: 0.0,
            last_beat: None,
            start: f64::NEG_INFINITY,
            until: f64::NEG_INFINITY,
            fill: 0,
            head: 0,
            cuts: None,
            clock: cf_runtime::audio::BeatClock::new(),
        }
    }

    /// Un épisode est en cours à `beat`.
    #[must_use]
    pub fn active(&self, beat: f64) -> bool {
        beat < self.until
    }

    /// Avance d'une image. `may_start(secondes)` est consulté au déclenchement (budget de mise en scène) ; un refus
    /// laisse passer ce déclenchement.
    pub fn update(&mut self, input: &SlitInput, bpm: f32, may_start: &mut dyn FnMut(f64) -> bool) -> SlitFrame {
        let t = self.tuning;
        let beat = input.beat;
        let d_beat = self.last_beat.map_or(0.0, |b| (beat - b).max(0.0));
        self.last_beat = Some(beat);
        // Une coupe vide l'anneau et coupe l'épisode : l'historique montrerait le plan d'avant.
        let cut = self.cuts.is_some_and(|c| c != input.cuts);
        self.cuts = Some(input.cuts);
        if cut || !input.allowed || input.quality >= 2 {
            self.until = self.until.min(beat);
            self.fill = 0;
        }
        self.hot = if input.z_tr > t.z_threshold {
            self.hot + d_beat
        } else {
            (self.hot - d_beat).max(0.0)
        };
        if !self.active(beat) && !cut && input.allowed && input.quality < 2 && self.hot >= t.sustain_beats {
            let bars = if input.z_tr > t.long_z { 2.0 } else { 1.0 };
            let beat_s = 60.0 / f64::from(bpm.max(30.0));
            if may_start(4.0 * bars * beat_s) {
                self.start = beat;
                self.until = beat + 4.0 * bars;
                self.fill = 0;
            }
            self.hot = 0.0;
        }
        let envelope = match input.forced {
            Some(part) => {
                self.until = self.until.max(beat + 1.0);
                part.clamp(0.0, 1.0)
            }
            None => self.envelope(beat),
        };
        let capture = envelope > 0.0 || self.active(beat);
        if !capture {
            self.fill = 0;
            return SlitFrame {
                head: self.head,
                ..SlitFrame::default()
            };
        }
        self.head = (self.head + 1) % RING;
        self.fill = (self.fill + 1).min(RING);
        // Tant que l'anneau n'est pas plein, le retard se limite aux images déjà capturées.
        let by_time = if input.dt > 0.0 {
            (t.max_delay_s / input.dt).floor()
        } else {
            0.0
        };
        let max_delay = by_time.min((RING - 1) as f32).min((self.fill - 1) as f32).max(0.0);
        SlitFrame {
            capture: true,
            head: self.head,
            amount: envelope,
            max_delay,
        }
    }

    /// Part du balayage à `beat` : arrivée `easeOutExpo`, sortie `easeInCubic` (DA §4.1).
    fn envelope(&self, beat: f64) -> f32 {
        if !beat.is_finite() || beat < self.start || self.start == f64::NEG_INFINITY {
            return 0.0;
        }
        let t = self.tuning;
        let u_in = ((beat - self.start) / t.fade_in_beats.max(1e-3)).clamp(0.0, 1.0) as f32;
        let arrive = if u_in >= 1.0 {
            1.0
        } else {
            1.0 - 2f32.powf(-10.0 * u_in)
        };
        let left = ((self.until - beat) / t.fade_out_beats.max(1e-3)).clamp(0.0, 1.0) as f32;
        let gone = 1.0 - left;
        (arrive * (1.0 - gone * gone * gone)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const BPM: f32 = 128.0;

    fn run(scan: &mut SlitScan, frames: usize, z: f32, cuts: impl Fn(usize) -> u64, start: usize) -> Vec<SlitFrame> {
        (start..start + frames)
            .map(|i| {
                let input = SlitInput {
                    dt: DT,
                    beat: i as f64 * f64::from(DT) * f64::from(BPM) / 60.0,
                    z_tr: z,
                    cuts: cuts(i),
                    quality: 0,
                    allowed: true,
                    forced: None,
                };
                scan.update(&input, BPM, &mut |_| true)
            })
            .collect()
    }

    #[test]
    fn la_memoire_est_constante_et_dans_le_budget() {
        // 1080p : 960 × 540 × 8 octets × 8 images ≈ 33 Mo (DA : ≈ 35 Mo).
        let bytes = ring_bytes(1920, 1080);
        assert_eq!(bytes, 960 * 540 * 8 * 8);
        assert!(bytes <= 35 * 1024 * 1024);
        assert_eq!(ring_bytes(1, 1), 8 * 8);
    }

    #[test]
    fn transitoires_soutenus_deux_temps_puis_une_ou_deux_mesures() {
        let mut scan = SlitScan::default();
        // 2 temps à 128 BPM ≈ 56 images : rien avant.
        let out = run(&mut scan, 50, 2.5, |_| 0, 0);
        assert!(out.iter().all(|f| f.amount == 0.0 && !f.capture));
        let out = run(&mut scan, 400, 2.5, |_| 0, 50);
        let lit = out.iter().filter(|f| f.amount > 0.0).count();
        // Une mesure ≈ 112 images (z ≤ 3 : 1 mesure), puis le refroidissement avant un second épisode.
        assert!((100..=130).contains(&lit) || lit > 200, "{lit}");
        assert!(out.iter().all(|f| f.amount <= 1.0 && f.max_delay <= (RING - 1) as f32));
        // Retard ≤ 130 ms.
        assert!(out.iter().all(|f| f.max_delay * DT <= 0.13 + 1e-6));
    }

    #[test]
    fn coupe_a_chaque_coupe_de_plan() {
        let mut scan = SlitScan::default();
        let _ = run(&mut scan, 80, 3.5, |_| 0, 0);
        let mid = run(&mut scan, 1, 3.5, |_| 0, 80);
        assert!(mid[0].amount > 0.0, "{mid:?}");
        let after = run(&mut scan, 1, 0.0, |_| 1, 81);
        assert!(after[0].amount == 0.0 && !after[0].capture, "{after:?}");
    }

    #[test]
    fn l_anneau_se_remplit_avant_de_retarder() {
        let mut scan = SlitScan::default();
        let out = run(&mut scan, 70, 3.5, |_| 0, 0);
        let first = out.iter().position(|f| f.capture).expect("jamais déclenché");
        assert!(out[first].max_delay.abs() < 1e-6);
        assert!((out[first + 7].max_delay - 7.0).abs() < 1e-6);
        // La tête avance d'une couche par image capturée.
        assert_eq!((out[first].head + 1) % RING, out[first + 1].head);
    }

    #[test]
    fn coupe_en_respiration_et_au_palier_deux() {
        let mut scan = SlitScan::default();
        for (allowed, quality) in [(false, 0), (true, 2)] {
            for i in 0..300 {
                let input = SlitInput {
                    dt: DT,
                    beat: f64::from(i) * 0.035,
                    z_tr: 4.0,
                    cuts: 0,
                    quality,
                    allowed,
                    forced: None,
                };
                assert_eq!(scan.update(&input, BPM, &mut |_| true).amount, 0.0);
            }
        }
    }

    #[test]
    fn refuse_par_le_budget_rien_ne_part() {
        let mut scan = SlitScan::default();
        for i in 0..300 {
            let input = SlitInput {
                dt: DT,
                beat: f64::from(i) * 0.035,
                z_tr: 4.0,
                allowed: true,
                ..SlitInput::default()
            };
            assert!(!scan.update(&input, BPM, &mut |_| false).capture);
        }
    }
}

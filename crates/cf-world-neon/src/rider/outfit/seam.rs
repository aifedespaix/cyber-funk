//! La couture lumineuse de P2 §4.1, miroir en Rust de `rider_tint.wesl` (testée sans GPU) :
//!
//! `I_c = m_c·c_id·[ I0 + I_k·g_k·W(u_s, t) + I_s·Ŝ(f(u_s)) + I_φ·P(u_s, φ) ]`, pertes de fibre, puis `I_c ≤ I_max(palier)`.
//!
//! - `u_s` est la distance au sternum dans le repère du corps (m) : faute de second jeu d'UV, c'est l'abscisse
//!   curviligne d'une couture qui partirait du cœur en ligne droite ; l'onde de kick part bien du sternum.
//! - `g_k` est le niveau rendu par le limiteur photosensible (`signals.rs`) : le shader ne lit jamais un kick brut pour une
//!   luminance. `Ŝ` arrive lissé par une pente bornée (`MIN_FADE`), le chenillard est borné à 3 Hz en chaque point.

use cf_analysis::SPECTRUM_BANDS;

/// Célérité de l'onde de kick le long de la couture (m/s).
pub const KICK_SPEED_MPS: f32 = 3.0;
/// Durée de vie de l'onde `τ` (s).
pub const KICK_TAU_S: f32 = 0.25;
/// Épaisseur du front de l'onde (m).
pub const KICK_SIGMA_M: f32 = 0.08;
/// Longueur de décroissance de la lumière au bout d'une fibre (m) : 2 mm dans P2, 2 cm ici (le bout fait un pixel au
/// moins à 20 m de l'écran).
pub const TIP_LENGTH_M: f32 = 0.02;
/// Plafond de luminance d'une couture avant le bloom, par palier de qualité (`QualityLevers::level`).
pub const I_MAX: [f32; 3] = [1.5, 1.2, 0.9];
/// Au plus ce nombre de passages du chenillard par seconde en un point (Hz) : sous le seuil de 3 flashs par seconde.
pub const CHASE_MAX_HZ: f32 = 3.0;

/// Le plafond du palier `level` (au-delà du dernier, le dernier).
#[must_use]
pub fn i_max(level: usize) -> f32 {
    I_MAX[level.min(I_MAX.len() - 1)]
}

/// L'onde de kick `W(u_s, t)` : un front gaussien par kick récent, qui part du sternum à [`KICK_SPEED_MPS`] et s'éteint en
/// [`KICK_TAU_S`]. `ages` : âges (s) des quatre derniers kicks (`KickWave::ages`).
#[must_use]
pub fn kick_wave(u_s: f32, ages: [f32; 4]) -> f32 {
    ages.iter()
        .map(|&age| {
            let x = (u_s - KICK_SPEED_MPS * age) / KICK_SIGMA_M;
            (-x * x).exp() * (-age / KICK_TAU_S).exp()
        })
        .sum::<f32>()
        .min(1.0)
}

/// Le spectre le long de la couture, `Ŝ(f(u_s))` : `f = f_min·(f_max/f_min)^(u_s/L_c)` tombe, sur des bandes
/// logarithmiques, à l'indice `31·u_s/L_c` ; interpolation linéaire entre deux bandes.
#[must_use]
pub fn spectrum_at(u_s: f32, length_m: f32, spectrum: &[f32; SPECTRUM_BANDS]) -> f32 {
    let x = (u_s / length_m.max(0.01)).clamp(0.0, 1.0) * (SPECTRUM_BANDS - 1) as f32;
    let i = (x.floor() as usize).min(SPECTRUM_BANDS - 2);
    let f = x - i as f32;
    spectrum[i] * (1.0 - f) + spectrum[i + 1] * f
}

/// `wrap` de P2 : ramène dans `[−0,5, 0,5]`.
#[must_use]
pub fn wrap(x: f32) -> f32 {
    x - x.round()
}

/// Le chenillard `P = exp(−(wrap(u_s/L_c − phase)·L_c/σ_p)²)`, `phase` en tours.
#[must_use]
pub fn chase(u_s: f32, length_m: f32, phase: f32, sigma_m: f32) -> f32 {
    let l = length_m.max(0.01);
    let x = wrap(u_s / l - phase) * l / sigma_m.max(0.001);
    (-x * x).exp()
}

/// La phase du chenillard (tours) et sa fréquence en un point (Hz) : `n` tours par temps, ramenés à un nombre entier de
/// tours par mesure si `n·BPM/60` dépasse [`CHASE_MAX_HZ`] (la phase reste continue au passage de la mesure).
#[must_use]
pub fn chase_phase(beat_phase: f32, bar_phase: f32, turns_per_beat: f32, bpm: f32) -> (f32, f32) {
    let bpm = if bpm.is_finite() && bpm > 0.0 { bpm } else { 120.0 };
    let per_beat = turns_per_beat.max(1.0).round();
    if per_beat * bpm / 60.0 <= CHASE_MAX_HZ {
        return ((per_beat * beat_phase).fract(), per_beat * bpm / 60.0);
    }
    // Par mesure : au plus `CHASE_MAX_HZ` passages par seconde, au moins un par mesure.
    let bar_s = 240.0 / bpm;
    let per_bar = (CHASE_MAX_HZ * bar_s).floor().max(1.0);
    ((per_bar * bar_phase).fract(), per_bar / bar_s)
}

/// Pertes de fibre : `I·exp(−κ·u_s) + I_bout·exp(−(L_c − u_s)/ℓ)`.
#[must_use]
pub fn fibre(intensity: f32, u_s: f32, length_m: f32, loss: f32, tip: f32) -> f32 {
    if loss <= 0.0 && tip <= 0.0 {
        return intensity;
    }
    intensity * (-loss * u_s.max(0.0)).exp() + tip * (-(length_m - u_s).max(0.0) / TIP_LENGTH_M).exp()
}

/// Ce que lit une couture en un point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeamPoint {
    /// Distance au sternum (m).
    pub u_s: f32,
    /// Longueur de couture `L_c` (m) : la plus grande distance au sternum sur le corps.
    pub length_m: f32,
    /// Masque `m_c`, 0..1.
    pub mask: f32,
}

/// Les signaux de l'image, déjà bornés (`signals.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeamDrive<'a> {
    /// Âges des quatre derniers kicks.
    pub kick_ages: [f32; 4],
    /// Niveau du limiteur, 0..1 : 0 sans spectacle, en respiration ou flashs coupés.
    pub kick_gain: f32,
    /// Spectre lissé, 0..1.
    pub spectrum: &'a [f32; SPECTRUM_BANDS],
    /// Phase du chenillard (tours), pondérée par la confiance dans la grille dans `chase_gain`.
    pub chase_phase: f32,
    /// Part du chenillard, 0..1 (confiance dans la grille).
    pub chase_gain: f32,
    /// Plafond du palier.
    pub i_max: f32,
}

/// L'intensité d'une couture (sans la couleur), bornée par `i_max`.
#[must_use]
pub fn intensity(style: &super::style::Style, point: SeamPoint, drive: &SeamDrive<'_>) -> f32 {
    let g = style.gains;
    let wave = g.kick * drive.kick_gain.clamp(0.0, 1.0) * kick_wave(point.u_s, drive.kick_ages);
    let spectrum = g.spectrum * spectrum_at(point.u_s, point.length_m, drive.spectrum).clamp(0.0, 1.0);
    let chase = g.chase
        * drive.chase_gain.clamp(0.0, 1.0)
        * chase(point.u_s, point.length_m, drive.chase_phase, style.chase_sigma_m);
    let raw = g.rest + wave + spectrum + chase;
    let lit = fibre(raw, point.u_s, point.length_m, g.loss, g.tip);
    (point.mask.clamp(0.0, 1.0) * lit).clamp(0.0, drive.i_max)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::super::style::{STYLE_COUNT, STYLES};
    use super::*;

    const NEVER: [f32; 4] = [60.0; 4];
    const FLAT: [f32; SPECTRUM_BANDS] = [0.0; SPECTRUM_BANDS];

    fn drive(spectrum: &[f32; SPECTRUM_BANDS]) -> SeamDrive<'_> {
        SeamDrive {
            kick_ages: NEVER,
            kick_gain: 0.0,
            spectrum,
            chase_phase: 0.0,
            chase_gain: 0.0,
            i_max: i_max(0),
        }
    }

    #[test]
    fn au_repos_la_couture_reste_lisible() {
        let point = SeamPoint {
            u_s: 0.3,
            length_m: 0.9,
            mask: 1.0,
        };
        let i = intensity(&STYLES[0], point, &drive(&FLAT));
        assert!((i - 0.15).abs() < 1e-6, "{i}");
    }

    /// L'impulsion part du cœur vers les extrémités : à l'âge `a`, le front est à `c·a` du sternum.
    #[test]
    fn l_onde_de_kick_part_du_sternum() {
        let ages = [0.1, 60.0, 60.0, 60.0];
        let peak = (0..100)
            .map(|i| i as f32 * 0.01)
            .max_by(|a, b| kick_wave(*a, ages).total_cmp(&kick_wave(*b, ages)))
            .unwrap_or_default();
        assert!((peak - KICK_SPEED_MPS * 0.1).abs() < 0.011, "front à {peak}");
        assert!(kick_wave(0.3, NEVER) < 1e-6);
    }

    /// Règle 7 : sans le limiteur (spectacle absent, respiration), le kick ne monte pas la luminance d'un pixel.
    #[test]
    fn sans_le_limiteur_le_kick_n_allume_rien() {
        let point = SeamPoint {
            u_s: 0.3,
            length_m: 0.9,
            mask: 1.0,
        };
        let mut d = drive(&FLAT);
        d.kick_ages = [0.1, 0.5, 1.0, 1.5];
        let off = intensity(&STYLES[2], point, &d);
        d.kick_gain = 1.0;
        let on = intensity(&STYLES[2], point, &d);
        assert!((off - 0.15).abs() < 1e-6 && on > off + 0.5, "{off} {on}");
    }

    #[test]
    fn le_chenillard_ne_passe_jamais_plus_de_trois_fois_par_seconde() {
        for bpm in (40..=240).step_by(5) {
            for turns in [1.0, 2.0, 4.0] {
                let (_, hz) = chase_phase(0.3, 0.6, turns, bpm as f32);
                assert!(
                    hz <= CHASE_MAX_HZ + 1e-4 && hz > 0.0,
                    "{bpm} BPM, {turns} tours : {hz} Hz"
                );
            }
        }
    }

    #[test]
    fn la_fibre_s_epuise_et_ressort_au_bout() {
        let s = &STYLES[1];
        let near = fibre(1.0, 0.05, 0.9, s.gains.loss, s.gains.tip);
        let mid = fibre(1.0, 0.6, 0.9, s.gains.loss, s.gains.tip);
        let tip = fibre(1.0, 0.9, 0.9, s.gains.loss, s.gains.tip);
        assert!(near > mid && tip > mid, "{near} {mid} {tip}");
    }

    proptest! {
        /// Luminance bornée avant le bloom, quelles que soient la tenue, la position et les signaux.
        #[test]
        fn la_couture_ne_depasse_jamais_le_plafond(
            style in 0..STYLE_COUNT,
            u in 0.0f32..2.0,
            len in 0.1f32..2.0,
            ages in proptest::array::uniform4(0.0f32..2.0),
            gain in 0.0f32..1.0,
            band in 0.0f32..1.0,
            phase in 0.0f32..1.0,
            level in 0usize..4,
        ) {
            let spectrum = [band; SPECTRUM_BANDS];
            let d = SeamDrive {
                kick_ages: ages,
                kick_gain: gain,
                spectrum: &spectrum,
                chase_phase: phase,
                chase_gain: 1.0,
                i_max: i_max(level),
            };
            let i = intensity(&STYLES[style], SeamPoint { u_s: u, length_m: len, mask: 1.0 }, &d);
            prop_assert!((0.0..=i_max(level) + 1e-6).contains(&i));
        }
    }
}

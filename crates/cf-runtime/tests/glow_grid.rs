//! Un kick à 128 BPM sur la grille de mesure simulée, sans GPU : l'accent lumineux ne doit produire **aucune**
//! transition mesurée (WCAG 2.3.1 : variation ≥ 10 % de la luminance moyenne d'une case), là où l'impulsion brute en
//! produisait deux par kick.
//!
//! La grille modèle le pire contenu : **toutes** les cases de l'écran battent sur le kick, chacune avec la variation
//! [`WORST_RAW_SWING`] sous l'impulsion brute, sur un fond de [`BASE_LUMA`]. En répétition (Xvfb, `demo.ron`, contenu
//! d'avant l'étape 6), la variation médiane par kick des cases les plus vives allait jusqu'à 8,5 % (horizon : soleil,
//! brume, ville au loin) et le plafond s'engageait en continu ; le modèle en prend trois fois plus, sur tout l'écran.
//! Le détecteur est celui du verrou final (`cf_show::limiter::FlashMeter`), seuils inchangés.

use cf_runtime::{audio::FilteredSignals, audio::GLOW_PEAK, audio::KICK_PULSE_TAU_S, audio::KickGlow, audio::KickWave};
use cf_show::limiter::{FlashMeter, LumaFrame};

/// Variation (0..1) d'une case sous l'impulsion brute, au sommet du kick : le pire contenu modélisé.
const WORST_RAW_SWING: f32 = 0.25;
/// Luminance de fond d'une case (0..1) : plus vive que la case la plus vive mesurée en répétition (≈ 0,39).
const BASE_LUMA: f32 = 0.4;

/// Ce que la grille lit du kick : l'impulsion brute (`raw`) ou l'accent lumineux, normalisé à son sommet nominal.
fn simulate(bpm: f64, fps: f64, seconds: f64, raw: bool) -> (u8, u8) {
    let dt = 1.0 / fps;
    let period = 60.0 / bpm;
    let mut wave = KickWave::default();
    let mut glow = KickGlow::default();
    let mut meter = FlashMeter::new();
    let mut next_kick = 0.0;
    let (mut max_transitions, mut max_flashes) = (0, 0);
    let frames = (seconds * fps) as u64;
    for frame in 0..frames {
        let t = frame as f64 * dt;
        // Comme le moteur de routage : l'onde vieillit, puis les kicks de l'image, puis l'accent.
        wave.age(dt as f32);
        if t >= next_kick {
            wave.push();
            next_kick += period;
        }
        let pulse = wave.pulse(KICK_PULSE_TAU_S);
        glow.step(dt as f32, pulse);
        // Les shaders gardent leurs gains `1 + a·pouls` : seul le pouls change. L'accent vaut au plus `GLOW_PEAK`, là
        // où l'impulsion brute vaut 1.
        let accent = if raw { pulse } else { glow.value(1.0) };
        let luma = BASE_LUMA + WORST_RAW_SWING * accent;
        let reading = meter.observe(&LumaFrame::uniform(frame, t, luma, 0.0)).copied();
        if t > 1.0
            && let Some(r) = reading
        {
            max_transitions = max_transitions.max(r.transitions);
            max_flashes = max_flashes.max(r.flashes);
        }
    }
    (max_transitions, max_flashes)
}

#[test]
fn un_kick_a_128_bpm_ne_produit_plus_de_transition_mesuree() {
    for fps in [24.0, 60.0, 144.0] {
        let (transitions, flashes) = simulate(128.0, fps, 10.0, false);
        assert_eq!((transitions, flashes), (0, 0), "accent lumineux à {fps} i/s");
    }
}

#[test]
fn l_impulsion_brute_flashait_sur_la_meme_grille() {
    // Le test mord : le même contenu sur l'impulsion brute fait deux transitions par kick (≥ 2 flashs/s).
    let (transitions, flashes) = simulate(128.0, 60.0, 10.0, true);
    assert!(
        transitions >= 4 && flashes >= 2,
        "{transitions} transitions, {flashes} flashs"
    );
}

#[test]
fn la_marge_tient_jusqu_a_180_bpm() {
    // Un kick plus serré laisse moins de temps à la descente : le sommet réel de l'accent ne doit pas monter.
    for bpm in [90.0, 128.0, 150.0, 174.0, 180.0] {
        assert_eq!(simulate(bpm, 60.0, 10.0, false), (0, 0), "{bpm} BPM");
    }
    // Marge : le sommet nominal fois la variation du pire contenu reste sous la moitié du seuil WCAG.
    const { assert!(GLOW_PEAK * WORST_RAW_SWING < 0.1) };
}

#[test]
fn les_signaux_publient_l_accent_borne() {
    // `FilteredSignals::at_pulse` (démos, captures) pose l'accent au même niveau que l'impulsion, borné au sommet.
    let s = FilteredSignals::at_pulse(1.0);
    assert!((s.kick_pulse() - 1.0).abs() < 1e-6);
    assert!((s.kick_glow() - GLOW_PEAK).abs() < 1e-6);
}

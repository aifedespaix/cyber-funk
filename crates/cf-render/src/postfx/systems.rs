//! Les systèmes du post-process, en `CfSet::Present` : équiper le compositeur, puis recopier chaque image l'état des
//! effets dans ses composants (uniformes d'étalonnage, bloom).

use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use cf_analysis::Section;
use cf_runtime::CurrentShowFx;
use cf_show::limiter::Rgb;

use super::SlitUniforms;
use super::bloom::{bloom_intensity, bloom_mip, bloom_settings, bloom_strength, bloom_tail};
use super::finish::{grain_frame, grain_gain};
use super::slit::SlitInput;
use super::{GradeUniforms, GrainUniforms, LensWeather, PersistUniforms, PostFxSettings, PostFxState, ShotCuts};
use crate::{Compositor, LayerTargets};
use cf_runtime::AudioFeatures;
use cf_runtime::{audio::CalibrationMute as Mute, audio::FilteredSignals, audio::Stage};

/// Aberration chromatique au sommet d'un kick (`pulse × 0.006` de `PostFX.setPulse`).
const KICK_ABERRATION: f32 = 0.006;
/// En respiration, la séparation RVB du kick tombe à presque rien.
const BREATHING_ABERRATION: f32 = 0.1;

/// Pose sur le compositeur ce que le post-process lui demande : uniformes d'étalonnage, tonemapping neutre, dither.
///
/// Une seule fois par compositeur (le filtre `Without<GradeUniforms>` le rend muet ensuite) ; le bloom suit
/// [`PostFxSettings`] dans [`update_postfx`].
pub(super) fn equip_compositor(
    mut commands: Commands,
    compositors: Query<Entity, (With<Compositor>, Without<GradeUniforms>)>,
) {
    for entity in &compositors {
        commands.entity(entity).insert((
            GradeUniforms::default(),
            GrainUniforms::default(),
            PersistUniforms::default(),
            SlitUniforms::default(),
            // Le `NeutralToneMapping` de Sillage est l'opérateur « Khronos PBR Neutral ».
            Tonemapping::KhronosPbrNeutral,
            // Le ciel en dégradé sombre est le premier à se baguer en 8 bits.
            DebandDither::Enabled,
        ));
    }
}

fn to_vec3(rgb: Rgb) -> Vec3 {
    Vec3::new(rgb.r, rgb.g, rgb.b)
}

/// Identifiant d'idée du balayage temporel (budget de mise en scène).
pub const IDEA_SLIT: &str = "rupture:slit-scan";

/// Balayage temporel (DA §5, idée n° 4) : une idée, elle passe par le budget de mise en scène (C9).
#[allow(clippy::too_many_arguments, reason = "les sources de l'image, chacune lue une fois")]
fn step_slit(
    slit: &mut super::slit::SlitScan,
    dt: f32,
    signals: Option<&FilteredSignals>,
    audio: Option<&AudioFeatures>,
    cuts: u64,
    quality: u8,
    allowed: bool,
    mut stage: Option<&mut Stage>,
    forced: Option<f32>,
) -> super::slit::SlitFrame {
    // L'horloge continue : la grille et les kicks ne comptent pas les mêmes temps ; sauter de l'un à l'autre au seuil de
    // confiance laissait un épisode « en cours » des centaines de temps, ou le coupait net.
    let beat = match signals {
        Some(s) => slit.clock.step_signals(s),
        None => slit.clock.beat(),
    };
    let input = SlitInput {
        dt,
        beat,
        z_tr: audio.map_or(0.0, |a| a.z_tr),
        cuts,
        quality,
        allowed,
        forced,
    };
    let bpm = audio.and_then(|a| a.bpm).unwrap_or(120.0);
    slit.update(&input, bpm, &mut |seconds| {
        stage
            .as_deref_mut()
            .is_none_or(|s| s.try_idea(IDEA_SLIT, &[cf_show::stage::FxFamily::PostFx], seconds))
    })
}

/// L'accent du bloom. Le bloom est de la lumière : il respire sur l'accent borné, pas sur l'impulsion brute (le flash
/// du kick, lui, passe par `ShowFx` et son limiteur). Coupé en calibration (`CF_MUTE=bloom`).
fn bloom_accent(signals: Option<&FilteredSignals>, mute: Option<&Mute>) -> f32 {
    if mute.is_some_and(|m| m.bloom) {
        0.0
    } else {
        signals.map_or(0.0, FilteredSignals::kick_glow)
    }
}

/// `x` borné à 0..1, `fallback` s'il n'est pas fini.
fn unit_or(x: f32, fallback: f32) -> f32 {
    if x.is_finite() { x.clamp(0.0, 1.0) } else { fallback }
}

/// L'averse vue par les gouttes sur l'objectif (aucune en calibration, `CF_MUTE=drops`).
fn lens_rain(weather: LensWeather, mute: Option<&Mute>) -> f32 {
    if mute.is_some_and(|m| m.drops) {
        0.0
    } else {
        weather.rain
    }
}

/// Fait avancer les effets du spectacle (et leur limiteur) et les gouttes, puis écrit les uniformes et le bloom du
/// compositeur. Aucune allocation : tout est mis à jour en place.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "un système Bevy lit chaque source dans son propre paramètre"
)]
pub(super) fn update_postfx(
    mut commands: Commands,
    mut state: ResMut<PostFxState>,
    time: Res<Time<Real>>,
    settings: Res<PostFxSettings>,
    weather: Res<LensWeather>,
    show: Option<Res<CurrentShowFx>>,
    audio: Option<Res<AudioFeatures>>,
    signals: Option<Res<FilteredSignals>>,
    targets: Option<Res<LayerTargets>>,
    (cuts, flash): (Option<Res<ShotCuts>>, Option<Res<cf_runtime::FlashBudget>>),
    (mut stage, mute): (Option<ResMut<Stage>>, Option<Res<Mute>>),
    mut compositors: Query<
        (
            Entity,
            &mut GradeUniforms,
            &mut GrainUniforms,
            (&mut PersistUniforms, &mut SlitUniforms),
            Option<&mut Bloom>,
        ),
        With<Compositor>,
    >,
) {
    let now = time.elapsed_secs_f64();
    let dt = state.last_time.map_or(0.0, |last| (now - last).max(0.0) as f32);
    state.last_time = Some(now);

    let pulse = signals.as_deref().map_or(0.0, FilteredSignals::kick_pulse);
    let peak = audio.as_ref().is_some_and(|a| a.section == Section::Peak);
    let show = show.as_deref().map(|current| &current.0);
    let state = &mut *state;
    if let Some(flash) = flash.as_deref() {
        state.show_fx.link(flash.gate());
    }
    state.show_fx.update(show, pulse, peak, now, settings.quality);
    state
        .lens
        .update(lens_rain(*weather, mute.as_deref()), weather.speed_ratio, dt);
    let transient = state
        .transient
        .step(signals.as_deref().map_or(0.0, |s| s.transient_accent), dt);
    state.peak_mix += (f32::from(u8::from(peak)) - state.peak_mix) * (1.0 - (-dt * 2.0).exp());
    let quality = settings.quality;
    // Paliers (DA §3.1, règle 5) : rayons au plein seulement, halation et persistance jusqu'au palier 1.
    let persist = state.persistence.update(
        cuts.as_deref().map_or(0, |c| c.0),
        show.map_or(0.0, |s| s.heat),
        weather.speed_ratio,
        dt,
        // Coupée : la traînée vers le point de fuite recopie les émissifs (voiture, panneaux) en doublons décalés.
        false,
    );

    let slit = step_slit(
        &mut state.slit,
        dt,
        signals.as_deref(),
        audio.as_deref(),
        cuts.as_deref().map_or(0, |c| c.0),
        quality,
        // Coupé, forçage compris : chaque colonne rejoue une image passée, les lumières se répètent en écho (refusé par le
        // propriétaire, comme la persistance et la halation).
        false,
        stage.as_deref_mut(),
        None,
    );
    let fx = &state.show_fx;
    // Respiration : la séparation RVB tombe à presque rien, même celle du kick.
    let base = if show.is_some_and(|s| s.breathing) {
        BREATHING_ABERRATION
    } else {
        1.0
    };
    let size = targets.map_or(UVec2::new(1920, 1080), |t| t.size()).max(UVec2::ONE);
    let strength = bloom_strength(bloom_accent(signals.as_deref(), mute.as_deref()));
    let gain = unit_or(settings.bloom_gain, 1.0);
    let mip = bloom_mip(size.y, settings.bloom_divisor);

    let mist = unit_or(settings.mist, 0.0);
    // Coupée : ses 8 échantillons en anneau dessinent 8 copies décalées des hautes lumières (effet de duplication).
    let halation = 0.0;
    // Coupés : leurs 10 prises vers la source dessinent 10 copies des phares et des lettres (refusé par le propriétaire).
    let rays = 0.0;
    for (entity, mut grade, mut grain, (mut persistence, mut slit_uniforms), bloom) in &mut compositors {
        let next = SlitUniforms {
            amount: slit.amount,
            max_delay: slit.max_delay,
            head: slit.head,
            capture: u32::from(slit.capture),
        };
        if *slit_uniforms != next {
            *slit_uniforms = next;
        }
        *grain = GrainUniforms {
            gain: grain_gain(state.peak_mix),
            frame: grain_frame(now),
            ..*grain
        };
        *persistence = PersistUniforms {
            decay: persist.decay,
            zeta: persist.zeta,
            reset: persist.reset,
            enabled: f32::from(u8::from(persist.enabled)),
            parity: persistence.parity ^ 1,
            ..*persistence
        };
        *grade = GradeUniforms {
            aberration: pulse * KICK_ABERRATION * base + fx.split(),
            // L'horloge longue reste en `f64` ; le shader n'en veut que la partie fractionnaire.
            time: now.fract() as f32,
            halation,
            rays,
            glitch: fx.glitch(),
            transient,
            lens: state.lens.amount,
            rain_time: state.lens.rain_time as f32,
            aspect: size.x as f32 / size.y as f32,
            // Seuls chemins de lumière plein écran : les sorties du limiteur photosensible.
            flash: fx.flash(),
            flash_color: to_vec3(fx.flash_color()),
            sweep: fx.sweep(),
            sweep_color: to_vec3(fx.sweep_color()),
            sweep_pos: fx.sweep_pos(),
            contrast: fx.contrast(),
            saturation: fx.saturation(),
            slow: fx.slow(),
            // Flou radial du ralenti coupé : ses 4 prises sont elles aussi des copies décalées.
            blur: 0.0,
            ..*grade
        };
        match (settings.bloom, bloom) {
            (true, Some(mut bloom)) => {
                bloom.intensity = bloom_intensity(strength) * gain;
                bloom.low_frequency_boost = bloom_tail(mist);
                if bloom.max_mip_dimension != mip {
                    bloom.max_mip_dimension = mip;
                }
            }
            // Bascules seulement : pas de commande en régime établi.
            (true, None) => {
                let mut bloom = bloom_settings(strength, mip);
                bloom.intensity *= gain;
                bloom.low_frequency_boost = bloom_tail(mist);
                commands.entity(entity).insert(bloom);
            }
            (false, Some(_)) => {
                commands.entity(entity).remove::<Bloom>();
            }
            (false, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::postfx::slit::SlitScan;

    /// Revue C8-C9 : un épisode déclenché sur la grille (500 temps) puis lu sur les kicks (40 temps) quand la confiance
    /// hésite restait « en cours » jusqu'à ce que les kicks rattrapent la grille (des minutes de capture, aucun nouvel
    /// épisode). Avec l'horloge continue, il finit à l'heure.
    #[test]
    fn le_balayage_finit_a_l_heure_quand_la_confiance_hesite() {
        let mut slit = SlitScan::default();
        let dt = 1.0 / 60.0;
        let (mut started, mut late) = (false, 0);
        for i in 0..(60 * 40) {
            let t = f64::from(i) * f64::from(dt);
            let trust = if t < 3.0 || (t * 2.0).floor() as i64 % 2 == 0 {
                0.9
            } else {
                0.3
            };
            let mut signals = FilteredSignals::default();
            signals.grid_beat = 500.0 + t * 2.0;
            signals.kick_beat = 40.0 + t * 2.0;
            signals.grid_trust = trust;
            let features = cf_analysis::AudioFeatures {
                bpm: Some(120.0),
                z_tr: if t < 3.0 { 3.0 } else { 0.0 },
                ..cf_analysis::AudioFeatures::default()
            };
            let audio = AudioFeatures(features);
            let frame = step_slit(&mut slit, dt, Some(&signals), Some(&audio), 0, 0, true, None, None);
            started |= frame.capture;
            if t > 20.0 && frame.capture {
                late += 1;
            }
        }
        assert!(started, "le balayage n'est jamais parti");
        assert_eq!(late, 0, "capture encore en cours après 20 s");
    }
}

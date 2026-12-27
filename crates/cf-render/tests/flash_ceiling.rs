//! Le verrou final mesuré dans une vraie `App`, sans GPU : la carte graphique est simulée (pente par pixel d'après les
//! uniformes posés sur le compositeur, grille déposée dans la boîte aux lettres avec deux images de retard).
//!
//! Ce que ces tests tiennent : la boucle mesure → plafond → uniformes → image suivante ; un stroboscope plein écran
//! est ramené à au plus 3 flashs par seconde glissante ; le budget refuse les départs pendant le plafonnement ; une
//! image calme n'est jamais touchée. Le rendu réel (shaders, lecture asynchrone) est vérifié sous Xvfb.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::collections::VecDeque;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use cf_render::{Compositor, FloatingOrigin, LayersPlugin, PostFxPlugin};
use cf_render::{postfx::CeilingStamp, postfx::CeilingUniforms, postfx::FinalLock};
use cf_runtime::{CorePlugin, CurrentShowFx, FlashBudget, ShowFxInput};
use cf_show::limiter::ceiling::{ceiling_pixel, cell_hold};
use cf_show::limiter::meter::{DARK_LIMIT, FLASH_DELTA, Zigzag};
use cf_show::limiter::{FlashPriority, LumaFrame};

const FRAME: Duration = Duration::from_micros(16_667);
/// Retard simulé de la lecture GPU (images).
const LAG: u64 = 2;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), CorePlugin))
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_resource::<FloatingOrigin>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
        .insert_resource(CurrentShowFx(ShowFxInput {
            flashes: true,
            breathing: false,
            heat: 0.0,
            time_scale: 1.0,
            cue_seq: 0,
            fx_rgb_split: 0.0,
            fx_flash: 1.0,
            drop: None,
        }))
        .add_plugins((
            LayersPlugin {
                fallback_size: UVec2::new(64, 36),
            },
            PostFxPlugin,
        ));
    app.update();
    app
}

/// La carte graphique simulée : applique la pente des uniformes à l'image d'entrée, et livre la mesure en retard.
struct FakeGpu {
    out: Option<f32>,
    in_flight: VecDeque<LumaFrame>,
    outputs: Vec<(f64, f32)>,
}

impl FakeGpu {
    fn frame(&mut self, app: &mut App, input: f32) -> f32 {
        // Les mesures des images `≤ courante − LAG` arrivent avant la décision de l'image.
        let current = app.world().resource::<FinalLock>().frame() + 1;
        while self.in_flight.front().is_some_and(|f| f.frame + LAG <= current) {
            let f = self.in_flight.pop_front().unwrap();
            app.world().resource::<FinalLock>().inbox().push(&f);
        }
        app.update();
        let (uniforms, stamp) = app
            .world_mut()
            .query_filtered::<(&CeilingUniforms, &CeilingStamp), With<Compositor>>()
            .single(app.world())
            .map(|(u, s)| (*u, *s))
            .expect("un compositeur équipé");
        assert_eq!(stamp.frame, current);
        let step = (uniforms.enabled > 0.5).then_some(uniforms.max_step);
        let prev = self.out.unwrap_or(input);
        let out = ceiling_pixel([prev; 3], [input; 3], cell_hold([input, 0.0], [prev, 0.0], step))[0];
        self.out = Some(out);
        self.in_flight
            .push_back(LumaFrame::uniform(stamp.frame, stamp.t, out, 0.0));
        self.outputs.push((stamp.t, out));
        out
    }
}

fn fake() -> FakeGpu {
    FakeGpu {
        out: None,
        in_flight: VecDeque::new(),
        outputs: Vec::new(),
    }
}

/// Plus grand nombre de transitions WCAG de la sortie sur une seconde glissante (vérité terrain indépendante).
fn max_transitions(outputs: &[(f64, f32)]) -> usize {
    let mut zig = Zigzag::new();
    let at: Vec<f64> = outputs
        .iter()
        .filter(|(_, y)| zig.push(*y, FLASH_DELTA, Some(DARK_LIMIT)).is_some())
        .map(|(t, _)| *t)
        .collect();
    (0..at.len())
        .map(|i| at[i..].iter().take_while(|&&t| t - at[i] < 1.0).count())
        .max()
        .unwrap_or(0)
}

#[test]
fn un_stroboscope_plein_ecran_est_plafonne_a_trois_flashs() {
    let mut app = app();
    let mut gpu = fake();
    let mut held = false;
    for i in 0..600 {
        // 15 Hz noir / blanc : 30 transitions par seconde en entrée.
        let input = if (i / 2) % 2 == 0 { 0.0 } else { 1.0 };
        gpu.frame(&mut app, input);
        let lock = app.world().resource::<FinalLock>();
        if lock.status().level >= 1.0 {
            let gate = app.world().resource::<FlashBudget>().gate().clone();
            // Le budget ne sert aucun jeton pendant le plafonnement, même au rang du drop.
            held |= !gate.available(FlashPriority::Drop);
        }
    }
    let worst = max_transitions(&gpu.outputs);
    assert!(worst <= 7, "{worst} transitions en une seconde (> 3 flashs)");
    assert!(held, "le budget est retenu pendant le plafonnement");
    let lock = app.world().resource::<FinalLock>();
    assert!(lock.status().measuring && lock.status().lag_frames <= LAG);
    let report = lock.last_report().expect("un bilan flash.measured");
    assert!(report.ducked && report.flashes >= 2, "{report:?}");
}

#[test]
fn une_image_calme_n_est_jamais_touchee() {
    let mut app = app();
    let mut gpu = fake();
    for i in 0..300 {
        let input = 0.3 + 0.04 * (i as f32 * 0.1).sin();
        let out = gpu.frame(&mut app, input);
        assert!((out - input).abs() < 1e-6, "image {i} modifiée");
    }
    let lock = app.world().resource::<FinalLock>();
    assert_eq!(lock.status().level, 0.0);
    assert!(lock.last_report().is_none());
}

#[test]
fn sans_mesure_le_verrou_reste_libre() {
    // Sans carte graphique (aucune lecture), rien ne s'engage : pas de « mesure aveugle » avant la première mesure.
    let mut app = app();
    for _ in 0..120 {
        app.update();
    }
    let status = *app.world().resource::<FinalLock>().status();
    assert!(!status.measuring && !status.blind && status.level == 0.0, "{status:?}");
}

//! Les bornes de la caméra : propriétés du suivi, tremblement, et une session de 10 minutes avec tout le catalogue.

use bevy::math::{DVec3, Quat, Vec3};
use cf_render::CameraPose;

use super::*;
use crate::director::CinemaDirector;
use crate::rng::CinemaRng;
use crate::shots;
use crate::testkit::{BoxCity, DT, Sim, TEN_MINUTES};
use crate::types::TransitionKind;
use crate::world::CinemaFrame;

/// Marge numérique des mesures (°/s, °/s²) : l'intégration est en `f32`.
const RATE_EPS: f32 = 0.05;
const ACCEL_EPS: f32 = 1.0;

/// Mesure les bornes sur une suite de poses de base ; les images de coupe, de recalage et d'éclair ne sont pas mesurées.
#[derive(Default)]
struct Meter {
    prev: Option<Quat>,
    prev_omega: Option<Vec3>,
    max_rate: f32,
    max_accel: f32,
    measured: u32,
}

impl Meter {
    fn push(&mut self, rotation: Quat, step: RotationStep, dt: f32) {
        match step {
            RotationStep::Snapped => {
                // Recalage : la vitesse repart de zéro.
                self.prev = Some(rotation);
                self.prev_omega = Some(Vec3::ZERO);
                return;
            }
            RotationStep::Burst => {
                // Éclair : non mesuré, mais sa vitesse sert de référence à l'image suivante.
                self.prev_omega = self.prev.map(|p| measured_omega(p, rotation, dt));
                self.prev = Some(rotation);
                return;
            }
            RotationStep::Bounded => {}
        }
        if let Some(prev) = self.prev {
            let omega = measured_omega(prev, rotation, dt);
            self.max_rate = self.max_rate.max(omega.length().to_degrees());
            if let Some(before) = self.prev_omega {
                self.max_accel = self.max_accel.max(((omega - before) / dt).length().to_degrees());
                self.measured += 1;
            }
            self.prev_omega = Some(omega);
        }
        self.prev = Some(rotation);
    }

    fn check(&self, tuning: &MotionTuning) {
        assert!(self.measured > 100, "trop peu de mesures : {}", self.measured);
        assert!(
            self.max_rate <= tuning.max_rate_deg + RATE_EPS,
            "vitesse angulaire {:.2}°/s",
            self.max_rate
        );
        assert!(
            self.max_accel <= tuning.max_accel_deg + ACCEL_EPS,
            "accélération angulaire {:.2}°/s²",
            self.max_accel
        );
    }
}

#[test]
fn le_suivi_borne_une_cible_qui_saute_partout() {
    let tuning = MotionTuning::default();
    let mut limiter = AngularLimiter::default();
    let mut rng = CinemaRng::new(7);
    let mut meter = Meter::default();
    let mut target = Quat::IDENTITY;
    for i in 0..20_000 {
        // Toutes les 30 images, la cible tourne de 0 à 50° (sous le seuil de recalage) ; cadence variable.
        if i % 30 == 0 {
            let axis = Vec3::new(rng.next_f32() - 0.5, rng.next_f32() - 0.5, rng.next_f32() - 0.5);
            let angle = rng.next_f32() * 50f32.to_radians();
            target = (Quat::from_axis_angle(axis.normalize_or(Vec3::Y), angle) * target).normalize();
        }
        let dt = 1.0 / (30.0 + 210.0 * rng.next_f32());
        let step = limiter.step(target, dt, &tuning, &mut || true);
        meter.push(limiter.rotation(), step, dt);
    }
    meter.check(&tuning);
    // Il finit par rejoindre la cible.
    for _ in 0..600 {
        limiter.step(target, DT, &tuning, &mut || true);
    }
    assert!(angle_between(limiter.rotation(), target) < 1e-3);
}

#[test]
fn un_panoramique_regulier_est_suivi_sans_retard() {
    let tuning = MotionTuning::default();
    let mut limiter = AngularLimiter::default();
    let rate = 30f32.to_radians();
    let mut t = 0.0f32;
    for _ in 0..600 {
        t += DT;
        limiter.step(Quat::from_rotation_y(rate * t), DT, &tuning, &mut || true);
    }
    let lag = angle_between(limiter.rotation(), Quat::from_rotation_y(rate * t)).to_degrees();
    assert!(lag < 0.5, "retard {lag:.2}°");
}

#[test]
fn le_panoramique_eclair_est_borne_en_vitesse_et_en_duree() {
    let tuning = MotionTuning::default();
    let mut limiter = AngularLimiter::default();
    limiter.start_burst(&tuning);
    let target = Quat::from_rotation_y(55f32.to_radians());
    let (mut burst_s, mut peak) = (0.0f32, 0.0f32);
    for _ in 0..120 {
        let before = limiter.rotation();
        if limiter.step(target, DT, &tuning, &mut || true) == RotationStep::Burst {
            burst_s += DT;
        }
        peak = peak.max(measured_omega(before, limiter.rotation(), DT).length().to_degrees());
    }
    assert!(burst_s <= tuning.burst_s + DT, "éclair de {burst_s} s");
    assert!(
        peak <= tuning.burst_rate_deg + RATE_EPS && peak > tuning.max_rate_deg,
        "{peak}°/s"
    );
}

#[test]
fn la_focale_est_bornee_et_ralentit_pendant_un_panoramique() {
    let tuning = MotionTuning::default();
    let mut fov = FovLimiter::default();
    fov.snap(60.0);
    let mut prev = fov.fov();
    for _ in 0..60 {
        fov.step(100.0, DT, false, false, &tuning);
        assert!((fov.fov() - prev) / DT <= tuning.fov_rate_deg + 1e-3);
        prev = fov.fov();
    }
    fov.step(20.0, DT, true, false, &tuning);
    assert!((prev - fov.fov()) / DT <= tuning.fov_rate_while_pan_deg + 1e-3);
}

#[test]
fn le_tremblement_reste_dans_ses_bornes_et_se_coupe() {
    let tuning = ShakeTuning::default();
    let mut trauma = Trauma::default();
    let mut rng = CinemaRng::new(3);
    let (mut max_rot, mut max_shift) = (0.0f32, 0.0f32);
    for i in 0..36_000 {
        let kick = if i % 14 == 0 { 1.0 + rng.next_f32() * 3.0 } else { 0.0 };
        trauma.step(kick, true, DT, &tuning);
        let o = trauma.offset(f64::from(i) * f64::from(DT), &tuning);
        max_rot = max_rot.max(o.rotation.length().to_degrees());
        max_shift = max_shift.max(o.shift.length());
    }
    assert!(
        max_rot <= tuning.max_rotation_deg + 1e-4 && max_rot > 0.05,
        "{max_rot}°"
    );
    assert!(max_shift <= tuning.max_shift_m + 1e-6, "{max_shift} m");
    // Coupé : la porte se ferme en 0,1 s, aucun kick ne rajoute de trauma.
    for i in 0..12 {
        trauma.step(1.0, false, DT, &tuning);
        let _ = trauma.offset(f64::from(i), &tuning);
    }
    assert_eq!(trauma.offset(1.0, &tuning), ShakeOffset::default());
}

#[test]
fn au_dessus_de_170_bpm_ni_tremblement_ni_coup_de_focale() {
    let mut finish = CameraFinish::default();
    let pose = CameraPose::default();
    let mut input = FinishInput {
        dt: DT,
        bpm: Some(175.0),
        ..FinishInput::default()
    };
    for i in 0..120 {
        input.time = f64::from(i) * f64::from(DT);
        input.kick = if i % 10 == 0 { 1.0 } else { 0.0 };
        input.fov_kick = 1.0;
        let out = *finish.apply(&pose, &input);
        assert!(angle_between(out.rotation, pose.rotation) < 1e-6);
        assert!((out.fov_deg - pose.fov_deg).abs() < 1e-4);
    }
}

#[test]
fn le_coup_de_focale_est_borne_a_deux_degres() {
    let mut finish = CameraFinish::default();
    let pose = CameraPose::default();
    let input = FinishInput {
        dt: DT,
        fov_kick: 5.0,
        bpm: Some(128.0),
        ..FinishInput::default()
    };
    let out = *finish.apply(&pose, &input);
    assert!(out.fov_deg - pose.fov_deg <= FOV_PUNCH_MAX_DEG + 1e-4);
    // L'accent de quartier passe par les bornes : au plus 20°/s, plafonné à 6°.
    let mut input = FinishInput {
        dt: DT,
        accent_fov_deg: 40.0,
        ..FinishInput::default()
    };
    let mut prev = finish.base().fov_deg;
    for i in 0..300 {
        input.time = f64::from(i) * f64::from(DT);
        finish.apply(&pose, &input);
        assert!((finish.base().fov_deg - prev) / DT <= 20.0 + 1e-3);
        prev = finish.base().fov_deg;
    }
    assert!((prev - pose.fov_deg - ACCENT_FOV_MAX_DEG).abs() < 0.05, "{prev}");
}

/// Le critère d'acceptation de C9 : tout le catalogue, une soirée simulée de 10 minutes, la vitesse et l'accélération
/// angulaires de la caméra bornées hors coupes (et hors panoramiques éclair, qui ont leur propre borne).
#[test]
fn dix_minutes_de_catalogue_vitesse_et_acceleration_angulaires_bornees() {
    let mut sim = Sim::new(true);
    let mut director = CinemaDirector::new(shots::catalog(), false, 11);
    let mut finish = CameraFinish::default();
    let city = BoxCity;
    let start = CameraPose {
        position: sim.world.car + DVec3::new(0.0, 3.0, 8.0),
        ..CameraPose::default()
    };
    director.start(&start, &CinemaFrame::new(&sim.world, &city, &[]));
    let tuning = MotionTuning::default();
    let mut meter = Meter::default();
    let (mut cuts, mut was_whip, mut prev_count) = (director.stats().cuts, false, sim.world.beat.count);
    let mut burst_frames = 0u32;
    let mut max_burst_frames = 0u32;
    while sim.world.time < TEN_MINUTES {
        sim.step();
        let frame = CinemaFrame::new(&sim.world, &city, &[]);
        let target = *director.update(&frame);
        let stats = director.stats();
        let whip = director.transition() == Some(TransitionKind::Whip);
        let input = FinishInput {
            dt: frame.dt,
            time: frame.time,
            cut: stats.cuts != cuts,
            whip: whip && !was_whip,
            kick: if frame.beat.count == prev_count { 0.0 } else { 1.0 },
            car_shake: director.take_shake(),
            fov_kick: frame.beat.pulse,
            bpm: frame.beat.bpm,
            drop_now: frame.show.drop_now,
            ..FinishInput::default()
        };
        was_whip = whip;
        prev_count = frame.beat.count;
        finish.apply_with(&target, &input, &mut || director.try_cut(frame.time));
        cuts = director.stats().cuts;
        let step = finish.last_step();
        if step == RotationStep::Burst {
            burst_frames += 1;
            max_burst_frames = max_burst_frames.max(burst_frames);
        } else {
            burst_frames = 0;
        }
        meter.push(finish.base().rotation, step, frame.dt);
    }
    meter.check(&tuning);
    let f = finish.stats();
    assert!(f.cuts > 20, "{f:?}");
    // Un recalage est une coupe de fait : il est passé par le plafond de cadence du réalisateur, compté dans ses coupes.
    assert!(u64::from(director.stats().cuts) >= f.snaps, "{f:?}");
    assert!(
        max_burst_frames as f32 * DT <= tuning.burst_s + DT,
        "éclair de {max_burst_frames} images"
    );
    println!(
        "C9 caméra 10 min : {f:?}, ω max {:.1}°/s, α max {:.1}°/s²",
        meter.max_rate, meter.max_accel
    );
}

/// Revue C8-C9 : une pose voulue ou un kick non finis ne rendent jamais la caméra NaN (un NaN dans `trauma` ou un
/// recalage sur une pose NaN restait jusqu'à la coupe suivante, ou pour toujours).
#[test]
fn un_nan_en_entree_ne_rend_pas_la_camera_nan() {
    let mut finish = CameraFinish::default();
    let good = CameraPose::default();
    let bad = CameraPose {
        rotation: Quat::from_xyzw(f32::NAN, 0.0, 0.0, 1.0),
        fov_deg: f32::NAN,
        ..CameraPose::default()
    };
    let input = |cut: bool, kick: f32| FinishInput {
        dt: DT,
        cut,
        kick,
        accent_fov_deg: f32::NAN,
        bpm: Some(120.0),
        ..FinishInput::default()
    };
    finish.apply(&good, &input(false, 0.0));
    for i in 0..120 {
        let target = if i % 3 == 0 { &bad } else { &good };
        let out = *finish.apply(target, &input(i % 5 == 0, if i % 2 == 0 { f32::NAN } else { 1.0 }));
        assert!(
            out.rotation.is_finite() && out.position.is_finite() && out.fov_deg.is_finite(),
            "image {i} : {out:?}"
        );
    }
    assert!(finish.trauma().is_finite());
}

//! Les touches et la souris du garage : elles ne font qu'écrire [`Bench`], la caméra et les ordres de vol.
//!
//! Les lettres sont lues telles qu'elles sont **imprimées** sur le clavier (`Key`), pas à leur place physique
//! (`KeyCode`) : `A` est la touche marquée A en AZERTY comme en QWERTY. Les chiffres, eux, se lisent à leur place : en
//! AZERTY ils n'existent qu'avec Majuscule.

use bevy::input::keyboard::Key;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use cf_render::palette::PRESETS;
use cf_runtime::{ManualDrive, ManualOrder};
use cf_world_neon::car::CarVariant;

use crate::bench::{Bench, Decor, SPEEDS, toggle_flight};
use crate::camera::{Rig, VIEWS};

/// Rotation par pixel de souris, rad, et par seconde de flèche tenue, rad/s.
const MOUSE_RAD_PER_PX: f32 = 0.005;
const ARROW_RAD_PER_S: f32 = 1.4;
/// Décalage par pixel de souris, part de la distance.
const PAN_PER_PX: f32 = 0.0012;
/// Zoom par seconde de touche tenue, en crans de molette.
const ZOOM_PER_S: f32 = 8.0;
/// Écart minimal entre deux changements de décor ou de lampe, s : marteler la touche ne fait jamais trois sauts de
/// lumière plein écran par seconde (règle 7 ; le verrou final reste derrière).
const CUT_GAP_S: f32 = 0.5;

/// Les vues, à leur place sur la rangée des chiffres et sur le pavé numérique.
const VIEW_KEYS: [(KeyCode, KeyCode); VIEWS.len()] = [
    (KeyCode::Digit1, KeyCode::Numpad1),
    (KeyCode::Digit2, KeyCode::Numpad2),
    (KeyCode::Digit3, KeyCode::Numpad3),
    (KeyCode::Digit4, KeyCode::Numpad4),
    (KeyCode::Digit5, KeyCode::Numpad5),
    (KeyCode::Digit6, KeyCode::Numpad6),
    (KeyCode::Digit7, KeyCode::Numpad7),
    (KeyCode::Digit8, KeyCode::Numpad8),
    (KeyCode::Digit9, KeyCode::Numpad9),
    (KeyCode::Digit0, KeyCode::Numpad0),
];

fn is_letter(key: &Key, letter: &str) -> bool {
    matches!(key, Key::Character(c) if c.eq_ignore_ascii_case(letter))
}

fn flip(value: &mut bool) {
    *value = !*value;
}

/// Une lettre et le bouton qu'elle change.
type Toggle = (&'static str, fn(&mut Bench));

/// `CfSet::Input` : le clavier.
pub(crate) fn keyboard(
    time: Res<Time>,
    letters: Res<ButtonInput<Key>>,
    places: Res<ButtonInput<KeyCode>>,
    mut bench: ResMut<Bench>,
    mut manual: ResMut<ManualDrive>,
    mut rig: ResMut<Rig>,
    mut last_cut_s: Local<f32>,
) {
    let hit = |letter: &str| letters.get_just_pressed().any(|key| is_letter(key, letter));
    let held = |letter: &str| letters.get_pressed().any(|key| is_letter(key, letter));
    let axis = |plus: bool, minus: bool| f32::from(i8::from(plus) - i8::from(minus));

    // `Q` pour les mains posées sur ZQSD, `A` pour celles sur WASD.
    let steer = axis(held("d"), held("a") || held("q"));
    let brake = held("s");
    if bench.steer.to_bits() != steer.to_bits() || bench.brake != brake {
        bench.steer = steer;
        bench.brake = brake;
    }

    let toggles: [Toggle; 13] = [
        ("m", |b| flip(&mut b.autopilot)),
        ("v", |b| b.speed = (b.speed + 1) % SPEEDS.len()),
        ("c", |b| flip(&mut b.driver)),
        ("x", |b| {
            b.variant = match b.variant {
                CarVariant::Dirty => CarVariant::Cyber,
                CarVariant::Cyber => CarVariant::Dirty,
            }
        }),
        ("l", |b| flip(&mut b.headlights)),
        ("n", |b| flip(&mut b.beam)),
        ("o", |b| flip(&mut b.present)),
        ("r", |b| flip(&mut b.rain)),
        ("k", |b| flip(&mut b.kick)),
        ("f", |b| flip(&mut b.flashes)),
        ("p", |b| b.theme = (b.theme + 1) % PRESETS.len()),
        // Pas `+` et `-` : sur un clavier français, `-` est aussi la touche 6, celle d'une vue.
        ("w", |b| b.nudge_bpm(4.0)),
        ("z", |b| b.nudge_bpm(-4.0)),
    ];
    for (letter, change) in toggles {
        if hit(letter) {
            change(&mut bench);
        }
    }
    if places.just_pressed(KeyCode::F1) {
        flip(&mut bench.help);
    }

    let now = time.elapsed_secs();
    let (decor, lamp) = (hit("e"), hit("b"));
    if (decor || lamp) && now - *last_cut_s >= CUT_GAP_S {
        *last_cut_s = now;
        if lamp {
            flip(&mut bench.lamp);
        }
        if decor {
            bench.decor = match bench.decor {
                Decor::Studio => Decor::Road,
                Decor::Road => Decor::City,
                Decor::City => Decor::Studio,
            };
        }
    }

    if hit("h") {
        toggle_flight(&mut manual);
    }
    let orders = [
        ("u", ManualOrder::Up),
        ("j", ManualOrder::Down),
        ("g", ManualOrder::RollRight),
        ("y", ManualOrder::SpinRight),
        ("i", ManualOrder::Backflip),
    ];
    for (letter, order) in orders {
        if hit(letter) {
            manual.push(order);
        }
    }

    for (index, (row, pad)) in VIEW_KEYS.into_iter().enumerate() {
        if places.just_pressed(row) || places.just_pressed(pad) {
            rig.select(index);
        }
    }
    if hit("t") {
        rig.toggle_turntable();
    }
    let dt = time.delta_secs();
    let turn = Vec2::new(
        axis(places.pressed(KeyCode::ArrowLeft), places.pressed(KeyCode::ArrowRight)),
        axis(places.pressed(KeyCode::ArrowUp), places.pressed(KeyCode::ArrowDown)),
    );
    if turn != Vec2::ZERO {
        let step = turn * ARROW_RAD_PER_S * dt;
        rig.turn(step.x, step.y);
    }
    let zoom = axis(places.pressed(KeyCode::PageUp), places.pressed(KeyCode::PageDown));
    if zoom.abs() > 0.0 {
        rig.zoom(zoom * ZOOM_PER_S * dt);
    }
}

/// `CfSet::Input` : la souris. Bouton gauche : tourner ; bouton droit : déplacer ; molette : zoomer.
pub(crate) fn mouse(
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    mut rig: ResMut<Rig>,
) {
    let delta = motion.delta;
    if delta != Vec2::ZERO {
        if buttons.pressed(MouseButton::Left) {
            rig.turn(delta.x * MOUSE_RAD_PER_PX, delta.y * MOUSE_RAD_PER_PX);
        } else if buttons.pressed(MouseButton::Right) {
            rig.pan(delta.x * PAN_PER_PX, delta.y * PAN_PER_PX);
        }
    }
    if scroll.delta.y.abs() > 0.0 {
        let steps = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / 100.0,
        };
        rig.zoom(steps);
    }
}

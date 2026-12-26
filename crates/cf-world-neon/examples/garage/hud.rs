//! L'aide à l'écran : une ligne par touche, avec l'état de ce qu'elle commande.
//!
//! Du texte dans la surcouche 2D du rig, comme les titres du show : ni bloom, ni étalonnage.

use std::fmt::Write as _;

use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::text::FontSource;
use bevy::window::PrimaryWindow;
use cf_render::OverlayLayer;
use cf_render::palette::{PRESETS, preset_name};
use cf_runtime::{LockFeedback, ManualDrive};
use cf_world_neon::rider::gearbox::Gear;

use crate::bench::{Bench, Decor, SPEEDS};
use crate::camera::Rig;
use crate::facts::{Facts, Probe};

/// Taille du texte et marge au bord, px.
const FONT_PX: f32 = 13.0;
const MARGIN_PX: f32 = 10.0;
/// Largeur du fond : la plus longue ligne (56 signes), à 0,6 em par signe.
const PANEL_PX: Vec2 = Vec2::new(56.0 * FONT_PX * 0.602 + 2.0 * MARGIN_PX, 436.0);
/// Cadence de l'affichage, s : les nombres restent lisibles.
const REFRESH_S: f32 = 0.2;

/// Un élément de l'aide.
#[derive(Component, Debug)]
pub(crate) struct Hud;

/// `Startup` : le texte et son fond.
pub(crate) fn spawn_hud(mut commands: Commands, server: Res<AssetServer>) {
    commands.spawn((
        Name::new("aide"),
        Hud,
        OverlayLayer,
        Text2d::new(""),
        TextFont {
            font: FontSource::from(server.load::<Font>("fonts/DejaVuSansMono-Bold.ttf")),
            font_size: FontSize::Px(FONT_PX),
            ..default()
        },
        TextColor(Color::srgb(0.86, 0.9, 0.95)),
        Anchor::TOP_LEFT,
        Transform::from_xyz(0.0, 0.0, 1.0),
    ));
    commands.spawn((
        Name::new("aide : fond"),
        Hud,
        OverlayLayer,
        Sprite::from_color(Color::srgba(0.0, 0.0, 0.0, 0.66), PANEL_PX),
        Anchor::TOP_LEFT,
        Transform::default(),
    ));
}

const fn on_off(on: bool) -> &'static str {
    if on { "oui" } else { "non" }
}

fn gear_name(gear: Option<Gear>) -> String {
    match gear {
        None => "-".into(),
        Some(Gear::Neutral) => "point mort".into(),
        Some(Gear::Reverse) => "marche arrière".into(),
        Some(Gear::Forward(n)) => format!("{n}"),
    }
}

/// Le texte de l'aide. Écrire dans une `String` n'échoue pas : les `Result` de `writeln!` sont ignorés.
fn write_help(out: &mut String, bench: &Bench, rig: &Rig, floor: u8, held: bool, facts: &Facts) {
    out.clear();
    let mut line = |key: &str, what: &str, state: &str| {
        let _ = writeln!(out, "{key:<8}{what:<24}{state}");
    };
    line("1..9 0", "vue", rig.name());
    line("souris", "gauche tourne, droit déplace, molette zoome", "");
    line("T", "plateau tournant", on_off(rig.turntable));
    let decor = match bench.decor {
        Decor::Studio => "studio",
        Decor::Road => "route",
        Decor::City => "ville",
    };
    line("E", "décor", decor);
    let lamp = match (bench.decor, bench.lamp) {
        (Decor::Studio, true) => "oui (absente du show)",
        (Decor::Studio, false) => "non",
        _ => "studio seulement",
    };
    line("B", "lampe du studio", lamp);
    line("X", "voiture", facts.variant.label());
    let driver = match (facts.driver_shown, bench.driver) {
        (true, _) => "visible",
        (false, false) => "caché",
        (false, true) => "aucun sur cette voiture",
    };
    line("C", "conducteur", driver);
    let degrees = format!(
        "{:+.0}° clignotant {}",
        -facts.wheel_rad.to_degrees(),
        on_off(facts.blink > 0.05)
    );
    line("A Q / D", "volant + clignotant", &degrees);
    line("S", "frein", &format!("{:.0} %", facts.brake * 100.0));
    let speed = if bench.autopilot {
        "au gré du pilote"
    } else {
        SPEEDS.get(bench.speed).map_or("", |s| s.0)
    };
    line("V", "allure", &format!("{speed} ({:.0} km/h)", facts.speed_mps * 3.6));
    line("", "rapport engagé", &gear_name(facts.gear));
    line("M", "pilote automatique", on_off(bench.autopilot));
    line("H", "décoller / se poser", flight_name(facts.hover));
    line("U / J", "étage + / -", &format!("{floor} ({:.1} m)", facts.altitude_m));
    line("G Y I", "tonneau, vrille, salto", "en vol, pilote manuel");
    line("L", "phares", on_off(bench.headlights));
    line("N", "faisceau traversé", on_off(bench.beam));
    line("O", "voiture présente", on_off(bench.present));
    line(
        "R",
        "pluie",
        &format!("{} ({:.0} %)", on_off(bench.rain), facts.rain * 100.0),
    );
    let theme = PRESETS.get(bench.theme).map_or("", |p| preset_name(*p));
    line(
        "P",
        "palette",
        &format!("{theme}{}", if facts.fading { " (fondu)" } else { "" }),
    );
    line("K", "kick simulé", on_off(bench.kick));
    line("W / Z", "tempo + / -", &format!("{:.0} BPM", bench.bpm));
    let flashes = match (bench.flashes, held) {
        (false, _) => "coupés",
        (true, false) => "autorisés",
        (true, true) => "retenus par le verrou",
    };
    line("F", "flashs", flashes);
    line("", "éclat accordé au kick", &format!("{:.0} %", facts.pulse * 100.0));
    line("F1", "cacher cette aide", "");
}

/// `CfSet::Present` : garde l'aide dans le coin haut gauche, ou la cache.
pub(crate) fn place_hud(
    bench: Res<Bench>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut parts: Query<(&mut Transform, &mut Visibility, Has<Text2d>), With<Hud>>,
) {
    let Ok(window) = window.single() else { return };
    let corner = Vec2::new(-window.width() * 0.5, window.height() * 0.5) + Vec2::new(MARGIN_PX, -MARGIN_PX);
    for (mut transform, mut visibility, text) in &mut parts {
        let inset = if text { MARGIN_PX } else { 0.0 };
        let at = Vec3::new(corner.x + inset, corner.y - inset, transform.translation.z);
        if transform.translation != at {
            transform.translation = at;
        }
        visibility.set_if_neq(if bench.help {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// `CfSet::Present` : rafraîchit le texte.
pub(crate) fn update_hud(
    time: Res<Time<Real>>,
    (bench, rig, manual, lock): (Res<Bench>, Res<Rig>, Res<ManualDrive>, Res<LockFeedback>),
    probe: Probe,
    mut texts: Query<&mut Text2d, With<Hud>>,
    (mut next_s, mut buffer): (Local<f32>, Local<String>),
) {
    let now = time.elapsed_secs();
    if !bench.help || (now < *next_s && !bench.is_changed()) {
        return;
    }
    *next_s = now + REFRESH_S;
    let held = lock.level > 0.01;
    if let Some(facts) = probe.read() {
        write_help(&mut buffer, &bench, &rig, manual.status().floor, held, &facts);
    } else {
        buffer.clear();
        buffer.push_str("Chargement de la voiture…");
    }
    for mut text in &mut texts {
        if text.0 != *buffer {
            text.0.clone_from(&buffer);
        }
    }
}

/// Où en est la voiture entre la route et le vol.
const fn flight_name(hover: f32) -> &'static str {
    if hover < 0.01 {
        "au sol"
    } else if hover > 0.99 {
        "en vol"
    } else {
        "en transition"
    }
}

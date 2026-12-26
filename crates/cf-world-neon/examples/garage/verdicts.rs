//! Les verdicts de la vérification : ce que la voiture a fait ([`Facts`]) et ce que les captures montrent.
//!
//! Les nombres disent qu'un organe a bougé ou qu'une lumière s'est allumée ; ils ne disent pas que c'est beau : c'est le
//! propriétaire qui juge, devant son écran.

use bevy::prelude::*;
use cf_world_neon::car::CarVariant;

use crate::check::{Check, SIZE, Taken};
use crate::shots::{Rect, Shot, luma};

const WHOLE: Rect = ((0, 0), SIZE);
/// Le centre : les vues extérieures y cadrent la voiture.
const CENTRE: Rect = ((160, 90), (800, 450));

/// Le carnet des verdicts.
struct Report {
    ok: bool,
}

impl Report {
    fn verdict(&mut self, pass: bool, what: &str) {
        if pass {
            info!("OK     {what}");
        } else {
            error!("ÉCHEC  {what}");
            self.ok = false;
        }
    }
}

/// Un feu rouge allumé : vif et à dominante rouge. Pas de plafond sur le vert et le bleu : un feu stop fort rosit.
fn is_red(p: [f32; 3]) -> bool {
    p[0] > 200.0 && p[0] > 1.25 * p[1].max(p[2])
}

/// L'ambre d'un clignotant.
fn is_amber(p: [f32; 3]) -> bool {
    p[0] > 180.0 && p[1] > 80.0 && p[1] < 200.0 && p[2] < 100.0
}

/// Écart moyen entre deux captures, 0 à 255.
fn difference(a: &Shot, b: &Shot) -> f32 {
    if a.rgba.len() != b.rgba.len() || a.rgba.is_empty() {
        return 255.0;
    }
    let sum: u64 = a.rgba.iter().zip(&b.rgba).map(|(x, y)| u64::from(x.abs_diff(*y))).sum();
    sum as f32 / a.rgba.len() as f32
}

/// Deux scènes jouées toutes les deux (sinon le verdict est sauté : `CF_SCENES` n'en demande qu'une partie).
fn pair<'a>(check: &'a Check, a: &str, b: &str) -> Option<(&'a Taken, &'a Taken)> {
    Some((check.taken.get(a)?, check.taken.get(b)?))
}

pub(crate) fn evaluate(check: &Check) -> AppExit {
    let mut report = Report { ok: true };
    report.verdict(!check.taken.is_empty(), &format!("{} scènes jouées", check.taken.len()));
    each_scene(check, &mut report);
    gestures(check, &mut report);
    lights(check, &mut report);
    if report.ok {
        info!("vérification : tout est bon");
        AppExit::Success
    } else {
        error!("vérification : échec");
        AppExit::error()
    }
}

fn each_scene(check: &Check, report: &mut Report) {
    let mut names: Vec<_> = check.taken.keys().copied().collect();
    names.sort_unstable();
    for name in names {
        let Some(taken) = check.taken.get(name) else { continue };
        let Some(shot) = &taken.shot else {
            report.verdict(false, &format!("{name} : capture absente"));
            continue;
        };
        let size = (shot.width, shot.height());
        // Assez de pixels qui ne sont pas noirs : une scène vide ou une voiture absente échoue.
        let seen = if size == SIZE {
            shot.count_in(WHOLE, |p| luma(p) > 24.0)
        } else {
            0
        };
        report.verdict(
            taken.in_time && seen > 5000,
            &format!(
                "{name} : condition atteinte ({}), {seen} pixels éclairés",
                taken.in_time
            ),
        );
    }
}

/// Volant, mains, levier, conducteur, vol, choix de la voiture.
fn gestures(check: &Check, report: &mut Report) {
    if let Some((rest, turned)) = pair(check, "05-au-volant", "06-au-volant-a-droite") {
        let arms = [0, 1].map(|i| rest.facts.arms[i].angle_between(turned.facts.arms[i]));
        report.verdict(
            arms.iter().all(|a| *a > 0.1),
            &format!(
                "le volant tourne ({:.0}°) et les deux bras suivent ({:.0}° et {:.0}°)",
                turned.facts.wheel_rad.to_degrees(),
                arms[0].to_degrees(),
                arms[1].to_degrees()
            ),
        );
    }
    if let Some((shown, hidden)) = pair(check, "07-passager", "08-passager-sans-conducteur") {
        let changed = shown
            .shot
            .as_ref()
            .zip(hidden.shot.as_ref())
            .map(|(a, b)| difference(a, b));
        report.verdict(
            shown.facts.driver_shown && !hidden.facts.driver_shown && changed.is_some_and(|d| d > 2.0),
            &format!("le conducteur s'affiche et se cache (écart d'image {changed:.1?})"),
        );
    }
    if let Some((wheel, lever)) = pair(check, "09-mains-au-volant", "10-main-au-levier") {
        let right = wheel.facts.arms[0].angle_between(lever.facts.arms[0]);
        report.verdict(
            right > 0.1,
            &format!(
                "la main droite va au levier (bras déplacé de {:.0}°)",
                right.to_degrees()
            ),
        );
    }
    if let Some((cruise, stopped)) = pair(check, "09-mains-au-volant", "11-arret") {
        let lever = cruise.facts.lever.angle_between(stopped.facts.lever);
        report.verdict(
            lever > 0.05 && cruise.facts.gear != stopped.facts.gear,
            &format!(
                "le levier change de case ({:?} à {:?}, {:.0}°)",
                cruise.facts.gear,
                stopped.facts.gear,
                lever.to_degrees()
            ),
        );
    }
    if let Some((_, cyber)) = pair(check, "01-avant", "24-cybercar") {
        report.verdict(
            cyber.facts.variant == CarVariant::Cyber && !cyber.facts.driver_shown,
            "la CyberCar remplace la dirty car (sans conducteur : elle n'en a pas)",
        );
    }
}

/// Feux, clignotants, kick, flashs coupés, palette.
fn lights(check: &Check, report: &mut Report) {
    let count = |taken: &Taken, test: fn([f32; 3]) -> bool| {
        taken
            .shot
            .as_ref()
            .filter(|s| (s.width, s.height()) == SIZE)
            .map_or(0, |s| s.count_in(CENTRE, test))
    };
    if let Some((lit, dark)) = pair(check, "01-avant", "04-avant-sans-lampe") {
        let [a, b] = [lit, dark].map(|t| t.shot.as_ref().map_or(0.0, |s| s.mean_luma(WHOLE)));
        report.verdict(
            a > b + 2.0,
            &format!("la lampe du studio s'éteint ({a:.1} → {b:.1} de luminance)"),
        );
    }
    if let Some((calm, braking)) = pair(check, "02-arriere", "12-frein") {
        let (a, b) = (count(calm, is_red), count(braking, is_red));
        report.verdict(
            b > a + a / 2,
            &format!("frein : les feux stop s'allument ({a} → {b} pixels rouges)"),
        );
    }
    if let Some((calm, blinking)) = pair(check, "02-arriere", "13-clignotant") {
        let (a, b) = (count(calm, is_amber), count(blinking, is_amber));
        report.verdict(b > a + 15, &format!("clignotant : l'ambre apparaît ({a} → {b} pixels)"));
    }
    if let Some((on, off)) = pair(check, "14-kick", "15-flashs-coupes") {
        report.verdict(
            on.peak_pulse > 0.8 && off.peak_pulse < 0.01,
            &format!(
                "flashs : éclat du kick {:.2} autorisés, {:.2} coupés",
                on.peak_pulse, off.peak_pulse
            ),
        );
    }
    if let Some((velvet, gold)) = pair(check, "01-avant", "16-palette-or") {
        let changed = velvet
            .shot
            .as_ref()
            .zip(gold.shot.as_ref())
            .map(|(a, b)| difference(a, b));
        report.verdict(
            changed.is_some_and(|d| d > 0.5),
            &format!("la palette repeint la voiture (écart d'image {changed:.1?})"),
        );
    }
}

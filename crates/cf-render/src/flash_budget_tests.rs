//! Le budget servi dans une vraie `App` : plusieurs effets qui flashent dans la même image, un seul passe.

use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use cf_show::limiter::{Channel, FlashLimiter, FlashRequest, FlashSource};

use super::*;
use crate::postfx::ShowFxInput;
use crate::{CorePlugin, CurrentShowFx};

/// Trois effets du monde reliés au budget, qui demandent un flash à chaque image (pire cas : tous sur le même kick).
#[derive(Resource, Default)]
struct Effects {
    limiters: [FlashLimiter; 3],
    starts: Vec<(f64, usize)>,
}

fn flash_everything(time: Res<Time<Real>>, budget: Res<FlashBudget>, mut fx: ResMut<Effects>) {
    let now = time.elapsed_secs_f64();
    let Effects { limiters, starts } = &mut *fx;
    for (k, (limiter, source)) in limiters
        .iter_mut()
        .zip([FlashSource::Car, FlashSource::Signs, FlashSource::Traffic])
        .enumerate()
    {
        limiter.link(budget.gate(), source);
        limiter.set_policy(true, false);
        limiter.step(time.delta_secs());
        let request = FlashRequest {
            channel: Channel::Flash,
            peak: 0.4,
            attack_s: 0.08,
            decay_s: 0.08,
        };
        if limiter.trigger(request, now) {
            starts.push((now, k));
        }
    }
}

fn app(flashes: bool) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, CorePlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .init_resource::<Effects>()
        .insert_resource(CurrentShowFx(ShowFxInput {
            flashes,
            breathing: false,
            heat: 0.0,
            time_scale: 1.0,
            cue_seq: 0,
            fx_rgb_split: 0.0,
            fx_flash: 1.0,
            drop: None,
        }))
        .add_systems(Update, flash_everything.in_set(CfSet::Simulate));
    app
}

#[test]
fn plusieurs_effets_au_meme_instant_un_seul_passe() {
    let mut app = app(true);
    for _ in 0..600 {
        app.update();
    }
    let starts = &app.world().resource::<Effects>().starts;
    assert!(starts.len() >= 25, "le budget sert : {}", starts.len());
    for pair in starts.windows(2) {
        assert!(
            pair[1].0 - pair[0].0 >= 0.25 - 1e-9,
            "deux départs trop proches : {pair:?}"
        );
    }
    for w in starts.windows(4) {
        assert!(
            w[3].0 - w[0].0 >= 1.0 - 1e-9,
            "plus de 3 départs en une seconde : {w:?}"
        );
    }
    // Tous servis à tour de rôle n'est pas exigé, mais aucun départ simultané n'existe.
    let report = app.world().resource::<FlashBudget>().last_report().copied();
    let report = report.expect("des refus agrégés par seconde");
    assert!(report.total > 0 && report.starts <= 3, "{report:?}");
}

#[test]
fn flashkill_coupe_tout() {
    let mut app = app(false);
    for _ in 0..300 {
        app.update();
    }
    assert_eq!(app.world().resource::<Effects>().starts, Vec::new());
}

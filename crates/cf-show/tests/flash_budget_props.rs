//! Propriétés du budget de flashs unique : quels que soient les demandeurs, leurs rangs, l'ordre dans l'image (avant ou
//! après le service) et la cadence d'image, jamais plus de 3 départs par seconde glissante ni d'écart sous 0,25 s.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use cf_show::limiter::{
    Channel, FlashBudget, FlashGate, FlashLimiter, FlashRequest, FlashSource, MAX_FLASHES_PER_SECOND, MIN_GAP,
};
use proptest::prelude::*;
use std::sync::Arc;

/// Vérifie les deux garanties sur une suite d'instants de départ croissante.
fn check(starts: &[f64]) -> Result<(), TestCaseError> {
    for pair in starts.windows(2) {
        prop_assert!(pair[1] - pair[0] >= MIN_GAP - 1e-9, "écart {:?}", pair);
    }
    for w in starts.windows(MAX_FLASHES_PER_SECOND + 1) {
        prop_assert!(w[MAX_FLASHES_PER_SECOND] - w[0] >= 1.0 - 1e-9, "fenêtre {:?}", w);
    }
    Ok(())
}

/// Une image : durée, et pour chaque demandeur s'il demande et s'il passe avant ou après le service.
fn frames() -> impl Strategy<Value = Vec<(f64, Vec<(bool, bool)>)>> {
    prop::collection::vec(
        (
            1.0 / 240.0..0.12_f64,
            prop::collection::vec((any::<bool>(), any::<bool>()), 8),
        ),
        50..600,
    )
}

proptest! {
    #[test]
    fn jamais_plus_de_trois_departs_par_seconde(frames in frames(), sources in prop::collection::vec(0..FlashSource::COUNT, 8), drops in prop::collection::vec(any::<bool>(), 600)) {
        let mut budget = FlashBudget::new();
        let gate = FlashGate::new();
        let mut now = 0.0;
        let mut starts = Vec::new();
        for (i, (dt, asks)) in frames.iter().enumerate() {
            now += dt;
            // Demandeurs d'avant le service (le monde), puis service, puis ceux d'après (le post-process).
            for after in [false, true] {
                if after {
                    budget.serve(&gate, now, drops[i % drops.len()]);
                }
                for (k, (asks_now, is_after)) in asks.iter().enumerate() {
                    let source = FlashSource::ALL[sources[k]];
                    if *asks_now && *is_after == after && gate.take(source, source.priority()) {
                        starts.push(now);
                    }
                }
            }
        }
        check(&starts)?;
    }

    #[test]
    fn des_limiteurs_relies_respectent_le_budget_de_l_ecran(frames in frames()) {
        let gate = Arc::new(FlashGate::new());
        let mut budget = FlashBudget::new();
        let mut limiters: Vec<FlashLimiter> = (0..8)
            .map(|k| {
                let mut l = FlashLimiter::new();
                l.link(&gate, FlashSource::ALL[k]);
                l
            })
            .collect();
        let request = FlashRequest { channel: Channel::Flash, peak: 0.4, attack_s: 0.08, decay_s: 0.08 };
        let mut now = 0.0;
        let mut starts = Vec::new();
        for (dt, asks) in &frames {
            now += dt;
            for (l, (asks_now, _)) in limiters.iter_mut().zip(asks) {
                l.step(*dt as f32);
                if *asks_now && l.trigger(request, now) {
                    starts.push(now);
                }
            }
            budget.serve(&gate, now, false);
        }
        check(&starts)?;
    }

    #[test]
    fn flashkill_aucun_depart(frames in frames()) {
        let mut budget = FlashBudget::new();
        budget.set_policy(false, false);
        let gate = FlashGate::new();
        let mut now = 0.0;
        for (dt, asks) in &frames {
            now += dt;
            for (k, (asks_now, _)) in asks.iter().enumerate() {
                prop_assert!(!(*asks_now && gate.take(FlashSource::ALL[k], FlashSource::ALL[k].priority())));
            }
            budget.serve(&gate, now, true);
        }
    }
}

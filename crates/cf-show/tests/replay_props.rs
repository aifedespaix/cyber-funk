//! Propriété du rejeu : quelles que soient les actions de l'opérateur (ordre, densité, rafales), le rejeu de
//! l'enregistrement redonne exactement la même empreinte à chaque image.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "fichier de test : les aides hors #[test] peuvent échouer bruyamment"
)]

mod director_rig;
mod replay_rig;

use cf_show::replay::{Outcome, Recording, replay};
use director_rig::{cue, event, slot, titles};
use proptest::prelude::*;
use rand_core::SeedableRng;
use rand_pcg::Pcg32;
use replay_rig::{Live, any_action};

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    #[test]
    fn random_action_sequences_always_replay_identically(
        seed in any::<u64>(),
        actions_seed in any::<u64>(),
        every in 1u64..120,
        burst in 1usize..4,
        frames in 600u64..3_000,
    ) {
        let a = [
            cue("a0", "niveau-1-ville", "Cut", "After(seconds: 20.0)"),
            cue("a1", "niveau-3-envol", "OnDrop", "Bars(bars: 8)"),
            cue("a2", "niveau-5-cosmos", "OnPhrase", "Manual"),
        ]
        .concat();
        let b = cue("b0", "niveau-2-rues", "Fade(bars: 1)", "Manual");
        let show = event(&format!("{}{}", slot("a", "Auto", "", &a), slot("b", "Semi", "", &b)));
        let mut live = Live::new(&show, titles(), seed);
        let mut rng = Pcg32::seed_from_u64(actions_seed);
        for i in 0..frames {
            let actions: Vec<_> = if i % every == 0 { (0..burst).map(|_| any_action(&mut rng)).collect() } else { Vec::new() };
            live.frame(&actions, &[]);
        }
        let recording = Recording::from_bytes(live.finish()).unwrap();
        let report = replay::<Pcg32>(&recording, show, titles());
        prop_assert_eq!(report.frames, frames);
        prop_assert_eq!(&report.segments[0].outcome, &Outcome::Identical);
        prop_assert_eq!(report.segments[0].replayed, frames);
    }
}

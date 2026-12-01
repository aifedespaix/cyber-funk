use super::*;

const DT: f64 = 1.0 / 60.0;

/// Sert le budget à 60 i/s pendant `seconds`, en demandant à chaque image pour chaque source de `asks` ; rend les
/// instants des départs accordés et les sources servies.
fn run(budget: &mut FlashBudget, gate: &FlashGate, asks: &[FlashSource], seconds: f64) -> Vec<(f64, FlashSource)> {
    let mut out = Vec::new();
    let frames = (seconds / DT) as usize;
    for i in 0..frames {
        let now = i as f64 * DT;
        for &source in asks {
            if gate.take(source, source.priority()) {
                out.push((now, source));
            }
        }
        budget.serve(gate, now, false);
    }
    out
}

#[test]
fn trois_departs_par_seconde_pour_tout_l_ecran() {
    let mut budget = FlashBudget::new();
    let gate = FlashGate::new();
    let asks = [
        FlashSource::Car,
        FlashSource::Signs,
        FlashSource::Traffic,
        FlashSource::Beams,
    ];
    let starts = run(&mut budget, &gate, &asks, 10.0);
    assert!(starts.len() <= 30, "{}", starts.len());
    assert!(starts.len() >= 25, "le budget doit rester utilisé : {}", starts.len());
    for pair in starts.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= MIN_GAP - 1e-9, "{pair:?}");
    }
}

#[test]
fn plusieurs_effets_au_meme_instant_un_seul_passe() {
    let mut budget = FlashBudget::new();
    let gate = FlashGate::new();
    budget.serve(&gate, 0.0, false);
    let granted = [FlashSource::Car, FlashSource::Signs, FlashSource::Traffic]
        .into_iter()
        .filter(|s| gate.take(*s, s.priority()))
        .count();
    assert_eq!(granted, 1);
    let served = budget.serve(&gate, DT, false);
    assert_eq!(served.started, Some(FlashSource::Car));
    assert_eq!(served.issued, None, "l'écart de 0,25 s tient");
}

#[test]
fn flashkill_coupe_tout() {
    let mut budget = FlashBudget::new();
    let gate = FlashGate::new();
    budget.set_policy(false, false);
    assert_eq!(
        run(&mut budget, &gate, &[FlashSource::DropFx, FlashSource::PostFx], 3.0),
        Vec::new()
    );
    budget.set_policy(true, true);
    assert_eq!(
        run(&mut budget, &gate, &[FlashSource::DropFx], 3.0),
        Vec::new(),
        "respiration"
    );
}

#[test]
fn un_refus_reserve_le_jeton_a_son_rang() {
    let mut budget = FlashBudget::new();
    let gate = FlashGate::new();
    budget.serve(&gate, 0.0, false);
    // Le monde prend le jeton avant le look, dans la même image.
    assert!(gate.take(FlashSource::Car, FlashPriority::Ambient));
    assert!(!gate.take(FlashSource::PostFx, FlashPriority::Look));
    budget.serve(&gate, DT, false);
    // Au prochain jeton, le monde est refusé et le look passe.
    let mut t = DT;
    while !gate.available(FlashPriority::Look) {
        t += DT;
        budget.serve(&gate, t, false);
    }
    assert!(!gate.take(FlashSource::Car, FlashPriority::Ambient));
    assert!(gate.take(FlashSource::PostFx, FlashPriority::Look));
}

#[test]
fn le_drop_qui_frappe_reserve_le_jeton() {
    let mut budget = FlashBudget::new();
    let gate = FlashGate::new();
    budget.serve(&gate, 0.0, true);
    assert!(!gate.take(FlashSource::PostFx, FlashPriority::Look));
    assert!(gate.take(FlashSource::DropFx, FlashPriority::Drop));
}

#[test]
fn les_refus_sont_agreges_par_seconde() {
    let mut budget = FlashBudget::new();
    let gate = FlashGate::new();
    let mut reports = Vec::new();
    for i in 0..(2.5 / DT) as usize {
        let now = i as f64 * DT;
        gate.take(FlashSource::Car, FlashPriority::Ambient);
        gate.take(FlashSource::Signs, FlashPriority::Ambient);
        if let Some(r) = budget.serve(&gate, now, false).report {
            reports.push(r);
        }
    }
    assert_eq!(reports.len(), 2, "une ligne par seconde : {reports:?}");
    let first = reports[0];
    assert!(first.total > 100, "{first:?}");
    assert_eq!(first.total, first.budget + first.rank + first.killed);
    assert!(first.starts <= 3);
}

#[test]
fn horloge_non_finie_n_emet_rien() {
    let mut budget = FlashBudget::new();
    let gate = FlashGate::new();
    assert_eq!(budget.serve(&gate, f64::NAN, false).issued, None);
    budget.serve(&gate, 5.0, false);
    assert_eq!(budget.serve(&gate, 4.0, false).issued, None, "horloge qui recule");
}

#[test]
fn a_rang_egal_les_sources_passent_a_tour_de_role() {
    let mut budget = FlashBudget::new();
    let gate = FlashGate::new();
    // Trois effets du monde demandent sur chaque kick (2 par seconde), toujours dans le même ordre d'image : sans tour
    // de rôle, le premier gagnerait à chaque fois.
    let asks = [FlashSource::Beams, FlashSource::Signs, FlashSource::Car];
    let mut served = [0_u32; 3];
    for i in 0..(12.0 / DT) as usize {
        let now = i as f64 * DT;
        if i % 30 == 0 {
            for (k, s) in asks.iter().enumerate() {
                if gate.take(*s, s.priority()) {
                    served[k] += 1;
                }
            }
        }
        budget.serve(&gate, now, false);
    }
    assert!(served.iter().all(|n| *n >= 5), "{served:?}");
}

//! Les deux seuils d'image lente du dépôt, partagés par le journal (`perf.slow_frame`), l'endurance (`--soak`) et le
//! voyant de santé. Deux seuils nommés, pas un, parce qu'ils répondent à deux questions différentes :
//!
//! - [`HITCH_FRAME_MS`] (50 ms) : **la saccade se voit-elle ?** À 60 i/s, une image de plus de 50 ms en remplace au
//!   moins deux : le public voit un à-coup. C'est le critère de l'endurance (aucune hors passation, J9-01) et l'orange du
//!   voyant (p99). On les **compte** ; on ne les journalise pas une par une.
//! - [`SLOW_FRAME_MS`] (100 ms) : **un incident à expliquer ?** Au-delà, l'image s'arrête franchement (carte graphique
//!   ou disque saturés, début de gel) : une ligne `perf.slow_frame` au journal (deux par seconde au plus) et le rouge du
//!   voyant. À 50 ms le journal se remplirait des saccades du chargement et du rendu logiciel, et noierait les gels.
//!
//! Toucher à l'un de ces seuils : relire `.claude/skills/live-safety` (endurance), `debug-logs` (faits journalisés) et
//! `docs/endurance.md`, qui les citent.

/// Image plus longue que ceci (ms) : saccade visible. Critère d'endurance, orange du voyant de santé.
pub const HITCH_FRAME_MS: f32 = 50.0;

/// Image plus longue que ceci (ms) : incident journalisé (`perf.slow_frame`), rouge du voyant de santé.
pub const SLOW_FRAME_MS: f32 = 100.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logged_slow_frame_is_always_a_hitch() {
        // Toute image journalisée est aussi comptée par l'endurance : l'inverse ferait mentir le bilan.
        const { assert!(SLOW_FRAME_MS > HITCH_FRAME_MS) };
    }
}

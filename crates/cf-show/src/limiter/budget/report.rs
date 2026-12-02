//! Le bilan des refus du guichet : relevé à chaque service, rendu une fois par seconde (`flash.denied` au journal).

use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, Ordering};
pub use super::super::source::{FlashPriority, FlashSource};
use super::super::{MAX_FLASHES_PER_SECOND, MIN_GAP, WINDOW};

impl FlashBudget {
    /// Relève les refus du guichet ; rend le bilan de la seconde quand elle se termine.
    pub(super) fn collect(&mut self, gate: &FlashGate, now: f64) -> Option<DeniedReport> {
        let mut report = None;
        if now - self.second_at >= 1.0 {
            report = self.report();
            self.second_at = now;
            self.second_denied = [0; FlashSource::COUNT];
            self.second_budget = 0;
            self.second_rank = 0;
            self.second_killed = 0;
            self.second_ceiling = 0;
            self.second_starts = 0;
        }
        let mut total = 0;
        for (sum, counter) in self.second_denied.iter_mut().zip(&gate.denied) {
            let n = counter.swap(0, Ordering::Relaxed);
            *sum += n;
            total += n;
        }
        let rank = gate.denied_rank.swap(0, Ordering::Relaxed).min(total);
        self.second_rank += rank;
        match self.closed {
            Closed::Killed => self.second_killed += total - rank,
            Closed::Budget => self.second_budget += total - rank,
            Closed::Ceiling => self.second_ceiling += total - rank,
        }
        for (k, wanted) in gate.wanted.iter().enumerate() {
            let w = wanted.swap(0, Ordering::Relaxed);
            if let Some(rank) = FlashPriority::ALL.get(usize::from(w).wrapping_sub(1)) {
                self.denied_at[k] = now;
                self.denied_rank[k] = *rank;
            }
        }
        report
    }

    pub(super) fn report(&self) -> Option<DeniedReport> {
        let total: u32 = self.second_denied.iter().sum();
        if total == 0 || !self.second_at.is_finite() {
            return None;
        }
        let (top, top_count) = FlashSource::ALL
            .into_iter()
            .zip(self.second_denied)
            .max_by_key(|(_, n)| *n)
            .unwrap_or((FlashSource::PostFx, 0));
        Some(DeniedReport {
            at_s: self.second_at,
            total,
            budget: self.second_budget,
            rank: self.second_rank,
            killed: self.second_killed,
            ceiling: self.second_ceiling,
            starts: self.second_starts,
            top,
            top_count,
        })
    }
}

//! Le budget de flashs unique de l'écran, côté Bevy (règle 7, WCAG 2.3.1).
//!
//! La logique vit dans [`cf_show::limiter::FlashBudget`] ; ici la ressource qui la porte avec le guichet partagé
//! ([`FlashGate`]), et le système qui la sert une fois par image, **en `CfSet::Present`, en dernier avant le
//! post-process** ([`FlashServe`]).
//!
//! Chaque effet qui flashe (post-process, routage audio, voiture, trafic, enseignes, faisceaux, gerbe du drop, brume,
//! orage, astres, hyperespace, monuments, coupes caméra sombre ↔ clair…) relie ses limiteurs au guichet
//! ([`cf_show::limiter::FlashLimiter::link`]) : un départ de flash exige le jeton de l'écran, au plus un par image, au
//! plus 3 par seconde glissante, écart ≥ 0,25 s. Refusé, l'effet joue sa version sans flash.
//!
//! Journal : `flash.denied`, **une ligne par seconde** qui a connu des refus (compte, motif dominant, source la plus
//! refusée, départs accordés dans la seconde), jamais une ligne par refus.

use std::sync::Arc;

use bevy::prelude::*;
use cf_debuglog::Level;
use cf_show::limiter::{self, DeniedReport, FlashGate};
use serde_json::json;

use crate::CfSet;
use crate::debuglog::DebugLog;
use crate::postfx::CurrentShowFx;

/// Le budget de flashs de l'écran : la logique et le guichet que partagent tous les limiteurs reliés.
///
/// Écrit par le seul système [`FlashServe`] ; les effets n'en lisent que le guichet (`gate`), sans verrou.
#[derive(Resource, Debug, Default)]
pub struct FlashBudget {
    logic: limiter::FlashBudget,
    gate: Arc<FlashGate>,
    last_report: Option<DeniedReport>,
}

impl FlashBudget {
    /// Le guichet à donner aux limiteurs (`FlashLimiter::link`).
    #[must_use]
    pub fn gate(&self) -> &Arc<FlashGate> {
        &self.gate
    }

    /// La logique (politique, départs accordés).
    #[must_use]
    pub fn logic(&self) -> &limiter::FlashBudget {
        &self.logic
    }

    /// Le plafond mesuré de l'image finale retient l'écran (aucun départ). Écrit par le verrou final
    /// (`postfx::ceiling`), avant le service.
    pub fn set_ceiling_hold(&mut self, held: bool) {
        self.logic.set_ceiling_hold(held);
    }

    /// Dernier bilan de refus (seconde terminée avec au moins un refus).
    #[must_use]
    pub fn last_report(&self) -> Option<&DeniedReport> {
        self.last_report.as_ref()
    }
}

/// L'ensemble du service du budget, dans `CfSet::Present`, avant le post-process.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlashServe;

/// Installe la ressource et son service. Ajouté par [`crate::CorePlugin`].
pub(crate) fn build(app: &mut App) {
    app.init_resource::<FlashBudget>()
        .configure_sets(Update, FlashServe.in_set(CfSet::Present))
        .add_systems(Update, serve_flash_budget.in_set(FlashServe));
}

/// `CfSet::Present`, [`FlashServe`] : sert le budget à l'horloge réelle de l'image (un ralenti ou une vitesse de bac
/// à sable ne change rien à ce que voit le public). Sans spectacle, aucun flash (comme chaque effet).
fn serve_flash_budget(
    time: Option<Res<Time<Real>>>,
    show: Option<Res<CurrentShowFx>>,
    mut budget: ResMut<FlashBudget>,
    log: Option<Res<DebugLog>>,
) {
    // Sans horloge (application de test minimale), aucun jeton : rien ne flashe.
    let Some(time) = time else {
        return;
    };
    let show = show.as_deref().map(|s| s.0);
    let budget = &mut *budget;
    budget
        .logic
        .set_policy(show.is_some_and(|s| s.flashes), show.is_none_or(|s| s.breathing));
    let drop_now = show.is_some_and(|s| s.drop.is_some());
    let served = budget.logic.serve(&budget.gate, time.elapsed_secs_f64(), drop_now);
    let Some(report) = served.report else {
        return;
    };
    budget.last_report = Some(report);
    if let Some(log) = log.as_deref() {
        log.0.point(
            Level::Info,
            "flash.denied",
            None,
            Some(motive(&report)),
            denied_data(&report),
        );
    }
}

/// Le motif dominant d'une seconde de refus.
fn motive(report: &DeniedReport) -> &'static str {
    if report.ceiling > 0 && report.ceiling >= report.budget.max(report.rank).max(report.killed) {
        "plafond mesuré de l'image"
    } else if report.killed >= report.budget.max(report.rank) {
        "flashs coupés"
    } else if report.rank > report.budget {
        "réservé à un rang plus haut"
    } else {
        "budget de l'écran épuisé"
    }
}

/// Les données de la ligne `flash.denied`.
#[must_use]
pub fn denied_data(report: &DeniedReport) -> serde_json::Value {
    json!({
        "at_s": report.at_s,
        "denied": report.total,
        "budget": report.budget,
        "rank": report.rank,
        "killed": report.killed,
        "ceiling": report.ceiling,
        "starts": report.starts,
        "top": report.top.name(),
        "top_denied": report.top_count,
    })
}

#[cfg(test)]
#[path = "flash_budget_tests.rs"]
mod tests;

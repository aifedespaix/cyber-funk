//! Le budget de flashs **unique** de tout l'écran (WCAG 2.3.1).
//!
//! Chaque effet garde son [`FlashLimiter`](super::FlashLimiter) (enveloppe, plafond, pentes, politique), mais un départ
//! de flash n'est accordé que si l'effet obtient aussi **le jeton** du budget partagé. Pris séparément, une douzaine de
//! limiteurs à 3 flashs/s pouvaient en produire bien plus à l'écran ; ici le total est borné :
//!
//! - au plus [`MAX_FLASHES_PER_SECOND`] départs par seconde glissante, **tous effets confondus** ;
//! - au moins [`MIN_GAP`] entre deux départs ;
//! - rien quand les flashs sont coupés (`FlashKill`) ou en respiration.
//!
//! # Le jeton
//!
//! Deux moitiés, pour rester sans verrou et sans allocation :
//!
//! - [`FlashGate`] : le guichet partagé (atomiques). Un effet appelle [`FlashGate::take`] au moment de flasher ; la
//!   réponse est immédiate. Au plus **un** jeton existe à la fois : jamais deux départs dans la même image.
//! - [`FlashBudget`] : la logique, servie une fois par image (`serve`) par un seul système. Elle constate si le jeton
//!   précédent a été pris, l'enregistre comme départ, puis émet (ou non) le jeton suivant.
//!
//! **Preuve de l'écart.** Un jeton émis au service de l'instant `T` n'est pris que dans l'image de `T` ou la suivante
//! (il est repris au service d'après) ; le départ réel `A` vérifie donc `T ≤ A ≤ T'` (`T'` : service suivant). Le budget
//! enregistre `T'`, la borne haute. Un nouveau jeton n'est émis à `T₂` que si `T₂ − T' ≥ MIN_GAP` ; le départ suivant
//! `A₂ ≥ T₂` est donc à `A₂ − A ≥ MIN_GAP`. Même raisonnement pour la fenêtre d'une seconde. Les instants sont ceux de
//! l'horloge de l'image (tous les systèmes d'une image lisent le même temps).
//!
//! # Priorités, sans file d'attente
//!
//! `Drop` > `Look` (look, macro, coupe caméra) > `Ambient` (monde). Un effet refusé ne réessaie pas plus tard : il joue
//! sa version sans flash (pas de file qui décalerait le rythme). La priorité se joue par **réservation** : un refus
//! laisse une trace d'une demi-seconde ([`WANT_MEMORY`]) ; tant qu'elle dure, le jeton est réservé à cette source (un
//! rang plus haut peut toujours le prendre). Entre sources refusées, le rang le plus haut l'emporte, puis, à rang égal,
//! celle servie il y a le plus longtemps : tour de rôle, aucun effet du monde n'est affamé parce que son système passe
//! après les autres dans l'image. Le drop qui frappe réserve le jeton au rang du drop (`drop_now`).

use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, Ordering};

use super::{MAX_FLASHES_PER_SECOND, MIN_GAP, WINDOW};

/// Durée (s) pendant laquelle un refus réserve le jeton à son rang : un temps à 120 BPM.
pub const WANT_MEMORY: f64 = 0.5;

/// Rang d'une demande de flash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlashPriority {
    /// Le monde : voiture, trafic, enseignes, météo, astres…
    Ambient = 0,
    /// Le look ou une macro (post-process, routage), et la coupe caméra sombre ↔ clair.
    Look = 1,
    /// Le drop qui frappe.
    Drop = 2,
}

impl FlashPriority {
    const COUNT: usize = 3;
    const ALL: [Self; Self::COUNT] = [Self::Ambient, Self::Look, Self::Drop];
}

/// Qui demande un flash : une entrée par famille d'effets (plusieurs limiteurs peuvent partager une source).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // Noms explicites ; le détail de chaque source est dans `name`.
pub enum FlashSource {
    PostFx = 0,
    Routing,
    Density,
    DropFx,
    Fog,
    Beams,
    Signs,
    Facade,
    Car,
    Traffic,
    Meteors,
    Storm,
    Hyper,
    Landmarks,
    CameraCut,
}

impl FlashSource {
    /// Nombre de sources.
    pub const COUNT: usize = 15;
    /// Toutes les sources, dans l'ordre de leur indice.
    pub const ALL: [Self; Self::COUNT] = [
        Self::PostFx,
        Self::Routing,
        Self::Density,
        Self::DropFx,
        Self::Fog,
        Self::Beams,
        Self::Signs,
        Self::Facade,
        Self::Car,
        Self::Traffic,
        Self::Meteors,
        Self::Storm,
        Self::Hyper,
        Self::Landmarks,
        Self::CameraCut,
    ];

    /// Rang par défaut de la source (un effet peut le relever, ex. le post-process pendant un drop).
    #[must_use]
    pub const fn priority(self) -> FlashPriority {
        match self {
            Self::DropFx | Self::Fog => FlashPriority::Drop,
            Self::PostFx | Self::Routing | Self::Density | Self::CameraCut => FlashPriority::Look,
            _ => FlashPriority::Ambient,
        }
    }

    /// Nom stable, pour le journal (`flash.denied`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PostFx => "postfx",
            Self::Routing => "routing",
            Self::Density => "density",
            Self::DropFx => "dropfx",
            Self::Fog => "fog",
            Self::Beams => "beams",
            Self::Signs => "signs",
            Self::Facade => "facade",
            Self::Car => "car",
            Self::Traffic => "traffic",
            Self::Meteors => "meteors",
            Self::Storm => "storm",
            Self::Hyper => "hyper",
            Self::Landmarks => "landmarks",
            Self::CameraCut => "camera-cut",
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// Aucun jeton dans le guichet.
const NO_TOKEN: u16 = 0;

/// Le guichet partagé : partagé par `Arc` entre tous les limiteurs reliés et le système qui sert le budget.
///
/// Sans verrou ni allocation : `take` est un échange atomique, appelable depuis des systèmes Bevy parallèles.
#[derive(Debug)]
pub struct FlashGate {
    /// `NO_TOKEN`, ou `(1 + source réservée) << 8 | (1 + rang minimal)` ; source réservée 0 : toute source du rang.
    token: AtomicU16,
    /// `1 + indice` de la source qui a pris le jeton en cours, 0 sinon.
    taker: AtomicU8,
    /// Refus depuis le dernier service, par source.
    denied: [AtomicU32; FlashSource::COUNT],
    /// Parmi eux, ceux refusés parce qu'un jeton existait mais réservé (rang plus haut ou autre source).
    denied_rank: AtomicU32,
    /// Rang le plus haut refusé à chaque source depuis le dernier service (`1 + rang`, 0 : aucun refus).
    wanted: [AtomicU8; FlashSource::COUNT],
}

impl Default for FlashGate {
    fn default() -> Self {
        Self::new()
    }
}

impl FlashGate {
    /// Guichet vide : aucun jeton tant que le budget n'a pas été servi.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            token: AtomicU16::new(NO_TOKEN),
            taker: AtomicU8::new(0),
            denied: [const { AtomicU32::new(0) }; FlashSource::COUNT],
            denied_rank: AtomicU32::new(0),
            wanted: [const { AtomicU8::new(0) }; FlashSource::COUNT],
        }
    }

    /// Demande le jeton pour un départ de flash **maintenant**. Vrai : le départ est accordé (et compté). Faux : l'effet
    /// joue sa version sans flash ; le refus est compté pour le journal et réserve le rang (voir le module).
    pub fn take(&self, source: FlashSource, priority: FlashPriority) -> bool {
        let rank = u16::from(priority as u8 + 1);
        let me = source.index() as u16 + 1;
        let taken = self.token.try_update(Ordering::AcqRel, Ordering::Acquire, |t| {
            let (min, only) = (t & 0xff, t >> 8);
            (t != NO_TOKEN && (rank > min || (rank == min && (only == 0 || only == me)))).then_some(NO_TOKEN)
        });
        match taken {
            Ok(_) => {
                self.taker.store(source.index() as u8 + 1, Ordering::Release);
                true
            }
            Err(t) => {
                if t != NO_TOKEN {
                    self.denied_rank.fetch_add(1, Ordering::Relaxed);
                }
                self.denied[source.index()].fetch_add(1, Ordering::Relaxed);
                self.wanted[source.index()].fetch_max(priority as u8 + 1, Ordering::Relaxed);
                false
            }
        }
    }

    /// Un jeton est-il disponible pour ce rang (sans le prendre) ? Pour l'affichage et les tests.
    #[must_use]
    pub fn available(&self, priority: FlashPriority) -> bool {
        let t = self.token.load(Ordering::Acquire);
        t != NO_TOKEN && u16::from(priority as u8 + 1) >= t & 0xff
    }
}

/// Pourquoi aucun jeton n'était disponible au dernier service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closed {
    /// Flashs coupés ou respiration.
    Killed,
    /// Écart, fenêtre d'une seconde, ou jeton déjà pris dans l'image.
    Budget,
}

/// Bilan d'une seconde de refus, pour le journal (`flash.denied`) : une ligne par seconde, jamais une par refus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeniedReport {
    /// Début de la seconde (s, horloge du budget).
    pub at_s: f64,
    /// Refus de la seconde.
    pub total: u32,
    /// … parce que le budget était épuisé (3/s, écart, jeton déjà pris).
    pub budget: u32,
    /// … parce que le jeton était réservé (rang plus haut, ou autre source à son tour).
    pub rank: u32,
    /// … parce que les flashs étaient coupés (`FlashKill`, respiration).
    pub killed: u32,
    /// Départs accordés dans la seconde.
    pub starts: u32,
    /// Source la plus refusée et son compte.
    pub top: FlashSource,
    /// Refus de `top`.
    pub top_count: u32,
}

/// Ce qu'un service a fait.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Served {
    /// Le jeton précédent a été pris : un départ a été enregistré, par cette source.
    pub started: Option<FlashSource>,
    /// Rang minimal du jeton émis pour l'image suivante, `None` si aucun.
    pub issued: Option<FlashPriority>,
    /// Source à qui le jeton émis est réservé (à ce rang), `None` : toute source.
    pub reserved: Option<FlashSource>,
    /// Bilan de la seconde écoulée, quand une seconde vient de se terminer avec au moins un refus.
    pub report: Option<DeniedReport>,
}

/// La logique du budget unique. Écrite par le seul système qui la sert, une fois par image. Taille fixe.
#[derive(Clone, Debug)]
pub struct FlashBudget {
    allowed: bool,
    /// Départs enregistrés (borne haute de chaque départ réel), en anneau : la plus ancienne est à `cursor`.
    starts: [f64; MAX_FLASHES_PER_SECOND],
    cursor: usize,
    last_start: f64,
    /// Un jeton a été émis au dernier service.
    issued: bool,
    closed: Closed,
    /// Dernier refus vu, et son rang, par source.
    denied_at: [f64; FlashSource::COUNT],
    denied_rank: [FlashPriority; FlashSource::COUNT],
    /// Dernier départ accordé, par source (tour de rôle).
    served_at: [f64; FlashSource::COUNT],
    last_now: f64,
    // Bilan de la seconde en cours.
    second_at: f64,
    second_denied: [u32; FlashSource::COUNT],
    second_budget: u32,
    second_rank: u32,
    second_killed: u32,
    second_starts: u32,
    total_starts: u64,
}

impl Default for FlashBudget {
    fn default() -> Self {
        Self::new()
    }
}

impl FlashBudget {
    /// Budget neuf, flashs permis.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            allowed: true,
            starts: [f64::NEG_INFINITY; MAX_FLASHES_PER_SECOND],
            cursor: 0,
            last_start: f64::NEG_INFINITY,
            issued: false,
            closed: Closed::Budget,
            denied_at: [f64::NEG_INFINITY; FlashSource::COUNT],
            denied_rank: [FlashPriority::Ambient; FlashSource::COUNT],
            served_at: [f64::NEG_INFINITY; FlashSource::COUNT],
            last_now: f64::NEG_INFINITY,
            second_at: f64::NEG_INFINITY,
            second_denied: [0; FlashSource::COUNT],
            second_budget: 0,
            second_rank: 0,
            second_killed: 0,
            second_starts: 0,
            total_starts: 0,
        }
    }

    /// Flashs permis seulement si le réglage est actif et hors respiration (même règle que chaque limiteur).
    pub fn set_policy(&mut self, flashes: bool, breathing: bool) {
        self.allowed = flashes && !breathing;
    }

    /// Les flashs sont-ils permis ?
    #[must_use]
    pub const fn permitted(&self) -> bool {
        self.allowed
    }

    /// Départs accordés depuis la création.
    #[must_use]
    pub const fn total_starts(&self) -> u64 {
        self.total_starts
    }

    /// Le service de l'image, à l'instant `now` (s, horloge réelle de l'image, croissante). `drop_now` : le drop frappe
    /// dans cette image, le jeton suivant lui est réservé.
    ///
    /// Reprend le jeton non pris, enregistre le départ du jeton pris, fait le bilan des refus, puis émet le jeton
    /// suivant si l'écart, la fenêtre et la politique le permettent. Une horloge qui recule ou non finie n'émet rien.
    pub fn serve(&mut self, gate: &FlashGate, now: f64, drop_now: bool) -> Served {
        // 1. Le jeton précédent : repris s'il traîne, compté comme départ s'il a été pris.
        let left = gate.token.swap(NO_TOKEN, Ordering::AcqRel);
        let taker = gate.taker.swap(0, Ordering::AcqRel);
        let mut started = None;
        let valid = now.is_finite() && now >= self.last_now;
        let stamp = if valid { now } else { self.last_now.max(self.last_start) };
        if self.issued && left == NO_TOKEN {
            // Borne haute du départ réel : l'image de ce service (voir la preuve du module).
            self.starts[self.cursor] = stamp;
            self.cursor = (self.cursor + 1) % MAX_FLASHES_PER_SECOND;
            self.last_start = stamp;
            self.second_starts += 1;
            self.total_starts += 1;
            started = FlashSource::ALL.get(usize::from(taker).wrapping_sub(1)).copied();
            if let Some(source) = started {
                // La source servie n'a plus besoin de réservation et passe en fin de tour.
                self.denied_at[source.index()] = f64::NEG_INFINITY;
                self.served_at[source.index()] = stamp;
            }
        }
        self.issued = false;
        // 2. Les refus depuis le dernier service.
        let report = self.collect(gate, stamp);
        if !valid {
            return Served {
                started,
                issued: None,
                reserved: None,
                report,
            };
        }
        self.last_now = now;
        // 3. Le jeton suivant.
        let (issued, reserved) = self.issue(gate, now, drop_now).unzip();
        Served {
            started,
            issued,
            reserved: reserved.flatten(),
            report,
        }
    }

    fn issue(&mut self, gate: &FlashGate, now: f64, drop_now: bool) -> Option<(FlashPriority, Option<FlashSource>)> {
        if !self.allowed {
            self.closed = Closed::Killed;
            return None;
        }
        if now - self.last_start < MIN_GAP || now - self.starts[self.cursor] < WINDOW {
            self.closed = Closed::Budget;
            return None;
        }
        // La source refusée récemment de plus haut rang, puis servie il y a le plus longtemps.
        let pick = FlashSource::ALL
            .into_iter()
            .filter(|s| now - self.denied_at[s.index()] < WANT_MEMORY)
            .min_by(|a, b| {
                let (ra, rb) = (self.denied_rank[a.index()], self.denied_rank[b.index()]);
                rb.cmp(&ra)
                    .then(self.served_at[a.index()].total_cmp(&self.served_at[b.index()]))
            });
        let (rank, only) = match pick {
            _ if drop_now => (FlashPriority::Drop, None),
            Some(source) => (self.denied_rank[source.index()], Some(source)),
            None => (FlashPriority::Ambient, None),
        };
        let only_bits = only.map_or(0, |s| s.index() as u16 + 1);
        gate.token
            .store(only_bits << 8 | u16::from(rank as u8 + 1), Ordering::Release);
        self.issued = true;
        // Un refus avant le prochain service vient d'un jeton déjà pris dans l'image : budget.
        self.closed = Closed::Budget;
        Some((rank, only))
    }

    /// Relève les refus du guichet ; rend le bilan de la seconde quand elle se termine.
    fn collect(&mut self, gate: &FlashGate, now: f64) -> Option<DeniedReport> {
        let mut report = None;
        if now - self.second_at >= 1.0 {
            report = self.report();
            self.second_at = now;
            self.second_denied = [0; FlashSource::COUNT];
            self.second_budget = 0;
            self.second_rank = 0;
            self.second_killed = 0;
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

    fn report(&self) -> Option<DeniedReport> {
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
            starts: self.second_starts,
            top,
            top_count,
        })
    }
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;

//! Ableton Link (J3-04) : tempo et phase partagés avec les autres applications du réseau local.
//!
//! ```text
//! réseau local ◀──▶ session Link ──▶ LinkSource::capture ──▶ LinkClock::estimate ──▶ TempoEstimate
//!   (rusty_link, feature `link`)       (µs, tempo, temps)      pairs ≥ 1 sinon rien     ──▶ arbitre (cf-analysis)
//! ```
//!
//! Tout ce qui ne touche pas la bibliothèque C++ vit ici sans feature : le trait [`LinkSource`], l'estimation
//! ([`LinkClock`]) et une session simulée ([`FakeLink`]) qui permet de tester le tempo, la phase et la perte des pairs
//! sans réseau. Seul [`AblLinkSource`] (feature `link`) parle à Link.
//!
//! La bibliothèque Link est sous licence GPL-2.0-or-later (ou licence commerciale d'Ableton) : la feature `link` est
//! donc **désactivée par défaut**, et un binaire distribué qui l'embarque devient GPL (voir `docs/guide-operateur.md`).
//!
//! Le **quantum** est de 4 temps (une mesure) : la phase de Link est alors celle de la mesure, et l'estimation annonce
//! `bar_aligned` (le temps 1 est connu). Une session sans pair n'est pas une source : Link seul ne ferait que renvoyer
//! son propre tempo par défaut.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::TempoEstimate;

/// Temps par quantum : une mesure en 4/4.
pub const LINK_QUANTUM: f64 = 4.0;

/// Ce que Link dit à un instant : son horloge, le tempo de la session, et la position en temps à cet instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkSnapshot {
    /// Horloge propre de Link (µs), celle des appels de la bibliothèque.
    pub micros: i64,
    /// Tempo de la session (BPM).
    pub tempo_bpm: f64,
    /// Position en temps à `micros`, pour [`LINK_QUANTUM`] : sa partie entière modulo 4 est le temps dans la mesure.
    pub beat: f64,
}

/// Une session Link : réelle ([`AblLinkSource`]) ou simulée ([`FakeLink`]).
pub trait LinkSource: Send + Sync + fmt::Debug {
    /// Active ou coupe la participation au réseau.
    fn set_enabled(&mut self, enabled: bool);

    /// La session est active.
    fn is_enabled(&self) -> bool;

    /// Nombre d'autres applications dans la session.
    fn peers(&self) -> u64;

    /// L'état de la session à l'instant présent, lu une fois (horloge et position cohérentes entre elles).
    fn capture(&mut self) -> LinkSnapshot;
}

/// La source de tempo Link : la session, et ce qu'on en tire pour l'arbitre.
#[derive(Debug)]
pub struct LinkClock {
    source: Box<dyn LinkSource>,
}

impl LinkClock {
    /// Enveloppe une session et l'active.
    #[must_use]
    pub fn new(mut source: Box<dyn LinkSource>) -> Self {
        source.set_enabled(true);
        Self { source }
    }

    /// Nombre d'autres applications dans la session (0 : Link tourne mais n'est pas une source).
    #[must_use]
    pub fn peers(&self) -> u64 {
        self.source.peers()
    }

    /// Active ou coupe Link.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.source.set_enabled(enabled);
    }

    /// Link est actif.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.source.is_enabled()
    }

    /// Le tempo et la position, ancrés à `now_s` (l'horloge monotone de l'application). `None` sans pair, coupé, ou si
    /// Link rend un tempo inutilisable.
    pub fn estimate(&mut self, now_s: f64) -> Option<TempoEstimate> {
        if !self.source.is_enabled() || self.source.peers() == 0 {
            return None;
        }
        let snapshot = self.source.capture();
        let usable = snapshot.tempo_bpm.is_finite() && snapshot.tempo_bpm > 0.0 && snapshot.beat.is_finite();
        usable.then_some(TempoEstimate {
            time_s: now_s,
            beat: snapshot.beat,
            bpm: snapshot.tempo_bpm,
            bar_aligned: true,
            confidence: 1.0,
        })
    }
}

/// Une session Link simulée : pairs et tempo réglables, la position avance avec l'horloge qu'on lui donne.
///
/// Cloner donne une poignée sur la même session : le test garde une poignée pour changer le tempo ou faire partir les
/// pairs pendant que la session simulée vit dans la [`LinkClock`].
#[derive(Debug, Clone)]
pub struct FakeLink {
    shared: Arc<FakeShared>,
}

#[derive(Debug)]
struct FakeShared {
    enabled: std::sync::atomic::AtomicBool,
    peers: AtomicU64,
    /// Tempo en milli-BPM.
    tempo_milli: AtomicU64,
    /// Horloge de Link (µs), avancée à la main.
    micros: std::sync::atomic::AtomicI64,
    /// Position à `micros == 0`, en milli-temps.
    beat0_milli: std::sync::atomic::AtomicI64,
}

impl FakeLink {
    /// Une session simulée à `bpm`, sans pair, avec l'horloge à 0 et la position à 0.
    #[must_use]
    pub fn new(bpm: f64) -> Self {
        Self {
            shared: Arc::new(FakeShared {
                enabled: std::sync::atomic::AtomicBool::new(false),
                peers: AtomicU64::new(0),
                tempo_milli: AtomicU64::new(to_milli(bpm)),
                micros: std::sync::atomic::AtomicI64::new(0),
                beat0_milli: std::sync::atomic::AtomicI64::new(0),
            }),
        }
    }

    /// Fixe le nombre de pairs.
    pub fn set_peers(&self, peers: u64) {
        self.shared.peers.store(peers, Ordering::Relaxed);
    }

    /// Change le tempo de la session.
    pub fn set_tempo(&self, bpm: f64) {
        self.shared.tempo_milli.store(to_milli(bpm), Ordering::Relaxed);
    }

    /// Avance l'horloge de Link de `seconds`.
    pub fn advance(&self, seconds: f64) {
        self.shared
            .micros
            .fetch_add((seconds * 1_000_000.0).round() as i64, Ordering::Relaxed);
    }
}

fn to_milli(value: f64) -> u64 {
    (value * 1000.0).round().max(0.0) as u64
}

impl LinkSource for FakeLink {
    fn set_enabled(&mut self, enabled: bool) {
        self.shared.enabled.store(enabled, Ordering::Relaxed);
    }

    fn is_enabled(&self) -> bool {
        self.shared.enabled.load(Ordering::Relaxed)
    }

    fn peers(&self) -> u64 {
        self.shared.peers.load(Ordering::Relaxed)
    }

    fn capture(&mut self) -> LinkSnapshot {
        let micros = self.shared.micros.load(Ordering::Relaxed);
        let tempo_bpm = self.shared.tempo_milli.load(Ordering::Relaxed) as f64 / 1000.0;
        let beat0 = self.shared.beat0_milli.load(Ordering::Relaxed) as f64 / 1000.0;
        LinkSnapshot {
            micros,
            tempo_bpm,
            beat: beat0 + micros as f64 / 1_000_000.0 * tempo_bpm / 60.0,
        }
    }
}

#[cfg(feature = "link")]
pub use real::AblLinkSource;

#[cfg(feature = "link")]
mod real {
    use std::sync::Mutex;

    use rusty_link::{AblLink, SessionState};

    use super::{LINK_QUANTUM, LinkSnapshot, LinkSource};

    /// La vraie session Link (bibliothèque C++ d'Ableton, via `rusty_link`).
    pub struct AblLinkSource {
        link: AblLink,
        /// `SessionState` est `Send` sans être `Sync` : le `Mutex` rend la session partageable entre threads (il n'est
        /// jamais disputé, seul le fil principal l'utilise).
        state: Mutex<SessionState>,
    }

    impl std::fmt::Debug for AblLinkSource {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("AblLinkSource")
                .field("enabled", &self.link.is_enabled())
                .field("peers", &self.link.num_peers())
                .finish_non_exhaustive()
        }
    }

    impl AblLinkSource {
        /// Une session non encore active, au tempo `bpm` tant qu'aucun pair n'en impose un.
        #[must_use]
        pub fn new(bpm: f64) -> Self {
            Self {
                link: AblLink::new(bpm),
                state: Mutex::new(SessionState::new()),
            }
        }

        /// Propose un tempo à la session : tous les pairs le suivent. Réservé aux tests et aux outils ; l'application
        /// suit le tempo des autres, elle ne le leur impose pas.
        pub fn propose_tempo(&mut self, bpm: f64) {
            if let Ok(state) = self.state.get_mut() {
                self.link.capture_app_session_state(state);
                state.set_tempo(bpm, self.link.clock_micros());
                self.link.commit_app_session_state(state);
            }
        }
    }

    impl LinkSource for AblLinkSource {
        fn set_enabled(&mut self, enabled: bool) {
            self.link.enable(enabled);
        }

        fn is_enabled(&self) -> bool {
            self.link.is_enabled()
        }

        fn peers(&self) -> u64 {
            self.link.num_peers()
        }

        fn capture(&mut self) -> LinkSnapshot {
            // Le fil de l'application (et non le fil audio) : l'état « app » de Link, qui peut verrouiller.
            let micros = self.link.clock_micros();
            let Ok(state) = self.state.get_mut() else {
                // Mutex empoisonné : impossible, personne d'autre ne le prend ; un instantané sans tempo est écarté.
                return LinkSnapshot {
                    micros,
                    tempo_bpm: 0.0,
                    beat: 0.0,
                };
            };
            self.link.capture_app_session_state(state);
            LinkSnapshot {
                micros,
                tempo_bpm: state.tempo(),
                beat: state.beat_at_time(micros, LINK_QUANTUM),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(fake: &FakeLink) -> LinkClock {
        LinkClock::new(Box::new(fake.clone()))
    }

    #[test]
    fn sans_pair_link_n_est_pas_une_source() {
        let fake = FakeLink::new(120.0);
        let mut link = clock(&fake);
        assert!(link.is_enabled());
        assert_eq!(link.peers(), 0);
        assert_eq!(link.estimate(1.0), None);
    }

    #[test]
    fn avec_un_pair_le_tempo_et_la_phase_sont_suivis() {
        let fake = FakeLink::new(126.0);
        fake.set_peers(2);
        let mut link = clock(&fake);
        let first = link.estimate(10.0).expect("une estimation");
        assert!((first.bpm - 126.0).abs() < 1e-9);
        assert!(first.bar_aligned);
        assert!((first.beat).abs() < 1e-9);
        // Deux secondes à 126 BPM : 4,2 temps ; l'estimation suit l'horloge de Link.
        fake.advance(2.0);
        let later = link.estimate(12.0).expect("une estimation");
        assert!((later.beat - 4.2).abs() < 1e-6, "{}", later.beat);
        // Le pair change le tempo : l'estimation le suit.
        fake.set_tempo(90.0);
        let changed = link.estimate(12.1).expect("une estimation");
        assert!((changed.bpm - 90.0).abs() < 1e-9);
    }

    #[test]
    fn la_perte_des_pairs_et_la_coupure_retirent_la_source() {
        let fake = FakeLink::new(128.0);
        fake.set_peers(1);
        let mut link = clock(&fake);
        assert!(link.estimate(0.0).is_some());
        fake.set_peers(0);
        assert_eq!(link.estimate(1.0), None, "plus de pair : repli sur les autres sources");
        fake.set_peers(1);
        link.set_enabled(false);
        assert_eq!(link.estimate(2.0), None, "Link coupé");
    }

    #[test]
    fn un_tempo_inutilisable_est_ecarte() {
        let fake = FakeLink::new(0.0);
        fake.set_peers(1);
        assert_eq!(clock(&fake).estimate(0.0), None);
    }
}

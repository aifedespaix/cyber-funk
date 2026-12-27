//! Le **plafond mesuré** : dernier verrou sur l'image finale (WCAG 2.3.1).
//!
//! Le budget ([`super::budget`]) borne les départs que les effets déclarent. Il ne voit ni l'effet non relié, ni la
//! palette qui change, ni le bloom qui s'emballe, ni la coupe mal estimée. Ce plafond regarde **l'image que reçoit le
//! public** (mesurée par la carte graphique, comptée par [`FlashMeter`]) et, si elle s'approche de 3 flashs par
//! seconde, **lisse** la sortie : le post-process borne la variation de la luminance moyenne de chaque case de la
//! grille d'une image à l'autre (`|ΔȲ| ≤ R·dt`, et de même pour le rouge saturé) en mélangeant chaque pixel à la sortie
//! précédente dans la seule proportion nécessaire ([`cell_hold`], interpolée entre cases), sans jamais couper l'image.
//! Une zone dont la luminance moyenne ne bouge pas (mouvement de caméra) n'est pas traînée. Pendant ce temps, le
//! budget refuse tout départ ([`super::FlashBudget::set_ceiling_hold`]).
//!
//! # Le retard de la mesure
//!
//! La mesure de l'image `N` arrive au monde principal à l'image `N + k` (lecture asynchrone : `k` vaut 2 à 4 en
//! pratique, rendu en parallèle compris) ; la décision prise à `N + k` s'applique à l'image `N + k`. Ce qu'on corrige
//! est donc toujours l'image `N + k`, jamais celle qu'on a mesurée. `k` est connu à chaque image (le tampon de l'image
//! mesurée revient avec sa grille) et la preuve qui suit en tient compte, en **images** (une transition par case et
//! par image au plus, quelle que soit la durée d'une image).
//!
//! Notations : `C(m)` = transitions réelles de l'écran dans la seconde qui finit à l'image `m` ; `n` = le compte de la
//! dernière image mesurée, `m − k`. Un flash = deux transitions ; 3 flashs/s ⇔ `C ≤ 7` (`⌊7/2⌋ = 3`). Les images
//! `m − k + 1 … m − 1` ne sont pas encore vues : `C(m − 1) ≤ n + k − 1`.
//!
//! 1. **Engagement.** Le plafond s'engage dès que `n ≥ min(`[`ENGAGE_TRANSITIONS`]`, 8 − k)`. Libre, l'image `m`
//!    vérifie donc `n ≤ 7 − k`, d'où `C(m) ≤ n + k ≤ 7`. Le seuil de 5 (2,5 flashs : un 3ᵉ flash commence) est la marge ;
//!    `8 − k` le resserre quand la mesure prend du retard (`k = 4` → 4, `k = 5` → 3…).
//! 2. **Gel d'engagement.** De l'engagement à l'arrivée de la mesure de la dernière image libre, `R = 0` : la sortie
//!    tient l'image (aucune transition possible). À la fin du gel, `n` voit tout ce qui a été passé libre.
//! 3. **Plafonné.** Avec `R ≤` [`DUCK_SLEW`] (0,5 /s), une case met au moins `0,1 / 0,5 = 0,2 s` pour parcourir une
//!    transition : tant que la mesure a moins de [`BLIND_LAG_S`] (0,2 s) de retard, au plus une transition échappe à
//!    `n`. Si `n ≥ 7`, `R = 0` ; sinon `C ≤ n + 1 ≤ 7`, et la transition suivante sera vue avant de pouvoir finir.
//!    Régime établi : au plus `0,5 / 0,1 = 5` transitions par seconde (+1 au bord), soit 3 flashs.
//! 4. **Relâchement.** Après [`HOLD_S`] sans danger (`n ≤` [`CALM_TRANSITIONS`]), le niveau décroît en
//!    [`RELEASE_S`] et `R = DUCK_SLEW / niveau²` remonte progressivement : la sortie rattrape l'image en un fondu, jamais
//!    d'un coup. Pendant le relâchement la règle d'engagement (1) s'applique comme en libre, gel compris.
//! 5. **Mesure aveugle.** Si la dernière mesure a plus de [`BLIND_LAG_FRAMES`] images ou de [`BLIND_LAG_S`] de retard,
//!    le plafond s'engage sans gel (les mesures peuvent ne jamais revenir : un gel figerait l'image) avec
//!    `R = DUCK_SLEW` : au plus 5 transitions par seconde, soit 3 flashs/s en régime établi ; la borne glissante exacte
//!    n'est plus prouvée tant que dure l'aveuglement (journal `flash.ducked`, motif `blind`).
//!
//! `FlashKill` ou respiration : seuil d'engagement abaissé à [`ENGAGE_TRANSITIONS_STRICT`] et pente divisée par deux.
//!
//! Approximations, rattrapées par la boucle fermée (la mesure porte sur la sortie : si une case dépasse quand même,
//! `n` le voit et `R` tombe à 0) : la proportion est interpolée entre centres de cases (sans quoi des blocs se
//! verraient), donc exacte au centre d'une case seulement ; la passe calcule ses moyennes sur l'image d'entrée de la
//! même image (pas de retard), mais un pixel sur quatre ; le seuil de saturation du rouge (`R/(R+G+B) ≥ 0,8`) peut
//! faire basculer un pixel d'un coup.

use super::cells::CellMask;
use super::meter::{FlashMeter, LumaFrame, MeterReading};

/// Transitions mesurées sur une seconde qui engagent le plafond (2,5 flashs : un 3ᵉ flash commence).
pub const ENGAGE_TRANSITIONS: u8 = 5;
/// … en `FlashKill` ou respiration (1,5 flash).
pub const ENGAGE_TRANSITIONS_STRICT: u8 = 3;
/// Transitions à partir desquelles la sortie est tenue (`R = 0`) : 7 = 3 flashs.
pub const FREEZE_TRANSITIONS: u8 = MAX_TRANSITIONS;
/// Au plus ce nombre de transitions sur la seconde pour relâcher.
pub const CALM_TRANSITIONS: u8 = 2;
/// Tenue (s) du plafond après la dernière mesure dangereuse.
pub const HOLD_S: f64 = 1.0;
/// Durée (s) du relâchement, plafond plein → libre.
pub const RELEASE_S: f64 = 1.5;
/// Pente maximale de luminance relative d'un pixel, plafond plein (par seconde).
pub const DUCK_SLEW: f32 = 0.5;
/// Facteur de pente en `FlashKill` / respiration.
pub const STRICT_FACTOR: f32 = 0.5;
/// Plafond de la preuve : 7 transitions sur une seconde = 3 flashs.
pub const MAX_TRANSITIONS: u8 = 7;
/// Retard de la mesure (images) au-delà duquel elle est aveugle (le seuil `8 − k` tomberait à zéro).
pub const BLIND_LAG_FRAMES: u64 = 7;
/// Retard de la mesure (s) au-delà duquel elle est aveugle : `FLASH_DELTA / DUCK_SLEW`, le temps d'une transition
/// plafonnée (point 3 de la preuve).
pub const BLIND_LAG_S: f64 = 0.2;
/// Pas de temps maximal pris en compte par mise à jour (s).
const MAX_DT: f64 = 0.1;

/// Ce que le spectacle permet : flashs actifs, respiration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CeilingPolicy {
    /// Réglage des flashs actif (pas de `FlashKill`).
    pub flashes: bool,
    /// Mode respiration.
    pub breathing: bool,
}

impl CeilingPolicy {
    const fn strict(self) -> bool {
        !self.flashes || self.breathing
    }
}

/// Pourquoi le plafond s'est engagé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuckReason {
    /// La mesure s'approche de 3 flashs/s.
    Measured,
    /// La mesure est en retard : on ne sait plus ce que voit le public.
    Blind,
}

impl DuckReason {
    /// Nom stable, pour le journal.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Blind => "blind",
        }
    }
}

/// Début ou fin du plafonnement (journal `flash.ducked`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DuckEvent {
    /// Le plafond s'engage.
    Start {
        /// Instant (s).
        at_s: f64,
        /// Motif.
        reason: DuckReason,
        /// Transitions mesurées sur la seconde.
        transitions: u8,
    },
    /// La sortie est de nouveau libre.
    End {
        /// Instant (s).
        at_s: f64,
        /// Durée du plafonnement (s).
        duration_s: f64,
    },
}

/// Bilan d'une seconde où au moins un flash a été mesuré (journal `flash.measured`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredReport {
    /// Début de la seconde (s).
    pub at_s: f64,
    /// Plus grand nombre de flashs mesurés sur une seconde glissante pendant cette seconde.
    pub flashes: u8,
    /// Plus grand nombre de transitions.
    pub transitions: u8,
    /// Le compte venait du rouge saturé.
    pub red: bool,
    /// Plus grande variation de luminance comptée (0..1).
    pub peak_delta: f32,
    /// Plus grande part de l'écran qui a flashé (0..1).
    pub share: f32,
    /// Le plafond a été engagé pendant la seconde.
    pub ducked: bool,
    /// Les cases qui ont flashé pendant la seconde (réunion des lectures) : **où** pulse l'image.
    pub cells: CellMask,
}

/// Ce qu'une mise à jour demande au rendu et au budget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CeilingOutput {
    /// Niveau du plafond, 0 (libre) → 1 (plein).
    pub level: f32,
    /// Pente maximale de luminance d'un pixel (par seconde) ; `None` : sortie libre. `Some(0.0)` : image tenue.
    pub slew_per_s: Option<f32>,
    /// Le budget doit refuser tout départ.
    pub hold_starts: bool,
    /// Début ou fin du plafonnement à cette mise à jour.
    pub event: Option<DuckEvent>,
    /// Bilan de la seconde qui vient de finir, s'il y a eu au moins un flash mesuré.
    pub report: Option<MeasuredReport>,
    /// Retard de la dernière mesure (images) ; 0 avant la première.
    pub lag_frames: u64,
    /// La mesure est en retard (point 5 de la preuve).
    pub blind: bool,
}

/// Le plafond : le détecteur et la décision. Écrit par un seul système, une fois par image. Taille fixe.
#[derive(Clone, Debug)]
pub struct FlashCeiling {
    meter: FlashMeter,
    level: f32,
    reason: DuckReason,
    since: f64,
    hold_until: f64,
    /// Image d'engagement : tenue tant que la mesure de l'image d'avant n'est pas arrivée.
    freeze_from: Option<u64>,
    last_now: Option<f64>,
    second: Option<MeasuredReport>,
}

impl Default for FlashCeiling {
    fn default() -> Self {
        Self::new()
    }
}

impl FlashCeiling {
    /// Plafond libre, aucune mesure.
    #[must_use]
    pub fn new() -> Self {
        Self {
            meter: FlashMeter::new(),
            level: 0.0,
            reason: DuckReason::Measured,
            since: 0.0,
            hold_until: f64::NEG_INFINITY,
            freeze_from: None,
            last_now: None,
            second: None,
        }
    }

    /// Le détecteur (dernière lecture).
    #[must_use]
    pub const fn meter(&self) -> &FlashMeter {
        &self.meter
    }

    /// Niveau courant (0 libre → 1 plein).
    #[must_use]
    pub const fn level(&self) -> f32 {
        self.level
    }

    /// Prend en compte une image mesurée (dans l'ordre des images).
    pub fn observe(&mut self, frame: &LumaFrame) {
        let Some(reading) = self.meter.observe(frame).copied() else {
            return;
        };
        if reading.flashes > 0 {
            let s = self.second.get_or_insert(MeasuredReport {
                at_s: reading.t,
                flashes: 0,
                transitions: 0,
                red: false,
                peak_delta: 0.0,
                share: 0.0,
                ducked: false,
                cells: CellMask::EMPTY,
            });
            s.red |= reading.red_transitions >= 2 && reading.red_transitions >= reading.luma_transitions;
            s.flashes = s.flashes.max(reading.flashes);
            s.transitions = s.transitions.max(reading.transitions);
            s.peak_delta = s.peak_delta.max(reading.peak_delta);
            s.share = s.share.max(reading.share);
            s.cells.union(reading.cells);
        } else if let Some(s) = &mut self.second {
            s.peak_delta = s.peak_delta.max(reading.peak_delta);
        }
    }

    /// La décision de l'image `frame` (numéro du monde principal) à l'instant `now` (s, horloge réelle).
    pub fn update(&mut self, frame: u64, now: f64, policy: CeilingPolicy) -> CeilingOutput {
        let dt = self.last_now.map_or(0.0, |last| (now - last).clamp(0.0, MAX_DT));
        self.last_now = Some(now);
        let reading: MeterReading = *self.meter.reading();
        let last = self.meter.last_frame();
        let lag = last.map_or(0, |l| frame.saturating_sub(l));
        let blind = last.is_some() && (lag > BLIND_LAG_FRAMES || now - reading.t > BLIND_LAG_S);
        let n = reading.transitions;
        let strict = policy.strict();
        let margin = if strict {
            ENGAGE_TRANSITIONS_STRICT
        } else {
            ENGAGE_TRANSITIONS
        };
        // Point 1 de la preuve : libre seulement si `n + k ≤ 7`.
        let engage_at = margin.min((MAX_TRANSITIONS + 1).saturating_sub(lag.min(8) as u8));
        let mut event = None;
        if n >= engage_at || blind {
            if self.level < 1.0 {
                // Engagement (ou ré-engagement pendant un relâchement) : gel jusqu'à la mesure de la dernière image
                // libre. Aveugle, pas de gel (la mesure peut ne pas revenir).
                self.freeze_from = (!blind).then_some(frame);
                if self.level <= 0.0 {
                    self.reason = if blind { DuckReason::Blind } else { DuckReason::Measured };
                    self.since = now;
                    event = Some(DuckEvent::Start {
                        at_s: now,
                        reason: self.reason,
                        transitions: n,
                    });
                }
            }
            self.level = 1.0;
            self.hold_until = now + HOLD_S;
        } else if self.level > 0.0 && now >= self.hold_until && n <= CALM_TRANSITIONS {
            self.level = (f64::from(self.level) - dt / RELEASE_S).max(0.0) as f32;
            if self.level <= 0.0 {
                event = Some(DuckEvent::End {
                    at_s: now,
                    duration_s: now - self.since,
                });
            }
        }
        if let Some(from) = self.freeze_from
            && last.is_some_and(|l| l + 1 >= from)
        {
            self.freeze_from = None;
        }
        let base = if strict { DUCK_SLEW * STRICT_FACTOR } else { DUCK_SLEW };
        let slew_per_s = (self.level > 0.0).then(|| {
            if blind {
                base
            } else if self.freeze_from.is_some() || n >= FREEZE_TRANSITIONS {
                0.0
            } else {
                base / (self.level * self.level)
            }
        });
        let report = self.close_second(now);
        CeilingOutput {
            level: self.level,
            slew_per_s,
            hold_starts: self.level > 0.0,
            event,
            report,
            lag_frames: lag,
            blind,
        }
    }

    /// Clôt la seconde de bilan quand elle est écoulée.
    fn close_second(&mut self, now: f64) -> Option<MeasuredReport> {
        let ducked = self.level > 0.0;
        let s = self.second.as_mut()?;
        s.ducked |= ducked;
        if now - s.at_s < 1.0 {
            return None;
        }
        self.second.take()
    }
}

/// Coefficients de la luminance relative (linéaire, Rec. 709 / sRGB).
pub const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// La grandeur rouge (`R − G − B`) a son propre seuil, `RED_DELTA / RED_SCALE = 0,0625` contre `0,1` en luminance :
/// sa pente est réduite d'autant.
pub const RED_SLEW_RATIO: f32 = super::meter::RED_DELTA / super::meter::RED_SCALE / super::meter::FLASH_DELTA;

/// La part de la sortie précédente à garder dans une case (**miroir de référence** du shader `ceiling.wgsl`) :
/// `input` et `prev` sont les moyennes de la case (luminance relative, rouge saturé) de l'image du rendu et de la
/// sortie précédente ; `max_step` la variation permise à la moyenne de luminance dans cette image (`R · dt` ; `None` :
/// sortie libre). Mélanger chaque pixel de la case dans cette proportion (`out = mix(image, sortie précédente, part)`)
/// ramène la variation de la moyenne à `max_step` (et à `max_step · RED_SLEW_RATIO` pour le rouge) : une case dont la
/// moyenne bouge peu n'est pas touchée, même si ses pixels bougent (mouvement de caméra).
#[must_use]
pub fn cell_hold(input: [f32; 2], prev: [f32; 2], max_step: Option<f32>) -> f32 {
    let Some(step) = max_step else {
        return 0.0;
    };
    let step = step.max(0.0);
    let part = |delta: f32, allowed: f32| if delta > allowed { 1.0 - allowed / delta } else { 0.0 };
    let luma = part((input[0] - prev[0]).abs(), step);
    let red = part((input[1] - prev[1]).abs(), step * RED_SLEW_RATIO);
    luma.max(red).clamp(0.0, 1.0)
}

/// Un pixel de la passe : `mix(image, sortie précédente, part)` (miroir du shader).
#[must_use]
pub fn ceiling_pixel(prev: [f32; 3], input: [f32; 3], hold: f32) -> [f32; 3] {
    let k = hold.clamp(0.0, 1.0);
    [
        input[0] + (prev[0] - input[0]) * k,
        input[1] + (prev[1] - input[1]) * k,
        input[2] + (prev[2] - input[2]) * k,
    ]
}

#[cfg(test)]
#[path = "ceiling_tests.rs"]
mod tests;

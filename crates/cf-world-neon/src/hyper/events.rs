//! Les cinq événements du quartier Hyper-Transit (P1 §1.3) : détection sur les signaux, bascule de Schmitt,
//! quantification, cooldown, et toute variation de luminance passée par le limiteur photosensible (règle 7).
//!
//! | ID | Déclenchement (score > 1) | Départ | Cooldown | Ce qui passe par le limiteur |
//! |---|---|---|---|---|
//! | EV1 cascade | `z(F_B) > 2 ∧ B > 0,6` | tout de suite | ½ temps | l'éclat de l'onde sur les anneaux |
//! | EV2 hyperdrive | armé par `pente(centroïde) > 0` 4 mesures `∧ B < 0,3` ; tir `E_f − E_s > 0,35 ∧ B > 0,7` | mesure | 16 mesures | l'éclair du tir et le stroboscope |
//! | EV3 orage d'arcs | `z(F_H) > 2,5` sur 3 temps de 4 | temps | 4 mesures | chaque salve d'arcs (un temps) |
//! | EV4 apnée | `E_s < 0,25` pendant 2 mesures, fin à `E_s > 0,4` | — | — | rien : une rampe de pente bornée |
//! | EV5 surcharge | `Q ≥ 1` | mesure | 8 mesures | l'anneau de choc |
//!
//! Les éclats du tube (EV1, EV2, stroboscope, EV5) partagent **un** limiteur : ils couvrent tous l'image entière et WCAG
//! compte les flashs de la zone, pas de l'effet. Les arcs (EV3), petits et posés sur la plaine, ont le leur. Le niveau
//! rendu est celui du limiteur ; l'effet qui l'a obtenu en dernier le porte ([`Owner`]).

use cf_show::limiter::{Channel, FlashLimiter, FlashRequest, MIN_FADE};

use super::trigger::{Quantize, Trigger, TriggerSpec, above, below};

/// Réglages des événements (valeurs de départ de P1 §1.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventTuning {
    /// EV1 : célérité de l'onde (m/s) et sa durée de vie `τ` (s).
    pub cascade_speed: f32,
    /// EV1 : `τ` de l'onde (s).
    pub cascade_tau_s: f32,
    /// EV5 : gain de charge `γ` (1/s par unité de B) et fuite `τ_Q` (s) de `Q̇ = γ·B − Q/τ_Q`.
    pub charge_gain: f32,
    /// EV5 : `τ_Q` (s).
    pub charge_tau_s: f32,
    /// EV5 : célérité de l'anneau de choc (m/s) et sa durée de vie (s).
    pub shock_speed: f32,
    /// EV5 : durée de vie de l'anneau de choc (s).
    pub shock_tau_s: f32,
    /// EV4 : lumière qui reste au plasma et à l'horizon (le reste s'éteint).
    pub apnea_floor: f32,
}

impl Default for EventTuning {
    fn default() -> Self {
        Self {
            cascade_speed: 150.0,
            cascade_tau_s: 0.18,
            // Sous B = 0,8 tenu, Q tend vers γ·B·τ_Q = 1,2 : la surcharge tombe après ~9 s de basses pleines.
            charge_gain: 0.25,
            charge_tau_s: 6.0,
            shock_speed: 120.0,
            shock_tau_s: 0.6,
            apnea_floor: 0.2,
        }
    }
}

/// Les signaux d'une image (P1 §0).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HyperInput {
    /// Durée de l'image (s).
    pub dt_s: f32,
    /// Horloge (s).
    pub now_s: f64,
    /// Temps musical continu (4 par mesure, croissant).
    pub beat: f64,
    /// Tempo (BPM), 0 s'il n'est pas établi.
    pub bpm: f32,
    /// Basses, médiums, aigus, 0..1.
    pub bass: f32,
    /// Médiums.
    pub mid: f32,
    /// Aigus.
    pub high: f32,
    /// Volume global, 0..1 (source de `E_f` et `E_s`).
    pub loud: f32,
    /// Brillance (le centroïde spectral), 0..1.
    pub brightness: f32,
    /// `z(F_B)`, score z du flux des basses.
    pub z_bass: f32,
    /// `z(F_H)`, score z du flux des aigus.
    pub z_high: f32,
    /// `(flashes, respiration)` du spectacle ; `None` sans spectacle.
    pub policy: Option<(bool, bool)>,
}

/// Identifiant d'idée d'EV2 (budget de mise en scène).
pub const IDEA_HYPERDRIVE: &str = "hyper:hyperdrive";
/// Identifiant d'idée d'EV3.
pub const IDEA_ARCS: &str = "hyper:arcs";

/// Qui porte l'éclat du limiteur du tube.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Owner {
    /// Personne.
    #[default]
    None,
    /// EV1.
    Cascade,
    /// EV2 (tir).
    Hyperdrive,
    /// Stroboscope (pendant EV2).
    Strobe,
    /// EV5.
    Shock,
}

/// Ce que les shaders lisent des événements. Tout est déjà limité.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HyperFx {
    /// Âges (s) des quatre dernières ondes EV1, la plus récente d'abord (60 : aucune).
    pub cascade_age: [f32; 4],
    /// Éclat des ondes EV1 (limiteur), 0..1.
    pub cascade: f32,
    /// Enveloppe d'EV2 `e = exp(−t/2T_mesure)`, 0..1 (géométrie : anneaux ×2, `κ0` ×3, étirement).
    pub hyper: f32,
    /// Éclair du tir d'EV2 (limiteur), 0..1.
    pub hyper_flash: f32,
    /// Stroboscope spatial (anneaux alternés), 0..1 (limiteur).
    pub strobe: f32,
    /// Salve d'arcs EV3 (limiteur), 0..1.
    pub arcs: f32,
    /// Nombre d'arcs de la salve, `ceil(6·H)`.
    pub arc_count: u32,
    /// Numéro du temps de la salve (graine du choix des pylônes `h(id, N_beat)`).
    pub arc_beat: u32,
    /// Lumière gardée par EV4 (1 : rien d'éteint, `apnea_floor` : apnée complète).
    pub light: f32,
    /// EV4 en cours (l'atmosphère s'épaissit, `AtmosphereLook::apnea`).
    pub apnea: bool,
    /// Charge du générateur `Q`, 0..1+.
    pub charge: f32,
    /// Âge (s) de la dernière décharge EV5 (60 : aucune).
    pub shock_age: f32,
    /// Éclat de l'anneau de choc (limiteur), 0..1.
    pub shock: f32,
}

/// Âge d'une onde qui n'a pas eu lieu.
pub const NEVER_S: f32 = 60.0;
/// Constantes de temps (s) de `E_f` et `E_s` (P1 §0).
const FAST_TAU_S: f32 = 0.3;
const SLOW_TAU_S: f32 = 4.0;
/// Constante de temps (s) du lissage du centroïde avant sa pente.
const CENTROID_TAU_S: f32 = 1.0;
/// Échelle de la pente du centroïde (1/s) : `pente > 0` devient le score `1 + pente/échelle`.
const SLOPE_SCALE: f32 = 0.02;

fn ema(value: &mut f32, x: f32, dt: f32, tau: f32) {
    *value += (x - *value) * (1.0 - (-dt / tau.max(1e-3)).exp());
}

/// Les cinq événements. Taille fixe, sans allocation ; une instance par monde.
#[derive(Debug, Clone)]
pub struct HyperEvents {
    tuning: EventTuning,
    cascade: Trigger,
    arm: Trigger,
    fire: Trigger,
    arcs: Trigger,
    apnea: Trigger,
    shock: Trigger,
    tube: FlashLimiter,
    plain: FlashLimiter,
    owner: Owner,
    fast: f32,
    slow: f32,
    centroid: f32,
    slope: f32,
    /// Part des derniers temps où `z(F_H) > 2,5` (moyenne glissante sur 4 temps).
    hat_share: f32,
    armed_until: f64,
    hyper_since: Option<f64>,
    storm_until: f64,
    last_beat: f64,
    fx: HyperFx,
}

impl Default for HyperEvents {
    fn default() -> Self {
        Self::new(EventTuning::default())
    }
}

impl HyperEvents {
    /// Relie les deux limiteurs au budget de flashs unique de l'écran.
    pub fn link(&mut self, gate: &std::sync::Arc<cf_show::limiter::FlashGate>) {
        self.tube.link(gate, cf_show::limiter::FlashSource::Hyper);
        self.plain.link(gate, cf_show::limiter::FlashSource::Hyper);
    }

    /// Des événements au repos.
    #[must_use]
    pub fn new(tuning: EventTuning) -> Self {
        Self {
            tuning,
            cascade: Trigger::new(TriggerSpec::new(Quantize::Now, 0.5)),
            arm: Trigger::new(TriggerSpec::new(Quantize::Now, 0.0).hold(16.0)),
            fire: Trigger::new(TriggerSpec::new(Quantize::Bar, 64.0)),
            arcs: Trigger::new(TriggerSpec::new(Quantize::Beat, 16.0)),
            apnea: Trigger::new(TriggerSpec {
                // Fin de l'apnée à `E_s > 0,4` : le score `(1 − E_s)/0,75` y vaut 0,8.
                off: 0.8,
                ..TriggerSpec::new(Quantize::Now, 0.0).hold(8.0)
            }),
            shock: Trigger::new(TriggerSpec::new(Quantize::Bar, 32.0)),
            tube: FlashLimiter::new(),
            plain: FlashLimiter::new(),
            owner: Owner::None,
            fast: 0.0,
            slow: 0.0,
            centroid: 0.0,
            slope: 0.0,
            hat_share: 0.0,
            armed_until: f64::NEG_INFINITY,
            hyper_since: None,
            storm_until: f64::NEG_INFINITY,
            last_beat: f64::NEG_INFINITY,
            fx: HyperFx {
                cascade_age: [NEVER_S; 4],
                light: 1.0,
                shock_age: NEVER_S,
                ..HyperFx::default()
            },
        }
    }

    /// Ce que les shaders lisent.
    #[must_use]
    pub fn fx(&self) -> &HyperFx {
        &self.fx
    }

    /// `E_f` et `E_s`.
    #[must_use]
    pub fn energies(&self) -> (f32, f32) {
        (self.fast, self.slow)
    }

    /// Lance un événement à la main (catalogue, MIDI) : `k` de 1 à 5. Le départ reste soumis au limiteur et au
    /// spectacle, pas au cooldown (l'opérateur décide).
    pub fn force(&mut self, k: u8, input: &HyperInput) {
        match k {
            1 => self.start_cascade(input.now_s),
            2 => self.start_hyper(input.beat, input.now_s),
            3 => self.storm_until = input.beat + 8.0,
            4 => self.fx.apnea = !self.fx.apnea,
            5 => self.fx.charge = 1.0,
            _ => {}
        }
    }

    fn flash(&mut self, owner: Owner, decay_s: f32, now_s: f64) -> bool {
        let request = FlashRequest {
            channel: Channel::Flash,
            peak: Channel::Flash.cap(),
            attack_s: MIN_FADE,
            decay_s,
        };
        let granted = self.tube.trigger(request, now_s);
        if granted {
            self.owner = owner;
        }
        granted
    }

    fn start_cascade(&mut self, now_s: f64) {
        if self.flash(Owner::Cascade, self.tuning.cascade_tau_s.max(MIN_FADE), now_s) {
            self.fx.cascade_age.rotate_right(1);
            self.fx.cascade_age[0] = 0.0;
        }
    }

    fn start_hyper(&mut self, beat: f64, now_s: f64) {
        self.hyper_since = Some(beat);
        self.flash(Owner::Hyperdrive, 0.4, now_s);
    }

    /// Avance d'une image.
    pub fn update(&mut self, input: &HyperInput) -> &HyperFx {
        self.update_with(input, &mut |_, _| true)
    }

    /// Comme [`Self::update`], avec le budget de mise en scène (DA §4.2, C9) : `may_start(id, secondes)` est consulté
    /// quand EV2 ou EV3 va commencer, les deux « idées » du quartier (une idée par phrase). EV1 (accent de kick), EV4
    /// (réponse au break) et EV5 (cycle de charge) sont des réactions, pas des idées : ils n'y passent pas.
    pub fn update_with(
        &mut self,
        input: &HyperInput,
        may_start: &mut dyn FnMut(&'static str, f64) -> bool,
    ) -> &HyperFx {
        let dt = input.dt_s.max(0.0);
        let (flashes, breathing) = input.policy.unwrap_or((false, true));
        self.tube.set_policy(flashes, breathing);
        self.plain.set_policy(flashes, breathing);
        let beat = input.beat;
        let bar_s = if input.bpm > 1.0 { 240.0 / input.bpm } else { 2.0 };

        ema(&mut self.fast, input.loud, dt, FAST_TAU_S);
        ema(&mut self.slow, input.loud, dt, SLOW_TAU_S);
        let before = self.centroid;
        ema(&mut self.centroid, input.brightness, dt, CENTROID_TAU_S);
        if dt > 0.0 {
            ema(&mut self.slope, (self.centroid - before) / dt, dt, CENTROID_TAU_S);
        }
        for age in &mut self.fx.cascade_age {
            *age = (*age + dt).min(NEVER_S);
        }
        self.fx.shock_age = (self.fx.shock_age + dt).min(NEVER_S);

        // EV1 : l'attaque de kick.
        let score = above(input.z_bass, 2.0).min(above(input.bass, 0.6));
        if self.cascade.update(score, beat) {
            self.start_cascade(input.now_s);
        }

        // EV2 : armé par la montée (centroïde qui monte, basses retenues), tiré sur la mesure par la frappe.
        let arm = (1.0 + self.slope / SLOPE_SCALE).min(below(input.bass, 0.3));
        self.arm.update(arm, beat);
        if self.arm.held(beat) {
            // L'armement survit 8 mesures à sa condition : au drop, les basses reviennent justement.
            self.armed_until = beat + 32.0;
        }
        let fire = above(self.fast - self.slow, 0.35).min(above(input.bass, 0.7));
        let armed = beat <= self.armed_until;
        if self.fire.update(if armed { fire } else { 0.0 }, beat) && may_start(IDEA_HYPERDRIVE, f64::from(8.0 * bar_s))
        {
            self.armed_until = f64::NEG_INFINITY;
            self.start_hyper(beat, input.now_s);
        }
        // `e = exp(−t/2T_mesure)`, `t` en temps : `t/2T_mesure = Δtemps/8`.
        self.fx.hyper = self
            .hyper_since
            .map_or(0.0, |since| (-(beat - since).max(0.0) / 8.0).exp() as f32);
        // Stroboscope pendant l'hyperdrive : `m = floor(180/BPM)` éclats par temps au plus (≤ 3/s), le limiteur tranche.
        if self.fx.hyper > 0.3 {
            let m = (180.0 / input.bpm.max(1.0)).floor().max(1.0);
            let per_beat = f64::from(m);
            if self.last_beat.is_finite() && (beat * per_beat).floor() > (self.last_beat * per_beat).floor() {
                let duty = 0.3 * bar_s / 4.0 / m;
                self.flash(Owner::Strobe, duty.max(MIN_FADE), input.now_s);
            }
        }

        // EV3 : transitoires d'aigus soutenus.
        let beat_s = bar_s / 4.0;
        let hot = if input.z_high > 2.5 { 1.0 } else { 0.0 };
        ema(&mut self.hat_share, hot, dt, 4.0 * beat_s);
        if self.arcs.update(self.hat_share / 0.75, beat) && may_start(IDEA_ARCS, f64::from(2.0 * bar_s)) {
            self.storm_until = beat + 8.0;
        }
        if beat < self.storm_until && self.last_beat.is_finite() && beat.floor() > self.last_beat.floor() {
            let request = FlashRequest {
                channel: Channel::Flash,
                peak: Channel::Flash.cap(),
                attack_s: MIN_FADE,
                decay_s: (beat_s / 4.0).max(MIN_FADE),
            };
            if self.plain.trigger(request, input.now_s) {
                self.fx.arc_count = (6.0 * input.high.clamp(0.0, 1.0)).ceil().max(1.0) as u32;
                self.fx.arc_beat = beat.floor().max(0.0) as u32;
            }
        }

        // EV4 : le break. La rampe d'extinction dure au moins une mesure (et au moins 1 s) : pente bornée.
        if self.apnea.update(below(self.slow, 0.25), beat) {
            self.fx.apnea = true;
        }
        if !self.apnea.high() && self.slow > 0.4 {
            self.fx.apnea = false;
        }
        let floor = self.tuning.apnea_floor;
        let target = if self.fx.apnea { floor } else { 1.0 };
        let max_step = (1.0 - floor) / bar_s.max(1.0) * dt;
        self.fx.light += (target - self.fx.light).clamp(-max_step, max_step);

        // EV5 : la charge du générateur.
        let q = &mut self.fx.charge;
        *q += (self.tuning.charge_gain * input.bass.clamp(0.0, 1.0) - *q / self.tuning.charge_tau_s) * dt;
        *q = q.clamp(0.0, 1.5);
        // La décharge a lieu même refusée par le limiteur (la charge retombe) ; seul son éclat est limité.
        if self.shock.update(above(*q, 1.0) + 1e-3, beat) {
            self.fx.charge = 0.0;
            self.fx.shock_age = 0.0;
            self.flash(Owner::Shock, self.tuning.shock_tau_s, input.now_s);
        }

        self.tube.step(dt);
        self.plain.step(dt);
        let level = self.tube.value(Channel::Flash) / Channel::Flash.cap();
        let of = |owner: Owner| if self.owner == owner { level } else { 0.0 };
        self.fx.cascade = of(Owner::Cascade);
        self.fx.hyper_flash = of(Owner::Hyperdrive);
        self.fx.strobe = of(Owner::Strobe);
        self.fx.shock = of(Owner::Shock);
        self.fx.arcs = self.plain.value(Channel::Flash) / Channel::Flash.cap();
        self.last_beat = beat;
        &self.fx
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;

//! Le choix et le lancement d'une cascade : suivre les portes du spectacle, tenter un départ (ordre, drop, tirage),
//! choisir parmi les cascades permises, lancer, terminer. Séparé de [`super`] pour garder chaque fichier lisible ; mêmes
//! règles (pur, temps et hasard injectés).

use bevy::math::DVec3;
use cf_runtime::EventOrigin;

use super::super::kind::{StuntKind, StuntTier};
use super::super::permit::{StuntLink, level_open, permitted};
use super::super::script::{Planned, StuntCtx, StuntEnv, StuntPose, StuntRegistry, StuntShow};
use super::super::world::StuntWorld;
use super::{FIRST_GAP, GAP, HISTORY, MIN_SPEED, OVERDUE, RARE_GAP, StuntDirector, StuntFrame, fold_period};

impl StuntDirector {
    /// Suit les portes du spectacle : l'attente ne compte que depuis l'entrée dans un niveau qui permet les cascades (le
    /// premier délai repart alors de zéro). Renvoie vrai si des cascades sont permises (toujours hors spectacle).
    pub(super) fn track(&mut self, show: Option<&StuntShow<'_>>, now: f64, link: &mut dyn StuntLink) -> bool {
        if show.is_some() && !self.show_seen {
            self.entered = false;
        }
        self.show_seen = show.is_some();
        self.scale = show.map_or(1.0, |s| f64::from(s.gates.stunt_gap_scale));
        let open = show.is_none_or(level_open);
        if !open {
            self.entered = false;
        } else if !self.entered {
            self.entered = true;
            if show.is_some() {
                self.wait = self.rng.range(FIRST_GAP.0, FIRST_GAP.1) * self.scale;
            }
        }
        if let (Some(_), true) = (show, open) {
            self.ascension.poll(link, now);
        }
        open
    }

    /// Tente de lancer une cascade à ce temps de la musique : ordre de l'opérateur, drop préparé, sinon tirage.
    pub(super) fn try_start(
        &mut self,
        f: &StuntFrame<'_>,
        mut env: StuntEnv<'_>,
        registry: &StuntRegistry,
        world: &mut dyn StuntWorld,
        link: &mut dyn StuntLink,
    ) {
        let b = f.beat;
        let bar = b.kick && b.count.is_multiple_of(4);
        let phrase = bar && b.count.is_multiple_of(16);
        let drop = f.show.map_or(f.drop, |s| s.drop_now);
        let planned = f.show.map_or(Planned::None, |s| s.planned);
        if f.road_speed < MIN_SPEED || world.busy() {
            return;
        }
        self.period = fold_period(b.bpm);
        env.period = self.period;

        // L'Ascension demandée à la main part au prochain temps fort, sans regarder la porte `ascension`.
        if f.show.is_some()
            && (bar || drop)
            && self.ascension.queued(f.now)
            && self.launch(
                StuntKind::Ascension,
                false,
                EventOrigin::Manual,
                &env,
                registry,
                world,
                link,
            )
        {
            return;
        }
        if planned != Planned::None && !drop {
            return;
        }
        // Le drop frappe : la cascade préparée pendant la montée part sur cette image, même si l'attente n'est pas finie.
        if drop {
            match planned {
                Planned::Kind(kind) => {
                    let cooled = kind != StuntKind::Ascension || self.ascension.ready(f.now);
                    if cooled && self.launch(kind, false, EventOrigin::Manual, &env, registry, world, link) {
                        return;
                    }
                }
                Planned::Unknown if !self.warned_unknown => {
                    // Le chef des drops a préparé une cascade que le catalogue ne connaît pas : on tire comme sans plan.
                    self.warned_unknown = true;
                    tracing::warn!("cascades : le drop préparé réclame une cascade inconnue du catalogue");
                }
                _ => {}
            }
        }
        if planned != Planned::Unknown {
            self.warned_unknown = false;
        }

        // Mode manuel : le tirage au hasard est le seul lancement spontané.
        if !self.spontaneous {
            return;
        }
        // Un drop interrompt l'attente : c'est le moment de la plus grosse cascade.
        if !(self.wait <= 0.0 || (drop && self.wait < 10.0)) {
            return;
        }
        let overdue = self.wait < -OVERDUE;
        // Passé le retard, on part sur n'importe quel instant ; sinon il faut un temps fort ou un drop.
        if !bar && !drop && !overdue {
            return;
        }
        let when = Moment {
            bar,
            phrase,
            drop,
            overdue,
        };
        let mut total = self.gather(f, &env, registry, world, link, when, false);
        if total <= 0.0 && drop {
            total = self.gather(f, &env, registry, world, link, when, true);
        }
        if self.candidates.is_empty() || total <= 0.0 {
            return;
        }
        let mut roll = self.rng.unit() * total;
        let mut chosen = self.candidates[self.candidates.len() - 1];
        for (kind, weight) in self.candidates.iter().zip(&self.weights) {
            roll -= weight;
            if roll <= 0.0 {
                chosen = *kind;
                break;
            }
        }
        self.launch(chosen, true, EventOrigin::Auto, &env, registry, world, link);
    }

    /// Remplit `candidates` et `weights` ; `relaxed` : au drop, faute de cascade alignée « drop », toutes les autres
    /// conviennent.
    #[allow(clippy::too_many_arguments)] // Le contexte du tirage : une struct de plus n'éclairerait rien.
    fn gather(
        &mut self,
        f: &StuntFrame<'_>,
        env: &StuntEnv<'_>,
        registry: &StuntRegistry,
        world: &mut dyn StuntWorld,
        link: &mut dyn StuntLink,
        when: Moment,
        relaxed: bool,
    ) -> f64 {
        use super::super::kind::StuntAlign as Align;
        self.candidates.clear();
        self.weights.clear();
        let mut total = 0.0;
        let ready = self.ascension.ready(f.now);
        for script in registry.iter() {
            let kind = script.kind();
            if self.history.contains(&kind) || !permitted(script, f.show.as_ref(), ready) {
                continue;
            }
            let fits = match script.align() {
                Align::Drop => when.drop,
                _ if relaxed => true,
                Align::Phrase => when.phrase || when.overdue,
                Align::Bar => when.bar || when.overdue,
            };
            if !fits {
                continue;
            }
            let tier = script.tier();
            if tier == StuntTier::Rare && f.now - self.last_rare < RARE_GAP {
                continue;
            }
            if !script.available(env, &*world) {
                continue;
            }
            // Les grosses cascades aiment les moments intenses ; le spectacle écarte celles qui ont trop servi.
            let mut weight = script.weight()
                * tier.factor()
                * if tier == StuntTier::Rare {
                    0.5 + f.intensity
                } else {
                    1.0
                };
            if f.show.is_some() {
                weight *= link.freshness_weight(kind.freshness_id(), f.now);
            }
            self.candidates.push(kind);
            self.weights.push(weight);
            total += weight;
        }
        total
    }

    /// Lance `kind` si la route le permet ; `mark` : noter l'usage (le chef des drops l'a déjà fait pour sa cascade
    /// préparée) ; `origin` : qui la demande.
    #[allow(clippy::too_many_arguments)] // Le contexte du lancement : une struct de plus n'éclairerait rien.
    pub(super) fn launch(
        &mut self,
        kind: StuntKind,
        mark: bool,
        origin: EventOrigin,
        env: &StuntEnv<'_>,
        registry: &StuntRegistry,
        world: &mut dyn StuntWorld,
        link: &mut dyn StuntLink,
    ) -> bool {
        let Some(script) = registry.get(kind) else {
            return false;
        };
        if !script.available(env, &*world) {
            return false;
        }
        let mut ctx = StuntCtx {
            env,
            world: &mut *world,
            rng: &mut self.rng,
        };
        self.run = Some(script.begin(&mut ctx));
        self.t = 0.0;
        self.fade = 1.0;
        self.dying = false;
        self.aborted = false;
        self.cut = false;
        self.kind = kind;
        self.progress = 0.0;
        self.pose = StuntPose {
            x: env.car_x,
            altitude: env.altitude,
            pitch: 0.0,
            roll: 0.0,
            hover: false,
            focus: DVec3::new(env.car_x, env.altitude, env.car_z),
            time_scale: None,
        };
        world.hold(true);
        if script.tier() == StuntTier::Rare {
            self.last_rare = env.time;
        }
        if kind == StuntKind::Ascension {
            self.ascension.started(env.time, &mut self.rng);
        }
        if mark && env.show.is_some() {
            link.freshness_mark(kind.freshness_id(), env.time);
        }
        self.history.push(kind);
        if self.history.len() > HISTORY {
            self.history.remove(0);
        }
        self.launches = self.launches.wrapping_add(1);
        self.origin = origin;
        true
    }

    pub(super) fn finish(&mut self, world: &mut dyn StuntWorld, intensity: f64) {
        if let Some(mut run) = self.run.take() {
            run.end(world);
        }
        self.active = false;
        self.forced_run = false;
        self.weight = 0.0;
        self.fx_off = false;
        world.hold(false);
        // Un morceau intense enchaîne un peu plus vite.
        self.wait = self.rng.range(GAP.0, GAP.1) * (1.2 - 0.4 * intensity) * self.scale;
    }
}

/// L'instant du tirage : sur quoi une cascade peut s'aligner.
#[allow(clippy::struct_excessive_bools)] // Les quatre alignements possibles d'un instant de tirage.
#[derive(Debug, Clone, Copy)]
struct Moment {
    bar: bool,
    phrase: bool,
    drop: bool,
    overdue: bool,
}

//! La bande des mutations externes : ce que le monde fait au chef du spectacle **entre deux images** (ordre pris,
//! déclencheur pris, ralenti demandé, élément marqué dans la fraîcheur).
//!
//! Le chef du spectacle n'est pas seulement une fonction de ses [`ShowInput`](super::ShowInput) : la caméra, les
//! cascades et le trafic prennent ses ordres et marquent sa fraîcheur pendant l'image, après lui. Pour rejouer un show à
//! l'identique (`crate::replay`), ces gestes sont notés ici dans l'ordre, puis rejoués avant l'image suivante.
//!
//! ```text
//! image N : update ─▶ (monde : take, take_trigger_where, request_time_scale, freshness_mut().mark) ─▶ bande
//! image N+1 : l'enregistreur lit la bande ─▶ update (vide la bande) ─▶ …
//! rejeu   : apply_external(bande N+1) ─▶ update N+1
//! ```
//!
//! Rejeu rendu (avec le monde, qui continue d'appeler ces méthodes) : le chef est **scellé**. Les gestes du monde ne
//! changent plus rien ; `take` et `take_trigger_where` répondent d'après la bande enregistrée de l'image à venir (le
//! monde voit donc les mêmes ordres), et c'est la bande enregistrée, appliquée avant l'image, qui modifie l'état.
//!
//! Taille fixe après l'ouverture : aucune allocation par image (une bande pleine compte ses pertes, et le rejeu les
//! signale au lieu de diverger en silence).

use std::sync::Arc;

use cf_control::TriggerId;
use rand_core::Rng;

use super::ShowDirector;
use super::orders::Order;

/// Gestes du monde retenus entre deux images ; au-delà ils sont comptés perdus.
pub const TAPE_CAPACITY: usize = 32;

/// Un geste du monde sur le chef du spectacle.
#[derive(Debug, Clone, PartialEq)]
pub enum External {
    /// Un ordre vivant a été pris (`take` qui rend vrai ; un `take` à vide ne change rien et n'est pas noté).
    Take(Order),
    /// Un déclencheur du monde a été pris.
    Trigger(TriggerId),
    /// Ralenti du monde demandé : facteur (0,1 → 1) et durée (s).
    TimeScale {
        /// Facteur de temps.
        scale: f32,
        /// Durée de tenue (s).
        seconds: f32,
    },
}

/// Un geste enregistré qui ne s'applique pas au rejeu : l'état a déjà divergé.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternalMismatch(pub External);

/// La bande et le script du mode scellé.
#[derive(Debug, Default)]
pub(crate) struct Tape {
    ops: Vec<External>,
    lost: u32,
    sealed: bool,
    /// Rejeu rendu : la bande enregistrée de l'image à venir, et ce que le monde en a déjà pris.
    script: Vec<(External, bool)>,
}

impl Tape {
    pub(crate) fn new() -> Self {
        Self {
            ops: Vec::with_capacity(TAPE_CAPACITY),
            lost: 0,
            sealed: false,
            script: Vec::with_capacity(TAPE_CAPACITY),
        }
    }

    fn push(&mut self, op: External) {
        if self.ops.len() < TAPE_CAPACITY {
            self.ops.push(op);
        } else {
            self.lost = self.lost.saturating_add(1);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.ops.clear();
        self.lost = 0;
    }

    pub(crate) fn sealed(&self) -> bool {
        self.sealed
    }

    /// Mode scellé : la réponse au monde vient du script.
    fn answer(&mut self, wanted: impl Fn(&External) -> bool) -> Option<&External> {
        let (op, used) = self.script.iter_mut().find(|(op, used)| !*used && wanted(op))?;
        *used = true;
        Some(op)
    }
}

/// Ce que le monde a fait depuis la dernière image : gestes, gestes perdus (bande pleine), marques de fraîcheur et
/// marques perdues.
#[derive(Debug, Clone, Copy)]
pub struct TapeView<'a> {
    /// Gestes, dans l'ordre.
    pub ops: &'a [External],
    /// Gestes qui n'ont pas tenu sur la bande.
    pub ops_lost: u32,
    /// Éléments marqués dans la fraîcheur (id, instant en s), dans l'ordre.
    pub marks: &'a [(Arc<str>, f64)],
    /// Marques qui n'ont pas tenu dans le journal.
    pub marks_lost: u32,
}

impl<R: Rng> ShowDirector<R> {
    /// Vrai une seule fois après un ordre encore vivant (`take` de Sillage), à appeler par le système concerné.
    pub fn take(&mut self, order: Order) -> bool {
        if self.tape.sealed() {
            return self.tape.answer(|op| *op == External::Take(order)).is_some();
        }
        let taken = self.state.orders.take(order);
        if taken {
            self.tape.push(External::Take(order));
        }
        taken
    }

    /// Prend le plus ancien déclencheur du monde en attente (`Trigger`), à appeler par le système du trafic.
    pub fn take_trigger(&mut self) -> Option<TriggerId> {
        self.take_trigger_where(|_| true)
    }

    /// Prend le plus ancien déclencheur que `wanted` reconnaît (les autres restent en file pour leur système).
    pub fn take_trigger_where(&mut self, wanted: impl Fn(&TriggerId) -> bool) -> Option<TriggerId> {
        if self.tape.sealed() {
            return match self.tape.answer(|op| matches!(op, External::Trigger(id) if wanted(id))) {
                Some(External::Trigger(id)) => Some(id.clone()),
                _ => None,
            };
        }
        let id = self.state.orders.take_trigger_where(wanted)?;
        self.tape.push(External::Trigger(id.clone()));
        Some(id)
    }

    /// Ralentit le monde à `scale` (0,1 → 1) pendant `seconds`, puis revient progressivement à 1.
    pub fn request_time_scale(&mut self, scale: f32, seconds: f32) {
        if self.tape.sealed() {
            return;
        }
        self.scale.request(scale, seconds);
        self.tape.push(External::TimeScale { scale, seconds });
    }

    /// Les gestes du monde depuis la dernière image (à lire juste avant `update`, qui vide la bande).
    #[must_use]
    pub fn tape(&self) -> TapeView<'_> {
        let (marks, marks_lost) = self.freshness.journal();
        TapeView {
            ops: &self.tape.ops,
            ops_lost: self.tape.lost,
            marks,
            marks_lost,
        }
    }

    /// Rejoue des gestes enregistrés (avant l'`update` de leur image), même scellé. Réservé au rejeu.
    ///
    /// # Errors
    ///
    /// Le premier geste qui ne s'applique pas (ordre déjà retombé, déclencheur absent) : l'état a divergé de
    /// l'enregistrement. Les gestes suivants ne sont pas appliqués.
    pub fn apply_external(&mut self, ops: &[External], marks: &[(Arc<str>, f64)]) -> Result<(), ExternalMismatch> {
        for op in ops {
            let applied = match op {
                External::Take(order) => self.state.orders.take(*order),
                External::Trigger(id) => self.state.orders.take_trigger_where(|t| t == id).is_some(),
                External::TimeScale { scale, seconds } => {
                    self.scale.request(*scale, *seconds);
                    true
                }
            };
            if !applied {
                return Err(ExternalMismatch(op.clone()));
            }
        }
        for (id, now) in marks {
            self.freshness.record(id, *now);
        }
        Ok(())
    }

    /// Scelle le chef (rejeu rendu) avec la bande enregistrée de l'image à venir, ou le descelle (`None`). Scellé, les
    /// gestes du monde ne changent plus l'état : seules les réponses de `take` viennent de `script`.
    pub fn seal(&mut self, script: Option<&[External]>) {
        self.tape.script.clear();
        self.tape.sealed = script.is_some();
        if let Some(script) = script {
            let room = TAPE_CAPACITY.saturating_sub(self.tape.script.len());
            self.tape
                .script
                .extend(script.iter().take(room).map(|op| (op.clone(), false)));
        }
        self.freshness.set_sealed(self.tape.sealed);
    }

    /// Réponse du guichet de flashs au creux d'avant-drop pendant la dernière image (`None` : pas demandé). Enregistrée :
    /// le rejeu rend la même.
    #[must_use]
    pub fn density_gate(&self) -> Option<bool> {
        self.density_gate
    }
}

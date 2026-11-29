//! Familles partagées : un seul réservoir de pièces pour toute la fenêtre, prêté aux tronçons qui en ont besoin.
//!
//! Une famille ordinaire réserve `per_chunk` pièces à chaque emplacement : c'est juste quand chaque tronçon en remplit
//! à peu près autant, ruineux quand un tronçon sur cent en a besoin (la ville procédurale de C5 : 192 pièces par rangée,
//! mais seulement dans trois quartiers sur sept, et 85 pièces par rangée en moyenne même dans la Ruche). Une famille partagée garde
//! le plafond par tronçon (le plan est le même) mais préalloue un total choisi par le monde, dimensionné sur la pire
//! fenêtre. Les pièces passent d'un emplacement à l'autre par changement de parent, jamais par création d'entité.
//!
//! Tout est préalloué : prêter et rendre ne font que déplacer des `Entity` entre deux tableaux de taille fixe.

use bevy::prelude::Entity;

/// Le réservoir d'une famille partagée et ce qu'il a prêté à chaque emplacement.
#[derive(Debug, Clone)]
pub(crate) struct SharedFamily {
    /// Plafond par emplacement (le `per_chunk` de la famille).
    cap: usize,
    /// Pile des pièces libres (la dernière rendue ressort la première : un emplacement qui rend tout puis reprend autant
    /// retrouve ses propres pièces, sans changer de parent).
    free: Vec<Entity>,
    /// Pièces prêtées, par bloc de `cap` : `[emplacement][rang]`.
    lent: Vec<Entity>,
    /// Nombre de pièces prêtées à chaque emplacement.
    lens: Vec<usize>,
}

impl SharedFamily {
    /// Réservoir sur des entités déjà créées, pour `slots` emplacements d'au plus `cap` pièces chacun.
    pub(crate) fn new(cap: usize, slots: usize, entities: Vec<Entity>) -> Self {
        let mut free = entities;
        // La première entité ressort la première : plus lisible au débogage.
        free.reverse();
        Self {
            cap,
            free,
            lent: vec![Entity::PLACEHOLDER; cap * slots],
            lens: vec![0; slots],
        }
    }

    /// Les pièces prêtées à un emplacement, dans l'ordre du plan.
    pub(crate) fn lent(&self, slot: usize) -> &[Entity] {
        let len = self.lens.get(slot).copied().unwrap_or(0);
        self.lent.get(slot * self.cap..slot * self.cap + len).unwrap_or(&[])
    }

    /// Rend toutes les pièces d'un emplacement ; `on_release` reçoit chacune (pour la cacher).
    pub(crate) fn release_all(&mut self, slot: usize, mut on_release: impl FnMut(Entity)) {
        let Some(len) = self.lens.get_mut(slot) else { return };
        let start = slot * self.cap;
        // Du dernier rang au premier : la pile les rendra dans l'ordre du plan.
        for &entity in self.lent[start..start + *len].iter().rev() {
            on_release(entity);
            self.free.push(entity);
        }
        *len = 0;
    }

    /// Emprunte une pièce de plus pour l'emplacement, ou `None` si le réservoir est vide ou l'emplacement plein.
    pub(crate) fn acquire(&mut self, slot: usize) -> Option<Entity> {
        let len = self.lens.get_mut(slot)?;
        if *len >= self.cap {
            return None;
        }
        let entity = self.free.pop()?;
        if let Some(cell) = self.lent.get_mut(slot * self.cap + *len) {
            *cell = entity;
        }
        *len += 1;
        Some(entity)
    }

    /// Entités du réservoir, prêtées ou libres.
    pub(crate) fn capacity(&self) -> usize {
        self.free.len() + self.lens.iter().sum::<usize>()
    }

    /// Pièces libres.
    #[cfg(test)]
    pub(crate) fn available(&self) -> usize {
        self.free.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entities(n: u32) -> Vec<Entity> {
        (0..n)
            .map(|i| Entity::from_raw_u32(i + 1).expect("index valide"))
            .collect()
    }

    #[test]
    fn rendre_puis_reprendre_redonne_les_memes_pieces() {
        let mut family = SharedFamily::new(4, 3, entities(6));
        let first: Vec<_> = (0..3).filter_map(|_| family.acquire(1)).collect();
        assert_eq!(family.lent(1), first.as_slice());
        let mut hidden = Vec::new();
        family.release_all(1, |e| hidden.push(e));
        assert_eq!(hidden.len(), 3);
        assert_eq!(family.lent(1).len(), 0);
        let again: Vec<_> = (0..3).filter_map(|_| family.acquire(1)).collect();
        assert_eq!(first, again, "mêmes pièces, même ordre : aucun changement de parent");
    }

    #[test]
    fn plafond_par_emplacement_et_reservoir_epuise() {
        let mut family = SharedFamily::new(2, 3, entities(3));
        assert!(family.acquire(0).is_some());
        assert!(family.acquire(0).is_some());
        assert!(family.acquire(0).is_none(), "plafond de l'emplacement");
        assert!(family.acquire(2).is_some());
        assert!(family.acquire(1).is_none(), "réservoir vide");
        assert_eq!(family.available(), 0);
        assert_eq!(family.capacity(), 3);
        family.release_all(0, |_| {});
        assert_eq!(family.available(), 2);
        assert!(
            family.acquire(1).is_some(),
            "une pièce rendue passe à un autre emplacement"
        );
        assert!(family.acquire(9).is_none(), "emplacement inconnu");
        assert_eq!(family.capacity(), 3, "rien n'est créé ni perdu");
    }
}

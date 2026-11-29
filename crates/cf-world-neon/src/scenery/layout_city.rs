//! Les bâtiments procéduraux d'une rangée (C5, C6) : corps puis habillage, posés dans les tampons de [`Row`].

use super::super::city::row::{buildings_of_row, place};
use super::super::city::{Building, CityPart, MAX_CITY_BUILDINGS, MAX_CITY_PARTS};
use super::super::config::SceneryConfig;
use super::Row;

impl Row {
    /// Pose les bâtiments procéduraux (corps d'abord, du plus proche au plus lointain), puis leur habillage (C6) : chaque
    /// bâtiment reçoit une part égale de la place restante, pour que le lointain ne soit pas dépouillé.
    pub(super) fn generate_city(&mut self, config: &SceneryConfig) {
        use super::super::city::{archetypes::compose, dressing, row::frame_of};
        let mut buildings = [Building::EMPTY; MAX_CITY_BUILDINGS];
        let mut count = buildings_of_row(self.index, config, &mut buildings);
        for (k, b) in buildings[..count].iter().enumerate() {
            let shape = compose(b.arch, &frame_of(b));
            if self.city_count + shape.pieces().len() > MAX_CITY_PARTS {
                count = k;
                break;
            }
            let (city, used) = (&mut self.city, &mut self.city_count);
            let mut emit = |part: CityPart| {
                city.get_mut(*used)
                    .map(|slot| (*slot, *used) = (part, *used + 1))
                    .is_some()
            };
            let bounds = place(b, self.index, &mut emit);
            if bounds[4] > 0.0 {
                let (x, z) = (f64::midpoint(bounds[0], bounds[1]), f64::midpoint(bounds[2], bounds[3]));
                self.push_hitbox(x, z, bounds[1] - bounds[0], bounds[3] - bounds[2], bounds[4]);
            }
        }
        dressing::place::dress_row(
            &buildings[..count],
            config,
            self.index,
            &mut self.city,
            &mut self.city_count,
        );
    }
}

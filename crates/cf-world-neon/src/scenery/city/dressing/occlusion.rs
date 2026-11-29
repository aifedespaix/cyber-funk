//! L'occlusion du score de visibilité (`occlusion_k` de P2 §3.3) : un socket tourné vers la route est masqué si un
//! bâtiment voisin, plus près de la route et plus haut que lui, coupe sa ligne de vue.
//!
//! Simplification assumée : la ligne de vue est le segment horizontal du socket jusqu'à l'axe de la route, à son abscisse
//! le long de la route (le spectateur regarde la façade de face depuis la route) ; un voisin est un cylindre (son site,
//! son rayon d'emprise, sa hauteur). On ne regarde que les voisins qui peuvent s'interposer : les trois rangées de
//! cellules `i − 1 ..= i + 1` (au-delà, leur emprise ne couvre plus l'abscisse du socket) et les deux colonnes `j` vers
//! la route, la sienne comprise (les colonnes plus proches encore sont cachées par celles-ci ou passent sous le socket).
//! Binaire (0 ou 1) : pas de demi-masque. Les sockets tournés vers le ciel ne sont jamais masqués.
//!
//! Pur et sans allocation : au plus [`MAX_SCREENS`] voisins par bâtiment habillé. Les voisins tirés sont gardés dans
//! un petit cache de rangée ([`Neighbours`]) : l'habillage d'une rangée et celui des voisins de ses câbles regardent
//! sans cesse les mêmes cellules. Coût mesuré d'une rangée de la Ruche (opt-level 1) : 98 µs sans occlusion, 265 µs sans
//! cache, 193 µs avec.

use cf_show::district::DistrictId;

use super::super::cells::{Building, district_seed};
use super::super::hits::kept_building;
use super::super::{Socket, tuning};
use crate::scenery::SceneryConfig;

/// Cellules gardées au plus par le cache d'une rangée (au-delà, les plus anciennes sont remplacées).
const CACHE_CELLS: usize = 96;
/// Clé des cases vides du cache (jamais lue : seules les `len` premières cases comptent).
const PLACEHOLDER: DistrictId = DistrictId {
    kind: cf_show::district::DistrictKind::Neon,
    variant: 0,
};

/// Les voisins tirés pendant l'habillage d'une rangée, et la configuration de la ville.
#[derive(Debug, Clone)]
pub struct Neighbours<'a> {
    /// La configuration de la ville (quartiers, zones dégagées, qualité).
    pub config: &'a SceneryConfig,
    cells: [(DistrictId, i64, i64, Option<Screen>); CACHE_CELLS],
    len: usize,
    next: usize,
}

impl<'a> Neighbours<'a> {
    /// Un cache vide.
    #[must_use]
    pub fn new(config: &'a SceneryConfig) -> Self {
        Self {
            config,
            cells: [(PLACEHOLDER, 0, 0, None); CACHE_CELLS],
            len: 0,
            next: 0,
        }
    }

    /// Le voisin de la cellule `(i, j)` du quartier `id`, tiré ou relu.
    fn screen(&mut self, id: DistrictId, i: i64, j: i64) -> Option<Screen> {
        if let Some(&(.., s)) = self.cells[..self.len]
            .iter()
            .find(|c| c.0 == id && c.1 == i && c.2 == j)
        {
            return s;
        }
        let t = tuning(id.kind)?;
        let screen = kept_building(id, t, district_seed(id), i, j, self.config).map(|(n, _)| Screen {
            s: n.site.0,
            x: n.site.1,
            radius: n.radius,
            height: n.height,
        });
        if let Some(slot) = self.cells.get_mut(self.next) {
            *slot = (id, i, j, screen);
        }
        self.len = (self.len + 1).min(CACHE_CELLS);
        self.next = (self.next + 1) % CACHE_CELLS;
        screen
    }
}

/// Voisins examinés au plus : 3 rangées × 2 colonnes, moins la cellule du bâtiment.
pub const MAX_SCREENS: usize = 5;

/// Un voisin qui peut masquer : site `(s, x)` (m), rayon d'emprise et hauteur (m).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Screen {
    s: f64,
    x: f64,
    radius: f64,
    height: f64,
}

/// Les voisins d'un bâtiment qui peuvent masquer ses sockets.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Screens {
    items: [Screen; MAX_SCREENS],
    len: usize,
}

impl Screens {
    /// Nombre de voisins retenus.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Aucun voisin ne peut masquer.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Les voisins de `b` entre lui et la route : ceux que la rangée de leur site garde (même règle que la ville).
#[must_use]
pub fn screens_of(b: &Building, neighbours: &mut Neighbours<'_>) -> Screens {
    let mut out = Screens::default();
    let (i, j) = b.cell;
    // La colonne vers la route : j − 1 à droite (x > 0), j + 1 à gauche.
    let toward = if b.site.1 > 0.0 { -1 } else { 1 };
    for dj in [0, toward] {
        for di in -1..=1 {
            if (di, dj) == (0, 0) {
                continue;
            }
            let Some(n) = neighbours.screen(b.district, i + di, j + dj) else {
                continue;
            };
            // Du même côté et plus près de la route.
            if n.x.signum() != b.site.1.signum() || n.x.abs() >= b.site.1.abs() {
                continue;
            }
            if let Some(slot) = out.items.get_mut(out.len) {
                *slot = n;
                out.len += 1;
            }
        }
    }
    out
}

/// L'occlusion (0 ou 1) d'un socket posé dans le monde (`world_socket`).
#[must_use]
pub fn occlusion(screens: &Screens, socket: &Socket) -> f32 {
    if socket.normal[1].abs() > 0.5 {
        return 0.0;
    }
    let [x, y, z] = socket.pos.map(f64::from);
    let s = -z;
    let hidden = screens.items[..screens.len].iter().any(|n| {
        n.height > y && (n.s - s).abs() < n.radius && n.x.signum() == x.signum() && n.x.abs() + n.radius < x.abs()
    });
    if hidden { 1.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use cf_show::district::{DistrictId, DistrictKind};

    use super::super::world_socket;
    use super::*;
    use crate::scenery::city::archetypes::compose;
    use crate::scenery::city::building;
    use crate::scenery::city::row::frame_of;

    fn config_of(id: DistrictId) -> SceneryConfig {
        let mut config = SceneryConfig::default();
        config.set_districts_active(true);
        assert!(config.push_district(-1_000_000, -999_000, id, 0));
        config
    }

    /// Dans la Ruche, une part des façades tournées vers la route est masquée, jamais sans un voisin réel (cherché à part,
    /// par force brute sur les cellules alentour) plus proche de la route, plus haut et couvrant l'abscisse du socket ;
    /// un toit n'est jamais masqué.
    #[test]
    fn un_voisin_plus_haut_masque_les_facades_derriere_lui() {
        let id = DistrictId {
            kind: DistrictKind::Hive,
            variant: 0,
        };
        let config = config_of(id);
        let (mut faces, mut masked) = (0, 0);
        for i in 0..200 {
            for j in -7..7 {
                let Some(b) = building(id, i, j, &config) else { continue };
                let screens = screens_of(&b, &mut Neighbours::new(&config));
                for local in compose(b.arch, &frame_of(&b)).sockets() {
                    let socket = world_socket(&b, local);
                    let o = occlusion(&screens, &socket);
                    if socket.normal[1].abs() > 0.5 {
                        assert!(o < 0.5, "un toit n'est jamais masqué");
                        continue;
                    }
                    faces += 1;
                    if o < 0.5 {
                        continue;
                    }
                    masked += 1;
                    let [x, y, z] = socket.pos.map(f64::from);
                    let blocker = (i - 3..=i + 3)
                        .flat_map(|a| (-8..8).map(move |c| (a, c)))
                        .any(|(a, c)| {
                            (a, c) != (i, j)
                                && building(id, a, c, &config).is_some_and(|n| {
                                    n.height > y
                                        && (n.site.0 + z).abs() < n.radius
                                        && n.site.1.signum() == x.signum()
                                        && n.site.1.abs() + n.radius < x.abs()
                                })
                        });
                    assert!(blocker, "façade de ({i}, {j}) masquée sans voisin");
                }
            }
        }
        assert!(faces > 1_000, "{faces} façades");
        assert!(masked * 20 > faces, "{masked} façades masquées sur {faces}");
        assert!(
            masked * 2 < faces,
            "la plupart des façades restent visibles ({masked} sur {faces})"
        );
        println!("Ruche : {masked} façades masquées sur {faces}");
    }

    /// Mesure (à la main, `--ignored --nocapture`) : la part de l'occlusion dans le coût d'une rangée de la Ruche.
    #[test]
    #[ignore = "mesure de temps, dépend de la machine"]
    fn mesure_le_cout_de_l_occlusion() {
        use std::time::Instant;
        let config = config_of(DistrictId {
            kind: DistrictKind::Hive,
            variant: 1,
        });
        let t = Instant::now();
        for index in 0..400 {
            std::hint::black_box(crate::scenery::layout::Row::generate(index, &config));
        }
        let row_us = t.elapsed().as_secs_f64() * 1e6 / 400.0;
        println!(
            "Ruche : rangée {row_us:.0} µs (mesuré en opt-level 1 : 98 µs sans occlusion, 265 µs sans cache de voisins, 193 µs avec)"
        );
    }
}

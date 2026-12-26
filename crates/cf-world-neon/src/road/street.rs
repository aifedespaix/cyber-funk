//! Les façades que la chaussée mouillée reflète : les vraies tours du premier rang, rangées par cellules de 6,5 m.
//!
//! La ville est une fonction pure de l'index de rangée ([`Row::generate`]) : on relit ici, pour les rangées autour de la
//! caméra, ce que le streaming affiche. Le shader (`road_water.wesl`) y trouve en une lecture la tour qu'un rayon réfléchi
//! touche, sa teinte, sa hauteur, ses arêtes : une traînée tombe à l'aplomb du néon qui la fait.
//!
//! **Coût** : une rangée générée par image (celle qui entre dans la fenêtre, sinon la plus ancienne, pour suivre un
//! changement de quartier, de qualité ou de zone dégagée sans rien écouter). Tableaux de taille fixe, aucune allocation.

use bevy::math::{Vec3, Vec4};
use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;
use cf_render::{CameraPose, FloatingOrigin, ScenePalette, StreamFocus};

use crate::facade::{FacadeLook, TINT_COUNT, tints};
use crate::hyper::systems::HyperState;
use crate::scenery::{Row, SPACING_M, SceneryConfig, Tier};
use crate::sky::SkyLook;
use crate::world::NeonWorld;

/// Rangées gardées (624 m de rue) : 8 derrière l'œil, le reste devant.
pub const STREET_ROWS: usize = ROWS as usize;
const ROWS: i64 = 24;
/// Cellules par rangée.
const PER_ROW: usize = 4;
/// Cellules par côté (`STREET_CELLS` du shader).
pub const STREET_CELLS: usize = STREET_ROWS * PER_ROW;
/// Longueur d'une cellule, m (`STREET_CELL_M` du shader).
pub const STREET_CELL_M: f32 = SPACING_M as f32 / PER_ROW as f32;
/// Rangées gardées derrière l'œil : un plan qui regarde en arrière voit aussi des reflets.
const ROWS_BEHIND: i64 = 8;
/// Au-delà de cette distance à l'axe (m), une tour n'est plus du premier rang : trop loin pour marquer la chaussée.
const MAX_INNER_M: f32 = 46.0;
/// Recouvrement minimal d'une tour et d'une cellule, m.
const MIN_OVERLAP_M: f32 = 0.8;

/// Les uniformes de la rue. Même ordre que `Street` dans `road_water.wesl`. Tout à zéro : ni ville ni ciel.
#[derive(Debug, Clone, Copy, PartialEq, ShaderType)]
pub struct StreetParams {
    /// `x` : z rendu du bord arrière de la cellule 0, `y` : présence de la ville, `z` : présence du ciel (0 à 1).
    pub head: Vec4,
    /// `x` : distance de la façade à l'axe, `y` : sommet (0 : rien), `zw` : bords arrière et avant, m devant `head.x`.
    pub geo: [Vec4; STREET_CELLS * 2],
    /// `rgb` : teinte de la tour, `w` : graine + 1024 × étage de la ceinture lumineuse.
    pub look: [Vec4; STREET_CELLS * 2],
}

impl Default for StreetParams {
    fn default() -> Self {
        Self {
            head: Vec4::ZERO,
            geo: [Vec4::ZERO; STREET_CELLS * 2],
            look: [Vec4::ZERO; STREET_CELLS * 2],
        }
    }
}

/// La façade d'une cellule. `top` nul : pas de tour.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Face {
    inner: f32,
    top: f32,
    /// Bords arrière et avant, m devant l'ancre de la rangée.
    span: [f32; 2],
    tag: u32,
}

/// Une rangée relue : ses cellules, côté gauche puis côté droit.
#[derive(Debug, Clone, Copy)]
struct StreetRow {
    index: i64,
    faces: [[Face; PER_ROW]; 2],
}

impl StreetRow {
    const EMPTY: Self = Self {
        index: i64::MIN,
        faces: [[Face {
            inner: 0.0,
            top: 0.0,
            span: [0.0; 2],
            tag: 0,
        }; PER_ROW]; 2],
    };

    fn read(index: i64, config: &SceneryConfig) -> Self {
        let mut out = Self { index, ..Self::EMPTY };
        let row = Row::generate(index, config);
        for part in row.parts().iter().filter(|p| p.tier == Tier::Body) {
            let half = Vec3::from_array(part.size) * 0.5;
            out.add(part.x, half.x, part.z, half.z, part.y + part.size[1], part.tag());
        }
        for part in row.city_parts() {
            // Corps droits qui partent du sol ; un corps tourné compte par son emprise.
            if Tier::from_bits(part.tag >> 14) != Tier::Body || part.tilt != 0.0 || part.base[1] > 3.0 {
                continue;
            }
            let (sin, cos) = part.yaw.sin_cos();
            let (w, d) = (part.size[0] * 0.5, part.size[2] * 0.5);
            let (hx, hz) = ((cos * w).abs() + (sin * d).abs(), (sin * w).abs() + (cos * d).abs());
            // Étage de ceinture d'une pièce d'archétype : 6 bits (les bits 22 et 23 sont des drapeaux).
            let tag = part.tag & !(0b11 << 22);
            out.add(part.base[0], hx, part.base[2], hz, part.base[1] + part.size[1], tag);
        }
        out
    }

    /// Range un corps dans les cellules qu'il couvre ; la façade la plus proche de la route gagne.
    fn add(&mut self, x: f32, half_x: f32, z: f32, half_z: f32, top: f32, tag: u32) {
        let inner = x.abs() - half_x;
        if top < 3.0 || !(crate::route::ROAD_HALF_WIDTH_M..MAX_INNER_M).contains(&inner) {
            return;
        }
        // Vers l'avant : la route file vers −z.
        let span = [-z - half_z, -z + half_z];
        for (i, face) in self.faces[usize::from(x > 0.0)].iter_mut().enumerate() {
            let start = STREET_CELL_M * i as f32 - SPACING_M as f32 / 2.0;
            let overlap = span[1].min(start + STREET_CELL_M) - span[0].max(start);
            if overlap > MIN_OVERLAP_M && (face.top <= 0.0 || inner < face.inner) {
                *face = Face { inner, top, span, tag };
            }
        }
    }
}

/// La rue relue autour de l'œil : un anneau de rangées.
#[derive(Resource, Debug)]
pub struct Street {
    rows: [StreetRow; STREET_ROWS],
    /// Prochaine rangée relue quand aucune n'entre dans la fenêtre.
    turn: i64,
    /// Première rangée de la fenêtre.
    first: i64,
    /// Présence de la ville et du ciel, 0 à 1.
    presence: [f32; 2],
}

impl Default for Street {
    fn default() -> Self {
        Self {
            rows: [StreetRow::EMPTY; STREET_ROWS],
            turn: 0,
            first: 0,
            presence: [0.0; 2],
        }
    }
}

impl Street {
    fn slot(index: i64) -> usize {
        index.rem_euclid(ROWS) as usize
    }

    /// Avance la fenêtre autour de `eye_z` (absolu) et relit une rangée.
    pub fn update(&mut self, eye_z: f64, config: &SceneryConfig) {
        self.first = (-eye_z / SPACING_M).round() as i64 - ROWS_BEHIND;
        // La rangée qui manque la plus proche de l'œil d'abord.
        let missing = (0..ROWS)
            .map(|k| self.first + (k + ROWS_BEHIND) % ROWS)
            .find(|&index| self.rows[Self::slot(index)].index != index);
        let index = missing.unwrap_or_else(|| {
            self.turn = (self.turn + 1) % ROWS;
            self.first + self.turn
        });
        self.rows[Self::slot(index)] = StreetRow::read(index, config);
    }

    /// Les uniformes, en repère rendu : `render_z` donne le z rendu d'un z absolu.
    #[must_use]
    pub fn params(&self, tints: &[Vec4; TINT_COUNT], render_z: impl Fn(f64) -> f32) -> StreetParams {
        let mut out = StreetParams::default();
        let half = SPACING_M as f32 / 2.0;
        let head = -(self.first as f64) * SPACING_M + SPACING_M / 2.0;
        out.head = Vec4::new(render_z(head), self.presence[0], self.presence[1], 0.0);
        for (k, index) in (self.first..self.first + ROWS).enumerate() {
            let row = &self.rows[Self::slot(index)];
            if row.index != index {
                continue;
            }
            let ahead = k as f32 * SPACING_M as f32 + half;
            for (side, faces) in row.faces.iter().enumerate() {
                for (i, face) in faces.iter().enumerate().filter(|(_, f)| f.top > 0.0) {
                    let at = side * STREET_CELLS + k * PER_ROW + i;
                    out.geo[at] = Vec4::new(face.inner, face.top, face.span[0] + ahead, face.span[1] + ahead);
                    let tint = tints[(face.tag >> 10 & 0xF) as usize];
                    let packed = (face.tag & 0x3FF) + 1024 * (face.tag >> 16 & 0xFF);
                    out.look[at] = tint.truncate().extend(packed as f32);
                }
            }
        }
        out
    }
}

/// Ce que la rue lit du monde pour savoir ce qui est visible.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct StreetWorld<'w> {
    world: Option<Res<'w, NeonWorld>>,
    pose: Option<Res<'w, CameraPose>>,
    facade: Option<Res<'w, FacadeLook>>,
    sky: Option<Res<'w, SkyLook>>,
    hyper: Option<Res<'w, HyperState>>,
}

/// `CfSet::Simulate`, après les tronçons : relit une rangée de la ville autour de l'œil.
pub(super) fn follow_street(
    focus: Query<&cf_render::AbsolutePosition, With<StreamFocus>>,
    seen: StreetWorld,
    mut street: ResMut<Street>,
) {
    let (Ok(focus), Some(world)) = (focus.single(), seen.world.as_deref()) else {
        return;
    };
    // La caméra précède ou suit la voiture : la fenêtre se cale à mi-chemin des deux, sans la suivre en vol lointain.
    let eye = seen.pose.as_deref().map_or(focus.0.z, |p| p.position.z);
    street.update(
        focus.0.z + ((eye - focus.0.z) * 0.5).clamp(-150.0, 150.0),
        world.scenery(),
    );
    let built = seen.facade.as_deref().map_or(1.0, |f| {
        // Les tours s'allument une fois formées : leurs reflets n'arrivent pas avant elles.
        smooth(0.45, 0.9, f.build) * (1.0 - f.collapse)
    });
    let city = if world.has_city() { built.clamp(0.0, 1.0) } else { 0.0 };
    // Sous le tube d'Hyper-Transit il n'y a pas de ciel à refléter.
    let open = 1.0 - seen.hyper.as_deref().map_or(0.0, |h| h.presence.clamp(0.0, 1.0));
    let sky = seen.sky.as_deref().map_or(1.0, |s| s.reveal.clamp(0.0, 1.0)) * open;
    street.presence = [city, sky];
}

fn smooth(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Les uniformes de la rue pour l'image.
pub(super) fn street_params(street: &Street, palette: &ScenePalette, origin: &FloatingOrigin) -> StreetParams {
    street.params(&tints(palette), |z| {
        origin.to_render(bevy::math::DVec3::new(0.0, 0.0, z)).z
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::road::material::ROAD_SOURCE;

    fn filled(eye_z: f64) -> (Street, SceneryConfig) {
        let config = SceneryConfig::default();
        let mut street = Street::default();
        for _ in 0..STREET_ROWS {
            street.update(eye_z, &config);
        }
        (street, config)
    }

    /// Chaque cellule nomme une vraie tour : la requête de façade de la ville la trouve à la même distance de l'axe.
    #[test]
    fn les_cellules_sont_les_tours_du_premier_rang() {
        let (street, config) = filled(-5000.0);
        let params = street.params(&[Vec4::ONE; TINT_COUNT], |z| z as f32);
        let mut found = 0;
        for (i, geo) in params.geo.iter().enumerate().filter(|(_, g)| g.y > 0.0) {
            let side = if i < STREET_CELLS { -1 } else { 1 };
            let z = f64::from(params.head.x - geo.z.midpoint(geo.w));
            if geo.x < 25.0 {
                let near = crate::scenery::query::facade(&config, side, z, 0.1).expect("une façade");
                assert!((near - geo.x).abs() < 0.01, "cellule {i} : {} au lieu de {near}", geo.x);
                found += 1;
            }
            // La tour couvre bien sa cellule.
            let start = (i % STREET_CELLS) as f32 * STREET_CELL_M;
            assert!(geo.w > start && geo.z < start + STREET_CELL_M);
        }
        assert!(found > 40, "{found} cellules");
    }

    #[test]
    fn la_fenetre_suit_l_oeil_et_ne_relit_qu_une_rangee_par_image() {
        let (mut street, config) = filled(0.0);
        let before = street.first;
        street.update(-SPACING_M, &config);
        assert_eq!(street.first, before + 1);
        // La rangée entrée est déjà là : la fenêtre est complète.
        for k in 0..ROWS {
            let index = street.first + k;
            assert_eq!(street.rows[Street::slot(index)].index, index);
        }
    }

    /// Les bords d'une tour ne bougent pas quand la fenêtre avance : aucun saut de reflet.
    #[test]
    fn une_tour_garde_sa_place_quand_la_fenetre_avance() {
        let (mut street, config) = filled(-2600.0);
        let at = |s: &Street, cell: usize| {
            let p = s.params(&[Vec4::ONE; TINT_COUNT], |z| z as f32);
            (p.geo[cell].x, p.head.x - p.geo[cell].z, p.look[cell])
        };
        let before = at(&street, 5 * PER_ROW + 1);
        street.update(-2600.0 - SPACING_M, &config);
        assert_eq!(before, at(&street, 4 * PER_ROW + 1));
    }

    #[test]
    fn une_ville_vide_ne_reflete_rien() {
        let mut config = SceneryConfig::default();
        config.set_empty(true);
        let mut street = Street::default();
        for _ in 0..STREET_ROWS {
            street.update(0.0, &config);
        }
        let params = street.params(&[Vec4::ONE; TINT_COUNT], |z| z as f32);
        assert!(params.geo.iter().all(|g| *g == Vec4::ZERO));
    }

    #[test]
    fn le_shader_a_la_meme_disposition() {
        assert!(ROAD_SOURCE.contains(&format!("const STREET_CELLS: i32 = {STREET_CELLS};")));
        assert!(ROAD_SOURCE.contains(&format!("const STREET_CELL_M: f32 = {STREET_CELL_M};")));
        assert_eq!(
            ROAD_SOURCE
                .matches(&format!("array<vec4<f32>, {}>", STREET_CELLS * 2))
                .count(),
            2
        );
    }
}

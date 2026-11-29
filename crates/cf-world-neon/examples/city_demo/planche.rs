//! La planche des 30 visuels de l'habillage (C6) : trente panneaux en six colonnes (hologrammes, enseignes, graffitis
//! par rangées de cinq), posés au-dessus de la ville et visibles seulement dans la scène `20-planche`. Mêmes pièces que
//! les panneaux du jeu : le pavé unité, le matériau de façade, un tag de pièce d'archétype qui porte le rang du visuel.

use bevy::math::DVec3;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use cf_render::{AbsolutePosition, WorldLayer};
use cf_world_neon::Runner;
use cf_world_neon::scenery::SceneryAssets;
use cf_world_neon::scenery::city::row::ARCH_FLAG;

use crate::scenes::ForcedView;

/// Hauteur de la planche au-dessus du point suivi (m), et sa distance à la caméra.
pub(crate) const PLANCHE_Y_M: f32 = 300.0;
pub(crate) const PLANCHE_DIST_M: f32 = 21.0;
const PANEL_M: (f32, f32) = (4.2, 2.6);
const GAP_M: f32 = 0.5;
const COLUMNS: usize = 6;

/// Les panneaux de la planche, posés une fois.
#[derive(Resource)]
pub(crate) struct Planche(Vec<Entity>);

/// Pose les trente panneaux (cachés) dès que les ressources de la ville existent.
pub(crate) fn spawn_planche(mut commands: Commands, scenery: Option<Res<SceneryAssets>>, done: Option<Res<Planche>>) {
    let (Some(scenery), None) = (scenery, done) else {
        return;
    };
    let mut entities = Vec::with_capacity(30);
    for v in 0..30u32 {
        // Colonnes : 0-4 hologrammes H01..H05, puis H06..H10, enseignes, enseignes, graffitis, graffitis.
        let (col, row) = (v / 5, 4 - v % 5);
        let x = (col as f32 - (COLUMNS as f32 - 1.0) / 2.0) * (PANEL_M.0 + GAP_M);
        let y = row as f32 * (PANEL_M.1 + GAP_M) - 2.5 * (PANEL_M.1 + GAP_M);
        // Teintes du cycle prismatique (graffitis), graine et rang du visuel + 1 dans les bits 27..31.
        let tag = ((v * 37) & 0xFF) | (v % 6) << 10 | ARCH_FLAG | (4 << 24) | (v + 1) << 27;
        let e = commands
            .spawn((
                Name::new(format!("planche {v}")),
                WorldLayer,
                Mesh3d(scenery.mesh.clone()),
                MeshMaterial3d(scenery.material.clone()),
                MeshTag::new(tag),
                AbsolutePosition(DVec3::new(f64::from(x), f64::from(y), 0.0)),
                Transform::from_scale(Vec3::new(PANEL_M.0, PANEL_M.1, 0.25)),
                Visibility::Hidden,
            ))
            .id();
        entities.push(e);
    }
    commands.insert_resource(Planche(entities));
}

/// Montre la planche (devant la caméra imposée) quand la scène la demande, la cache sinon.
pub(crate) fn place_planche(
    planche: Option<Res<Planche>>,
    forced: Res<ForcedView>,
    runner: Query<&AbsolutePosition, (With<Runner>, Without<MeshTag>)>,
    mut panels: Query<(&mut AbsolutePosition, &mut Visibility), With<MeshTag>>,
) {
    let (Some(planche), Ok(car)) = (planche, runner.single()) else {
        return;
    };
    let shown = forced.0.is_some_and(|(offset, _)| offset[1] >= PLANCHE_Y_M);
    for (k, &e) in planche.0.iter().enumerate() {
        let Ok((mut pos, mut vis)) = panels.get_mut(e) else {
            continue;
        };
        let (col, row) = (k / 5, 4 - k % 5);
        let x = (col as f32 - (COLUMNS as f32 - 1.0) / 2.0) * (PANEL_M.0 + GAP_M);
        let y = PLANCHE_Y_M + (row as f32 - 2.5) * (PANEL_M.1 + GAP_M);
        let at = car.0 + DVec3::new(f64::from(x), f64::from(y), -f64::from(PLANCHE_DIST_M));
        if pos.0 != at {
            pos.0 = at;
        }
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        vis.set_if_neq(want);
    }
}

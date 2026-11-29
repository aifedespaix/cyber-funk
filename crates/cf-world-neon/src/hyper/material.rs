//! Le matériau d'Hyper-Transit : un shader WESL (`assets/shaders/cf-world-neon/hyper.wesl`, suivi de
//! `hyper_horizon.wesl` et de `atmosphere.wesl`) pour toutes les pièces du quartier, embarqué dans le binaire (règle 8).
//!
//! La sorte de pièce est dans les 4 bits bas du `MeshTag` ([`Kind`]), sa graine dans les bits 4..11 et son tramage de
//! LOD dans les bits 12..15 (0 : entière, 15 : effacée). Aucune donnée d'instance n'est réécrite par image : seuls les
//! uniformes changent (P2 §3.4), et le tramage pendant un fondu de LOD.

use bevy::asset::{Asset, Assets, Handle, uuid_handle};
use bevy::material::AlphaMode;
use bevy::math::Vec4;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::{Shader, ShaderRef};

use super::spectrogram::HISTORY_VEC4;

const SHADER: Handle<Shader> = uuid_handle!("8a3e51c2-6f0d-4b7a-9e21-c4d5f60718a9");
/// Source : le tube et la plaine, puis l'horizon, puis l'atmosphère commune.
const SOURCE: &str = concat!(
    include_str!("../../../../assets/shaders/cf-world-neon/hyper.wesl"),
    "\n",
    include_str!("../../../../assets/shaders/cf-world-neon/hyper_horizon.wesl"),
    "\n",
    include_str!("../../../../assets/shaders/cf-world-neon/atmosphere.wesl")
);
const PATH: &str = "cf-world-neon/hyper.wesl";

/// La sorte d'une pièce (4 bits bas du `MeshTag`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Kind {
    /// Paroi du tube (coque dehors, néons dedans).
    Wall = 0,
    /// Nervure (anneau physique).
    Rib = 1,
    /// Carte émissive de la bouche.
    Card = 2,
    /// Grille de sol de la plaine.
    Ground = 3,
    /// Pylône (jambes, traverse).
    Pylon = 4,
    /// Câble suspendu.
    Cable = 5,
    /// Arc électrique entre deux pylônes.
    Arc = 6,
    /// Générateur plasma (tore).
    Torus = 7,
    /// Horizon-spectre et soleil à bandes (couche de fond).
    Horizon = 8,
    /// Fond du tube : un disque de la couleur de sa brume, posé à la portée de coupe quand aucune bouche n'est en vue
    /// (sinon le ciel se verrait par le bout du tube coupé).
    Cap = 9,
    /// Capsule du colosse holographique (C9, DA §5 idée n° 5), additive.
    Colossus = 10,
}

/// Le tag d'une pièce : sorte, graine (8 bits), tramage (4 bits).
#[must_use]
pub fn tag(kind: Kind, seed: u32, dither: u32) -> u32 {
    kind as u32 | (seed & 0xff) << 4 | (dither.min(15)) << 12
}

/// Les uniformes de l'image. Même ordre que la structure `Hyper` de `hyper.wesl`, tout en `Vec4`.
#[derive(Debug, Clone, Copy, PartialEq, Default, ShaderType)]
pub struct HyperParams {
    /// x : temps (s, borné), y : temps musical (borné), z : phase de mesure, w : phase du temps.
    pub frame: Vec4,
    /// x : `B`, y : `M`, z : `H`, w : `E_s`.
    pub audio: Vec4,
    /// x : portée de coupe du tube (m), y : hauteur de l'axe, z : `κ0·mul` (courbure), w : étirement `e` d'EV2.
    pub tube: Vec4,
    /// x : décalage du réseau d'anneaux de lumière (m), y : sens du chenillard `g`, z : netteté `p`, w : écart `L`.
    pub chase: Vec4,
    /// Âges (s) des quatre dernières ondes EV1.
    pub cascade_age: Vec4,
    /// x : éclat EV1, y : éclair EV2, z : stroboscope, w : salve d'arcs EV3 (tout limité).
    pub fx: Vec4,
    /// x : lumière gardée (EV4), y : charge `Q`, z : âge du choc EV5, w : éclat du choc.
    pub fx2: Vec4,
    /// x : nombre d'arcs, y : temps de la salve, z : célérité de l'onde EV1, w : célérité du choc EV5.
    pub arcs: Vec4,
    /// xyz : générateur plasma le plus proche (repère rendu), w : présence du quartier (0..1, horizon).
    pub source: Vec4,
    /// Cyan, magenta, encre (RVB linéaire).
    pub cyan: Vec4,
    /// Magenta.
    pub magenta: Vec4,
    /// Encre (le fond, la coque).
    pub ink: Vec4,
    /// Soleil (RVB linéaire).
    pub sun: Vec4,
    /// xy : l'origine flottante modulo la maille de la grille de sol (x, z).
    pub origin: Vec4,
    /// Colosse (C9). x : part des tranches encore là, y : lumière (0..1), z : altitude de ses pieds (repère rendu).
    pub colossus: Vec4,
}

/// L'histoire de la ville-spectrogramme (64 temps × 32 bandes) et le spectre de l'image.
#[derive(Debug, Clone, Copy, PartialEq, ShaderType)]
pub struct HyperHistory {
    /// L'histoire, la plus récente d'abord (voir `Spectrogram::write_uniform`).
    pub rows: [Vec4; HISTORY_VEC4],
}

impl Default for HyperHistory {
    fn default() -> Self {
        Self {
            rows: [Vec4::ZERO; HISTORY_VEC4],
        }
    }
}

/// Le matériau. Deux instances : opaque (tube, plaine) et additive (arcs, carte, horizon).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, PartialEq, Default)]
pub struct HyperMaterial {
    /// Les uniformes de l'image.
    #[uniform(0)]
    pub params: HyperParams,
    /// L'histoire du spectre (lue par l'horizon seulement).
    #[uniform(1)]
    pub history: HyperHistory,
    /// L'éclairage de scène et la brume (C3, `atmosphere.wesl`).
    #[uniform(9)]
    pub scene: crate::atmosphere::SceneLightParams,
    /// Additive : arcs, carte de bouche, horizon. Ne fait pas partie du bloc d'uniformes.
    pub additive: bool,
}

crate::atmosphere::systems::scene_lit!(HyperMaterial);

impl Material for HyperMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.additive {
            AlphaMode::Add
        } else {
            AlphaMode::Opaque
        }
    }

    /// Le monde n'est pas éclairé (règle du plan) : pas d'ombre. Le passage de profondeur est celui de Bevy, qui ne voit
    /// pas la déformation du tube : on le coupe, le tube n'occulte donc pas la ville par la pyramide de profondeur (la
    /// ville est de toute façon coupée par `hyper::cull` dans le tube).
    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // La paroi est vue des deux côtés (néons dedans, coque dehors), comme les arcs et la carte.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Enregistre le shader dans `Assets<Shader>`.
pub(crate) fn embed_shader(shaders: &mut Assets<Shader>) {
    if let Err(error) = shaders.insert(SHADER.id(), Shader::from_wesl(SOURCE, PATH)) {
        // Impossible avec un identifiant UUID ; le quartier resterait invisible plutôt que de couper le show.
        tracing::error!(%error, "shader d'Hyper-Transit non enregistré");
    }
}

/// Une couleur de palette en `Vec4`.
#[must_use]
pub fn vec4(c: cf_render::palette::LinearRgb) -> Vec4 {
    Vec4::new(c.r, c.g, c.b, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_tag_garde_sorte_graine_et_tramage() {
        let t = tag(Kind::Torus, 0x1ab, 20);
        assert_eq!(t & 0xf, Kind::Torus as u32);
        assert_eq!((t >> 4) & 0xff, 0xab);
        assert_eq!(t >> 12, 15);
    }
}

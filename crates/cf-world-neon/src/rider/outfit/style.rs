//! Les dix tenues de P2 §4 : une table de réglages, tirée par graine. Une tenue est une **variante du matériau** du pilote
//! (couleur, rugosité, motif et termes des coutures, effets propres) et un jeu de tissus (rubans au vertex, cape Verlet).
//!
//! Écarts à P2 §4 (voir le journal C8) : pas de foule, les tenues habillent les pilotes des motos et le conducteur ;
//! les coutures sont des bandes procédurales dans le repère du corps (le maillage n'a pas de second jeu d'UV) ; leur
//! largeur est de 6 à 14 mm et non 1,5 mm (illisible à 20 m de l'écran, même élargie par `fwidth`).

use crate::rng::{label, lowbias32};

/// Nombre de tenues.
pub const STYLE_COUNT: usize = 10;
/// Au plus ce nombre de rubans par pilote : les entités sont posées une fois, à l'ouverture.
pub const MAX_RIBBONS: usize = 3;

/// Le motif des coutures, dans le repère du corps (`seam.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Pattern {
    /// Coutures verticales autour du corps et un empiècement aux épaules.
    Panels = 0,
    /// Fibres serrées, verticales, qui s'épuisent le long du corps et ressortent au bout.
    Fibres = 1,
    /// Anneaux horizontaux (bandes réfléchissantes, liserés).
    Rings = 2,
    /// Grille (anneaux et coutures verticales).
    Grid = 3,
    /// Circuit hexagonal (motif G08).
    Hex = 4,
    /// Points (LED, voyants) : une matrice dans le repère du corps.
    Dots = 5,
}

/// Où s'attache un ruban, sur le repère du pilote (`frame.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Derrière la tête (bandeau, crête, capuche).
    Head,
    /// Haut du dos, entre les épaules.
    Back,
    /// Épaule gauche.
    ShoulderLeft,
    /// Épaule droite.
    ShoulderRight,
    /// Taille, au dos.
    Waist,
}

/// Un ruban : un pan de tissu attaché par son bord haut, libre au bout (`m_att` croît le long du ruban).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ribbon {
    /// Point d'attache.
    pub anchor: Anchor,
    /// Longueur (m) et largeur (m).
    pub length_m: f32,
    /// Largeur (m).
    pub width_m: f32,
    /// Penchant au repos : 0 traîne vers l'arrière, 1 pend vers le bas.
    pub droop: f32,
    /// Décalage de phase `h` de l'onde (tours).
    pub phase: f32,
}

/// Le tissu d'une tenue : l'onde au vertex de P2 §4.2 et, s'il y en a une, la cape Verlet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cloth {
    /// `A0` (m).
    pub a0_m: f32,
    /// `q` : une ondulation complète dure `1/q` temps.
    pub q: f32,
    /// `a2` : part du bruit.
    pub a2: f32,
    /// `κ_u`, `κ_v` (tours par m) : la direction de propagation de l'onde.
    pub kappa: (f32, f32),
    /// Les rubans (au plus [`MAX_RIBBONS`]).
    pub ribbons: &'static [Ribbon],
    /// Cape Verlet `N × M` (colonnes, rangées), pour le pilote au premier plan seulement.
    pub cape: Option<(u8, u8)>,
}

/// Les gains des cinq termes de la couture (P2 §4.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeamGains {
    /// Repos `I0`.
    pub rest: f32,
    /// Onde de kick `I_k`.
    pub kick: f32,
    /// Spectre `I_s`.
    pub spectrum: f32,
    /// Chenillard `I_φ`.
    pub chase: f32,
    /// Pertes de fibre `κ` (1/m), 0 : sans pertes.
    pub loss: f32,
    /// Lumière qui ressort au bout de la fibre, `I_bout`.
    pub tip: f32,
}

/// Effets propres à une tenue (0 : absent).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Extras {
    /// Visière à balayage (oscilloscope des hauts-médiums), tête avant.
    pub visor: f32,
    /// Dégradé de soleil dans le dos, qui monte avec l'énergie lente.
    pub sun_back: f32,
    /// Film mince iridescent (teinte qui glisse avec l'angle de vue et les hauts-médiums).
    pub iridescence: f32,
    /// Bord émissif de Fresnel (capuche, voile).
    pub rim: f32,
    /// Cartouches qui respirent sur la mesure (masque à gaz).
    pub breath: f32,
    /// Matrice vu-mètre des points (le spectre allume les rangées).
    pub meter: f32,
}

/// Une tenue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// Nom (planche, journal).
    pub name: &'static str,
    /// Couleur du tissu (RVB linéaire), avant la luminance de la texture.
    pub base: [f32; 3],
    /// Rugosité perceptuelle `α` du tissu.
    pub roughness: f32,
    /// Couleur des coutures `c_id` (RVB linéaire).
    pub seam: [f32; 3],
    /// Second accent (rubans, bords, liserés alternés).
    pub accent: [f32; 3],
    /// Motif.
    pub pattern: Pattern,
    /// Pas du motif (m).
    pub pitch_m: f32,
    /// Demi-largeur d'une couture (m).
    pub width_m: f32,
    /// Termes de la couture.
    pub gains: SeamGains,
    /// Tours du chenillard par temps `n`.
    pub chase_turns: f32,
    /// Largeur du point du chenillard `σ_p` (m).
    pub chase_sigma_m: f32,
    /// Effets propres.
    pub extras: Extras,
    /// Tissus.
    pub cloth: Cloth,
}

pub use super::table::STYLES;

/// La tenue d'une graine : un hachage entier exact, la même sur toutes les machines.
#[must_use]
pub fn draw(seed: u32) -> usize {
    (lowbias32(seed ^ label("outfit")) as usize) % STYLE_COUNT
}

/// La tenue `index` (bornée à la table).
#[must_use]
pub fn style(index: usize) -> &'static Style {
    &STYLES[index % STYLE_COUNT]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_tirage_couvre_les_dix_tenues_et_reste_stable() {
        let mut seen = [0u32; STYLE_COUNT];
        for seed in 0..2_000 {
            seen[draw(seed)] += 1;
        }
        assert!(seen.iter().all(|&n| n > 120), "tirage déséquilibré : {seen:?}");
        assert_eq!(draw(42), draw(42));
    }

    /// Une tenue se reconnaît de loin : deux tenues diffèrent par leur motif, leur couleur de couture ou leur tissu.
    #[test]
    fn les_dix_tenues_sont_distinctes() {
        for (i, a) in STYLES.iter().enumerate() {
            assert!(a.cloth.ribbons.len() <= MAX_RIBBONS, "{}", a.name);
            for b in &STYLES[i + 1..] {
                let seam = a.seam.iter().zip(b.seam).map(|(x, y)| (x - y).abs()).sum::<f32>();
                let base = a.base.iter().zip(b.base).map(|(x, y)| (x - y).abs()).sum::<f32>();
                assert!(
                    a.pattern != b.pattern || seam > 0.3 || base > 0.05,
                    "{} et {} se confondent",
                    a.name,
                    b.name
                );
            }
        }
    }

    /// Le budget de P2 §4 : 64 points au plus pour une cape.
    #[test]
    fn les_capes_tiennent_dans_64_points() {
        for s in &STYLES {
            if let Some((n, m)) = s.cloth.cape {
                assert!(
                    usize::from(n) * usize::from(m) <= super::super::verlet::MAX_POINTS,
                    "{}",
                    s.name
                );
            }
        }
    }
}

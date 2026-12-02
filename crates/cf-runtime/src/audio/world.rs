//! Le contrat monde ↔ signaux : ce que les mondes (`cf-world-neon`) ont le droit de lire de l'audio.
//!
//! Le monde ne nomme jamais `AudioFeatures` (cliquet `cf-world-neon/tests/world_signals_contract.rs`). Il lit :
//!
//! | Quoi | Par | Cadence | Filtré ou brut |
//! | --- | --- | --- | --- |
//! | Rythme : phase du temps et de la mesure, onde de kick, confiance de la grille | [`FilteredSignals`](super::FilteredSignals) (`beat_phase`, `bar_phase`, `kick_wave`, `grid_trust`…) | une fois par image, `CfSet::Show` | filtré, latence visuelle compensée |
//! | **Lumière** qui bat sur le kick | `FilteredSignals::kick_glow()` | une fois par image | accent borné (`GLOW_PEAK`, montée ≥ 0,08 s) |
//! | **Mouvement, seuils, déclencheurs** reliés au budget de flashs | `FilteredSignals::kick_pulse()`, `kick_now` | une fois par image | impulsion brute, liste fermée (`glow_allowlist.txt`) |
//! | Énergie : bandes, volume, intensité, section, tempo, timbre, temps audio | [`WorldAudio`] → [`WorldEnergy`] | une fois par image (dernier pas d'analyse, décalé du retard visuel) | brut, déjà lissé par l'analyse |
//! | Spectre 32 bandes | `FilteredSignals::spectrum` | une fois par image | filtré (One-Euro + crête) |
//!
//! Ce que [`WorldEnergy`] **ne contient pas** : la grille (`kick`, `pulse`, `count`, `beat`, `phase`, `bar`, `phrase`)
//! et les accents (`onset`, `hat`, `transient`) d'`AudioFeatures` — ils passent par `FilteredSignals`, qui les filtre,
//! compense la latence et applique la règle de contenu photosensible ; ni le pas d'analyse, ni les sous-bandes, ni la
//! source et la confiance du tempo (affaire du chef du spectacle et de l'opérateur).
//!
//! [`WorldAudio`] lit la ressource `AudioFeatures` à l'instant où le système du monde tourne : même valeur, même ordre
//! d'exécution qu'une lecture directe, aucun système ni copie de plus.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cf_analysis::Section;

use super::AudioFeatures;

/// L'énergie de la musique, telle que le monde a le droit de la lire. Copiable, de taille fixe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldEnergy {
    /// Temps audio (s) du dernier pas d'analyse : n'avance pas quand aucune source ne livre.
    pub time_s: f64,
    /// Une source livre du signal ; faux pendant une perte : le monde ralentit en douceur.
    pub live: bool,
    /// Basses lissées, 0..1.
    pub bass: f32,
    /// Médiums lissés, 0..1.
    pub mid: f32,
    /// Aigus lissés, 0..1.
    pub high: f32,
    /// Volume global pondéré, 0..1.
    pub loud: f32,
    /// Tempo (BPM) arbitré (audio, MIDI Clock, Link), `None` sans tempo.
    pub bpm: Option<f32>,
    /// Section du morceau.
    pub section: Section,
    /// Vrai à l'image où la section change.
    pub section_changed: bool,
    /// Énergie lissée du morceau, 0 (calme) → 1 (sommet).
    pub intensity: f32,
    /// Brillance du spectre, 0 (sourd) → 1 (cristallin).
    pub brightness: f32,
    /// Platitude du spectre, 0 (note tenue) → 1 (souffle).
    pub noisiness: f32,
    /// Score z du punch, borné à -8..16.
    pub z_pb: f32,
    /// Score z des transitoires, borné à -8..16.
    pub z_tr: f32,
}

impl WorldEnergy {
    /// Silence (`AudioFeatures::NEUTRAL`) : ce que le monde lit sans analyse.
    pub const NEUTRAL: Self = Self::from_features(&cf_analysis::AudioFeatures::NEUTRAL);

    /// L'extrait autorisé d'un état d'analyse.
    #[must_use]
    pub const fn from_features(f: &cf_analysis::AudioFeatures) -> Self {
        Self {
            time_s: f.time_s,
            live: f.live,
            bass: f.bass,
            mid: f.mid,
            high: f.high,
            loud: f.loud,
            bpm: f.bpm,
            section: f.section,
            section_changed: f.section_changed,
            intensity: f.intensity,
            brightness: f.brightness,
            noisiness: f.noisiness,
            z_pb: f.z_pb,
            z_tr: f.z_tr,
        }
    }
}

impl Default for WorldEnergy {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

/// Paramètre de système : l'énergie de l'image pour un système du monde. Absente sans pont audio (tests, démos).
#[derive(SystemParam, Debug)]
pub struct WorldAudio<'w> {
    features: Option<Res<'w, AudioFeatures>>,
}

impl WorldAudio<'_> {
    /// L'énergie de l'image, `None` sans pont audio.
    #[must_use]
    pub fn energy(&self) -> Option<WorldEnergy> {
        self.features.as_deref().map(|f| WorldEnergy::from_features(&f.0))
    }

    /// L'énergie de l'image, le silence sans pont audio.
    #[must_use]
    pub fn energy_or_neutral(&self) -> WorldEnergy {
        self.energy().unwrap_or(WorldEnergy::NEUTRAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_extrait_recopie_l_energie_sans_la_grille() {
        let f = cf_analysis::AudioFeatures {
            time_s: 12.5,
            live: true,
            bass: 0.7,
            mid: 0.4,
            high: 0.2,
            loud: 0.5,
            bpm: Some(128.0),
            section: Section::Peak,
            section_changed: true,
            intensity: 0.9,
            brightness: 0.3,
            noisiness: 0.1,
            z_pb: 2.0,
            z_tr: 3.0,
            kick: true,
            pulse: 1.0,
            ..cf_analysis::AudioFeatures::NEUTRAL
        };
        let e = WorldEnergy::from_features(&f);
        assert_eq!(e.bpm, Some(128.0));
        assert_eq!(e.section, Section::Peak);
        assert!(e.live && e.section_changed);
        assert!((e.bass - 0.7).abs() < 1e-6 && (e.z_tr - 3.0).abs() < 1e-6);
    }

    #[test]
    fn sans_pont_audio_le_monde_lit_le_silence() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut state = bevy::ecs::system::SystemState::<WorldAudio>::new(app.world_mut());
        let audio = state.get(app.world()).expect("paramètre valide");
        assert!(audio.energy().is_none());
        assert_eq!(audio.energy_or_neutral(), WorldEnergy::NEUTRAL);
    }
}

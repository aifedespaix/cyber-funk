//! Agrégation de la santé de l'application en un voyant vert / orange / rouge, avec ses causes. Logique pure : ni
//! Bevy, ni egui ; le système de [`super`] collecte les sources, l'interface dessine.
//!
//! | Source | Orange | Rouge |
//! | --- | --- | --- |
//! | Images | < 50 i/s, ou p99 > `HITCH_FRAME_MS` (50 ms, seuil d'endurance) | < 30 i/s, ou p99 > `SLOW_FRAME_MS` (100 ms, seuil du journal) |
//! | Audio | sous-alimentation, erreur de périphérique (10 dernières s), pas de signal pendant le show | analyse arrêtée, capture perdue |
//! | MIDI | MIDI impossible à démarrer, contrôleur déconnecté | |
//! | Watchdog | gel il y a moins de 5 min | |
//! | Sauvegarde | dernière sauvegarde > 15 s pendant le show, sauvegarde sautée | > 60 s, écriture en échec |
//! | Verrou final | plafond engagé, mesure aveugle | |
//! | Enregistrement | blocs sautés (10 dernières s), écriture en échec, fil arrêté | |
//!
//! Le vert peut porter des remarques (aucun contrôleur MIDI, sauvegarde au repos…) : l'infobulle les liste aussi.

use std::fmt;

use cf_debuglog::{HITCH_FRAME_MS, SLOW_FRAME_MS};

/// Couleur du voyant, de la meilleure à la pire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Light {
    /// Tout va bien.
    #[default]
    Green,
    /// À surveiller : le show continue, quelque chose se dégrade.
    Orange,
    /// Agir : le show est atteint (ou va l'être).
    Red,
}

impl Light {
    /// Nom court (journal).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Green => "vert",
            Self::Orange => "orange",
            Self::Red => "rouge",
        }
    }
}

/// Une cause, avec sa gravité.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cause {
    /// Gravité.
    pub light: Light,
    /// Domaine (`images`, `audio`, `midi`, `watchdog`, `sauvegarde`, `verrou`, `enregistrement`).
    pub domain: &'static str,
    /// Texte pour l'opérateur.
    pub text: String,
}

/// Le voyant et ses causes (les plus graves d'abord).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Health {
    /// Couleur du voyant : la pire des causes.
    pub light: Light,
    /// Causes, triées de la plus grave à la moins grave.
    pub causes: Vec<Cause>,
}

impl fmt::Display for Health {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.light.name())?;
        for cause in &self.causes {
            write!(f, "\n  [{}] {} : {}", cause.light.name(), cause.domain, cause.text)?;
        }
        Ok(())
    }
}

pub use super::inputs::{AudioInputs, AutosaveInputs, FrameInputs, HealthInputs, LockInputs, MidiInputs, RecordInputs};

/// Un gel reste signalé ce temps (s).
const STALL_MEMORY_S: f64 = 300.0;

struct Causes(Vec<Cause>);

impl Causes {
    fn add(&mut self, light: Light, domain: &'static str, text: impl Into<String>) {
        self.0.push(Cause {
            light,
            domain,
            text: text.into(),
        });
    }
}

/// Évalue la santé.
#[must_use]
pub fn assess(inputs: &HealthInputs) -> Health {
    let mut c = Causes(Vec::new());
    frames(&mut c, inputs.frames);
    audio(&mut c, inputs.audio);
    midi(&mut c, inputs.midi);
    if let Some(age) = inputs.last_stall_s.filter(|a| *a < STALL_MEMORY_S) {
        c.add(Light::Orange, "watchdog", format!("gel de l'image il y a {age:.0} s"));
    }
    autosave(&mut c, inputs.autosave);
    lock(&mut c, inputs.lock);
    record(&mut c, inputs.record);
    let mut causes = c.0;
    // Tri stable : à gravité égale, l'ordre des domaines du tableau.
    causes.sort_by_key(|cause| std::cmp::Reverse(cause.light));
    Health {
        light: causes.iter().map(|c| c.light).max().unwrap_or_default(),
        causes,
    }
}

fn frames(c: &mut Causes, frames: Option<FrameInputs>) {
    let Some(f) = frames else {
        c.add(Light::Green, "images", "mesure en cours");
        return;
    };
    let light = if f.fps < 30.0 || f.p99_ms > SLOW_FRAME_MS {
        Light::Red
    } else if f.fps < 50.0 || f.p99_ms > HITCH_FRAME_MS {
        Light::Orange
    } else {
        return;
    };
    c.add(light, "images", format!("{:.0} i/s, p99 {:.0} ms", f.fps, f.p99_ms));
}

fn audio(c: &mut Causes, audio: Option<AudioInputs>) {
    let Some(a) = audio else {
        c.add(Light::Green, "audio", "pas de pont audio");
        return;
    };
    if !a.analysis_running {
        c.add(
            Light::Red,
            "audio",
            "analyse arrêtée : le monde ne suit plus la musique",
        );
    }
    if a.capture_lost {
        c.add(
            Light::Red,
            "audio",
            "périphérique d'entrée perdu, nouvelle tentative en cours",
        );
    }
    if a.recent_device_errors > 0 {
        c.add(
            Light::Orange,
            "audio",
            format!("{} erreur(s) du pilote audio (10 s)", a.recent_device_errors),
        );
    }
    if a.recent_underruns > 0 {
        c.add(
            Light::Orange,
            "audio",
            format!("{} sous-alimentation(s) du lecteur (10 s)", a.recent_underruns),
        );
    }
    if a.show_running && !a.live && !a.capture_lost {
        c.add(Light::Orange, "audio", "pas de signal : le monde ralentit");
    }
}

fn midi(c: &mut Causes, midi: Option<MidiInputs>) {
    let Some(m) = midi else { return };
    if !m.wanted {
        c.add(Light::Green, "midi", "MIDI coupé : clavier seul");
    } else if !m.running {
        c.add(Light::Orange, "midi", "MIDI indisponible : le clavier reste actif");
    } else if m.connected < m.max_connected {
        c.add(
            Light::Orange,
            "midi",
            format!(
                "contrôleur déconnecté ({}/{}) : reconnexion automatique",
                m.connected, m.max_connected
            ),
        );
    } else if m.connected == 0 {
        c.add(Light::Green, "midi", "aucun contrôleur MIDI : clavier seul");
    }
}

fn autosave(c: &mut Causes, autosave: Option<AutosaveInputs>) {
    let Some(a) = autosave else {
        c.add(
            Light::Green,
            "sauvegarde",
            "sauvegarde continue inactive (répétition, endurance)",
        );
        return;
    };
    if a.write_errors > 0 {
        c.add(
            Light::Red,
            "sauvegarde",
            format!("{} écriture(s) en échec : pas de reprise sûre", a.write_errors),
        );
    }
    if !a.armed {
        return;
    }
    match a.age_s {
        Some(age) if age > 60.0 => c.add(
            Light::Red,
            "sauvegarde",
            format!("dernière sauvegarde il y a {age:.0} s"),
        ),
        Some(age) if age > 15.0 => c.add(
            Light::Orange,
            "sauvegarde",
            format!("dernière sauvegarde il y a {age:.0} s"),
        ),
        _ => {}
    }
    if a.skipped > 0 {
        c.add(
            Light::Orange,
            "sauvegarde",
            format!("{} sauvegarde(s) sautée(s) : disque lent", a.skipped),
        );
    }
}

fn lock(c: &mut Causes, lock: Option<LockInputs>) {
    let Some(l) = lock else { return };
    if l.blind {
        c.add(
            Light::Orange,
            "verrou",
            "mesure de l'image en retard : plafond engagé par prudence",
        );
    } else if l.engaged {
        c.add(
            Light::Orange,
            "verrou",
            "plafond engagé : l'image flashe trop, elle est lissée",
        );
    } else if !l.measuring {
        c.add(Light::Green, "verrou", "image pas encore mesurée");
    }
}

fn record(c: &mut Causes, record: Option<RecordInputs>) {
    let Some(r) = record else {
        c.add(
            Light::Green,
            "enregistrement",
            "entrées non enregistrées : pas de rejeu",
        );
        return;
    };
    if r.write_errors > 0 || r.stopped {
        c.add(
            Light::Orange,
            "enregistrement",
            "écriture en échec : le rejeu sera incomplet",
        );
    }
    if r.recent_skipped > 0 {
        c.add(
            Light::Orange,
            "enregistrement",
            format!("{} bloc(s) sauté(s) (10 s) : disque lent", r.recent_skipped),
        );
    }
}

/// Ce que le voyant affiche, avec une hystérésis : une aggravation vers le rouge s'affiche tout de suite, tout autre
/// changement seulement s'il tient `HOLD_S` (pas de clignotement autour d'un seuil, pas de journal qui bégaie).
#[derive(Debug, Clone, Default)]
pub struct HealthTracker {
    shown: Health,
    candidate: Option<(Light, f64)>,
}

/// Tenue (s) d'un changement avant affichage.
pub const HOLD_S: f64 = 2.0;

impl HealthTracker {
    /// Ce qui est affiché.
    #[must_use]
    pub fn shown(&self) -> &Health {
        &self.shown
    }

    /// Nouvelle évaluation à l'instant `now` (s). Rend `Some(précédente couleur)` quand la couleur affichée change.
    pub fn update(&mut self, now: f64, health: Health) -> Option<Light> {
        let previous = self.shown.light;
        if health.light == previous {
            self.candidate = None;
            self.shown = health;
            return None;
        }
        let since = match self.candidate {
            Some((light, since)) if light == health.light => since,
            _ => now,
        };
        self.candidate = Some((health.light, since));
        if health.light == Light::Red || now - since >= HOLD_S {
            self.candidate = None;
            self.shown = health;
            return Some(previous);
        }
        None
    }
}

#[cfg(test)]
#[path = "logic_tests.rs"]
mod tests;

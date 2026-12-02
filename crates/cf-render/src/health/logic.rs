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

/// Images : `None` tant que la fenêtre de mesure est vide.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FrameInputs {
    /// Images par seconde.
    pub fps: f32,
    /// 99ᵉ percentile du temps d'image (ms).
    pub p99_ms: f32,
}

/// Audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools, reason = "états indépendants lus dans `AudioStatus`")]
pub struct AudioInputs {
    /// Le thread d'analyse tourne.
    pub analysis_running: bool,
    /// La capture choisie (micro, ligne) a perdu son périphérique et tente de le rouvrir.
    pub capture_lost: bool,
    /// Une source livre du signal.
    pub live: bool,
    /// Le show joue (sans signal, le monde ralentit : à signaler seulement pendant le show).
    pub show_running: bool,
    /// Sous-alimentations du lecteur dans les 10 dernières secondes.
    pub recent_underruns: u64,
    /// Erreurs du pilote de sortie dans les 10 dernières secondes.
    pub recent_device_errors: u64,
}

/// MIDI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MidiInputs {
    /// Le MIDI est voulu (pas `--no-midi`, pas coupé par l'opérateur).
    pub wanted: bool,
    /// Le MIDI a démarré.
    pub running: bool,
    /// Contrôleurs ouverts.
    pub connected: usize,
    /// Le plus grand nombre de contrôleurs vus ouverts depuis le lancement.
    pub max_connected: usize,
}

/// Sauvegarde continue.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AutosaveInputs {
    /// Le show est armé : il doit se sauvegarder toutes les 5 s.
    pub armed: bool,
    /// Âge (s) de la dernière sauvegarde postée ; `None` : aucune depuis l'armement.
    pub age_s: Option<f64>,
    /// Sauvegardes sautées (canal plein) depuis le lancement.
    pub skipped: u64,
    /// Écritures en échec depuis le lancement.
    pub write_errors: u64,
}

/// Verrou final mesuré.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LockInputs {
    /// La mesure GPU arrive.
    pub measuring: bool,
    /// Le plafond lisse l'image.
    pub engaged: bool,
    /// La mesure est en retard (plafond engagé par prudence).
    pub blind: bool,
}

/// Enregistrement des entrées.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RecordInputs {
    /// Blocs sautés dans les 10 dernières secondes.
    pub recent_skipped: u64,
    /// Blocs sautés depuis le lancement.
    pub skipped: u64,
    /// Écritures en échec.
    pub write_errors: u64,
    /// Le fil d'écriture s'est arrêté.
    pub stopped: bool,
}

/// Tout ce que le voyant regarde. Une source absente (`None`) est signalée comme remarque, jamais comme panne.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HealthInputs {
    /// Images.
    pub frames: Option<FrameInputs>,
    /// Audio.
    pub audio: Option<AudioInputs>,
    /// MIDI.
    pub midi: Option<MidiInputs>,
    /// Secondes depuis le dernier gel du watchdog ; `None` : aucun gel.
    pub last_stall_s: Option<f64>,
    /// Sauvegarde continue (absente en répétition, endurance, auto-test).
    pub autosave: Option<AutosaveInputs>,
    /// Verrou final.
    pub lock: Option<LockInputs>,
    /// Enregistrement des entrées.
    pub record: Option<RecordInputs>,
}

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

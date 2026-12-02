//! Ce que le voyant de santé lit de chaque source, recopié par le système de [`super`] (logique pure : ni Bevy, ni
//! egui). Chaque source absente vaut `None` dans [`HealthInputs`].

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

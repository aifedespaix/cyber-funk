//! L'empreinte d'une image du spectacle : de quoi dire **si** le rejeu diverge, à quelle image, et **quel champ**.
//!
//! Chaque groupe de champs de [`ShowState`] (et les [`ShowEvent`] de l'image) est formaté avec `Debug` dans un
//! hacheur FNV-1a, sans allocation : tout changement, même d'un bit de flottant (`Debug` d'un `f32` est exact), change
//! l'empreinte. L'empreinte totale (64 bits) couvre tout l'état (un champ ajouté plus tard doit être rangé dans un
//! groupe pour compiler) ; les empreintes
//! par groupe (8 bits chacune) servent à nommer le groupe qui diffère (une chance sur 256 de ne pas le trouver : le
//! rapport dit alors « champ indéterminé »).
//!
//! Hors empreinte (non déterministe ou hors du chef) : le rendu, le GPU, l'audio réel (seule sa version compactée,
//! [`super::ShowAudio`], entre dans le chef), l'heure murale.

use std::fmt::Debug;

use super::codec::Fnv;
use crate::director::{ShowEvent, ShowState};

/// Nombre de groupes de champs.
pub const FIELD_COUNT: usize = 18;

/// Noms des groupes, dans l'ordre de [`Fingerprint::fields`].
pub const FIELD_NAMES: [&str; FIELD_COUNT] = [
    "slot (slot, slot_seq, mode, armed_slot, handover)",
    "cue (cue, cue_seq, pending)",
    "cue_elapsed",
    "cue_progress / next_cue_in",
    "elapsed",
    "hold",
    "level / heat",
    "macros",
    "master / layers",
    "theme (hue_shift_deg, theme, theme_seq, theme_fade_s)",
    "safety (blackout, blackout_on, safe_look, flashes, breathing)",
    "drop_now",
    "time_scale",
    "orders",
    "dj_show_seq / dj_logo_seq",
    "density",
    "gates (mélange des looks)",
    "events (faits de l'image)",
];

/// Empreinte d'une image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint {
    /// Empreinte de tout l'état et des faits de l'image.
    pub total: u64,
    /// Empreinte réduite (8 bits) de chaque groupe, dans l'ordre de [`FIELD_NAMES`].
    pub fields: [u8; FIELD_COUNT],
}

impl Fingerprint {
    /// Empreinte de l'état publié et des faits de l'image (sans allocation).
    #[must_use]
    pub fn of(state: &ShowState, events: &[ShowEvent]) -> Self {
        let mut total = Fnv::NEW;
        let mut fields = [0u8; FIELD_COUNT];
        for (i, field) in fields.iter_mut().enumerate() {
            let mut h = Fnv::NEW;
            write_group(&mut h, i, state, events);
            total.bytes(&h.0.to_le_bytes());
            *field = fold(h.0);
        }
        Self { total: total.0, fields }
    }

    /// Les groupes qui diffèrent de `other`.
    pub fn differing(&self, other: &Self) -> impl Iterator<Item = &'static str> {
        let (a, b) = (self.fields, other.fields);
        (0..FIELD_COUNT).filter(move |&i| a[i] != b[i]).map(|i| FIELD_NAMES[i])
    }
}

/// Le texte `Debug` d'un groupe (pour le rapport de divergence : la valeur du rejeu).
#[must_use]
pub fn describe(state: &ShowState, events: &[ShowEvent], name: &str) -> Option<String> {
    let i = FIELD_NAMES.iter().position(|n| *n == name)?;
    let mut text = String::new();
    write_group(&mut text, i, state, events);
    Some(text)
}

fn fold(h: u64) -> u8 {
    let h = h ^ (h >> 32);
    let h = h ^ (h >> 16);
    (h ^ (h >> 8)) as u8
}

/// Formate le groupe `i`. La déstructuration est exhaustive : un champ ajouté à `ShowState` ne compile pas tant qu'il
/// n'est pas rangé dans un groupe (l'empreinte couvre donc toujours tout l'état). Une erreur de formatage n'existe pas
/// pour ces types ; elle est ignorée.
fn write_group(w: &mut impl std::fmt::Write, i: usize, s: &ShowState, events: &[ShowEvent]) {
    let ShowState {
        slot,
        slot_seq,
        mode,
        armed_slot,
        handover,
        cue,
        cue_seq,
        pending,
        cue_elapsed,
        cue_progress,
        next_cue_in,
        elapsed,
        hold,
        level,
        heat,
        macros,
        master,
        layers,
        hue_shift_deg,
        theme,
        theme_seq,
        theme_fade_s,
        blackout,
        blackout_on,
        safe_look,
        flashes,
        breathing,
        drop_now,
        time_scale,
        orders,
        dj_show_seq,
        dj_logo_seq,
        density,
        mixer,
    } = s;
    let parts: &[&dyn Debug] = match i {
        0 => &[slot, slot_seq, mode, armed_slot, handover],
        1 => &[cue, cue_seq, pending],
        2 => &[cue_elapsed],
        3 => &[cue_progress, next_cue_in],
        4 => &[elapsed],
        5 => &[hold],
        6 => &[level, heat],
        7 => &[macros],
        8 => &[master, layers],
        9 => &[hue_shift_deg, theme, theme_seq, theme_fade_s],
        10 => &[blackout, blackout_on, safe_look, flashes, breathing],
        11 => &[drop_now],
        12 => &[time_scale],
        13 => &[orders],
        14 => &[dj_show_seq, dj_logo_seq],
        15 => &[density],
        16 => &[mixer],
        _ => &[&events],
    };
    for part in parts {
        let _ignored = write!(w, "{part:?};");
    }
}

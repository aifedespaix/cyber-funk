//! Détecteur de flashs WCAG 2.3.1 sur la luminance **mesurée** de l'image finale (verrou final, voir [`super::ceiling`]).
//!
//! Le budget ([`super::budget`]) compte des départs **déclarés** ; ici on regarde ce que le public reçoit : la carte
//! graphique réduit chaque image composée à une grille de [`GRID_W`] × [`GRID_H`] cases (luminance relative moyenne et
//! rouge saturé moyen par case, voir `cf-render`), et ce module y compte les flashs, sans Bevy ni GPU.
//!
//! # Définitions (WCAG 2.3.1, « general flash » et « red flash »)
//!
//! - **Transition** : variation de luminance relative d'au moins [`FLASH_DELTA`] (10 %) entre deux extrêmes locaux
//!   successifs, quand le plus sombre des deux est sous [`DARK_LIMIT`] (0,8). Suivie par case avec un zigzag à seuil :
//!   une transition est comptée **dès** que l'écart au dernier extrême atteint le seuil (le plus tôt possible, ce qui
//!   réduit le retard de la mesure).
//! - **Flash** : une paire de transitions opposées ; `flashs = ⌊transitions / 2⌋` sur une seconde glissante.
//! - **Rouge saturé** : pixel où `R / (R + G + B) ≥ 0,8` ; la grandeur suivie est `(R − G − B) × 320` (négatif → 0),
//!   transition quand elle varie d'au moins [`RED_DELTA`] (20). Composantes linéaires 0..1, comme la luminance.
//! - **Surface** : WCAG ne compte un flash que s'il couvre ensemble au moins 25 % d'un champ de 10° (341 × 256 px vus
//!   sur un écran de 1024 × 768, soit un tiers × un tiers de l'écran : 25 % de ce champ = 1/36 ≈ 2,8 % de l'écran).
//!   Projeté en salle, le premier rang voit l'écran sous un angle plus grand : 10° y couvrent **moins** d'un tiers de
//!   la largeur. On prend donc plus prudent : champ de [`FIELD_W`] × [`FIELD_H`] cases (≈ 37 % × 33 % de l'écran) et
//!   surface minimale de [`AREA_CELLS`] cases sur 144, soit **≈ 2,1 % de l'écran** ([`AREA_FRACTION`]). Le compte de
//!   l'écran est le plus grand, sur toutes les positions du champ, du nombre de transitions que **au moins
//!   `AREA_CELLS` cases** du champ ont chacune connu dans la seconde. Une petite enseigne qui clignote seule dans sa
//!   case ne compte pas ; trois cases voisines qui battent ensemble, si.
//!
//! Taille fixe : 144 cases × deux séries, anneau de [`RING`] instants par série ; les cases (≈ 27 Ko) sont allouées une
//! fois, à la création, jamais ensuite.

use super::cells::CellMask;

/// Colonnes de la grille de mesure.
pub const GRID_W: usize = 16;
/// Lignes de la grille de mesure (16 × 9 : le format de l'image).
pub const GRID_H: usize = 9;
/// Nombre de cases.
pub const CELLS: usize = GRID_W * GRID_H;
/// Variation minimale de luminance relative d'une transition (WCAG : 10 %).
pub const FLASH_DELTA: f32 = 0.1;
/// Le plus sombre des deux extrêmes doit être sous ce niveau pour compter (WCAG : 0,80).
pub const DARK_LIMIT: f32 = 0.8;
/// Échelle de la grandeur rouge de WCAG : `(R − G − B) × 320`.
pub const RED_SCALE: f32 = 320.0;
/// Variation minimale de la grandeur rouge d'une transition (WCAG : 20).
pub const RED_DELTA: f32 = 20.0;
/// Largeur du champ de 10° en cases (prudent, voir la doc du module).
pub const FIELD_W: usize = 6;
/// Hauteur du champ de 10° en cases.
pub const FIELD_H: usize = 3;
/// Cases qui doivent flasher ensemble dans un champ pour que le flash compte.
pub const AREA_CELLS: usize = 3;
/// Part de l'écran correspondante (≈ 2,1 %).
pub const AREA_FRACTION: f32 = AREA_CELLS as f32 / CELLS as f32;
/// Fenêtre glissante du compte (s).
pub const WINDOW_S: f64 = 1.0;
/// Instants retenus par série : au-delà, le compte sature (bien au-dessus du plafond de 7 transitions).
pub const RING: usize = 8;

/// Une image mesurée : la grille réduite par la carte graphique.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LumaFrame {
    /// Numéro de l'image (horloge des images du monde principal) dont elle est la mesure.
    pub frame: u64,
    /// Instant (s, horloge réelle) de cette image.
    pub t: f64,
    /// Luminance relative moyenne de chaque case (0..1, ligne par ligne, en haut à gauche d'abord).
    pub luma: [f32; CELLS],
    /// Moyenne de `max(R − G − B, 0)` sur les pixels rouges saturés de chaque case (0..1, non mise à l'échelle).
    pub red: [f32; CELLS],
}

impl LumaFrame {
    /// Une image uniforme (tests, simulation).
    #[must_use]
    pub const fn uniform(frame: u64, t: f64, luma: f32, red: f32) -> Self {
        Self {
            frame,
            t,
            luma: [luma; CELLS],
            red: [red; CELLS],
        }
    }
}

/// Zigzag à seuil : suit les extrêmes locaux d'une série et signale chaque transition d'au moins `threshold`.
#[derive(Clone, Copy, Debug)]
pub struct Zigzag {
    /// 0 : sens inconnu ; 1 : montée ; −1 : descente.
    dir: i8,
    /// Extrême confirmé d'où part la jambe en cours.
    pivot: f32,
    /// Extrême courant de la jambe en cours (ou minimum, sens inconnu).
    extreme: f32,
    /// Maximum vu, sens inconnu.
    high: f32,
    /// La jambe en cours a été comptée.
    counted: bool,
    started: bool,
}

impl Default for Zigzag {
    fn default() -> Self {
        Self::new()
    }
}

impl Zigzag {
    /// Zigzag vide.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            dir: 0,
            pivot: 0.0,
            extreme: 0.0,
            high: 0.0,
            counted: false,
            started: false,
        }
    }

    /// Ajoute un échantillon ; rend l'amplitude de la transition comptée à cet échantillon, s'il y en a une.
    /// `dark` : le plus sombre des deux extrêmes doit être sous ce niveau (`None` : pas de condition, rouge).
    /// Un échantillon non fini est ignoré.
    pub fn push(&mut self, y: f32, threshold: f32, dark: Option<f32>) -> Option<f32> {
        if !y.is_finite() {
            return None;
        }
        let dark_ok = |low: f32| dark.is_none_or(|d| low < d);
        if !self.started {
            self.started = true;
            self.extreme = y;
            self.high = y;
            return None;
        }
        match self.dir {
            0 => {
                // `extreme` tient le minimum, `high` le maximum depuis le début.
                if y - self.extreme >= threshold {
                    return self.leg(1, self.extreme, y, dark_ok(self.extreme));
                }
                if self.high - y >= threshold {
                    return self.leg(-1, self.high, y, dark_ok(y));
                }
                self.extreme = self.extreme.min(y);
                self.high = self.high.max(y);
                None
            }
            1 => {
                if y >= self.extreme {
                    self.extreme = y;
                    None
                } else if self.extreme - y >= threshold {
                    self.leg(-1, self.extreme, y, dark_ok(y))
                } else {
                    None
                }
            }
            _ => {
                if y <= self.extreme {
                    self.extreme = y;
                    // Une descente entre deux clairs devient comptable si elle passe sous le seuil sombre.
                    if !self.counted && dark_ok(y) {
                        self.counted = true;
                        return Some(self.pivot - y);
                    }
                    None
                } else if y - self.extreme >= threshold {
                    self.leg(1, self.extreme, y, dark_ok(self.extreme))
                } else {
                    None
                }
            }
        }
    }

    fn leg(&mut self, dir: i8, pivot: f32, y: f32, counted: bool) -> Option<f32> {
        self.dir = dir;
        self.pivot = pivot;
        self.extreme = y;
        self.counted = counted;
        counted.then_some((y - pivot).abs())
    }
}

/// Les instants des dernières transitions d'une série (anneau).
#[derive(Clone, Copy, Debug)]
struct Times {
    at: [f64; RING],
    cursor: usize,
}

impl Times {
    const fn new() -> Self {
        Self {
            at: [f64::NEG_INFINITY; RING],
            cursor: 0,
        }
    }

    fn push(&mut self, t: f64) {
        self.at[self.cursor] = t;
        self.cursor = (self.cursor + 1) % RING;
    }

    /// Transitions dans `(now − WINDOW_S, now]` (sature à `RING`).
    fn count(&self, now: f64) -> u8 {
        self.at.iter().filter(|&&t| now - t < WINDOW_S).count() as u8
    }
}

#[derive(Clone, Copy, Debug)]
struct Cell {
    luma: Zigzag,
    red: Zigzag,
    luma_at: Times,
    red_at: Times,
}

impl Cell {
    const fn new() -> Self {
        Self {
            luma: Zigzag::new(),
            red: Zigzag::new(),
            luma_at: Times::new(),
            red_at: Times::new(),
        }
    }
}

/// Ce que la mesure d'une image dit de l'écran, sur la seconde glissante qui finit à cette image.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeterReading {
    /// Image mesurée.
    pub frame: u64,
    /// Son instant (s).
    pub t: f64,
    /// Transitions de luminance de l'écran (règle de surface), sur la seconde.
    pub luma_transitions: u8,
    /// Transitions de rouge saturé de l'écran, sur la seconde.
    pub red_transitions: u8,
    /// Le plus grand des deux : ce que le plafond regarde.
    pub transitions: u8,
    /// Flashs de l'écran sur la seconde : `⌊transitions / 2⌋`.
    pub flashes: u8,
    /// Part de l'écran (0..1) dont les cases ont connu au moins un flash (deux transitions) dans la seconde.
    pub share: f32,
    /// Plus grande variation de luminance comptée à cette image, toutes cases confondues (0..1).
    pub peak_delta: f32,
    /// Les cases qui ont connu au moins un flash (deux transitions) dans la seconde (`share` en est la part).
    pub cells: CellMask,
}

/// Le détecteur : 144 cases suivies chacune en luminance et en rouge saturé. Taille fixe.
#[derive(Clone, Debug)]
pub struct FlashMeter {
    /// Exactement `CELLS` cases.
    cells: Box<[Cell]>,
    last: Option<(u64, f64)>,
    reading: MeterReading,
}

impl Default for FlashMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl FlashMeter {
    /// Détecteur vide (la seule allocation du détecteur).
    #[must_use]
    pub fn new() -> Self {
        Self {
            cells: vec![Cell::new(); CELLS].into_boxed_slice(),
            last: None,
            reading: MeterReading {
                frame: 0,
                t: f64::NEG_INFINITY,
                luma_transitions: 0,
                red_transitions: 0,
                transitions: 0,
                flashes: 0,
                share: 0.0,
                peak_delta: 0.0,
                cells: CellMask::EMPTY,
            },
        }
    }

    /// Dernière lecture.
    #[must_use]
    pub const fn reading(&self) -> &MeterReading {
        &self.reading
    }

    /// Image de la dernière mesure prise en compte.
    #[must_use]
    pub fn last_frame(&self) -> Option<u64> {
        self.last.map(|(f, _)| f)
    }

    /// Prend en compte une image mesurée. Une image plus ancienne que la précédente (ou d'horloge non finie) est
    /// ignorée : les lectures arrivent dans l'ordre des images, une exception ne doit pas fausser les séries.
    pub fn observe(&mut self, frame: &LumaFrame) -> Option<&MeterReading> {
        if !frame.t.is_finite() || self.last.is_some_and(|(f, t)| frame.frame <= f || frame.t < t) {
            return None;
        }
        self.last = Some((frame.frame, frame.t));
        let now = frame.t;
        let mut luma_counts = [0_u8; CELLS];
        let mut red_counts = [0_u8; CELLS];
        let mut peak = 0.0_f32;
        let mut flashing = CellMask::EMPTY;
        for (k, cell) in self.cells.iter_mut().enumerate().take(CELLS) {
            if let Some(delta) = cell.luma.push(frame.luma[k], FLASH_DELTA, Some(DARK_LIMIT)) {
                cell.luma_at.push(now);
                peak = peak.max(delta);
            }
            if cell.red.push(frame.red[k] * RED_SCALE, RED_DELTA, None).is_some() {
                cell.red_at.push(now);
            }
            luma_counts[k] = cell.luma_at.count(now);
            red_counts[k] = cell.red_at.count(now);
            if luma_counts[k].max(red_counts[k]) >= 2 {
                flashing.insert(k);
            }
        }
        let luma_transitions = area_count(&luma_counts);
        let red_transitions = area_count(&red_counts);
        let transitions = luma_transitions.max(red_transitions);
        self.reading = MeterReading {
            frame: frame.frame,
            t: now,
            luma_transitions,
            red_transitions,
            transitions,
            flashes: transitions / 2,
            share: flashing.share(),
            peak_delta: peak,
            cells: flashing,
        };
        Some(&self.reading)
    }
}

/// Le compte de l'écran : sur toutes les positions du champ de 10°, le plus grand `n` tel qu'au moins
/// [`AREA_CELLS`] cases du champ aient chacune connu `n` transitions ou plus.
#[must_use]
pub fn area_count(counts: &[u8; CELLS]) -> u8 {
    let mut best = 0;
    for y0 in 0..=GRID_H - FIELD_H {
        for x0 in 0..=GRID_W - FIELD_W {
            // Les AREA_CELLS plus grands comptes du champ, en ordre décroissant.
            let mut top = [0_u8; AREA_CELLS];
            for y in y0..y0 + FIELD_H {
                for &c in &counts[y * GRID_W + x0..y * GRID_W + x0 + FIELD_W] {
                    if c > top[AREA_CELLS - 1] {
                        let mut i = AREA_CELLS - 1;
                        while i > 0 && top[i - 1] < c {
                            top[i] = top[i - 1];
                            i -= 1;
                        }
                        top[i] = c;
                    }
                }
            }
            best = best.max(top[AREA_CELLS - 1]);
        }
    }
    best
}

#[cfg(test)]
#[path = "meter_tests.rs"]
mod tests;

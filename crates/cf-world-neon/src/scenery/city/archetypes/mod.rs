//! Les 30 archétypes de la ville procédurale (P1 §2) : dix par quartier, composés du pavé unité (arbitrage de
//! `CHANTIERS.md` : un seul lot de dessin, aucune primitive nouvelle).
//!
//! Un archétype est une fonction pure de son [`Frame`] (rayon de l'emprise, hauteur, proportions, paramètre de forme) :
//! il rend des [`Piece`]s (pavés) dans le repère du bâtiment (origine au site, y = 0 au niveau de la route) et déclare
//! ses [`Socket`]s (types de P2 §3.3), que l'habillage (C6) occupe. Tout tient dans des tableaux de taille fixe.
//!
//! Les formes courbes (cylindre, sphère, tore, hyperboloïde) sont approchées par des pavés tournés les uns par rapport
//! aux autres (trois carrés à 0°, 30° et 60° donnent un dodécagone). Toutes les pièces tiennent dans le disque de rayon
//! [`FIT`]·`r` : la marge restante couvre les déformations au vertex (`facade_deform.wesl`).

mod foundry;
mod hive;
mod monolith;

use super::super::layout::{BASE_DEPTH_M, Tier};
use cf_show::district::DistrictKind;

/// Archétypes par quartier.
pub const PER_DISTRICT: usize = 10;
/// Pièces au plus par archétype.
pub const MAX_PIECES: usize = 24;
/// Sockets déclarés au plus par archétype.
pub const MAX_SOCKETS: usize = 24;
/// Part du rayon de l'emprise que les pièces occupent au plus (le reste : déformations, `Aabb` élargi).
pub const FIT: f32 = 0.9;

/// Un archétype : son rang dans le catalogue `0..30` (A01..A10, B01..B10, C01..C10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Arch(pub u8);

impl Arch {
    /// L'archétype `local` (0..10) du quartier procédural `kind`.
    #[must_use]
    pub fn of(kind: DistrictKind, local: usize) -> Self {
        let base = match kind {
            DistrictKind::Hive => 10,
            DistrictKind::Foundry => 20,
            _ => 0,
        };
        Self((base + local % PER_DISTRICT) as u8)
    }

    /// Le nom du catalogue (`A01`…`C10`).
    #[must_use]
    pub fn code(self) -> &'static str {
        const CODES: [&str; 30] = [
            "A01", "A02", "A03", "A04", "A05", "A06", "A07", "A08", "A09", "A10", "B01", "B02", "B03", "B04", "B05",
            "B06", "B07", "B08", "B09", "B10", "C01", "C02", "C03", "C04", "C05", "C06", "C07", "C08", "C09", "C10",
        ];
        CODES[usize::from(self.0) % 30]
    }

    /// La bande audio dominante de l'archétype (P1 §2, colonne « Impact audio »).
    #[must_use]
    pub fn band(self) -> Band {
        use Band::{Bass, High, Mid};
        const BANDS: [Band; 30] = [
            Bass, Bass, Bass, Mid, Bass, Mid, Mid, Mid, Bass, Bass, // A
            Mid, High, High, High, Mid, High, Mid, Mid, Bass, High, // B
            Bass, High, Mid, Bass, Bass, Mid, Bass, Mid, High, Mid, // C
        ];
        BANDS[usize::from(self.0) % 30]
    }

    /// La déformation au vertex de l'archétype (P1 §2, maths de structure 1 à 3).
    #[must_use]
    pub fn deform(self) -> Deform {
        match self.code() {
            "A06" | "A10" | "C01" => Deform::Noise,
            "A02" | "B01" | "B02" | "C03" => Deform::KickWave,
            "A01" | "A08" | "A09" => Deform::Twist,
            _ => Deform::None,
        }
    }

    /// Façade égaliseur (P1 §2, maths de structure 4) : A07, B02, B10.
    #[must_use]
    pub fn meter(self) -> bool {
        matches!(self.code(), "A07" | "B02" | "B10")
    }

    /// Le paramètre de forme `N = N0 + floor((ΔN + 1)·h)` (P2 §3.3) : terrasses, lames, empilements…
    #[must_use]
    pub fn shape_count(self, h: f64) -> u8 {
        let (n0, dn) = match self.code() {
            "A02" => (5, 2),
            "A04" | "A09" | "A10" => (4, 2),
            "B01" => (5, 4),
            "B04" | "B08" => (8, 4),
            "B07" | "B10" => (6, 6),
            "C03" => (6, 3),
            "C05" => (5, 3),
            "C06" => (3, 2),
            _ => (1, 0),
        };
        n0 + ((f64::from(dn) + 1.0) * h).floor().min(f64::from(dn)) as u8
    }
}

/// Bande audio dominante.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Band {
    /// Basses (20–150 Hz) : la masse.
    Bass,
    /// Médiums (500–4000 Hz) : la surface.
    Mid,
    /// Aigus et transitoires : le grain.
    High,
}

/// Déformation au vertex d'une pièce (2 bits du tag, `facade_deform.wesl`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Deform {
    /// Aucune.
    #[default]
    None = 0,
    /// Bruit 3D sur la normale, base ancrée (maths de structure 1).
    Noise = 1,
    /// Onde de kick qui monte étage par étage (maths de structure 2).
    KickWave = 2,
    /// Torsion autour de l'axe de la pièce (maths de structure 3).
    Twist = 3,
}

/// Type de socket (P2 §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SocketKind {
    /// Face : centre, normale, `(l, h)` ; holo, enseigne, graffiti, conduite.
    #[default]
    Face,
    /// Arête : segment `[A, B]` ; liseré néon, ancre de câble.
    Edge,
    /// Toit : disque `(c, R)` ; antenne, parabole, cuve, évent.
    Roof,
    /// Coin : point et bissectrice ; enseigne drapeau, ancre de câble.
    Corner,
    /// Sous-face : rectangle, normale vers le bas ; néon linéaire, évent de vapeur.
    Under,
}

/// Un socket, dans le repère du bâtiment (m).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Socket {
    /// Type.
    pub kind: SocketKind,
    /// Centre (face, toit, sous-face), point (coin) ou extrémité A (arête).
    pub pos: [f32; 3],
    /// Normale sortante (face, sous-face), bissectrice (coin), verticale (toit, arête).
    pub normal: [f32; 3],
    /// Arête : le vecteur `B − A`. Ailleurs : nul.
    pub span: [f32; 3],
    /// Face et sous-face : `(l, h)` ; toit : `(R, 0)` ; coin : `(taille, 0)` ; arête : `(longueur, 0)`.
    pub extent: [f32; 2],
}

/// Une pièce : un pavé dans le repère du bâtiment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Piece {
    /// Centre de la base (x, y, z), en m.
    pub base: [f32; 3],
    /// Largeur, hauteur, profondeur, en m.
    pub size: [f32; 3],
    /// Lacet propre de la pièce autour de son axe vertical, en rad.
    pub yaw: f32,
    /// Type de pièce pour le shader (corps, antenne…).
    pub tier: Tier,
    /// Seconde couleur de la palette du bâtiment (sinon la première).
    pub accent: bool,
    /// Déformation au vertex.
    pub deform: Deform,
}

impl Piece {
    /// Les quatre coins de l'emprise (x, z), lacet compris.
    #[must_use]
    pub fn corners(&self) -> [[f32; 2]; 4] {
        let (s, c) = self.yaw.sin_cos();
        let (hw, hd) = (self.size[0] / 2.0, self.size[2] / 2.0);
        [(-hw, -hd), (hw, -hd), (hw, hd), (-hw, hd)]
            .map(|(x, z)| [self.base[0] + x * c + z * s, self.base[2] - x * s + z * c])
    }

    /// Altitude du sommet.
    #[must_use]
    pub fn top(&self) -> f32 {
        self.base[1] + self.size[1]
    }
}

/// Ce qu'un archétype reçoit : tout ce qui le met à l'échelle et le varie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Rayon de l'emprise (cercle inscrit de la parcelle, rentré de la demi-rue), en m.
    pub r: f32,
    /// Hauteur du bâtiment au-dessus de la route, en m.
    pub h: f32,
    /// Proportions `(sx, sy, sz)` autour de 1 (P2 §3.3).
    pub prop: [f32; 3],
    /// Paramètre de forme (terrasses, lames…), voir [`Arch::shape_count`].
    pub n: u8,
    /// Tirages libres de l'archétype (yaw des conteneurs, tailles des greffons…), chacun dans [0, 1).
    pub draws: [f32; 8],
}

/// La forme d'un archétype : ses pièces et ses sockets. Taille fixe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pieces: [Piece; MAX_PIECES],
    piece_count: usize,
    sockets: [Socket; MAX_SOCKETS],
    socket_count: usize,
    deform: Deform,
}

impl Shape {
    fn new(deform: Deform) -> Self {
        Self {
            pieces: [Piece::default(); MAX_PIECES],
            piece_count: 0,
            sockets: [Socket::default(); MAX_SOCKETS],
            socket_count: 0,
            deform,
        }
    }

    /// Les pièces.
    #[must_use]
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces[..self.piece_count]
    }

    /// Les sockets déclarés.
    #[must_use]
    pub fn sockets(&self) -> &[Socket] {
        &self.sockets[..self.socket_count]
    }

    /// Un pavé posé à `(x, y, z)` (centre de sa base), de taille `(w, h, d)`, avec la déformation de l'archétype.
    fn block(&mut self, at: [f32; 3], size: [f32; 3], yaw: f32) -> &mut Self {
        let deform = self.deform;
        self.push(Piece {
            base: at,
            size,
            yaw,
            tier: Tier::Body,
            accent: false,
            deform,
        })
    }

    /// Un pavé qui plonge sous la route jusqu'à [`BASE_DEPTH_M`] et monte à `top`.
    fn ground(&mut self, x: f32, z: f32, w: f32, top: f32, d: f32, yaw: f32) -> &mut Self {
        self.block([x, -BASE_DEPTH_M, z], [w, top + BASE_DEPTH_M, d], yaw)
    }

    /// Un trait fin (mât, antenne, pied de treillis) : type antenne, sans déformation.
    fn mast(&mut self, x: f32, y: f32, z: f32, width: f32, height: f32) -> &mut Self {
        self.push(Piece {
            base: [x, y, z],
            size: [width, height, width],
            yaw: 0.0,
            tier: Tier::Antenna,
            accent: true,
            deform: Deform::None,
        })
    }

    /// La dernière pièce prend la seconde couleur de la palette.
    fn accent(&mut self) -> &mut Self {
        if let Some(p) = self.piece_count.checked_sub(1).and_then(|k| self.pieces.get_mut(k)) {
            p.accent = true;
        }
        self
    }

    fn push(&mut self, piece: Piece) -> &mut Self {
        if let Some(slot) = self.pieces.get_mut(self.piece_count) {
            *slot = piece;
            self.piece_count += 1;
        }
        self
    }

    fn socket(&mut self, socket: Socket) {
        if let Some(slot) = self.sockets.get_mut(self.socket_count) {
            *slot = socket;
            self.socket_count += 1;
        }
    }

    /// Socket de face : centre, normale horizontale `(nx, nz)`, taille `(l, h)`.
    fn face(&mut self, pos: [f32; 3], n: [f32; 2], l: f32, h: f32) {
        self.socket(Socket {
            kind: SocketKind::Face,
            pos,
            normal: [n[0], 0.0, n[1]],
            span: [0.0; 3],
            extent: [l, h],
        });
    }

    /// Socket d'arête de `a` à `b`.
    fn edge(&mut self, a: [f32; 3], b: [f32; 3]) {
        let span = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len = (span[0] * span[0] + span[1] * span[1] + span[2] * span[2]).sqrt();
        self.socket(Socket {
            kind: SocketKind::Edge,
            pos: a,
            normal: [0.0, 1.0, 0.0],
            span,
            extent: [len, 0.0],
        });
    }

    /// Socket de toit : disque de centre `c` et de rayon `r`.
    fn roof(&mut self, c: [f32; 3], r: f32) {
        self.socket(Socket {
            kind: SocketKind::Roof,
            pos: c,
            normal: [0.0, 1.0, 0.0],
            span: [0.0; 3],
            extent: [r, 0.0],
        });
    }

    /// Socket de coin : point et bissectrice horizontale.
    fn corner(&mut self, p: [f32; 3], n: [f32; 2], size: f32) {
        self.socket(Socket {
            kind: SocketKind::Corner,
            pos: p,
            normal: [n[0], 0.0, n[1]],
            span: [0.0; 3],
            extent: [size, 0.0],
        });
    }

    /// Socket de sous-face : rectangle `(l, p)` centré en `c`.
    fn under(&mut self, c: [f32; 3], l: f32, p: f32) {
        self.socket(Socket {
            kind: SocketKind::Under,
            pos: c,
            normal: [0.0, -1.0, 0.0],
            span: [0.0; 3],
            extent: [l, p],
        });
    }

    /// Les quatre faces verticales d'un pavé droit (non tourné) centré en `(x, z)`, de taille `(w, d)`, de `y0` à `y1`.
    fn box_faces(&mut self, x: f32, z: f32, w: f32, d: f32, y0: f32, y1: f32) {
        let ym = f32::midpoint(y0, y1);
        let hh = y1 - y0;
        self.face([x + w / 2.0, ym, z], [1.0, 0.0], d, hh);
        self.face([x - w / 2.0, ym, z], [-1.0, 0.0], d, hh);
        self.face([x, ym, z + d / 2.0], [0.0, 1.0], w, hh);
        self.face([x, ym, z - d / 2.0], [0.0, -1.0], w, hh);
    }
}

/// Compose l'archétype `arch` dans `frame`.
#[must_use]
pub fn compose(arch: Arch, frame: &Frame) -> Shape {
    let mut shape = Shape::new(arch.deform());
    let local = usize::from(arch.0) % PER_DISTRICT;
    match arch.0 / 10 {
        0 => monolith::compose(local, frame, &mut shape),
        1 => hive::compose(local, frame, &mut shape),
        _ => foundry::compose(local, frame, &mut shape),
    }
    shape
}

/// Un angle de `k` douzièmes de tour : les pavés d'une forme ronde.
fn turn(k: f32) -> f32 {
    k * std::f32::consts::TAU / 12.0
}

/// Point du cercle de rayon `rho` à l'angle `a`.
fn polar(rho: f32, a: f32) -> (f32, f32) {
    (rho * a.cos(), rho * a.sin())
}

#[cfg(test)]
mod tests;

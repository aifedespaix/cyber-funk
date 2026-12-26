//! Sockets : les points d'accroche d'un bâtiment (P2 §3.3), déclarés ici (C5) et habillés par C6.
//!
//! Dérivés de la géométrie des pavés d'un lot, pas écrits à la main archétype par archétype : toute face assez grande est
//! un socket `Face`, le dessus d'un pavé non recouvert un `Roof`, le dessous d'un porte-à-faux un `Under`, chaque arête
//! verticale un `Edge`, chaque coin de sommet un `Corner`. Les alvéoles, hublots et ventilateurs en nombre (A07, B02, B07)
//! ne sont pas des sockets : ils sont lus dans la façade par le shader.

use super::archetypes::{MAX_BOXES, compose};
use super::lot::Lot;

/// Sockets au plus par lot : visages et toits d'abord, arêtes et coins avec ce qui reste.
pub const MAX_SOCKETS: usize = 64;
/// Une face plus étroite ou plus basse que cela n'accueille rien, en m.
const MIN_FACE_M: f32 = 2.0;

/// Type d'un socket (P2 §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SocketKind {
    /// Centre, normale, `(l, h)` : holo, enseigne, graffiti, conduite.
    Face,
    /// Segment `[A, B]` : liseré néon, ancre de câble.
    Edge,
    /// Disque `(c, R)` : antenne, parabole, cuve, évent.
    Roof,
    /// Point et bissectrice : enseigne drapeau, ancre de câble.
    Corner,
    /// Rectangle tourné vers le bas : néon linéaire, évent de vapeur.
    Under,
}

/// Taille d'un socket : la plus petite de ses deux dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SocketSize {
    /// Moins de 6 m.
    S,
    /// De 6 à 15 m.
    M,
    /// De 15 à 40 m.
    L,
    /// 40 m et plus.
    Xl,
}

impl SocketSize {
    /// La classe d'une dimension en m.
    #[must_use]
    pub fn of(extent_m: f32) -> Self {
        if extent_m < 6.0 {
            Self::S
        } else if extent_m < 15.0 {
            Self::M
        } else if extent_m < 40.0 {
            Self::L
        } else {
            Self::Xl
        }
    }
}

/// Un socket, en repère du lot : axes du monde (le lacet du lot est déjà appliqué), origine au centre de l'emprise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Socket {
    /// Type.
    pub kind: SocketKind,
    /// Taille.
    pub size: SocketSize,
    /// Rang dans le lot : `graine_socket(type, k)`.
    pub k: u8,
    /// Centre (ou départ `A` d'une arête), `[x, y, z]` en m, `z` croissant vers l'arrière (axe du monde).
    pub at: [f32; 3],
    /// Fin `B` d'une arête ; égale à `at` sinon.
    pub end: [f32; 3],
    /// Normale sortante (unitaire ; vers le bas pour `Under`, vers le haut pour `Roof`).
    pub normal: [f32; 3],
    /// `(l, h)` d'une face ou d'un dessous, `(R, 0)` d'un toit, `(longueur, 0)` d'une arête.
    pub extent: [f32; 2],
}

/// Les sockets d'un lot.
#[derive(Debug, Clone, Copy)]
pub struct Sockets {
    items: [Socket; MAX_SOCKETS],
    len: usize,
}

impl Sockets {
    /// Les sockets, dans l'ordre de déclaration.
    #[must_use]
    pub fn as_slice(&self) -> &[Socket] {
        &self.items[..self.len]
    }

    fn push(&mut self, kind: SocketKind, at: [f32; 3], end: [f32; 3], normal: [f32; 3], extent: [f32; 2]) {
        if let Some(slot) = self.items.get_mut(self.len) {
            *slot = Socket {
                kind,
                size: SocketSize::of(if extent[1] > 0.0 { extent[0].min(extent[1]) } else { extent[0] }),
                k: self.len as u8,
                at,
                end,
                normal,
                extent,
            };
            self.len += 1;
        }
    }
}

/// Un pavé du lot, en mètres et en axes du monde.
#[derive(Clone, Copy, Default)]
struct Placed {
    c: [f32; 2],
    half: [f32; 2],
    y: [f32; 2],
    yaw: f32,
}

/// Les sockets du lot, calculés depuis ses pavés.
#[must_use]
pub fn sockets_of(lot: &Lot) -> Sockets {
    let boxes = compose(lot);
    let u = (lot.radius / std::f64::consts::SQRT_2) as f32;
    let (ux, uz) = (u * lot.scale[0], u * lot.scale[1]);
    let (sin, cos) = lot.yaw.sin_cos();
    let h = lot.height as f32;
    let mut placed = [Placed::default(); MAX_BOXES];
    for (slot, b) in placed.iter_mut().zip(boxes.as_slice()) {
        let (ox, oz) = (b.c[0] * ux, b.c[1] * uz);
        *slot = Placed {
            c: [ox * cos + oz * sin, -ox * sin + oz * cos],
            half: [b.half[0] * ux, b.half[1] * uz],
            y: [b.y[0] * h, b.y[1] * h],
            yaw: lot.yaw + b.yaw,
        };
    }
    let placed = &placed[..boxes.as_slice().len()];
    let mut out = Sockets {
        items: [Socket {
            kind: SocketKind::Face,
            size: SocketSize::S,
            k: 0,
            at: [0.0; 3],
            end: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            extent: [0.0; 2],
        }; MAX_SOCKETS],
        len: 0,
    };
    faces_and_roofs(placed, &mut out);
    under_and_edges(placed, &mut out);
    out
}

/// Visages, puis toits.
fn faces_and_roofs(placed: &[Placed], out: &mut Sockets) {
    for b in placed {
        let (sin, cos) = b.yaw.sin_cos();
        let (y0, y1) = (b.y[0].max(0.0), b.y[1]);
        let tall = y1 - y0;
        // Les quatre faces : normales ±x et ±z du pavé, tournées par son lacet.
        for (axis, sign) in [(0_usize, 1.0_f32), (0, -1.0), (1, 1.0), (1, -1.0)] {
            let (nx, nz) = if axis == 0 { (cos * sign, -sin * sign) } else { (sin * sign, cos * sign) };
            let wide = 2.0 * b.half[1 - axis];
            if wide < MIN_FACE_M || tall < MIN_FACE_M {
                continue;
            }
            let reach = b.half[axis];
            out.push(
                SocketKind::Face,
                [b.c[0] + nx * reach, y0 + tall / 2.0, b.c[1] + nz * reach],
                [b.c[0] + nx * reach, y0 + tall / 2.0, b.c[1] + nz * reach],
                [nx, 0.0, nz],
                [wide, tall],
            );
        }
    }
    for (k, b) in placed.iter().enumerate() {
        let r = b.half[0].min(b.half[1]);
        // Recouvert si le centre est sous un pavé plus haut.
        let covered = placed.iter().enumerate().any(|(m, o)| {
            m != k
                && o.y[1] > b.y[1] + 0.01
                && (o.c[0] - b.c[0]).abs() < o.half[0].max(o.half[1])
                && (o.c[1] - b.c[1]).abs() < o.half[0].max(o.half[1])
        });
        if !covered && r >= 1.5 {
            let at = [b.c[0], b.y[1], b.c[1]];
            out.push(SocketKind::Roof, at, at, [0.0, 1.0, 0.0], [r, 0.0]);
        }
    }
}

/// Dessous des porte-à-faux, arêtes verticales, coins de sommet : avec la place qui reste.
fn under_and_edges(placed: &[Placed], out: &mut Sockets) {
    for b in placed.iter().filter(|b| b.y[0] > 1.0) {
        let at = [b.c[0], b.y[0], b.c[1]];
        out.push(SocketKind::Under, at, at, [0.0, -1.0, 0.0], [2.0 * b.half[0], 2.0 * b.half[1]]);
    }
    for b in placed {
        let (sin, cos) = b.yaw.sin_cos();
        let (y0, y1) = (b.y[0].max(0.0), b.y[1]);
        for (sx, sz) in [(1.0_f32, 1.0_f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let (lx, lz) = (sx * b.half[0], sz * b.half[1]);
            let (x, z) = (b.c[0] + lx * cos + lz * sin, b.c[1] - lx * sin + lz * cos);
            if y1 - y0 >= MIN_FACE_M {
                out.push(SocketKind::Edge, [x, y0, z], [x, y1, z], [0.0, 1.0, 0.0], [y1 - y0, 0.0]);
            }
            let bis = (x - b.c[0]).hypot(z - b.c[1]).max(1e-3);
            out.push(
                SocketKind::Corner,
                [x, y1, z],
                [x, y1, z],
                [(x - b.c[0]) / bis, 0.0, (z - b.c[1]) / bis],
                [b.half[0].min(b.half[1]) * 2.0, 0.0],
            );
        }
    }
}

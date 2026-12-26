//! Les trois quartiers annexes de P1 §2 et les constantes de leur distribution (P2 §3.2).
//!
//! Les valeurs de P2 sont des valeurs de départ, regroupées ici pour être réglées à l'œil (règle commune n° 6).

/// Un quartier annexe : A Monolithes, B Ruche, C Fonderie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Annex {
    /// A : mégastructures brutalistes, 200 à 600 m. Réponse lente et massive.
    Monoliths,
    /// B : slums techwear, 10 à 60 m. Réponse nerveuse et fragmentée.
    Hive,
    /// C : cœur industriel, tuyaux, cuves, torchères. Réponse pulsée et mécanique.
    Foundry,
}

impl Annex {
    /// Les trois quartiers, dans l'ordre des archétypes (A01..A10, B01..B10, C01..C10).
    pub const ALL: [Annex; 3] = [Self::Monoliths, Self::Hive, Self::Foundry];

    /// Le quartier annexe d'un type de quartier, `None` pour la ville historique (Neon, banlieue, résidentiel).
    #[must_use]
    pub const fn of_kind(kind: cf_show::district::DistrictKind) -> Option<Self> {
        use cf_show::district::DistrictKind;
        match kind {
            DistrictKind::Monoliths => Some(Self::Monoliths),
            DistrictKind::Hive => Some(Self::Hive),
            DistrictKind::Foundry => Some(Self::Foundry),
            _ => None,
        }
    }

    /// Rang du quartier : 0 (A), 1 (B), 2 (C).
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::Monoliths => 0,
            Self::Hive => 1,
            Self::Foundry => 2,
        }
    }

    /// Lettre du quartier, pour les noms d'archétype.
    #[must_use]
    pub const fn letter(self) -> char {
        match self {
            Self::Monoliths => 'A',
            Self::Hive => 'B',
            Self::Foundry => 'C',
        }
    }

    /// Les réglages de distribution du quartier.
    #[must_use]
    pub const fn params(self) -> &'static Params {
        match self {
            Self::Monoliths => &MONOLITHS,
            Self::Hive => &HIVE,
            Self::Foundry => &FOUNDRY,
        }
    }
}

/// Réglages de distribution d'un quartier annexe (table de P2 §3.2, plus ce que le code réel impose).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// Maille `c_q`, en m.
    pub cell_m: f64,
    /// Hauteur minimale `H_min`, en m.
    pub h_min: f64,
    /// Hauteur maximale `H_max`, en m.
    pub h_max: f64,
    /// Densité `ρ_q` : part des sites construits.
    pub density: f64,
    /// Largeur de rue `w_rue`, en m : l'emprise est la parcelle rentrée de la moitié.
    pub street_m: f64,
    /// Perturbation des sites dans leur maille, 0 (grille) à 1.
    pub jitter: f64,
    /// Demi-largeur de la ville de chaque côté de la route, en m. P2 donne `12·c_q` ; la brume avale tout avant, et
    /// chaque rangée ne peut porter qu'un nombre borné de pièces : on s'arrête là où le budget des paliers s'arrête.
    pub x_reach_m: f64,
    /// Largeur d'une avenue transversale, en m (P2 ne la donne pas : `w_av`).
    pub avenue_m: f64,
    /// Emprise minimale (rayon du cercle inscrit) en dessous de laquelle le site reste vide, en m.
    pub min_radius_m: f64,
    /// Écart maximal de lacet autour des quatre orientations franches, en rad (±4° partout, ±15° en B).
    pub yaw_spread: f64,
    /// Nombre moyen d'antennes par socket de toit, `λ_q`.
    pub antenna_lambda: f64,
}

/// A : Monolithes.
pub const MONOLITHS: Params = Params {
    cell_m: 240.0,
    h_min: 200.0,
    h_max: 600.0,
    density: 0.55,
    street_m: 60.0,
    jitter: 0.35,
    x_reach_m: 720.0,
    avenue_m: 90.0,
    min_radius_m: 40.0,
    yaw_spread: 0.14,
    antenna_lambda: 1.2,
};

/// B : Ruche.
pub const HIVE: Params = Params {
    cell_m: 28.0,
    h_min: 10.0,
    h_max: 60.0,
    density: 0.92,
    street_m: 4.0,
    jitter: 0.80,
    x_reach_m: 196.0,
    avenue_m: 12.0,
    min_radius_m: 3.5,
    yaw_spread: 0.52,
    antenna_lambda: 2.5,
};

/// C : Fonderie.
pub const FOUNDRY: Params = Params {
    cell_m: 90.0,
    h_min: 30.0,
    h_max: 180.0,
    density: 0.70,
    street_m: 18.0,
    jitter: 0.50,
    x_reach_m: 360.0,
    avenue_m: 27.0,
    min_radius_m: 12.0,
    yaw_spread: 0.14,
    antenna_lambda: 0.8,
};

/// Couloir de la route : on ne bâtit pas à moins de `ROAD_HALF_WIDTH_M + ROAD_MARGIN_M` de l'axe (P2 : `w_route/2 + 12`).
pub const ROAD_MARGIN_M: f64 = 12.0;
/// Les avenues transversales reviennent tous les `AVENUE_EVERY_CELLS · c_q` (P2 : `L_av = 8·c_q`).
pub const AVENUE_EVERY_CELLS: f64 = 8.0;
/// Couloir des drones : demi-largeur autour de `x_d(s)`, en m.
pub const DRONE_HALF_WIDTH_M: f64 = 15.0;
/// Amplitude latérale du couloir des drones, en m, et sa période le long de la route.
pub const DRONE_SWAY_M: f64 = 80.0;
/// Période du couloir des drones, en m.
pub const DRONE_PERIOD_M: f64 = 900.0;
/// Altitude du couloir des drones, en m : les bâtiments dans le couloir plafonnent 10 m dessous.
pub const DRONE_CEILING_M: f64 = 120.0;
/// Garde sous le couloir des drones, en m.
pub const DRONE_CLEARANCE_M: f64 = 10.0;

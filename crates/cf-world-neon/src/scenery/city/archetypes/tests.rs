use proptest::prelude::*;

use super::*;
use crate::scenery::layout::BASE_DEPTH_M;

fn frame(r: f32, h: f32, n: u8, d: f32) -> Frame {
    Frame {
        r,
        h,
        prop: [1.0 + 0.15 * (d - 0.5), 1.0 + 0.25 * (d - 0.5), 1.0 - 0.15 * (d - 0.5)],
        n,
        draws: std::array::from_fn(|k| (d + k as f32 * 0.137).fract()),
    }
}

#[test]
fn trente_archetypes_trente_codes() {
    let mut codes: Vec<&str> = (0..30).map(|k| Arch(k).code()).collect();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), 30);
    for kind in [DistrictKind::Monolith, DistrictKind::Hive, DistrictKind::Foundry] {
        let letter = match kind {
            DistrictKind::Monolith => 'A',
            DistrictKind::Hive => 'B',
            _ => 'C',
        };
        for k in 0..PER_DISTRICT {
            assert!(Arch::of(kind, k).code().starts_with(letter));
        }
    }
}

#[test]
fn chaque_archetype_declare_ses_sockets_et_touche_le_sol() {
    for k in 0..30 {
        let arch = Arch(k);
        let shape = compose(arch, &frame(40.0, 120.0, arch.shape_count(0.5), 0.5));
        assert!(!shape.pieces().is_empty(), "{}", arch.code());
        assert!(!shape.sockets().is_empty(), "{} sans socket", arch.code());
        assert!(
            shape.pieces().iter().any(|p| (p.base[1] + BASE_DEPTH_M).abs() < 1e-3),
            "{} flotte : aucune pièce ne plonge sous la route",
            arch.code()
        );
    }
}

#[test]
fn les_deformations_sont_celles_de_p1() {
    let codes = |d: Deform| -> Vec<&str> { (0..30).map(Arch).filter(|a| a.deform() == d).map(Arch::code).collect() };
    assert_eq!(codes(Deform::Noise), ["A06", "A10", "C01"]);
    assert_eq!(codes(Deform::KickWave), ["A02", "B01", "B02", "C03"]);
    assert_eq!(codes(Deform::Twist), ["A01", "A08", "A09"]);
    let meters: Vec<&str> = (0..30).map(Arch).filter(|a| a.meter()).map(Arch::code).collect();
    assert_eq!(meters, ["A07", "B02", "B10"]);
}

proptest! {
    /// Toutes les pièces tiennent dans l'emprise (avec la marge des déformations), ont une taille positive et finie, et ne
    /// montent pas au-delà de la hauteur (proportions et mâts compris).
    #[test]
    fn les_pieces_tiennent_dans_l_emprise(
        k in 0u8..30,
        r in 4.0f32..140.0,
        h in 8.0f32..620.0,
        shape_draw in 0.0f64..1.0,
        d in 0.0f32..1.0,
    ) {
        // Les quartiers ne produisent pas d'emprise beaucoup plus large que haute (Ruche : R ≤ 15 m, H ≥ 8 m ; Monolithes :
        // R ≤ 160 m, H ≥ 150 m sous un couloir de drones).
        prop_assume!(r <= h + 20.0);
        let arch = Arch(k);
        let shape = compose(arch, &frame(r, h, arch.shape_count(shape_draw), d));
        prop_assert!(shape.pieces().len() <= MAX_PIECES);
        for p in shape.pieces() {
            prop_assert!(p.size.iter().all(|s| s.is_finite() && *s > 0.0), "{} {:?}", arch.code(), p);
            for [x, z] in p.corners() {
                prop_assert!(x.hypot(z) <= r * 0.97, "{} déborde : {} > {}", arch.code(), x.hypot(z), r);
            }
            prop_assert!(p.top() <= h * 1.4 + 2.0, "{} trop haut : {} pour {}", arch.code(), p.top(), h);
        }
        for s in shape.sockets() {
            prop_assert!(s.pos.iter().chain(&s.extent).all(|v| v.is_finite()));
            prop_assert!(s.pos[0].hypot(s.pos[2]) <= r * 1.05, "{} socket hors emprise", arch.code());
        }
    }
}

//! Port from TestStripeIndex.cpp: the StripeIndex tests (its PolyTree tests are in
//! tests/test_cpp_stripe_index.rs, as they need only the public API)

use super::{exceeds_ref_budget, StripeIndex};
use crate::core::{
    cross_product_sign, point_in_polygon, Path64, Point64, PointInPolygonResult as Pip,
};
use crate::engine::OutPt;

fn pt(x: i64, y: i64) -> Point64 {
    Point64::new(x, y)
}

fn path(coords: &[(i64, i64)]) -> Path64 {
    coords.iter().map(|&(x, y)| pt(x, y)).collect()
}

fn from_path(p: &Path64) -> StripeIndex {
    let mut index = StripeIndex::default();
    index.build_from_path(p);
    index
}

fn square() -> Path64 {
    path(&[(0, 0), (100, 0), (100, 100), (0, 100)])
}

/// Many-edged ring so the index spans several stripes
fn circle(r: i64, n: usize) -> Path64 {
    (0..n)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
            pt(
                (r as f64 * a.cos()).round() as i64,
                (r as f64 * a.sin()).round() as i64,
            )
        })
        .collect()
}

/// A closed OutPt ring in its own arena, headed by index 0
fn ring(p: &Path64) -> Vec<OutPt> {
    let n = p.len();
    p.iter()
        .enumerate()
        .map(|(i, &v)| {
            let mut op = OutPt::new(v, 0);
            op.set_next((i + 1) % n);
            op.set_prev((i + n - 1) % n);
            op
        })
        .collect()
}

/// Independent ground truth for "pt on boundary", so the comparisons can assert
/// exact equality off the boundary rather than skipping every IsOn
fn is_on_any_segment(poly: &Path64, p: Point64) -> bool {
    let mut a = poly[poly.len() - 1];
    for &b in poly {
        if cross_product_sign(a, b, p) == 0
            && p.x >= a.x.min(b.x)
            && p.x <= a.x.max(b.x)
            && p.y >= a.y.min(b.y)
            && p.y <= a.y.max(b.y)
        {
            return true;
        }
        a = b;
    }
    false
}

/// Deterministic LCG so the fuzz is reproducible
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, lo: i64, hi: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let span = (hi - lo + 1) as u64;
        lo + ((self.0 >> 33) % span) as i64
    }
}

fn assert_matches_brute_force(index: &StripeIndex, poly: &Path64, p: Point64) {
    let expected = if is_on_any_segment(poly, p) {
        Pip::IsOn
    } else {
        point_in_polygon(p, poly)
    };
    assert_eq!(index.point_in_polygon(p), expected, "at {:?}", (p.x, p.y));
}

#[test]
fn inside_point() {
    assert_eq!(
        from_path(&square()).point_in_polygon(pt(50, 50)),
        Pip::IsInside
    );
}

#[test]
fn outside_point() {
    let index = from_path(&square());
    for p in [pt(150, 50), pt(-10, 50), pt(50, 200), pt(50, -5)] {
        assert_eq!(index.point_in_polygon(p), Pip::IsOutside);
    }
}

#[test]
fn on_edge() {
    let index = from_path(&square());
    assert_eq!(index.point_in_polygon(pt(50, 0)), Pip::IsOn); // bottom (horizontal) edge
    assert_eq!(index.point_in_polygon(pt(100, 50)), Pip::IsOn); // right (vertical) edge
}

#[test]
fn on_vertex() {
    let index = from_path(&square());
    assert_eq!(index.point_in_polygon(pt(0, 0)), Pip::IsOn);
    assert_eq!(index.point_in_polygon(pt(100, 100)), Pip::IsOn);
}

/// Points on an edge's infinite line but off the segment must not read IsOn,
/// even when they share that edge's stripe
#[test]
fn collinear_extension_is_not_on() {
    let index = from_path(&square());
    for p in [pt(200, 0), pt(-50, 0), pt(100, 200)] {
        assert_eq!(index.point_in_polygon(p), Pip::IsOutside);
    }
}

#[test]
fn matches_brute_force_on_concave_polygon() {
    let poly = path(&[
        (0, 0),
        (100, 0),
        (100, 30),
        (30, 30),
        (30, 70),
        (100, 70),
        (100, 100),
        (0, 100),
    ]);
    let index = from_path(&poly);
    for y in (-5..=105).step_by(3) {
        for x in (-5..=105).step_by(3) {
            assert_matches_brute_force(&index, &poly, pt(x, y));
        }
    }
}

#[test]
fn degenerate_paths_are_outside() {
    let empty = from_path(&Path64::new());
    assert!(empty.is_empty());
    assert_eq!(empty.point_in_polygon(pt(0, 0)), Pip::IsOutside);

    let segment = from_path(&path(&[(0, 0), (10, 0)]));
    assert_eq!(segment.point_in_polygon(pt(5, 0)), Pip::IsOutside);
}

#[test]
fn multi_stripe_matches_brute_force() {
    let poly = circle(10000, 256);
    assert!(poly.len() > 64); // ensures sqrt(edges) yields several stripes
    let index = from_path(&poly);
    let mut rng = Lcg(0x9E3779B97F4A7C15);
    let mut checked = 0;
    for _ in 0..20000 {
        let x = rng.next(-10200, 10200);
        let y = rng.next(-10200, 10200);
        assert_matches_brute_force(&index, &poly, pt(x, y));
        checked += usize::from(!is_on_any_segment(&poly, pt(x, y)));
    }
    assert!(checked > 1000);
}

/// A zero-height ring is declined, so points on it are outside as
/// point_in_op_polygon says
#[test]
fn all_horizontal_ring_has_no_interior() {
    let index = from_path(&path(&[(0, 10), (50, 10), (100, 10)]));
    assert!(index.is_empty());
    for p in [pt(50, 10), pt(0, 10), pt(50, 0), pt(50, 20), pt(200, 10)] {
        assert_eq!(index.point_in_polygon(p), Pip::IsOutside);
    }
}

/// Points on the y_min, y_max and vertex rows stress half-open parity and clamping
#[test]
fn boundary_row_points_match_brute_force() {
    let poly = path(&[(0, 0), (100, 0), (60, 50), (100, 100), (0, 100), (40, 50)]);
    let index = from_path(&poly);
    for y in [0, 50, 100] {
        for x in -10..=110 {
            assert_matches_brute_force(&index, &poly, pt(x, y));
        }
    }
}

#[test]
fn build_from_ring_matches_build_from_path() {
    let poly = circle(5000, 97); // odd count, ensures distinct edges
    let arena = ring(&poly);
    let by_path = from_path(&poly);
    let mut by_ring = StripeIndex::default();
    by_ring.build_from_ring(0, &arena);
    assert_eq!(by_path.edge_count(), by_ring.edge_count());

    let mut rng = Lcg(0xD1B54A32D192ED03);
    for _ in 0..5000 {
        let x = rng.next(-5200, 5200);
        let y = rng.next(-5200, 5200);
        assert_eq!(
            by_ring.point_in_polygon(pt(x, y)),
            by_path.point_in_polygon(pt(x, y)),
            "at {:?}",
            (x, y)
        );
    }
}

/// A tall zigzag whose every edge spans the full Y range, so each lands in every
/// stripe: the index declines it rather than lose to brute force
#[test]
fn adversarial_comb_ring_declines_indexing() {
    let comb: Path64 = (0..200)
        .map(|i| pt(i, if i & 1 == 1 { 100000 } else { 0 }))
        .collect();
    assert!(from_path(&comb).is_empty());
}

/// Rust only: y offsets and ring heights that leave i64 must not overflow
#[test]
fn extreme_coordinates_do_not_overflow() {
    let big = i64::MAX / 2 + 10;
    let poly = path(&[(-5, -big), (5, -big), (5, big), (-5, big)]);
    let index = from_path(&poly);
    assert_eq!(index.point_in_polygon(pt(0, 0)), Pip::IsInside);
    assert_eq!(index.point_in_polygon(pt(0, i64::MAX)), Pip::IsOutside);
    assert_eq!(index.point_in_polygon(pt(0, i64::MIN)), Pip::IsOutside);
}

/// Rust only: the comb test of a ring whose stripe references leave a 32-bit
/// usize, such as 2,650,000 edges spanning 1627 stripes each (summed in 32 bits
/// they wrap to 16,582,704, under the limit of 21,200,000)
#[test]
fn comb_refs_above_u32_max_exceed_the_budget() {
    let edges = 2_650_000;
    assert!(1627 * edges as u64 > u64::from(u32::MAX));
    assert!(exceeds_ref_budget(
        std::iter::repeat(1627).take(edges),
        edges
    ));
    // the limit itself is still indexed
    let at_limit = || std::iter::repeat(8).take(edges);
    assert!(!exceeds_ref_budget(at_limit(), edges));
    assert!(exceeds_ref_budget(at_limit().chain([1]), edges));
}

/// The last edge number of an indexed ring must fit u32. Checked by count, as such
/// a ring needs over 128 GiB.
#[cfg(target_pointer_width = "64")]
#[test]
fn a_ring_with_edge_numbers_beyond_u32_is_declined() {
    let limit = u32::MAX as usize + 1;
    assert!(super::edge_ids_fit(1));
    assert!(super::edge_ids_fit(limit));
    assert!(!super::edge_ids_fit(limit + 1));
}

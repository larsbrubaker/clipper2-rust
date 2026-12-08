// Coordinates near 2^55, where converting to f64 before subtracting loses the
// low bits. Expected values are the output of C++ Clipper2 at 0812644.

use clipper2_rust::clipper::make_path64;
use clipper2_rust::core::*;
use clipper2_rust::engine::ClipType;
use clipper2_rust::engine_public::Clipper64;
use clipper2_rust::FillRule;

const B: i64 = 1 << 55;

fn pt(dx: i64, dy: i64) -> Point64 {
    Point64::new(B + dx, B + dy)
}

#[test]
fn test_large_coords_intersection_point() {
    let subject = vec![make_path64(&[
        36028797018963969,
        -18014398509481975,
        36028797018963969,
        -18014398509481964,
        36028797018963979,
        -18014398509481980,
    ])];
    let clip = vec![make_path64(&[
        36028797018963969,
        -18014398509481978,
        36028797018963973,
        -18014398509481965,
        36028797018963981,
        -18014398509481982,
    ])];
    let solution = clipper2_rust::intersect_64(&subject, &clip, FillRule::EvenOdd);
    assert_eq!(
        solution,
        vec![make_path64(&[
            36028797018963968,
            -18014398509481968,
            36028797018963968,
            -18014398509481976,
            36028797018963979,
            -18014398509481980,
        ])]
    );
}

#[test]
fn test_large_coords_open_path_intersection() {
    let open_subject = vec![vec![Point64::new(B, 0), Point64::new(B + 8, 8)]];
    let clip = vec![vec![
        Point64::new(B + 1, -1),
        Point64::new(B + 7, -1),
        Point64::new(B + 7, 50),
        Point64::new(B + 1, 50),
    ]];
    let mut clipper = Clipper64::new();
    clipper.add_open_subject(&open_subject);
    clipper.add_clip(&clip);
    let mut closed = Paths64::new();
    let mut open = Paths64::new();
    assert!(clipper.execute(
        ClipType::Intersection,
        FillRule::EvenOdd,
        &mut closed,
        Some(&mut open)
    ));
    assert_eq!(open, vec![vec![Point64::new(B, 1), Point64::new(B + 8, 7)]]);
}

#[test]
fn test_large_coords_core_helpers_subtract_before_converting() {
    let (a, b, c) = (pt(1, 3), pt(8, 5), pt(3, 11));
    assert_eq!(cross_product_three_points(a, b, c), 52.0);
    assert_eq!(dot_product_three_points(a, b, c), -23.0);
    assert_eq!(
        cross_product_two_vectors(Point64::new(3, B + 1), Point64::new(1, 3)),
        36028797018963960.0
    );
    assert_eq!(
        dot_product_two_vectors(Point64::new(B + 1, 0), Point64::new(3, 0)),
        1.080863910568919e+17
    );
    assert_eq!(distance_sqr(a, b), 53.0);
    assert_eq!(perpendic_dist_from_line_sqrd(a, b, c), 44.32786885245902);
    assert_eq!(
        perpendicular_distance_from_line_sqr(a, b, c),
        44.32786885245902
    );
    assert!(near_equal(&a, &b, 54.0));
    assert_eq!(get_closest_point_on_segment(c, a, b), pt(5, 4));
    assert_eq!(area(&vec![a, b, c]), 32.0);
    assert_eq!(area(&vec![a, b, c, pt(-5, 7)]), 64.0);
}

#[test]
fn test_area_sums_terms_in_cpp_order() {
    let path: PathD = vec![
        PointD::new(0.1, 0.2),
        PointD::new(1e9 + 0.3, 0.7),
        PointD::new(1e9 + 0.9, 3.1),
        PointD::new(0.4, 1e7 + 0.1),
        PointD::new(-3.3, 5.5),
    ];
    assert_eq!(area(&path), 5000001170999999.0);

    // the plain shoelace loop gives 0 for this triangle
    let n = 1000000000.5;
    let triangle: PathD = vec![
        PointD::new(n, n),
        PointD::new(n + 1.0, n),
        PointD::new(n, n + 1.0),
    ];
    assert_eq!(area(&triangle), 0.5);
}

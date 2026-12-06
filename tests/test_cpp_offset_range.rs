// Copyright 2025 - Clipper2 Rust port
// Ported from C++ tests: TestOffsets.cpp
//
// ClipperOffset's range checks, ClampToRange and the ellipse limits.

use clipper2_rust::core::*;
use clipper2_rust::offset::*;
use std::cell::Cell;
use std::rc::Rc;

fn path(v: &[i64]) -> Path64 {
    clipper2_rust::make_path64(v)
}

/// A callback giving `delta(j)`, as the C++ lambdas do
fn by_index(delta: impl Fn(usize) -> f64 + 'static) -> DeltaCallback64 {
    Box::new(move |_, _, j, _| delta(j))
}

fn expect_range_error(paths: &Paths64, et: EndType, cb: Option<DeltaCallback64>, delta: f64) {
    let mut co = ClipperOffset::new_default();
    co.add_paths(paths, JoinType::Miter, et);
    let mut solution = Paths64::new();
    match cb {
        Some(cb) => co.execute_with_callback(cb, &mut solution),
        None => co.execute(delta, &mut solution),
    }
    assert_eq!(co.error_code(), errors::RANGE_ERROR_I, "{paths:?} {delta}");
    assert!(solution.is_empty());
}

#[test]
fn test_offsets_delta_out_of_range() {
    let square = vec![path(&[0, 0, 1000, 0, 1000, 1000, 0, 1000])];
    let line = vec![path(&[0, 0, 1000, 0])];
    let point = vec![path(&[0, 0])];

    // every delta entry point must report the same range error
    for delta in [2f64.powi(61), -(2f64.powi(61)), f64::INFINITY, f64::NAN] {
        let always = move || by_index(move |_| delta);
        let start = by_index(move |j| if j != 0 { 10.0 } else { delta });
        let end = by_index(move |j| if j != 0 { delta } else { 10.0 });
        expect_range_error(&square, EndType::Polygon, None, delta);
        expect_range_error(&square, EndType::Polygon, Some(always()), delta);
        expect_range_error(&line, EndType::Butt, Some(start), delta);
        expect_range_error(&line, EndType::Butt, Some(end), delta);
        expect_range_error(&point, EndType::Polygon, Some(always()), delta);
    }

    // a delta in range with a large miter limit can still carry points past int64, or past
    // MAX_COORD on either side
    for (triangle, miter_limit) in miter_triangles() {
        let mut co = ClipperOffset::new(miter_limit, 0.0, false, false);
        co.add_paths(&vec![triangle], JoinType::Miter, EndType::Polygon);
        let mut solution = Paths64::new();
        co.execute(2f64.powi(60), &mut solution);
        assert_eq!(co.error_code(), errors::RANGE_ERROR_I);
        assert!(solution.is_empty());
    }
}

fn miter_triangles() -> [(Path64, f64); 3] {
    [
        (path(&[0, -1, 8, 0, 0, 1]), 9.0),
        (path(&[-12, 0, 12, 0, 0, 5]), 6.0),
        (path(&[0, -1, 2, 0, 0, 1]), 3.0),
    ]
}

// C++ also checks int32 ellipses, which the crate lacks, and the floating-point exception
// flags, which safe Rust can't read
#[test]
fn test_offsets_ellipse_steps_out_of_range() {
    let p = |x| Point64::new(x, 0);
    let two = |e: i32| 2f64.powi(e);

    // at half a unit of accuracy, a circle of radius 2^60 needs 3.4e9 steps
    assert!(ellipse_point64(p(0), two(60), 0.0, 0).is_empty());
    assert!(ellipse_point_d(PointD::new(0.0, 0.0), f64::INFINITY, 0.0, 4).is_empty());

    // an integral ellipse's points must fit the coordinate range, and a tiny one must not
    // divide by zero
    let below_63 = two(63) - two(10); // 0x1.fffffffffffffp62
    assert!(ellipse_point64(p(1023), below_63, 1.0, 4).is_empty());
    assert!(ellipse_point64(p(0), two(61), 1.0, 4).is_empty());
    assert_eq!(ellipse_point64(p(0), two(61) - 256.0, 1.0, 4).len(), 4);
    assert!(ellipse_point64(p(0), 1.0, two(61), 4).is_empty());
    assert_eq!(
        ellipse_point_d(PointD::new(0.0, 0.0), 0.0625, 0.0, 0).len(),
        1
    );
    assert_eq!(ellipse_point64(p(0), 0.0625, 0.0, 0), vec![p(0)]);

    // a radius_y of zero or less gives a circle
    for radius_y in [0.0, -1.0, f64::NEG_INFINITY] {
        assert_eq!(
            ellipse_point64(p(0), 2.0, radius_y, 4),
            path(&[2, 0, 0, 2, -2, 0, 0, -2]),
            "{radius_y}"
        );
        let circle = ellipse_point_d(PointD::new(0.0, 0.0), 2.0, radius_y, 4);
        assert_eq!(circle.len(), 4, "{radius_y}");
        for (pt, (x, y)) in circle
            .iter()
            .zip([(2.0, 0.0), (0.0, 2.0), (-2.0, 0.0), (0.0, -2.0)])
        {
            assert!(
                (pt.x - x).abs() < 1e-12 && (pt.y - y).abs() < 1e-12,
                "{radius_y} {pt:?}"
            );
        }
    }

    // an arc tolerance as coarse as the delta leaves a point's circle to Ellipse, and the
    // offset reports its failure
    let mut co = ClipperOffset::new(2.0, two(60), false, false);
    co.add_paths(&vec![path(&[0, 0])], JoinType::Round, EndType::Polygon);
    let mut solution = Paths64::new();
    co.execute(two(60), &mut solution);
    assert_eq!(co.error_code(), errors::RANGE_ERROR_I);
    assert!(solution.is_empty());
}

// Rust addition: a rect near the i64 limits, whose midpoint sum and width leave i64 (undefined
// in C++), has no ellipse, and doesn't panic a checked build
#[test]
fn test_ellipse_rect64_near_i64_limits() {
    let far = 5i64 << 60;
    for (left, right) in [
        (far, far + 4),
        (i64::MAX - 4, i64::MAX),
        (i64::MIN, i64::MIN + 4),
        (i64::MIN, i64::MAX),
    ] {
        let rect = Rect64::new(left, 0, right, 4);
        assert!(ellipse_rect64(&rect, 4).is_empty(), "{left} {right}");
        let rect = Rect64::new(0, left, 4, right);
        assert!(ellipse_rect64(&rect, 4).is_empty(), "{left} {right}");
    }
    // truncating division, as in C++
    assert_eq!(
        ellipse_rect64(&Rect64::new(-5, -5, 0, 0), 4),
        path(&[1, -2, -2, 1, -5, -2, -2, -5])
    );
}

/// Review reproducer: do_horizontal extrapolates a nearly horizontal edge to an offset of
/// 2^63, which RoundToInt64 converts per target, so the number of paths differs. The expected
/// paths are from the C++ binary of each architecture.
#[test]
fn test_offsets_union_extrapolation_per_target() {
    let w = 1i64 << 40;
    // (height, ClampToRange, the bottom y the offset leaves)
    for (h, clamp, y) in [
        (1i64 << 23, false, -(1i64 << 23)),
        (1 << 61, true, -2305843009213693951),
    ] {
        let paths = vec![
            path(&[-10, 0, 0, 0, w, -h, -1, -h]),
            path(&[w, 4, w, -1, 0, 0]),
        ];
        let mut co = ClipperOffset::new_default();
        co.set_clamp_to_range(clamp);
        co.add_paths(&paths, JoinType::Miter, EndType::Polygon);
        let mut solution = Paths64::new();
        co.execute(0.0, &mut solution);
        assert_eq!(co.error_code(), 0);
        // one path where the C++ cast gives INT64_MIN, two where it saturates
        let expected = if cfg!(any(
            target_arch = "x86_64",
            target_arch = "x86",
            all(
                target_arch = "wasm32",
                not(target_feature = "nontrapping-fptoint")
            )
        )) {
            vec![path(&[0, 0, w, -1, w, 4, 0, 0, -10, 0, -1, y, w, y])]
        } else {
            vec![
                path(&[w, 4, 0, 0, w, -1]),
                path(&[0, 0, -10, 0, -1, y, w, y]),
            ]
        };
        assert_eq!(solution, expected, "{h}");
    }
}

// Rust addition: a radius that isn't finite gives no ellipse, from either entry point
#[test]
fn test_ellipse_nonfinite_radius() {
    let (c, cd) = (Point64::new(3, 4), PointD::new(3.0, 4.0));
    for (rx, ry) in [
        (f64::NAN, 1.0),
        (1.0, f64::NAN),
        (f64::INFINITY, 1.0),
        (1.0, f64::INFINITY),
        (f64::NAN, 0.0),
    ] {
        assert!(ellipse_point64(c, rx, ry, 8).is_empty(), "{rx} {ry}");
        assert!(ellipse_point_d(cd, rx, ry, 8).is_empty(), "{rx} {ry}");
    }
    // a PointD ellipse has no coordinate range
    assert_eq!(ellipse_point_d(cd, 2f64.powi(62), 1.0, 4).len(), 4);
    assert!(ellipse_rect_d(&RectD::new(0.0, 0.0, f64::INFINITY, 2.0), 8).is_empty());
}

#[test]
fn test_offsets_delta_callback_stops_after_error() {
    // a group is dropped once a delta fails, so neither the rest of its path, its end cap nor
    // its other paths ask again
    let paths = vec![path(&[0, 0, 1000, 0, 1000, 1000]), path(&[2000, 0])];
    let calls = Rc::new(Cell::new(0));
    let counter = calls.clone();
    let mut co = ClipperOffset::new_default();
    co.add_paths(&paths, JoinType::Miter, EndType::Butt);
    let mut solution = Paths64::new();
    co.execute_with_callback(
        Box::new(move |_, _, j, _| {
            counter.set(counter.get() + 1);
            if j == 1 {
                f64::NAN
            } else {
                10.0
            }
        }),
        &mut solution,
    );
    assert_eq!(co.error_code(), errors::RANGE_ERROR_I);
    assert!(solution.is_empty());
    assert_eq!(calls.get(), 2);
}

/// C++'s `offset` lambda in TestOffsetsClampToRange: the solution and error code with
/// ClampToRange enabled
fn clamped(
    paths: &Paths64,
    jt: JoinType,
    delta: f64,
    miter_limit: f64,
    arc_tolerance: f64,
    cb: Option<DeltaCallback64>,
) -> (Paths64, i32) {
    let mut co = ClipperOffset::new(miter_limit, arc_tolerance, false, false);
    assert!(!co.clamp_to_range());
    co.set_clamp_to_range(true);
    co.add_paths(paths, jt, EndType::Polygon);
    let mut solution = Paths64::new();
    match cb {
        Some(cb) => co.execute_with_callback(cb, &mut solution),
        None => co.execute(delta, &mut solution),
    }
    (solution, co.error_code())
}

#[test]
fn test_offsets_clamp_to_range() {
    use JoinType::{Miter, Round};
    let two = |e: i32| 2f64.powi(e);
    let max = constants::MAX_COORD;
    let max_delta = max - 255; // the largest double below 2^61
    let square = vec![path(&[0, 0, 1000, 0, 1000, 1000, 0, 1000])];
    let simple = |paths: &Paths64, jt, delta| clamped(paths, jt, delta, 2.0, 0.0, None);

    // so tight an arc tolerance on so large a delta takes 2^20 steps per circle, not more
    // than an int holds
    for paths in [square.clone(), vec![path(&[0, 0])]] {
        let (solution, error) = clamped(&paths, Round, two(33), 2.0, two(-26), None);
        let sides = if paths[0].len() > 1 {
            4.0 * 1000.0 * two(33)
        } else {
            0.0
        };
        let expected = area_paths(&paths).abs() + sides + constants::PI * two(66);
        assert_eq!(error, 0);
        assert_eq!(solution.len(), 1);
        assert!(solution[0].len() <= (1 << 20) + 8);
        assert!((area_paths(&solution) / expected - 1.0).abs() <= 1e-9);
    }

    // a delta from MAX_COORD up keeps its sign at the largest valid magnitude, and the points
    // past MAX_COORD saturate
    for delta in [two(62), f64::INFINITY] {
        let bounds = Rect64::new(-max_delta, -max_delta, max, max);
        let (solution, error) = simple(&square, Miter, delta);
        assert_eq!((get_bounds_paths(&solution), error), (bounds, 0));
        let cb = by_index(move |_| delta);
        let (solution, error) = clamped(&square, Miter, 0.0, 2.0, 0.0, Some(cb));
        assert_eq!((get_bounds_paths(&solution), error), (bounds, 0));
        assert_eq!(simple(&square, Miter, -delta), (Paths64::new(), 0));
    }

    // a flat path grown by a callback keeps only what grew, and what grew past MAX_COORD
    // saturates first
    let line = vec![path(&[max - 1536, 0, max - 512, 0])];
    let grow = by_index(|_| 1024.0);
    let (grown, error) = clamped(&line, Round, 0.0, 2.0, 0.0, Some(grow));
    assert_eq!(error, 0);
    assert!(!grown.is_empty());
    assert_eq!(get_bounds_paths(&grown).right, max);

    // a NaN delta has no magnitude to clamp
    let nan = simple(&square, Miter, f64::NAN);
    assert_eq!(nan, (Paths64::new(), errors::RANGE_ERROR_I));

    // miters past int64 and past MAX_COORD saturate on whichever side they leave
    for ((triangle, miter_limit), left) in miter_triangles().into_iter().zip([false, true, false]) {
        let (solution, error) = clamped(&vec![triangle], Miter, two(60), miter_limit, 0.0, None);
        let bounds = get_bounds_paths(&solution);
        assert_eq!(error, 0);
        assert_eq!(bounds.right, max);
        assert_eq!(bounds.left == constants::MIN_COORD, left);
    }

    // a circle that fits beside MAX_COORD keeps its shape, though its centre doesn't fit a
    // double
    let (at_origin, _) = simple(&vec![path(&[0, 0])], Round, 16.0);
    let (beside, error) = simple(&vec![path(&[max - 32, 0])], Round, 16.0);
    assert_eq!(
        beside,
        clipper2_rust::translate_paths(&at_origin, max - 32, 0)
    );
    assert_eq!(error, 0);

    // a coordinate that needn't saturate is Ellipse's, so -100 + 10.5 and -100 + the next
    // double both round to -90
    for radius in [10.5, f64::from_bits(10.5f64.to_bits() + 1)] {
        let (top, error) = simple(&vec![path(&[-100, max])], Round, radius);
        assert_eq!((get_bounds_paths(&top).right, error), (-90, 0));
    }

    // Rust addition: upstream drops its centre-beyond-MAX_COORD check at fadce86, where such
    // input saturates to the corner (exact C++ fadce86 output; C++ 82ab4d4 gave no paths)
    let corner = vec![path(&[i64::MAX - 8, i64::MAX - 8])];
    let around_corner: Vec<i64> = [
        (0, 0),
        (-16, 0),
        (-16, -2),
        (-15, -4),
        (-15, -6),
        (-14, -8),
        (-13, -9),
        (-12, -11),
        (-10, -12),
        (-9, -14),
        (-7, -14),
        (-3, -16),
        (0, -16),
    ]
    .iter()
    .flat_map(|&(x, y)| [max + x, max + y])
    .collect();
    assert_eq!(
        simple(&corner, Round, 16.0),
        (vec![path(&around_corner)], 0)
    );

    // a point's circle saturates too, and Ellipse's own step count for a coarse arc tolerance
    // takes the same cap
    let (solution, error) = simple(&vec![path(&[1000, 0])], Round, two(62));
    assert_eq!((get_bounds_paths(&solution).right, error), (max, 0));
    let (circle, error) = clamped(&vec![path(&[0, 0])], Round, two(60), 2.0, two(60), None);
    assert_eq!(error, 0);
    assert_eq!(circle.len(), 1);
    assert!(circle[0].len() <= 1 << 20);
    assert!((area_paths(&circle) / (constants::PI * two(120)) - 1.0).abs() <= 1e-9);
}

#[test]
fn test_offsets_input_out_of_range() {
    let max = constants::MAX_COORD;

    // clamping saturates input beyond MAX_COORD to the limit, so this is the result to expect
    // from it
    let mut at_limit = ClipperOffset::new_default();
    at_limit.set_clamp_to_range(true);
    at_limit.add_paths(&vec![path(&[max, 0])], JoinType::Round, EndType::Polygon);
    let mut expected = Paths64::new();
    at_limit.execute(16.0, &mut expected);
    assert!(!expected.is_empty());

    let mut co = ClipperOffset::new_default();
    co.add_paths(
        &vec![path(&[max + 1000, 0])],
        JoinType::Round,
        EndType::Polygon,
    );
    let mut solution = Paths64::new();

    // input beyond MAX_COORD fails, even a point that a negative delta leaves out
    co.execute(-16.0, &mut solution);
    assert!(solution.is_empty());
    assert_eq!(co.error_code(), errors::RANGE_ERROR_I);

    // execute decides, so clamping set after add_paths applies, and clearing it fails again
    co.set_clamp_to_range(true);
    co.execute(16.0, &mut solution);
    assert_eq!(solution, expected);
    assert_eq!(co.error_code(), 0);
    co.set_clamp_to_range(false);
    co.execute(16.0, &mut solution);
    assert!(solution.is_empty());
    assert_eq!(co.error_code(), errors::RANGE_ERROR_I);
}

// ==========================================================================
// Rust additions: range and clamp cases the C++ tests leave out, pinned from C++
// at fadce86
// ==========================================================================

fn paths(v: &[&[i64]]) -> Paths64 {
    v.iter().map(|p| path(p)).collect()
}

fn offset(paths: &Paths64, jt: JoinType, et: EndType, delta: f64, clamp: bool) -> (i32, Paths64) {
    let mut co = ClipperOffset::new_default();
    co.set_clamp_to_range(clamp);
    co.add_paths(paths, jt, et);
    let mut solution = Paths64::new();
    co.execute(delta, &mut solution);
    (co.error_code(), solution)
}

const MAX: i64 = constants::MAX_COORD;
const FAILED: (i32, Paths64) = (errors::RANGE_ERROR_I, Paths64::new());

// a single point with a square, bevel or miter join makes a rectangle in integers, which a
// huge delta or a point outside the range must not overflow
#[test]
fn test_offsets_single_point_rect_at_range_limits() {
    let max_delta = 2f64.powi(61) - 256.0;
    let origin = paths(&[&[3, -5]]);
    let widest = paths(&[&[
        2305843009213693699,
        2305843009213693691,
        -2305843009213693693,
        2305843009213693691,
        -2305843009213693693,
        -2305843009213693701,
        2305843009213693699,
        -2305843009213693701,
    ]]);
    let past_x = paths(&[&[
        MAX,
        2305843009213693696,
        -2305843009213692696,
        2305843009213693696,
        -2305843009213692696,
        -2305843009213693696,
        MAX,
        -2305843009213693696,
    ]]);
    let at_max = paths(&[&[MAX, 10, MAX - 10, 10, MAX - 10, -10, MAX, -10]]);
    let at_ext = paths(&[&[
        MAX,
        -MAX + 10,
        MAX - 10,
        -MAX + 10,
        MAX - 10,
        -MAX,
        MAX,
        -MAX,
    ]]);

    for jt in [JoinType::Square, JoinType::Bevel, JoinType::Miter] {
        let run = |p: &Paths64, delta, clamp| offset(p, jt, EndType::Polygon, delta, clamp);

        for clamp in [false, true] {
            assert_eq!(run(&origin, max_delta, clamp), (0, widest.clone()));
            assert_eq!(run(&origin, f64::NAN, clamp), FAILED);
        }

        for (p, delta, clamped) in [
            (paths(&[&[1000, 0]]), max_delta, &past_x),
            (paths(&[&[MAX, 0]]), 10.0, &at_max),
            (paths(&[&[i64::MAX, i64::MIN]]), 10.0, &at_ext),
        ] {
            assert_eq!(run(&p, delta, false), FAILED);
            assert_eq!(run(&p, delta, true), (0, clamped.clone()));
        }

        for delta in [2f64.powi(61), 2f64.powi(63), 1e300, f64::INFINITY] {
            assert_eq!(run(&origin, delta, false), FAILED);
            assert_eq!(run(&origin, delta, true), (0, widest.clone()));
        }
        assert_eq!(run(&origin, f64::NEG_INFINITY, false), FAILED);
        assert_eq!(run(&origin, f64::NEG_INFINITY, true), (0, Paths64::new()));
    }
}

#[test]
fn test_offsets_range_checks_without_groups_and_repeated_executes() {
    for clamp in [false, true] {
        let mut co = ClipperOffset::new_default();
        co.set_clamp_to_range(clamp);
        let mut solution = Paths64::new();
        co.execute(f64::NAN, &mut solution);
        assert_eq!(co.error_code(), errors::RANGE_ERROR_I);
        co.execute(f64::INFINITY, &mut solution);
        let expected = if clamp { 0 } else { errors::RANGE_ERROR_I };
        assert_eq!(co.error_code(), expected);
    }

    // each execute resets the error and keeps the clamp flag
    let square = paths(&[&[0, 0, 100, 0, 100, 100, 0, 100]]);
    let grown = paths(&[&[110, 110, -10, 110, -10, -10, 110, -10]]);
    let mut co = ClipperOffset::new_default();
    co.add_paths(&square, JoinType::Miter, EndType::Polygon);
    let mut solution = Paths64::new();
    co.execute(f64::NAN, &mut solution);
    assert_eq!((co.error_code(), solution.len()), (64, 0));
    co.execute(10.0, &mut solution);
    assert_eq!((co.error_code(), &solution), (0, &grown));
    co.set_clamp_to_range(true);
    for delta in [f64::INFINITY, f64::NAN, 10.0] {
        co.execute(delta, &mut solution);
        assert_eq!(co.error_code(), if delta.is_nan() { 64 } else { 0 });
        assert!(co.clamp_to_range());
    }
    assert_eq!(solution, grown);
}

#[test]
fn test_offsets_input_out_of_range_insignificant_and_open() {
    let poly = paths(&[&[MAX - 100, 0, MAX + 100, 0, MAX + 100, 100, MAX - 100, 100]]);
    let saturated = paths(&[&[MAX, 100, MAX - 100, 100, MAX - 100, 0, MAX, 0]]);
    let run = |p: &Paths64, et, delta, clamp| offset(p, JoinType::Miter, et, delta, clamp);
    assert_eq!(run(&poly, EndType::Polygon, 0.25, false), FAILED);
    assert_eq!(run(&poly, EndType::Polygon, 0.25, true), (0, saturated));
    let line = paths(&[&[MAX + 100, 0, 0, 0]]);
    assert_eq!(run(&line, EndType::Butt, 0.25, false), FAILED);
    assert_eq!(run(&line, EndType::Butt, 0.25, true), (0, Paths64::new()));

    // every end type, beside MAX_COORD
    let bend = paths(&[&[MAX - 100, 0, MAX - 10, 50, MAX - 100, 90]]);
    for et in [
        EndType::Polygon,
        EndType::Joined,
        EndType::Butt,
        EndType::Square,
        EndType::Round,
    ] {
        assert_eq!(run(&bend, et, 20.0, false), FAILED, "{et:?}");
        let expected = if et == EndType::Joined {
            paths(&[
                &[MAX, 90, MAX - 100, 90, MAX, 72],
                &[MAX, 17, MAX - 100, 0, MAX, 0],
            ])
        } else {
            Paths64::new()
        };
        assert_eq!(run(&bend, et, 20.0, true), (0, expected), "{et:?}");
    }
}

#[test]
fn test_offsets_callback_clamp_non_negative_reverse_and_tree() {
    let square = paths(&[&[0, 0, 1000, 0, 1000, 1000, 0, 1000]]);
    let clamped = paths(&[&[
        1010, 0, MAX, 1000, 1000, MAX, 0, 1010, -10, 1000, -10, 0, 0, -10, 1000, -10,
    ]]);
    for clamp in [false, true] {
        for bad in [2f64.powi(62), f64::NAN] {
            let calls = Rc::new(Cell::new(0));
            let counter = calls.clone();
            let mut co = ClipperOffset::new_default();
            co.set_clamp_to_range(clamp);
            co.add_paths(&square, JoinType::Bevel, EndType::Polygon);
            let mut solution = Paths64::new();
            co.execute_with_callback(
                Box::new(move |_, _, j, _| {
                    counter.set(counter.get() + 1);
                    if j == 2 {
                        bad
                    } else {
                        10.0
                    }
                }),
                &mut solution,
            );
            let (error, expected, count) = if clamp && !bad.is_nan() {
                (0, clamped.clone(), 4)
            } else {
                (64, Paths64::new(), 3)
            };
            assert_eq!(
                (co.error_code(), solution, calls.get()),
                (error, expected, count)
            );
        }
    }

    // non-negative input, reversed
    let ell = paths(&[&[
        MAX - 200,
        0,
        MAX + 50,
        0,
        MAX + 50,
        60,
        MAX - 60,
        60,
        MAX - 60,
        200,
        MAX - 200,
        200,
    ]]);
    for clamp in [false, true] {
        let mut co = ClipperOffset::new(2.0, 0.0, false, true);
        co.set_non_negative_input(true);
        co.set_clamp_to_range(clamp);
        co.add_paths(&ell, JoinType::Round, EndType::Polygon);
        let mut solution = Paths64::new();
        co.execute(5.0, &mut solution);
        let expected = if clamp {
            let x = MAX - 255;
            (0, paths(&[&[MAX, -5, x, -5, x, 205, MAX, 205]]))
        } else {
            FAILED
        };
        assert_eq!((co.error_code(), solution), expected);
    }

    // execute_tree
    let (o, i) = (MAX - 1000, MAX - 800);
    let ring = paths(&[
        &[o, 0, MAX, 0, MAX, 1000, o, 1000],
        &[i, 200, i, 800, MAX - 200, 800, MAX - 200, 200],
    ]);
    for clamp in [false, true] {
        let mut co = ClipperOffset::new_default();
        co.set_clamp_to_range(clamp);
        co.add_paths(&ring, JoinType::Miter, EndType::Polygon);
        let mut tree = clipper2_rust::PolyTree64::new();
        co.execute_tree(10.0, &mut tree);
        if !clamp {
            assert_eq!((co.error_code(), tree.root().count()), (64, 0));
            continue;
        }
        assert_eq!((co.error_code(), tree.root().count()), (0, 1));
        let outer = &tree.nodes[tree.root().children()[0]];
        let (l, r) = (MAX - 1023, MAX - 255);
        assert_eq!(
            outer.polygon(),
            &path(&[MAX, 1010, l, 1010, l, -10, MAX, -10])
        );
        assert_eq!(outer.count(), 1);
        let l = MAX - 767;
        assert_eq!(
            tree.nodes[outer.children()[0]].polygon(),
            &path(&[l, 210, l, 790, r, 790, r, 210])
        );
    }
}

#[test]
fn test_inflate_paths_d_out_of_range() {
    let inflate = |p: &PathsD, delta| {
        clipper2_rust::inflate_paths_d(p, delta, JoinType::Miter, EndType::Polygon, 2.0, 2, 0.0)
    };
    let d = |v: &[f64]| vec![clipper2_rust::make_path_d(v)];
    let square = d(&[0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0, 10.0]);
    for delta in [1e30, f64::NAN, f64::INFINITY] {
        assert!(inflate(&square, delta).is_empty());
    }
    let (hi, lo) = (10000000000000010.0, -10000000000000000.0);
    assert_eq!(inflate(&square, 1e16), d(&[hi, hi, lo, hi, lo, lo, hi, lo]));
    // C++ throws here, from ScalePaths; the crate returns nothing
    assert!(inflate(&d(&[0.0, 0.0, 1e17, 0.0, 0.0, 1e17]), 1.0).is_empty());
}

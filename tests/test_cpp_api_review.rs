//! Public helpers whose results differed from C++ Clipper2 3.0.0. Expected values
//! are the output of C++ Clipper2 3.0.0 (733d8da) for the same calls, built with
//! and without USINGZ.

use clipper2_rust::*;

/// 2^53 + 1, which has no exact f64
const BIG: i64 = 9_007_199_254_740_993;

fn pt<T: num_traits::Num + Copy>(x: T, y: T, _z: i64) -> Point<T> {
    #[allow(unused_mut)]
    let mut p = Point::new(x, y);
    #[cfg(feature = "using_z")]
    {
        p.z = _z;
    }
    p
}

/// x, y and, under `using_z`, z
fn xyz<T: Copy>(path: &Path<T>) -> Vec<(T, T, i64)> {
    path.iter()
        .map(|p| {
            #[cfg(feature = "using_z")]
            return (p.x, p.y, p.z);
            #[cfg(not(feature = "using_z"))]
            return (p.x, p.y, 0);
        })
        .collect()
}

fn z(value: i64) -> i64 {
    if cfg!(feature = "using_z") {
        value
    } else {
        0
    }
}

fn sides<T: Copy>(r: Rect<T>) -> (T, T, T, T) {
    (r.left, r.top, r.right, r.bottom)
}

#[test]
fn transform_path_matches_cpp_for_every_type_pair() {
    let a: Path64 = vec![pt(BIG, -BIG, 7), pt(3, -4, 8)];
    let same: Path64 = transform_path(&a);
    assert_eq!(xyz(&same), [(BIG, -BIG, z(7)), (3, -4, z(8))]);
    let plural: Paths64 = transform_paths(&vec![a.clone()]);
    assert_eq!(xyz(&plural[0]), xyz(&same));
    let wide: PathD = transform_path(&a);
    assert_eq!(
        xyz(&wide),
        [
            (9007199254740992.0, -9007199254740992.0, z(7)),
            (3.0, -4.0, z(8))
        ]
    );

    let d: PathD = vec![pt(1.5, -1.5, 7), pt(2.5, -2.4, 8)];
    let rounded: Path64 = transform_path(&d);
    assert_eq!(xyz(&rounded), [(2, -2, z(7)), (3, -2, z(8))]);
    let copied: PathD = transform_path(&d);
    assert_eq!(xyz(&copied), [(1.5, -1.5, z(7)), (2.5, -2.4, z(8))]);

    let i: Path<i32> = vec![Point::new(i32::MAX, -3)];
    let from_i32: Path64 = transform_path(&i);
    assert_eq!(xyz(&from_i32), [(2147483647, -3, 0)]);
    let from_i32: PathD = transform_path(&i);
    assert_eq!(xyz(&from_i32), [(2147483647.0, -3.0, 0)]);

    let f: Path<f32> = vec![Point::new(1.5, -2.5)];
    let from_f32: Path64 = transform_path(&f);
    assert_eq!(xyz(&from_f32), [(2, -3, 0)]);
    let from_f32: PathD = transform_path(&f);
    assert_eq!(xyz(&from_f32), [(1.5, -2.5, 0)]);
}

#[test]
fn scale_rect_truncates_integers_and_rounds_floats_into_integers() {
    let n = Rect64::new(-5, -3, 7, 9);
    let to_int: Rect64 = scale_rect(&Rect64::new(1, 1, 3, 3), 0.5);
    assert_eq!(sides(to_int), (0, 0, 1, 1));
    let to_int: Rect64 = scale_rect(&n, 0.5);
    assert_eq!(sides(to_int), (-2, -1, 3, 4));
    let from_i32: Rect64 = scale_rect(&Rect::<i32>::new(-5, -3, 7, 9), 0.5);
    assert_eq!(sides(from_i32), (-2, -1, 3, 4));
    let from_f64: Rect64 = scale_rect(&RectD::new(-5.0, -3.0, 7.0, 9.0), 0.5);
    assert_eq!(sides(from_f64), (-3, -2, 4, 5));
    let from_f32: Rect64 = scale_rect(&Rect::<f32>::new(-5.0, -3.0, 7.0, 9.0), 0.5);
    assert_eq!(sides(from_f32), (-3, -2, 4, 5));
    let to_float: RectD = scale_rect(&n, 0.5);
    assert_eq!(sides(to_float), (-2.5, -1.5, 3.5, 4.5));
    // integer to integer still multiplies in double, as C++ does
    let big: Rect64 = scale_rect(&Rect64::new(0, 0, BIG, BIG), 1.0);
    assert_eq!(sides(big), (0, 0, BIG - 1, BIG - 1));

    let mut m = n;
    m.scale_by(0.5);
    assert_eq!(sides(m), (-2, -1, 3, 4));
    let mut m = Rect64::new(1, 1, 3, 3);
    m.scale_by(0.5);
    assert_eq!(sides(m), (0, 0, 1, 1));
}

#[test]
fn get_bounds_converts_between_point64_and_pointd() {
    const EMPTY: (i64, i64, i64, i64) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    let bounds = |path: PathD| sides(get_bounds_path_convert::<i64, f64>(&path));
    assert_eq!(bounds(vec![PointD::new(1.9, -1.9)]), (1, -1, 1, -1));
    assert_eq!(
        bounds(vec![
            PointD::new(-0.5, -1.9),
            PointD::new(1.5, 0.5),
            PointD::new(1.2, -1.2)
        ]),
        (0, -1, 1, 0)
    );
    assert_eq!(bounds(vec![PointD::new(f64::NAN, f64::NAN)]), EMPTY);
    assert_eq!(
        bounds(vec![
            PointD::new(3.7, f64::NAN),
            PointD::new(f64::NAN, -3.7)
        ]),
        (3, -3, 3, -3)
    );
    assert_eq!(bounds(PathD::new()), EMPTY);
    let paths: PathsD = vec![
        vec![PointD::new(1.9, -1.9)],
        vec![],
        vec![PointD::new(-7.9, 8.9)],
    ];
    assert_eq!(
        sides(get_bounds_paths_convert::<i64, f64>(&paths)),
        (-7, -1, 1, 8)
    );

    let r: RectD = get_bounds_path_convert(&vec![Point64::new(1, -1)]);
    assert_eq!(sides(r), (1.0, -1.0, 1.0, -1.0));
    let r: RectD = get_bounds_paths_convert(&vec![
        vec![Point64::new(BIG, -BIG)],
        vec![Point64::new(-2, 5)],
    ]);
    assert_eq!(
        sides(r),
        (-2.0, -9007199254740992.0, 9007199254740992.0, 5.0)
    );
    let r: Rect64 = get_bounds_paths_convert(&vec![vec![Point64::new(BIG, -BIG)]]);
    assert_eq!(sides(r), (BIG, -BIG, BIG, -BIG));
}

fn negative<const N: usize>(v: [f64; N]) -> [bool; N] {
    v.map(f64::is_sign_negative)
}

#[test]
fn float_negation_flips_the_sign_of_zero() {
    let u = -pt(0.0, 0.0, 9);
    assert_eq!(negative([u.x, u.y]), [true, true]);
    assert_eq!(xyz(&vec![u])[0].2, 0);
    let u = -PointD::new(-0.0, 2.5);
    assert_eq!(negative([u.x, u.y]), [false, true]);
    assert_eq!(u.y, -2.5);
    assert_eq!(xyz(&vec![-pt(3i64, -4, 9)]), [(-3, 4, 0)]);
}

#[test]
fn negate_in_place_keeps_z() {
    let mut v = pt(0.0, 0.0, 9);
    v.negate_in_place();
    assert_eq!(negative([v.x, v.y]), [true, true]);
    assert_eq!(xyz(&vec![v])[0].2, z(9));
    let mut w = pt(3i64, -4, 9);
    w.negate_in_place();
    assert_eq!(xyz(&vec![w]), [(-3, 4, z(9))]);
}

#[test]
fn rect_d_picks_operands_like_std_min_and_max() {
    let valid = RectD::new(0.0, 0.0, 2.0, 2.0);
    for side in 0..4 {
        let mut v = [0.0, 0.0, 2.0, 2.0];
        v[side] = f64::NAN;
        let nan = RectD::new(v[0], v[1], v[2], v[3]);
        assert!(!nan.intersects(&valid), "side {side}");
        assert!(valid.intersects(&nan), "side {side}");
        // the first operand's NaN stays, the second operand's is dropped
        let a = nan + valid;
        let a = [a.left, a.top, a.right, a.bottom];
        for (i, v) in a.iter().enumerate() {
            assert_eq!(v.is_nan(), i == side, "side {side}, {i}");
        }
        assert_eq!(sides(valid + nan), (0.0, 0.0, 2.0, 2.0));
    }

    let signs = |r: RectD| negative([r.left, r.top, r.right, r.bottom]);
    let plus = RectD::new(0.0, 0.0, 0.0, 0.0);
    let minus = RectD::new(-0.0, -0.0, -0.0, -0.0);
    assert_eq!(signs(plus + minus), [false; 4]);
    assert_eq!(signs(minus + plus), [true; 4]);
    let mut acc = plus;
    acc += minus;
    assert_eq!(signs(acc), [false; 4]);
}

#[test]
fn flattening_keeps_empty_polygons_below_the_root() {
    let mut tree = PolyTree64::new();
    let child = tree.add_child(0, Path64::new());
    let grandchild = tree.add_child(child, vec![Point64::new(1, 2)]);
    tree.add_child(grandchild, Path64::new());
    tree.add_child(0, Path64::new());
    let sizes: Vec<usize> = poly_tree_to_paths64(&tree).iter().map(Vec::len).collect();
    assert_eq!(sizes, [0, 1, 0, 0]);

    let mut tree = PolyTreeD::new();
    let child = tree.add_child(0, PathD::new());
    tree.add_child(child, vec![PointD::new(1.0, 2.0)]);
    let sizes: Vec<usize> = poly_tree_to_paths_d(&tree).iter().map(Vec::len).collect();
    assert_eq!(sizes, [0, 1]);
}

#[test]
fn clear_leaves_the_success_flag() {
    let mut data = ReuseableDataContainer64::new();
    data.add_paths(
        &vec![make_path64(&[0, 0, 100, 0, 100, 100])],
        PathType::Subject,
        false,
    );
    data.add_paths(
        &vec![make_path64(&[-5, 50, 200, 50])],
        PathType::Subject,
        true,
    );

    let mut c = Clipper64::new();
    let state = |c: &Clipper64| (c.base.succeeded, c.base.has_open_paths);
    assert_eq!(state(&c), (true, false));
    c.add_reuseable_data(&data);
    assert_eq!(state(&c), (false, true));
    c.clear();
    assert_eq!(state(&c), (false, false));
    let (mut closed, mut open) = (Paths64::new(), Paths64::new());
    assert!(c.execute(
        ClipType::Union,
        FillRule::NonZero,
        &mut closed,
        Some(&mut open)
    ));
    assert_eq!(state(&c), (true, false));
    assert!(closed.is_empty() && open.is_empty());
}

/// A raw execution leaves its output records behind: without `clean_up` the next
/// execution on that base builds the square a second time
#[test]
fn raw_execution_needs_clean_up_before_the_next_execution() {
    let square = vec![make_path64(&[0, 0, 10, 0, 10, 10, 0, 10])];
    for (clean, squares) in [(true, 1), (false, 2)] {
        let mut clipper = Clipper64::new();
        clipper.add_subject(&square);
        assert!(clipper
            .base
            .execute_internal(ClipType::Union, FillRule::NonZero, false));
        if clean {
            clipper.base.clean_up();
        }
        let mut solution = Paths64::new();
        assert!(clipper.execute(ClipType::Union, FillRule::NonZero, &mut solution, None));
        assert_eq!(solution.len(), squares, "clean_up: {clean}");
    }
}

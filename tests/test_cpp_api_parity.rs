//! Public API items of the C++ 3.0.0 headers. Expected values are the output of
//! C++ Clipper2 3.0.0 (733d8da) for the same calls, built with and without USINGZ.

use clipper2_rust::*;

/// z is `1000 + 7x + y` under `using_z`, as in the C++ driver
fn mk(c: &[i64]) -> Path64 {
    c.chunks(2)
        .map(|p| {
            #[allow(unused_mut)]
            let mut pt = Point64::new(p[0], p[1]);
            #[cfg(feature = "using_z")]
            {
                pt.z = 1000 + p[0] * 7 + p[1];
            }
            pt
        })
        .collect()
}

/// a closing duplicate, an empty path, a single point and a two point closed path
fn subjects() -> Paths64 {
    vec![
        mk(&[0, 0, 100, 0, 100, 100, 0, 100, 0, 0]),
        Path64::new(),
        mk(&[5, 5]),
        mk(&[1, 1, 9, 9]),
        mk(&[50, 50, 150, 50, 150, 150, 50, 150]),
    ]
}

fn clips() -> Paths64 {
    vec![mk(&[75, -25, 175, 75, 75, 175, -25, 75])]
}

fn opens() -> Paths64 {
    vec![mk(&[-50, 60, 200, 60]), mk(&[10, 10, 10, 140])]
}

fn container() -> ReuseableDataContainer64 {
    let mut c = ReuseableDataContainer64::new();
    c.add_paths(&subjects(), PathType::Subject, false);
    c.add_paths(&opens(), PathType::Subject, true);
    c.add_paths(&clips(), PathType::Clip, false);
    c
}

/// Add paths as the given kind, through the method a caller would use
fn add_as(c: &mut Clipper64, paths: &Paths64, kind: PathType, open: bool) {
    match (kind, open) {
        (PathType::Subject, false) => c.add_subject(paths),
        (PathType::Subject, true) => c.add_open_subject(paths),
        (PathType::Clip, _) => c.add_clip(paths),
    }
}

fn add_direct(c: &mut Clipper64) {
    c.add_subject(&subjects());
    c.add_open_subject(&opens());
    c.add_clip(&clips());
}

/// `[(x,y)(x,y)] ...`, with `,z` under `using_z`
fn show(paths: &Paths64) -> String {
    let path = |p: &Path64| {
        let pts: String = p
            .iter()
            .map(|q| {
                #[cfg(feature = "using_z")]
                return format!("({},{},{})", q.x, q.y, q.z);
                #[cfg(not(feature = "using_z"))]
                return format!("({},{})", q.x, q.y);
            })
            .collect();
        format!("[{pts}]")
    };
    paths.iter().map(path).collect::<Vec<_>>().join(" ")
}

fn run(c: &mut Clipper64, ct: ClipType, fr: FillRule) -> (String, String) {
    let (mut closed, mut open) = (Paths64::new(), Paths64::new());
    assert!(c.execute(ct, fr, &mut closed, Some(&mut open)));
    (show(&closed), show(&open))
}

fn expect(got: (String, String), plain: (&str, &str), z: (&str, &str)) {
    let want = if cfg!(feature = "using_z") { z } else { plain };
    assert_eq!((got.0.as_str(), got.1.as_str()), want);
}

#[test]
fn reuseable_data_gives_cpp_results_and_survives_execute_and_clear() {
    let data = container();
    let mut a = Clipper64::new();
    a.add_reuseable_data(&data);
    for _ in 0..2 {
        expect(
            run(&mut a, ClipType::Intersection, FillRule::NonZero),
            (
                "[(100,50)(150,50)(150,100)(100,150)(50,150)(50,100)(0,100)(0,50)(50,0)(100,0)]",
                "[(10,40)(10,110)] [(-10,60)(160,60)]",
            ),
            (
                "[(100,50,0)(150,50,2100)(150,100,0)(100,150,0)(50,150,1500)(50,100,0)(0,100,1100)(0,50,0)(50,0,0)(100,0,1700)]",
                "[(10,40,0)(10,110,0)] [(-10,60,0)(160,60,0)]",
            ),
        );
    }
    a.clear();
    expect(
        run(&mut a, ClipType::Union, FillRule::NonZero),
        ("", ""),
        ("", ""),
    );

    // a second clipper attaches the same container and matches adding the paths
    let mut b = Clipper64::new();
    b.add_reuseable_data(&data);
    let mut direct = Clipper64::new();
    add_direct(&mut direct);
    for c in [&mut b, &mut direct] {
        expect(
            run(c, ClipType::Union, FillRule::EvenOdd),
            (
                "[(175,75)(150,100)(150,150)(100,150)(75,175)(-25,75)(0,50)(0,0)(50,0)(75,-25)]",
                "[(10,110)(10,140)] [(-50,60)(-10,60)] [(160,60)(200,60)]",
            ),
            (
                "[(175,75,2300)(150,100,0)(150,150,2200)(100,150,0)(75,175,1700)(-25,75,900)(0,50,0)(0,0,1000)(50,0,0)(75,-25,1500)]",
                "[(10,110,0)(10,140,1210)] [(-50,60,710)(-10,60,0)] [(160,60,0)(200,60,2460)]",
            ),
        );
    }
}

/// Upstream C++ 3.0.0 shares the vertices on a repeated attach, and its sweep can then
/// fail an assertion or, with asserts off, never return, as for the closed paths of
/// https://github.com/PolyClipping/Clipper2/issues/25 (a fix in a fork is not
/// upstream). The copy behaves like adding the same paths twice.
#[test]
fn reuseable_data_attached_twice_equals_adding_the_paths_twice() {
    let data = container();
    let mut a = Clipper64::new();
    a.add_reuseable_data(&data);
    a.add_reuseable_data(&data);
    let mut direct = Clipper64::new();
    add_direct(&mut direct);
    add_direct(&mut direct);
    for c in [&mut a, &mut direct] {
        expect(
            run(c, ClipType::Xor, FillRule::NonZero),
            (
                "[(0,100)(50,100)(50,150)(100,150)(75,175)(-25,75)(0,50)] [(150,150)(100,150)(150,100)] [(75,-25)(175,75)(150,100)(150,50)(100,50)(100,0)(50,0)] [(0,50)(0,0)(50,0)]",
                "[(10,110)(10,140)] [(10,110)(10,140)] [(-50,60)(-10,60)] [(-50,60)(-10,60)] [(160,60)(200,60)] [(160,60)(200,60)] [(10,10)(10,40)] [(10,10)(10,40)]",
            ),
            (
                "[(0,100,1100)(50,100,0)(50,150,1500)(100,150,0)(75,175,1700)(-25,75,900)(0,50,0)] [(150,150,2200)(100,150,0)(150,100,0)] [(75,-25,1500)(175,75,2300)(150,100,0)(150,50,2100)(100,50,0)(100,0,1700)(50,0,0)] [(0,50,0)(0,0,1000)(50,0,0)]",
                "[(10,110,0)(10,140,1210)] [(10,110,0)(10,140,1210)] [(-50,60,710)(-10,60,0)] [(-50,60,710)(-10,60,0)] [(160,60,0)(200,60,2460)] [(160,60,0)(200,60,2460)] [(10,10,1080)(10,40,0)] [(10,10,1080)(10,40,0)]",
            ),
        );
    }
}

#[test]
fn reuseable_data_mixes_with_added_paths() {
    // a container holding only open paths marks the clipper as having open paths
    let mut open_only = ReuseableDataContainer64::new();
    open_only.add_paths(&opens(), PathType::Subject, true);
    let mut c = Clipper64::new();
    c.add_clip(&clips());
    c.add_reuseable_data(&open_only);
    expect(
        run(&mut c, ClipType::Difference, FillRule::NonZero),
        (
            "",
            "[(10,110)(10,140)] [(-50,60)(-10,60)] [(160,60)(200,60)] [(10,10)(10,40)]",
        ),
        (
            "",
            "[(10,110,0)(10,140,1210)] [(-50,60,710)(-10,60,0)] [(160,60,0)(200,60,2460)] [(10,10,1080)(10,40,0)]",
        ),
    );

    // added paths first, then a container
    let mut c = Clipper64::new();
    c.add_subject(&vec![mk(&[20, 20, 180, 30, 90, 190])]);
    c.add_reuseable_data(&container());
    expect(
        run(&mut c, ClipType::Difference, FillRule::NonZero),
        (
            "[(150,150)(112,150)(90,190)(81,169)(150,100)] [(180,30)(162,62)(127,27)] [(0,50)(0,0)(50,0)]",
            "[(10,110)(10,140)] [(-50,60)(-10,60)] [(160,60)(200,60)] [(10,10)(10,40)]",
        ),
        (
            "[(150,150,2200)(112,150,0)(90,190,1820)(81,169,0)(150,100,0)] [(180,30,2290)(162,62,0)(127,27,0)] [(0,50,0)(0,0,1000)(50,0,0)]",
            "[(10,110,0)(10,140,1210)] [(-50,60,710)(-10,60,0)] [(160,60,0)(200,60,2460)] [(10,10,1080)(10,40,0)]",
        ),
    );
}

#[test]
fn reuseable_data_container_clear_and_later_changes_leave_clippers_alone() {
    let mut data = container();
    let mut c = Clipper64::new();
    c.add_reuseable_data(&data);
    data.clear();
    let mut direct = Clipper64::new();
    add_direct(&mut direct);
    let want = run(&mut direct, ClipType::Union, FillRule::NonZero);
    assert_eq!(run(&mut c, ClipType::Union, FillRule::NonZero), want);

    let mut empty = Clipper64::new();
    empty.add_reuseable_data(&data);
    assert!(empty.execute(
        ClipType::Union,
        FillRule::NonZero,
        &mut Paths64::new(),
        None
    ));
}

/// random paths, with repeated points and closing duplicates, in several containers
#[test]
fn reuseable_data_equals_added_paths_on_random_input() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for _ in 0..500 {
        let mut direct = Clipper64::new();
        let mut attached = Clipper64::new();
        for _ in 0..1 + next(4) {
            let mut paths = Paths64::new();
            for _ in 0..next(4) {
                let mut p: Vec<i64> = (0..2 * next(7)).map(|_| next(12) as i64).collect();
                if p.len() > 1 && next(3) == 0 {
                    p.extend_from_within(0..2);
                }
                paths.push(mk(&p));
            }
            let (pt, open) = match next(3) {
                0 => (PathType::Subject, false),
                1 => (PathType::Subject, true),
                _ => (PathType::Clip, false),
            };
            add_as(&mut direct, &paths, pt, open);
            if next(4) == 0 {
                add_as(&mut attached, &paths, pt, open);
            } else {
                let mut data = ReuseableDataContainer64::new();
                data.add_paths(&paths, pt, open);
                attached.add_reuseable_data(&data);
            }
        }
        for ct in [
            ClipType::Intersection,
            ClipType::Union,
            ClipType::Difference,
            ClipType::Xor,
        ] {
            for fr in [FillRule::EvenOdd, FillRule::NonZero] {
                assert_eq!(run(&mut attached, ct, fr), run(&mut direct, ct, fr));
                let (mut ta, mut td) = (PolyTree64::new(), PolyTree64::new());
                let (mut oa, mut od) = (Paths64::new(), Paths64::new());
                attached.execute_tree(ct, fr, &mut ta, &mut oa);
                direct.execute_tree(ct, fr, &mut td, &mut od);
                assert_eq!(
                    show(&poly_tree_to_paths64(&ta)),
                    show(&poly_tree_to_paths64(&td))
                );
                assert_eq!(show(&oa), show(&od));
            }
        }
    }
}

#[test]
fn clipper_d_attaches_reuseable_data_unscaled() {
    let mut c = ClipperD::default();
    c.add_reuseable_data(&container());
    let (mut closed, mut open) = (PathsD::new(), PathsD::new());
    assert!(c.execute(
        ClipType::Intersection,
        FillRule::NonZero,
        &mut closed,
        Some(&mut open)
    ));
    let xy = |ps: &PathsD| -> Vec<Vec<(f64, f64)>> {
        ps.iter()
            .map(|p| p.iter().map(|q| (q.x, q.y)).collect())
            .collect()
    };
    assert_eq!(
        xy(&closed),
        vec![vec![
            (0.78125, 0.390625),
            (1.171875, 0.390625),
            (1.171875, 0.78125),
            (0.78125, 1.171875),
            (0.390625, 1.171875),
            (0.390625, 0.78125),
            (0.0, 0.78125),
            (0.0, 0.390625),
            (0.390625, 0.0),
            (0.78125, 0.0),
        ]]
    );
    assert_eq!(
        xy(&open),
        vec![
            vec![(0.078125, 0.3125), (0.078125, 0.859375)],
            vec![(-0.078125, 0.46875), (1.25, 0.46875)],
        ]
    );
}

#[test]
fn clipper_d_default_precision_and_poly_tree_d_area() {
    let subject = vec![
        make_path_d(&[0.0, 0.0, 10.003, 0.0, 10.003, 10.001, 0.0, 10.001]),
        make_path_d(&[2.5, 2.5, 2.5, 7.5, 7.5, 7.5, 7.5, 2.5]),
        make_path_d(&[4.0, 4.0, 6.0, 4.0, 5.0, 6.013]),
        make_path_d(&[20.0, 0.0, 23.337, 1.0, 21.0, 5.5]),
    ];
    let mut c = ClipperD::default();
    assert_eq!(c.scale(), ClipperD::new(2).scale());
    assert_eq!(c.scale(), 128.0);
    assert_eq!(c.error_code(), 0);
    c.add_subject(&subject);
    let mut tree = PolyTreeD::new();
    let mut open = PathsD::new();
    c.execute_tree(ClipType::Union, FillRule::EvenOdd, &mut tree, &mut open);
    assert_eq!(tree.area_of(0), 85.689453125);
    let top = tree.root().children().to_vec();
    assert_eq!(top.len(), 2);
    assert_eq!(tree.area_of(top[0]), 77.015625);
    assert_eq!(tree.area_of(top[1]), 8.673828125);
    let first = tree.nodes[top[1]].polygon()[0];
    assert_eq!((first.x, first.y), (23.3359375, 1.0));
    assert_eq!(tree.area_of(tree.nodes[top[0]].children()[0]), -22.984375);
}

#[test]
fn point_times_scale_rounds_like_cpp() {
    let p = Point64::new(5, -5) * 0.5;
    assert_eq!((p.x, p.y), (3, -3));
    let p = Point64::new(7, -7) * 1.5;
    assert_eq!((p.x, p.y), (11, -11));
    let d = PointD::new(1.5, -2.25) * 3.0;
    assert_eq!((d.x, d.y), (4.5, -6.75));
    #[cfg(feature = "using_z")]
    assert_eq!((Point64::new_z(1, 2, 9) * 2.0).z, 9);
}

#[test]
fn invalid_rect_constants() {
    assert_eq!(
        (INVALID_RECT64.left, INVALID_RECT64.top),
        (i64::MAX, i64::MAX)
    );
    assert_eq!(
        (INVALID_RECT64.right, INVALID_RECT64.bottom),
        (i64::MIN, i64::MIN)
    );
    assert_eq!(
        (INVALID_RECTD.left, INVALID_RECTD.top),
        (f64::MAX, f64::MAX)
    );
    assert_eq!(
        (INVALID_RECTD.right, INVALID_RECTD.bottom),
        (f64::MIN, f64::MIN)
    );
    assert!(!INVALID_RECT64.is_valid());
    assert!(!INVALID_RECTD.is_valid());
}

#[test]
fn clipper_offset_default_has_the_cpp_default_arguments() {
    let co = ClipperOffset::default();
    assert_eq!(co.miter_limit(), 2.0);
    assert_eq!(co.arc_tolerance(), 0.0);
    assert!(!co.preserve_collinear());
    assert!(!co.reverse_solution());
}

#[cfg(feature = "using_z")]
#[test]
fn clipper_offset_clear_z_callback_keeps_the_paths() {
    let mut co = ClipperOffset::default();
    for p in [
        mk(&[0, 0, 100, 0, 100, 100, 0, 100]),
        mk(&[50, 50, 150, 50, 150, 150, 50, 150]),
    ] {
        co.add_path(&p, JoinType::Round, EndType::Polygon);
    }
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = calls.clone();
    co.set_z_callback(
        move |_: &Point64, _: &Point64, _: &Point64, _: &Point64, pt: &mut Point64| {
            counter.set(counter.get() + 1);
            pt.z = 777;
        },
    );
    let mut out = Paths64::new();
    co.execute(5.0, &mut out);
    assert_eq!(calls.get(), 2);
    assert_eq!(
        show(&out),
        "[(105,-2,1700)(105,45,777)(152,45,2100)(155,48,2100)(155,152,2200)(152,155,2200)(48,155,1500)(45,152,1500)(45,105,777)(-2,105,1100)(-5,102,1100)(-5,-2,1000)(-2,-5,1000)(102,-5,1700)]"
    );
    co.clear_z_callback();
    co.execute(5.0, &mut out);
    assert_eq!(calls.get(), 2);
    assert_eq!(
        show(&out),
        "[(105,-2,1700)(105,45,0)(152,45,2100)(155,48,2100)(155,152,2200)(152,155,2200)(48,155,1500)(45,152,1500)(45,105,0)(-2,105,1100)(-5,102,1100)(-5,-2,1000)(-2,-5,1000)(102,-5,1700)]"
    );
}

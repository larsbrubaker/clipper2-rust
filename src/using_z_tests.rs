// Tests for the using_z feature (C++ USINGZ equivalent).
// These verify exact behavioral match with the C++ implementation:
// Point z semantics from clipper.core.h, z-callback and vertex z-inheritance
// from clipper.engine.cpp (SetZ), and the ClipperD descaling proxy from
// clipper.engine.h (ZCB).

use crate::clipper::{
    make_path64, make_path_z, make_path_zd, poly_tree_to_paths64, poly_tree_to_paths_d,
};
use crate::core::{get_line_intersect_pt, mid_point, transform_paths, Point64, PointD};
use crate::engine::ClipType;
use crate::engine_public::{Clipper64, ClipperD, PolyTree64, PolyTreeD};
use crate::{FillRule, Paths64, PathsD};
use std::panic::{catch_unwind, AssertUnwindSafe};

// ----------------------------------------------------------------------------
// Point z semantics (clipper.core.h)
// ----------------------------------------------------------------------------

#[test]
fn test_point_equality_ignores_z() {
    // C++ operator== compares only x and y under USINGZ
    let a = Point64::new_z(10, 20, 5);
    let b = Point64::new_z(10, 20, 99);
    assert_eq!(a, b);
    assert_ne!(a, Point64::new_z(10, 21, 5));
}

#[test]
fn test_point_arithmetic_zeroes_z() {
    // C++ operator+/-/unary- construct via Point(x, y), which zeroes z
    let a = Point64::new_z(10, 20, 5);
    let b = Point64::new_z(1, 2, 7);
    assert_eq!(a.add_point(b).z, 0);
    assert_eq!(a.sub_point(b).z, 0);
    assert_eq!(a.negate().z, 0);
    // mid_point also constructs via Point(x, y)
    assert_eq!(mid_point(a, b).z, 0);
}

#[test]
fn test_point_scale_preserves_z() {
    // C++ operator* is the one arithmetic op that carries z through
    let a = PointD::new_z(10.0, 20.0, 5);
    let s: PointD = a.scale(2.0f64);
    assert_eq!(s.z, 5);
}

#[test]
fn test_line_intersect_pt_zeroes_z() {
    // C++ GetLineIntersectPt explicitly writes ip.z = 0
    let mut ip = Point64::new_z(0, 0, 77);
    let found = get_line_intersect_pt(
        Point64::new(0, 0),
        Point64::new(10, 10),
        Point64::new(0, 10),
        Point64::new(10, 0),
        &mut ip,
    );
    assert!(found);
    assert_eq!(ip.z, 0);
}

#[test]
fn test_make_path_z() {
    let path = make_path_z(&[1, 2, 3, 4, 5, 6]);
    assert_eq!(path.len(), 2);
    assert_eq!((path[0].x, path[0].y, path[0].z), (1, 2, 3));
    assert_eq!((path[1].x, path[1].y, path[1].z), (4, 5, 6));
}

#[test]
fn test_make_path_zd() {
    // C++ MakePathZD truncates the z double with static_cast<int64_t>
    let path = make_path_zd(&[1.5, 2.5, 3.9, 4.5, 5.5, -6.9]);
    assert_eq!(path.len(), 2);
    assert_eq!(path[0].z, 3);
    assert_eq!(path[1].z, -6);
}

// ----------------------------------------------------------------------------
// Execute cleans up however it exits (clipper.engine.h CleanUpOnExit)
// ----------------------------------------------------------------------------

/// the payload of the z callback's panic
struct ZCallbackPanic;

#[test]
fn test_execute_after_z_callback_throws() {
    // a clipper must be left clean when a panic escapes execute
    let subject = vec![
        make_path64(&[0, 0, 100, 0, 100, 100, 0, 100]),
        make_path64(&[50, 50, 150, 50, 150, 150, 50, 150]),
    ];
    let clip = vec![make_path64(&[20, -10, 80, -10, 80, 200, 20, 200])];

    let mut fresh = Clipper64::new();
    fresh.add_subject(&subject);
    fresh.add_clip(&clip);
    let mut expected = Paths64::new();
    fresh.execute(ClipType::Xor, FillRule::NonZero, &mut expected, None);

    let mut clipper = Clipper64::new();
    clipper.add_subject(&subject);
    clipper.add_clip(&clip);
    let mut calls = 0;
    clipper.set_z_callback(move |_, _, _, _, _| {
        calls += 1;
        if calls == 3 {
            std::panic::panic_any(ZCallbackPanic);
        }
    });
    let mut solution = Paths64::new();
    let result = catch_unwind(AssertUnwindSafe(|| {
        clipper.execute(ClipType::Xor, FillRule::NonZero, &mut solution, None)
    }));
    // the callback's own panic, as C++ expects its std::runtime_error
    let payload = result.expect_err("the third z callback panics");
    assert!(payload.downcast_ref::<ZCallbackPanic>().is_some());

    clipper.clear_z_callback();
    clipper.execute(ClipType::Xor, FillRule::NonZero, &mut solution, None);
    assert_eq!(solution, expected);
    assert_eq!(xyz(&solution), two_squares_xor_clip());
}

/// Exact C++ 0812644 output of the Xor the panic tests retry: the same four
/// paths from all four execute overloads (all root children in the trees)
fn two_squares_xor_clip() -> Vec<Vec<(i64, i64, i64)>> {
    [
        &[50, 150, 80, 150, 80, 200, 20, 200, 20, 100, 50, 100][..],
        &[100, 50, 150, 50, 150, 150, 80, 150, 80, 0, 100, 0],
        &[20, 100, 0, 100, 0, 0, 20, 0],
        &[80, 0, 20, 0, 20, -10, 80, -10],
    ]
    .iter()
    .map(|path| path.chunks(2).map(|c| (c[0], c[1], 0)).collect())
    .collect()
}

#[test]
fn test_execute_tree_and_clipper_d_after_z_callback_panics() {
    // the same guard covers Clipper64::execute_tree and both ClipperD executes
    let subject = vec![
        make_path64(&[0, 0, 100, 0, 100, 100, 0, 100]),
        make_path64(&[50, 50, 150, 50, 150, 150, 50, 150]),
    ];
    let clip = vec![make_path64(&[20, -10, 80, -10, 80, 200, 20, 200])];
    let panic_at_third = || {
        let mut calls = 0;
        move || {
            calls += 1;
            if calls == 3 {
                panic!("Z callback");
            }
        }
    };

    let tree_of = |clipper: &mut Clipper64| {
        let (mut tree, mut open) = (PolyTree64::new(), Paths64::new());
        clipper.execute_tree(ClipType::Xor, FillRule::NonZero, &mut tree, &mut open);
        poly_tree_to_paths64(&tree)
    };
    let mut fresh = Clipper64::new();
    fresh.add_subject(&subject);
    fresh.add_clip(&clip);
    let expected = tree_of(&mut fresh);
    let mut clipper = Clipper64::new();
    clipper.add_subject(&subject);
    clipper.add_clip(&clip);
    let mut hit = panic_at_third();
    clipper.set_z_callback(move |_, _, _, _, _| hit());
    assert!(catch_unwind(AssertUnwindSafe(|| tree_of(&mut clipper))).is_err());
    clipper.clear_z_callback();
    assert_eq!(tree_of(&mut clipper), expected);
    let (mut tree, mut open) = (PolyTree64::new(), Paths64::new());
    clipper.execute_tree(ClipType::Xor, FillRule::NonZero, &mut tree, &mut open);
    assert!(open.is_empty());
    assert_eq!(tree.root().count(), 4);
    assert!(tree
        .root()
        .children()
        .iter()
        .all(|&c| tree.nodes[c].count() == 0));
    assert_eq!(xyz(&poly_tree_to_paths64(&tree)), two_squares_xor_clip());

    let subject_d: PathsD = transform_paths(&subject);
    let clip_d: PathsD = transform_paths(&clip);
    let paths_of = |clipper: &mut ClipperD| {
        let mut solution = PathsD::new();
        clipper.execute(ClipType::Xor, FillRule::NonZero, &mut solution, None);
        solution
    };
    let tree_d_of = |clipper: &mut ClipperD| {
        let (mut tree, mut open) = (PolyTreeD::new(), PathsD::new());
        clipper.execute_tree(ClipType::Xor, FillRule::NonZero, &mut tree, &mut open);
        poly_tree_to_paths_d(&tree)
    };
    let new_d = || {
        let mut clipper = ClipperD::new(2);
        clipper.add_subject(&subject_d);
        clipper.add_clip(&clip_d);
        clipper
    };
    let (expected_d, expected_tree_d) = (paths_of(&mut new_d()), tree_d_of(&mut new_d()));
    for use_tree in [false, true] {
        let mut clipper = new_d();
        let mut hit = panic_at_third();
        clipper.set_z_callback(move |_, _, _, _, _| hit());
        let run = |clipper: &mut ClipperD| {
            if use_tree {
                tree_d_of(clipper)
            } else {
                paths_of(clipper)
            }
        };
        assert!(catch_unwind(AssertUnwindSafe(|| run(&mut clipper))).is_err());
        clipper.clear_z_callback();
        let expected = if use_tree {
            &expected_tree_d
        } else {
            &expected_d
        };
        assert_eq!(&run(&mut clipper), expected);
        let cpp: Vec<Vec<(f64, f64, i64)>> = two_squares_xor_clip()
            .iter()
            .map(|path| {
                path.iter()
                    .map(|&(x, y, z)| (x as f64, y as f64, z))
                    .collect()
            })
            .collect();
        assert_eq!(xyz_d(&run(&mut clipper)), cpp);
        if use_tree {
            let (mut tree, mut open) = (PolyTreeD::new(), PathsD::new());
            clipper.execute_tree(ClipType::Xor, FillRule::NonZero, &mut tree, &mut open);
            assert!(open.is_empty());
            assert_eq!(tree.root().count(), 4);
            assert!(tree
                .root()
                .children()
                .iter()
                .all(|&c| tree.nodes[c].count() == 0));
        }
    }
}

#[test]
fn test_clear_z_callback_unregisters() {
    let subject = pentagram();
    let mut c64 = Clipper64::new();
    c64.add_subject(&subject);
    c64.set_z_callback(|_, _, _, _, _| panic!("cleared callback was called"));
    c64.clear_z_callback();
    let mut solution = Paths64::new();
    assert!(c64.execute(ClipType::Union, FillRule::NonZero, &mut solution, None));
    assert!(solution.iter().flatten().all(|pt| pt.z == 0));

    let mut cd = ClipperD::new(2);
    cd.add_subject(&transform_paths(&subject));
    cd.set_z_callback(|_, _, _, _, _| panic!("cleared callback was called"));
    cd.clear_z_callback();
    let mut solution = PathsD::new();
    assert!(cd.execute(ClipType::Union, FillRule::NonZero, &mut solution, None));
    assert!(solution.iter().flatten().all(|pt| pt.z == 0));
}

fn xyz(paths: &Paths64) -> Vec<Vec<(i64, i64, i64)>> {
    paths
        .iter()
        .map(|path| path.iter().map(|p| (p.x, p.y, p.z)).collect())
        .collect()
}

fn xyz_d(paths: &PathsD) -> Vec<Vec<(f64, f64, i64)>> {
    paths
        .iter()
        .map(|path| path.iter().map(|p| (p.x, p.y, p.z)).collect())
        .collect()
}

#[test]
fn test_panic_during_sweep_keeps_previous_outputs() {
    // C++ 0812644 clears these outputs only after the sweep succeeds
    // (Clipper64's flat paths are the exception, cleared on entry)
    let subject = vec![make_path64(&[0, 0, 100, 0, 100, 100, 0, 100])];
    let clip = vec![make_path64(&[20, -10, 80, -10, 80, 200, 20, 200])];
    let seed = vec![make_path64(&[1, 2, 3, 4, 5, 6])];
    let seed_d: PathsD = transform_paths(&seed);
    let new_64 = || {
        let mut c = Clipper64::new();
        c.add_subject(&subject);
        c.add_clip(&clip);
        c.set_z_callback(|_, _, _, _, _| panic!("Z callback"));
        c
    };
    let new_d = || {
        let mut c = ClipperD::new(2);
        c.add_subject(&transform_paths(&subject));
        c.add_clip(&transform_paths(&clip));
        c.set_z_callback(|_, _, _, _, _| panic!("Z callback"));
        c
    };

    let (mut closed, mut open) = (seed.clone(), seed.clone());
    assert!(catch_unwind(AssertUnwindSafe(|| new_64().execute(
        ClipType::Intersection,
        FillRule::NonZero,
        &mut closed,
        Some(&mut open)
    )))
    .is_err());
    assert!(closed.is_empty() && open.is_empty());

    let mut tree = PolyTree64::new();
    tree.add_child(0, seed[0].clone());
    let mut open = seed.clone();
    assert!(catch_unwind(AssertUnwindSafe(|| new_64().execute_tree(
        ClipType::Intersection,
        FillRule::NonZero,
        &mut tree,
        &mut open
    )))
    .is_err());
    assert_eq!(xyz(&poly_tree_to_paths64(&tree)), xyz(&seed));
    assert_eq!(xyz(&open), xyz(&seed));

    let (mut closed, mut open) = (seed_d.clone(), seed_d.clone());
    assert!(catch_unwind(AssertUnwindSafe(|| new_d().execute(
        ClipType::Intersection,
        FillRule::NonZero,
        &mut closed,
        Some(&mut open)
    )))
    .is_err());
    assert_eq!(xyz_d(&closed), xyz_d(&seed_d));
    assert_eq!(xyz_d(&open), xyz_d(&seed_d));

    let mut tree = PolyTreeD::new();
    tree.set_scale(0.25);
    tree.add_child(0, seed_d[0].clone());
    let mut open = seed_d.clone();
    assert!(catch_unwind(AssertUnwindSafe(|| new_d().execute_tree(
        ClipType::Intersection,
        FillRule::NonZero,
        &mut tree,
        &mut open
    )))
    .is_err());
    assert_eq!(tree.root().scale(), 0.25);
    assert_eq!(xyz_d(&poly_tree_to_paths_d(&tree)), xyz_d(&seed_d));
    assert_eq!(xyz_d(&open), xyz_d(&seed_d));
}

#[test]
fn test_panic_during_building_keeps_emitted_paths() {
    // the 9th and last callback comes from splitting a self-intersection while
    // the output is built; C++ 733d8da has by then handed over one square and
    // the open line
    let subject = vec![
        make_path64(&[18, 3, 7, 5, 0, 11, 12, 10]),
        make_path64(&[19, 17, 4, 14, 10, 3]),
        make_path64(&[100, 100, 110, 100, 110, 110, 100, 110]),
    ];
    let open_subject = vec![make_path64(&[120, 101, 130, 101])];
    let clip = vec![
        make_path64(&[16, 10, 5, 11, 12, 7]),
        make_path64(&[80, 80, 140, 80, 140, 140, 80, 140]),
    ];
    let square = vec![vec![
        (110, 110, 0),
        (100, 110, 0),
        (100, 100, 0),
        (110, 100, 0),
    ]];
    let line = vec![vec![(120, 101, 0), (130, 101, 0)]];
    // ClipperD(2) scales by 128, so dividing by 128 gives the same sweep
    let down = |paths: &Paths64| -> PathsD {
        paths
            .iter()
            .map(|path| {
                path.iter()
                    .map(|p| PointD::new_z(p.x as f64 / 128.0, p.y as f64 / 128.0, p.z))
                    .collect()
            })
            .collect()
    };
    let square_d = down(&vec![make_path64(&[
        110, 110, 100, 110, 100, 100, 110, 100,
    ])]);
    let line_d = down(&open_subject);
    let panic_at_ninth = || {
        let mut calls = 0;
        move || {
            calls += 1;
            if calls == 9 {
                panic!("Z callback");
            }
        }
    };

    for use_tree in [false, true] {
        let mut c = Clipper64::new();
        c.add_subject(&subject);
        c.add_open_subject(&open_subject);
        c.add_clip(&clip);
        let mut hit = panic_at_ninth();
        c.set_z_callback(move |_, _, _, _, _| hit());
        let (mut closed, mut tree, mut open) = (Paths64::new(), PolyTree64::new(), Paths64::new());
        let (ct, fr) = (ClipType::Intersection, FillRule::EvenOdd);
        assert!(catch_unwind(AssertUnwindSafe(|| if use_tree {
            c.execute_tree(ct, fr, &mut tree, &mut open)
        } else {
            c.execute(ct, fr, &mut closed, Some(&mut open))
        }))
        .is_err());
        if use_tree {
            closed = poly_tree_to_paths64(&tree);
        }
        assert_eq!(xyz(&closed), square, "tree: {}", use_tree);
        assert_eq!(xyz(&open), line, "tree: {}", use_tree);

        let mut c = ClipperD::new(2);
        c.add_subject(&down(&subject));
        c.add_open_subject(&down(&open_subject));
        c.add_clip(&down(&clip));
        let mut hit = panic_at_ninth();
        c.set_z_callback(move |_, _, _, _, _| hit());
        let (mut closed, mut tree, mut open) = (PathsD::new(), PolyTreeD::new(), PathsD::new());
        assert!(catch_unwind(AssertUnwindSafe(|| if use_tree {
            c.execute_tree(ct, fr, &mut tree, &mut open)
        } else {
            c.execute(ct, fr, &mut closed, Some(&mut open))
        }))
        .is_err());
        if use_tree {
            assert_eq!(tree.root().scale(), 1.0 / 128.0);
            closed = poly_tree_to_paths_d(&tree);
        }
        assert_eq!(xyz_d(&closed), xyz_d(&square_d), "tree: {}", use_tree);
        assert_eq!(xyz_d(&open), xyz_d(&line_d), "tree: {}", use_tree);
    }
}

#[test]
fn test_offset_panic_keeps_finished_paths_in_flat_output() {
    // C++ 0812644 offsets straight into the caller's paths
    let mut offset = ClipperOffset::new_default();
    offset.add_paths(
        &vec![
            vec![Point64::new_z(0, 0, 1)],
            vec![Point64::new_z(100, 100, 2)],
        ],
        JoinType::Square,
        EndType::Polygon,
    );
    offset.set_delta_callback(Some(Box::new(|path, _, _, _| {
        assert!(path[0].x == 0, "delta callback");
        10.0
    })));
    let mut solution = vec![make_path64(&[1, 2, 3, 4, 5, 6])];
    assert!(catch_unwind(AssertUnwindSafe(|| offset.execute(1.0, &mut solution))).is_err());
    assert_eq!(
        xyz(&solution),
        vec![vec![(-10, -10, 1), (10, -10, 1), (10, 10, 1), (-10, 10, 1)]]
    );
}

// ----------------------------------------------------------------------------
// Engine z-callback (clipper.engine.cpp SetZ / IntersectEdges)
// ----------------------------------------------------------------------------

/// Self-intersecting pentagram from the C++ UsingZ example: NonZero union
/// produces one outer ring whose 5 crossing points are new intersections
/// (callback fires) and whose 5 tips are original vertices (callback does not).
fn pentagram() -> Paths64 {
    vec![make_path64(&[100, 50, 10, 79, 65, 2, 65, 98, 10, 21])]
}

#[test]
fn test_z_callback_fires_at_intersections_64() {
    let mut c = Clipper64::new();
    c.add_subject(&pentagram());
    c.set_z_callback(|_, _, _, _, pt| pt.z = 1);
    let mut solution = Paths64::new();
    c.execute(ClipType::Union, FillRule::NonZero, &mut solution, None);

    assert_eq!(solution.len(), 1);
    assert_eq!(solution[0].len(), 10);
    let flagged = solution[0].iter().filter(|pt| pt.z == 1).count();
    let unflagged = solution[0].iter().filter(|pt| pt.z == 0).count();
    assert_eq!(
        flagged, 5,
        "each pentagram crossing must invoke the callback"
    );
    assert_eq!(unflagged, 5, "original tips must keep their input z");
}

#[test]
fn test_z_callback_receives_edge_vertices_64() {
    // Every callback invocation passes the four defining edge vertices; for
    // the pentagram all of them are original input vertices, so each must
    // match an input point exactly.
    let subject = pentagram();
    let inputs = subject[0].clone();
    let mut c = Clipper64::new();
    c.add_subject(&subject);
    c.set_z_callback(move |e1b, e1t, e2b, e2t, pt| {
        for v in [e1b, e1t, e2b, e2t] {
            assert!(
                inputs.iter().any(|p| p == v),
                "callback edge vertex {},{} is not an input vertex",
                v.x,
                v.y
            );
        }
        pt.z = 1;
    });
    let mut solution = Paths64::new();
    c.execute(ClipType::Union, FillRule::NonZero, &mut solution, None);
    assert_eq!(solution[0].iter().filter(|pt| pt.z == 1).count(), 5);
}

#[test]
fn test_default_z_used_when_no_vertex_matches() {
    // C++ SetZ assigns DefaultZ when the intersection matches no edge vertex,
    // and it does so before the callback runs; a no-op callback preserves it.
    let mut c = Clipper64::new();
    c.base.default_z = 42;
    c.add_subject(&pentagram());
    c.set_z_callback(|_, _, _, _, _| {});
    let mut solution = Paths64::new();
    c.execute(ClipType::Union, FillRule::NonZero, &mut solution, None);
    let flagged = solution[0].iter().filter(|pt| pt.z == 42).count();
    assert_eq!(flagged, 5, "unmatched intersections must receive default_z");
}

#[test]
fn test_z_inheritance_from_matching_vertex() {
    // When the intersection coincides with an edge vertex, SetZ inherits that
    // vertex's z (checking subject edges before clip edges). The clip square's
    // corner (50,50) lies inside the subject and its corners (50,0)/(0,50)
    // style crossings land exactly on clip vertices here: subject and clip
    // share the vertex (100, 100), which is also an intersection of the two
    // boundaries, so the output point there must carry the subject's z.
    let subject = vec![make_path_z(&[0, 0, 7, 100, 0, 7, 100, 100, 7, 0, 100, 7])];
    let clip = vec![make_path_z(&[
        50, 50, 9, 150, 50, 9, 150, 150, 9, 50, 150, 9,
    ])];
    let mut c = Clipper64::new();
    c.add_subject(&subject);
    c.add_clip(&clip);
    // no-op callback: the z visible in the solution is whatever SetZ assigned
    c.set_z_callback(|_, _, _, _, _| {});
    let mut solution = Paths64::new();
    c.execute(
        ClipType::Intersection,
        FillRule::NonZero,
        &mut solution,
        None,
    );

    assert_eq!(solution.len(), 1);
    // Solution is the square (50,50)-(100,100). The two boundary crossings
    // (100,50) and (50,100) match no input vertex -> default_z (0). The
    // corners (100,100) and (50,50) are original vertices carried through
    // from subject (z=7) and clip (z=9) respectively.
    for pt in &solution[0] {
        match (pt.x, pt.y) {
            (100, 100) => assert_eq!(pt.z, 7, "subject corner keeps subject z"),
            (50, 50) => assert_eq!(pt.z, 9, "clip corner keeps clip z"),
            (100, 50) | (50, 100) => assert_eq!(pt.z, 0, "crossings get default_z"),
            other => panic!("unexpected solution vertex {:?}", other),
        }
    }
}

#[test]
fn test_z_callback_fires_for_xor() {
    // Regression for the IntersectEdges Xor arm: C++ captures the
    // AddLocalMinPoly result and calls SetZ on it (clipper.engine.cpp
    // ClipType::Xor case); the port originally discarded it.
    let subject = vec![
        make_path64(&[0, 0, 100, 0, 100, 100, 0, 100]),
        make_path64(&[50, 50, 150, 50, 150, 150, 50, 150]),
    ];
    let mut c = Clipper64::new();
    c.add_subject(&subject);
    c.set_z_callback(|_, _, _, _, pt| pt.z = 1);
    let mut solution = Paths64::new();
    c.execute(ClipType::Xor, FillRule::EvenOdd, &mut solution, None);

    // The two boundary crossings (100,50) and (50,100) each appear in two
    // rings of the Xor result; every occurrence must have been flagged.
    let mut crossings = 0;
    for path in &solution {
        for pt in path {
            if (pt.x, pt.y) == (100, 50) || (pt.x, pt.y) == (50, 100) {
                assert_eq!(pt.z, 1, "crossing {},{} missed the callback", pt.x, pt.y);
                crossings += 1;
            }
        }
    }
    assert_eq!(crossings, 4);
}

// ----------------------------------------------------------------------------
// ClipperD descaling proxy (clipper.engine.h ZCB)
// ----------------------------------------------------------------------------

#[test]
fn test_clipper_d_callback_sees_descaled_coordinates() {
    let subject: PathsD = vec![crate::clipper::make_path_d(&[
        100.0, 50.0, 10.0, 79.0, 65.0, 2.0, 65.0, 98.0, 10.0, 21.0,
    ])];
    let mut c = ClipperD::new(2);
    c.add_subject(&subject);
    c.set_z_callback(|e1b, e1t, e2b, e2t, pt| {
        // With precision 2 the engine works on x100 coordinates; the proxy
        // must descale them back to the caller's space before invoking us.
        for v in [e1b, e1t, e2b, e2t] {
            assert!(
                v.x <= 100.0 && v.y <= 100.0,
                "coordinate not descaled: {},{}",
                v.x,
                v.y
            );
        }
        pt.z = 1;
    });
    let mut solution = PathsD::new();
    c.execute(ClipType::Union, FillRule::NonZero, &mut solution, None);

    // build_path_d_from_outpt must preserve z through the f64 conversion
    assert_eq!(solution.len(), 1);
    assert_eq!(solution[0].iter().filter(|pt| pt.z == 1).count(), 5);
}

// ----------------------------------------------------------------------------
// ClipperOffset z preservation (clipper.offset.cpp USINGZ sites)
// ----------------------------------------------------------------------------

use crate::clipper::inflate_paths_64;
use crate::offset::{ClipperOffset, EndType, JoinType};

/// Square with the same z on every vertex.
fn square_z(z: i64) -> Paths64 {
    vec![make_path_z(&[0, 0, z, 100, 0, z, 100, 100, z, 0, 100, z])]
}

fn assert_all_z(solution: &Paths64, expected: i64) {
    assert!(!solution.is_empty());
    for path in solution {
        for pt in path {
            assert_eq!(
                pt.z, expected,
                "offset point {},{} lost its z (got {})",
                pt.x, pt.y, pt.z
            );
        }
    }
}

#[test]
fn test_offset_single_point_round_preserves_z() {
    // C++ DoGroupOffset copies pt.z onto every vertex of the built circle
    let mut co = ClipperOffset::new_default();
    co.add_path(
        &make_path_z(&[10, 10, 9]),
        JoinType::Round,
        EndType::Polygon,
    );
    let mut solution = Paths64::new();
    co.execute(5.0, &mut solution);
    assert_all_z(&solution, 9);
}

#[test]
fn test_offset_single_point_square_preserves_z() {
    // C++ DoGroupOffset copies pt.z onto every vertex of the built square
    let mut co = ClipperOffset::new_default();
    co.add_path(
        &make_path_z(&[10, 10, 9]),
        JoinType::Miter,
        EndType::Polygon,
    );
    let mut solution = Paths64::new();
    co.execute(5.0, &mut solution);
    assert_all_z(&solution, 9);
}

#[test]
fn test_inflate_polygon_round_preserves_z() {
    // GetPerpendic and both DoRound emit sites carry the source vertex z
    let solution = inflate_paths_64(
        &square_z(5),
        10.0,
        JoinType::Round,
        EndType::Polygon,
        2.0,
        0.0,
    );
    assert_all_z(&solution, 5);
}

#[test]
fn test_inflate_polygon_miter_preserves_z() {
    // DoMiter carries path[j].z into the miter point
    let solution = inflate_paths_64(
        &square_z(7),
        10.0,
        JoinType::Miter,
        EndType::Polygon,
        2.0,
        0.0,
    );
    assert_all_z(&solution, 7);
}

#[test]
fn test_inflate_polygon_bevel_preserves_z() {
    // DoBevel carries path[j].z into both bevel points
    let solution = inflate_paths_64(
        &square_z(7),
        10.0,
        JoinType::Bevel,
        EndType::Polygon,
        2.0,
        0.0,
    );
    assert_all_z(&solution, 7);
}

#[test]
fn test_offsets_square_join_keeps_z() {
    // a square join's two corner vertices are built from one input vertex, so both must keep its z
    let square = make_path_z(&[0, 0, 1, 100, 0, 2, 100, 100, 3, 0, 100, 4]);
    let solution = inflate_paths_64(
        &vec![square.clone()],
        10.0,
        JoinType::Square,
        EndType::Polygon,
        2.0,
        0.0,
    );
    assert_eq!(solution.len(), 1);
    assert_eq!(solution[0].len(), 8);

    for pt in &solution[0] {
        let corner = if pt.x < 50 {
            if pt.y < 50 {
                square[0]
            } else {
                square[3]
            }
        } else if pt.y < 50 {
            square[1]
        } else {
            square[2]
        };
        assert_eq!(pt.z, corner.z, "{},{}", pt.x, pt.y);
    }
}

#[test]
fn test_inflate_open_path_round_preserves_z() {
    // Open-path caps are emitted via GetPerpendic/DoRound, which carry z
    let subject = vec![make_path_z(&[0, 0, 4, 100, 0, 4])];
    let solution = inflate_paths_64(&subject, 10.0, JoinType::Round, EndType::Round, 2.0, 0.0);
    assert_all_z(&solution, 4);
}

#[test]
fn test_offset_union_inherits_z_at_crossings() {
    // Two squares that overlap once inflated: the finishing union creates
    // intersection points, and ClipperOffset::ZCB inherits z when the edges
    // on both sides agree (bot1.z == bot2.z), with no user callback needed.
    // The second square is offset vertically so the inflated boundaries
    // genuinely cross mid-edge (aligned squares would merge via collinear
    // horizontal joins, which never create intersection events).
    let subject = vec![
        make_path_z(&[0, 0, 3, 50, 0, 3, 50, 50, 3, 0, 50, 3]),
        make_path_z(&[110, 40, 3, 160, 40, 3, 160, 90, 3, 110, 90, 3]),
    ];
    let solution = inflate_paths_64(&subject, 40.0, JoinType::Miter, EndType::Polygon, 2.0, 0.0);
    assert_eq!(
        solution.len(),
        1,
        "inflated squares must merge into one path"
    );
    assert_all_z(&solution, 3);
}

#[test]
fn test_offset_user_z_callback_fires_at_crossings() {
    // With z-less input the ZCB inheritance finds nothing (all z are 0), so
    // it forwards to the user callback, exactly like C++ zCallback64_.
    let subject = vec![
        make_path64(&[0, 0, 50, 0, 50, 50, 0, 50]),
        make_path64(&[110, 40, 160, 40, 160, 90, 110, 90]),
    ];
    let mut co = ClipperOffset::new_default();
    co.set_z_callback(|_, _, _, _, pt| pt.z = 99);
    co.add_paths(&subject, JoinType::Miter, EndType::Polygon);
    let mut solution = Paths64::new();
    co.execute(40.0, &mut solution);

    assert_eq!(
        solution.len(),
        1,
        "inflated squares must merge into one path"
    );
    let flagged = solution.iter().flatten().filter(|pt| pt.z == 99).count();
    assert!(
        flagged > 0,
        "union crossings must invoke the user z callback"
    );
}

#[test]
fn test_cpp_parity_single_point_open_path_clipper_d_z() {
    // exact C++ 0812644 output: the point made at the touching vertex has z 0
    let subjects = vec![make_path_zd(&[
        29.0, 14.5, 11.0, 26.5, 15.5, 12.0, 14.0, 20.5, 13.0,
    ])];
    let open_subjects = vec![make_path_zd(&[
        26.0, 28.0, 21.0, 26.0, 15.5, 22.0, 28.0, 18.0, 23.0,
    ])];
    let mut clipper = ClipperD::new(0);
    clipper.add_subject(&subjects);
    clipper.add_open_subject(&open_subjects);
    let (mut closed, mut open) = (PathsD::new(), PathsD::new());
    assert!(clipper.execute(
        ClipType::Union,
        FillRule::EvenOdd,
        &mut closed,
        Some(&mut open)
    ));
    let xyz: Vec<Vec<(f64, f64, i64)>> = open
        .iter()
        .map(|path| path.iter().map(|p| (p.x, p.y, p.z)).collect())
        .collect();
    assert_eq!(
        xyz,
        vec![
            vec![(26.0, 28.0, 21), (26.0, 15.5, 0)],
            vec![(26.0, 15.5, 0), (28.0, 18.0, 23)],
            vec![(26.0, 15.5, 0)],
        ]
    );
}

// ----------------------------------------------------------------------------
// Offset orientation (exact C++ 64a9ecc output, with z)
// ----------------------------------------------------------------------------

#[test]
fn test_offset_reversed_group_keeps_z() {
    let square = make_path_z(&[0, 0, 1, 0, 100, 2, 100, 100, 3, 100, 0, 4]);
    let mut co = ClipperOffset::new_default();
    co.add_path(&square, JoinType::Miter, EndType::Polygon);
    let mut solution = Paths64::new();
    co.execute(10.0, &mut solution);
    assert_eq!(
        xyz(&solution),
        vec![vec![
            (110, 110, 3),
            (-10, 110, 2),
            (-10, -10, 1),
            (110, -10, 4)
        ]]
    );
    co.execute(0.0, &mut solution);
    assert_eq!(
        xyz(&solution),
        vec![vec![(100, 100, 3), (0, 100, 2), (0, 0, 1), (100, 0, 4)]]
    );
}

#[test]
fn test_offset_keep_grown_regions_z() {
    // the union that keeps what grew installs the same z callbacks as the finishing union
    let line = make_path_z(&[0, 0, 3, 100, 0, 4]);
    let callback = || -> crate::offset::DeltaCallback64 {
        Box::new(|_, _, j, _| if j == 0 { -20.0 } else { 10.0 })
    };
    let mut co = ClipperOffset::new_default();
    co.add_path(&line, JoinType::Miter, EndType::Polygon);
    let mut solution = Paths64::new();
    co.execute_with_callback(callback(), &mut solution);
    assert_eq!(
        xyz(&solution),
        vec![vec![(110, 10, 4), (67, 0, 3), (110, -10, 4)]]
    );

    let mut co = ClipperOffset::new_default();
    co.set_z_callback(|_, _, _, _, pt| pt.z = 99);
    co.add_path(
        &make_path64(&[0, 0, 100, 0]),
        JoinType::Miter,
        EndType::Polygon,
    );
    co.execute_with_callback(callback(), &mut solution);
    assert_eq!(
        xyz(&solution),
        vec![vec![(110, 10, 0), (67, 0, 99), (110, -10, 0)]]
    );
}

// From TestPolygons.cpp - TestZCallbackAtCrossingJoin (PolyClipping/Clipper2#16)
#[test]
fn test_z_callback_at_crossing_join() {
    // (2,2) is created by CheckJoinRight after the crossing of subject (2,3)-(0,0) and clip
    // (0,5)-(3,0)
    let subject = vec![
        make_path_z(&[0, 2, 1, 2, 3, 2, 0, 0, 3]),
        make_path_z(&[0, 5, 4, 3, 3, 5, 0, 0, 6]),
    ];
    let clip = vec![make_path_z(&[3, 0, 7, 2, 4, 8, 0, 5, 9])];

    let mut clipper = Clipper64::new();
    clipper.set_z_callback(|e1bot, e1top, e2bot, e2top, pt| {
        pt.z = e1bot.z * 1000 + e1top.z * 100 + e2bot.z * 10 + e2top.z;
    });
    clipper.add_subject(&subject);
    clipper.add_clip(&clip);
    let mut solution = Paths64::new();
    clipper.execute(
        ClipType::Intersection,
        FillRule::NonZero,
        &mut solution,
        None,
    );

    assert_eq!(solution.len(), 1);
    assert_eq!(solution[0], make_path64(&[2, 4, 0, 5, 2, 2]));
    assert_eq!(solution[0][2].z, 2397);
}

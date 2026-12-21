// Copyright 2025 - Clipper2 Rust port
// Ported from C++ tests: TestPolygons.cpp
//
// Tests polygon clipping operations from the Polygons.txt test data file
// (1000 test cases), plus HorzSpikes (#720) and CollinearOnMacOs (#777).

use clipper2_rust::core::*;
use clipper2_rust::engine::ClipType;
use clipper2_rust::engine_public::*;
use clipper2_rust::utils::file_io;

/// The path of a test data file, which must open (as in C++, a missing file
/// fails the test instead of running no cases)
fn test_data_path(name: &str) -> String {
    let path = format!("{}/tests/data/{}", env!("CARGO_MANIFEST_DIR"), name);
    if let Err(error) = std::fs::File::open(&path) {
        panic!("cannot open {}: {}", path, error);
    }
    path
}

fn is_in_list(num: usize, list: &[usize]) -> bool {
    list.contains(&num)
}

#[test]
fn test_multiple_polygons() {
    let path = test_data_path("Polygons.txt");
    let start_num = 1usize;
    let end_num = 1000usize;
    let mut test_number = start_num;
    let mut failures: Vec<String> = Vec::new();

    while test_number <= end_num {
        let data = match file_io::load_test_num(&path, test_number) {
            Some(d) => d,
            None => break,
        };

        // Check Paths64 solutions
        let mut c = Clipper64::new();
        c.add_subject(&data.subj);
        c.add_open_subject(&data.subj_open);
        c.add_clip(&data.clip);
        let mut solution = Paths64::new();
        let mut solution_open = Paths64::new();
        c.execute(
            data.clip_type,
            data.fill_rule,
            &mut solution,
            Some(&mut solution_open),
        );

        let measured_area = area_paths(&solution) as i64;
        let measured_count = (solution.len() + solution_open.len()) as i64;

        // Check the polytree variant too
        let mut solution_polytree = PolyTree64::new();
        let mut solution_polytree_open = Paths64::new();
        let mut clipper_polytree = Clipper64::new();
        clipper_polytree.add_subject(&data.subj);
        clipper_polytree.add_open_subject(&data.subj_open);
        clipper_polytree.add_clip(&data.clip);
        clipper_polytree.execute_tree(
            data.clip_type,
            data.fill_rule,
            &mut solution_polytree,
            &mut solution_polytree_open,
        );
        let measured_area_polytree = solution_polytree.area_of(0) as i64;
        let solution_polytree_paths = clipper2_rust::poly_tree_to_paths64(&solution_polytree);
        let measured_count_polytree = solution_polytree_paths.len() as i64;

        let stored_count = data.count;
        let stored_area = data.area;

        // Check polygon counts
        if stored_count > 0 {
            let count_diff = (measured_count - stored_count).abs();
            let count_ok = if is_in_list(
                test_number,
                &[
                    120, 121, 130, 138, 140, 148, 163, 165, 166, 167, 168, 172, 173, 175, 178, 180,
                ],
            ) {
                count_diff <= 5
            } else if is_in_list(test_number, &[126]) {
                count_diff <= 3
            } else if is_in_list(test_number, &[16, 27, 181]) || (120..=184).contains(&test_number)
            {
                count_diff <= 2
            } else if is_in_list(test_number, &[23, 45, 87, 102, 111, 113, 191]) {
                count_diff <= 1
            } else if test_number == 185 {
                // unlike C++, the crate keeps the hole 630,424 643,410 642,409, an input
                // triangle of area 13.5 with two corners a unit apart (PolyClipping/Clipper2#27)
                measured_count == stored_count + 1
            } else {
                measured_count == stored_count
            };
            if !count_ok {
                failures.push(format!(
                    "Test {}: count mismatch (measured={}, stored={}, diff={})",
                    test_number, measured_count, stored_count, count_diff
                ));
            }
        }

        // Check polygon areas
        if stored_area > 0 {
            let measured = measured_area as f64;
            let stored = stored_area as f64;
            let tolerance = if is_in_list(test_number, &[19, 22, 23, 24]) {
                0.5
            } else if test_number == 193 {
                0.2
            } else if test_number == 63 {
                0.1
            } else if test_number == 16 {
                0.075
            } else if test_number == 26 {
                0.05
            } else if is_in_list(
                test_number,
                &[15, 52, 53, 54, 59, 60, 64, 66, 117, 119, 184],
            ) {
                0.02
            } else {
                0.01
            };
            // C++ EXPECT_NEAR: the tolerance scales with the measured area
            let area_ok = (measured - stored).abs() <= tolerance * measured;
            if !area_ok {
                let pct = (measured - stored).abs() / measured * 100.0;
                failures.push(format!(
                    "Test {}: area mismatch (measured={}, stored={}, diff={:.1}%, tol={:.1}%)",
                    test_number,
                    measured_area,
                    stored_area,
                    pct,
                    tolerance * 100.0
                ));
            }
        }

        // Paths vs PolyTree count/area should match
        if measured_count != measured_count_polytree {
            failures.push(format!(
                "Test {}: paths vs polytree count mismatch ({} vs {})",
                test_number, measured_count, measured_count_polytree
            ));
        }
        if measured_area != measured_area_polytree {
            failures.push(format!(
                "Test {}: paths vs polytree area mismatch ({} vs {})",
                test_number, measured_area, measured_area_polytree
            ));
        }

        test_number += 1;
    }

    // Report all failures at once
    assert!(
        failures.is_empty(),
        "{} polygon test failures in {} tests:\n{}",
        failures.len(),
        test_number - start_num,
        failures.join("\n")
    );
}

// ==========================================================================
// From TestPolygons.cpp - TestHorzSpikes (#720)
// ==========================================================================

#[test]
fn test_horz_spikes_issue_720() {
    let mut paths = vec![
        clipper2_rust::make_path64(&[1600, 0, 1600, 100, 2050, 100, 2050, 300, 450, 300, 450, 0]),
        clipper2_rust::make_path64(&[1800, 200, 1800, 100, 1600, 100, 2000, 100, 2000, 200]),
    ];
    let mut c = Clipper64::new();
    c.add_subject(&paths);
    c.execute(ClipType::Union, FillRule::NonZero, &mut paths, None);
    assert!(!paths.is_empty());
}

// ==========================================================================
// From TestPolygons.cpp - TestCollinearOnMacOs (#777)
// ==========================================================================

#[test]
fn test_collinear_on_macos_issue_777() {
    let subject = vec![
        clipper2_rust::make_path64(&[0, -453054451, 0, -433253797, -455550000, 0]),
        clipper2_rust::make_path64(&[0, -433253797, 0, 0, -455550000, 0]),
    ];
    let mut clipper = Clipper64::new();
    clipper.set_preserve_collinear(false);
    clipper.add_subject(&subject);
    let mut solution = Paths64::new();
    let mut solution_open = Paths64::new();
    clipper.execute(
        ClipType::Union,
        FillRule::NonZero,
        &mut solution,
        Some(&mut solution_open),
    );
    assert_eq!(solution.len(), 1);
    assert_eq!(solution[0].len(), 3);
    assert_eq!(is_positive(&subject[0]), is_positive(&solution[0]));
}

// ==========================================================================
// clipper2-rust issue #9 - union of triangles sharing axis-aligned edges
// left a zero-width spur (C++ Clipper2 returns the clean diamond)
// ==========================================================================

#[test]
fn test_union_axis_aligned_triangles_no_spur_issue_9() {
    // A diamond with vertices (+-2,0), (0,+-2), triangulated as two rings
    // around the origin. Several triangle edges lie on the x and y axes.
    let subjects = vec![
        clipper2_rust::make_path64(&[0, 0, 1, 0, 0, 1]),
        clipper2_rust::make_path64(&[1, 0, 2, 0, 0, 2]),
        clipper2_rust::make_path64(&[1, 0, 0, 2, 0, 1]),
        clipper2_rust::make_path64(&[0, 0, 0, 1, -1, 0]),
        clipper2_rust::make_path64(&[0, 1, 0, 2, -2, 0]),
        clipper2_rust::make_path64(&[0, 1, -2, 0, -1, 0]),
        clipper2_rust::make_path64(&[0, 0, -1, 0, 0, -1]),
        clipper2_rust::make_path64(&[-1, 0, -2, 0, 0, -2]),
        clipper2_rust::make_path64(&[-1, 0, 0, -2, 0, -1]),
        clipper2_rust::make_path64(&[0, 0, 0, -1, 1, 0]),
        clipper2_rust::make_path64(&[0, -1, 0, -2, 2, 0]),
        clipper2_rust::make_path64(&[0, -1, 2, 0, 1, 0]),
    ];

    let solution = clipper2_rust::union_subjects_64(&subjects, FillRule::NonZero);
    assert_eq!(solution.len(), 1);
    // C++ Clipper2 returns [(0,2), (-2,0), (0,-2), (2,0)]
    assert_eq!(solution[0].len(), 4, "unexpected spur: {:?}", solution[0]);
    assert_eq!(area(&solution[0]), 8.0);
}

// ==========================================================================
// From TestPolygons.cpp - TestXorDivergingSharedEdges (PolyClipping/Clipper2#13)
// ==========================================================================

#[test]
fn test_xor_diverging_shared_edges() {
    // the paths share edges that diverge at 33889,18931 by less than half a
    // unit for several scanbeams
    let subject = vec![clipper2_rust::make_path64(&[
        97513, 3213, 97542, 3449, 97548, 169199, 97559, 169465, 97626, 170263, 97663, 170547,
        97747, 170984, 97915, 171671, 97999, 171956, 98156, 172387, 98420, 173010, 98536, 173254,
        98766, 173674, 99129, 174259, 99290, 174494, 99585, 174873, 100292, 175675, 133417, 208800,
        133586, 209021, 133442, 209203, 129002, 213655, 128782, 213824, 128600, 213682, 7772,
        92854, 7604, 92634, 7752, 92446, 13507, 86686, 13738, 86509, 14008, 86472, 26760, 86465,
        27036, 86453, 27811, 86385, 28080, 86349, 28535, 86262, 29186, 86101, 29446, 86025, 29917,
        85856, 30530, 85596, 30783, 85475, 31229, 85228, 31842, 84841, 32182, 84600, 32810, 84072,
        33032, 83862, 33342, 83530, 33958, 82797, 34128, 82575, 34408, 82159, 34675, 81711, 34805,
        81471, 35000, 81054, 35259, 80418, 35352, 80157, 35483, 79709, 35634, 79071, 35688, 78786,
        35750, 78289, 35820, 77190, 35816, 24593, 35807, 24353, 35739, 23457, 35684, 23032, 35633,
        22770, 35468, 22076, 35370, 21745, 35176, 21200, 35042, 20881, 34747, 20272, 34566, 19941,
        34037, 19135, 33889, 18931, 33621, 18600, 32723, 17588, 32698, 3608, 32710, 3376, 32737,
        3177, 97246, 3177,
    ])];
    let clip = vec![clipper2_rust::make_path64(&[
        97512, 3212, 97542, 3449, 97548, 169199, 97559, 169465, 97626, 170263, 97663, 170547,
        97747, 170984, 97915, 171671, 97999, 171956, 98156, 172387, 98420, 173010, 98536, 173254,
        98766, 173674, 99129, 174259, 99290, 174494, 99585, 174873, 100292, 175675, 133417, 208800,
        133586, 209021, 133442, 209203, 129002, 213655, 128782, 213824, 128600, 213682, 7772,
        92854, 7604, 92634, 7752, 92446, 13507, 86686, 13738, 86509, 14008, 86472, 26760, 86465,
        27036, 86453, 27811, 86385, 28080, 86349, 28535, 86262, 29186, 86101, 29446, 86025, 29917,
        85856, 30530, 85596, 30783, 85475, 31229, 85228, 31842, 84841, 32182, 84600, 32810, 84072,
        33032, 83862, 33342, 83530, 33958, 82797, 34128, 82575, 34408, 82159, 34675, 81711, 34805,
        81471, 35000, 81054, 35259, 80418, 35352, 80157, 35483, 79709, 35634, 79071, 35688, 78786,
        35750, 78289, 35820, 77190, 35816, 24593, 35807, 24353, 35739, 23457, 35684, 23032, 35633,
        22770, 35468, 22076, 35370, 21745, 35176, 21200, 35042, 20881, 34747, 20272, 34566, 19941,
        34037, 19135, 33889, 18931, 33622, 18601, 33118, 18033, 33040, 17609, 33017, 3570, 33032,
        3337, 33058, 3177, 97246, 3177,
    ])];

    let solution = clipper2_rust::xor_64(&subject, &clip, FillRule::EvenOdd);
    let swapped = clipper2_rust::xor_64(&clip, &subject, FillRule::EvenOdd);
    assert!(!solution.is_empty());
    assert!(!swapped.is_empty());

    for path in solution.iter().chain(&swapped) {
        assert!(is_positive(path), "reversed contour: {:?}", path);
    }
    assert_eq!(area_paths(&solution), area_paths(&swapped));
}

// ==========================================================================
// From TestPolygons.cpp - TestDifferenceRoundsIntersections (PolyClipping/Clipper2#13)
// ==========================================================================

#[test]
fn test_difference_rounds_intersections() {
    // the exact difference has an area of 3.27; truncating its intersection
    // points reversed the only contour to an area of -3.5
    let subject = vec![clipper2_rust::make_path64(&[0, 10, 5, 2, 7, 1])];
    let clip = vec![clipper2_rust::make_path64(&[3, 6, 6, 1, 11, 11])];
    let solution = clipper2_rust::difference_64(&subject, &clip, FillRule::NonZero);

    assert_eq!(solution.len(), 1);
    assert!(is_positive(&solution[0]));
    assert!((area(&solution[0]) - 3.27).abs() <= 1.0);
}

// ==========================================================================
// From TestPolygons.cpp - TestIntersectPointIsNotFused
// ==========================================================================

#[test]
fn test_intersect_point_is_not_fused() {
    // both exact intersections have a coordinate of -100.5, and the tie rounds
    // to even unless the multiply and add are fused into one rounding
    let pt = |x: i64, y: i64| std::hint::black_box(Point64::new(x, y));
    let mut ip = Point64::new(0, 0);
    assert!(get_line_intersect_pt(
        pt(-207, -383),
        pt(350, 194),
        pt(347, 193),
        pt(-206, -384),
        &mut ip
    ));
    assert_eq!(ip, Point64::new(66, -100));
    assert!(get_line_intersect_pt(
        pt(-383, -207),
        pt(194, 350),
        pt(193, 347),
        pt(-384, -206),
        &mut ip
    ));
    assert_eq!(ip, Point64::new(-100, 66));
}

// ==========================================================================
// From TestPolygons.cpp - TestIntersectSnapsToNearbyEnd
// ==========================================================================

#[test]
fn test_intersect_snaps_to_nearby_end() {
    // the lines cross at (0.73, 0.09), which rounds to (1, 0), a unit beside the first segment's
    // start, and that start lies within half a unit of the second segment
    let mut ip = Point64::new(0, 0);
    assert!(get_line_intersect_pt(
        Point64::new(0, 0),
        Point64::new(8, 1),
        Point64::new(-12, 2),
        Point64::new(8, -1),
        &mut ip
    ));
    assert_eq!(ip, Point64::new(0, 0));
}

// ==========================================================================
// From TestPolygons.cpp - TestDifferenceClampsIntersectionToSegment
// ==========================================================================

#[test]
fn test_difference_clamps_intersection_to_segment() {
    let subject = vec![clipper2_rust::make_path64(&[
        6, 6, 8, 2, 2, 12, 3, 7, 12, 4,
    ])];
    let clip = vec![clipper2_rust::make_path64(&[
        10, 3, 7, 12, 3, 1, 2, 11, 11, 2, 1, 8,
    ])];
    let solution = clipper2_rust::difference_64(&subject, &clip, FillRule::EvenOdd);
    assert!(solution.iter().all(is_positive));
}

// ==========================================================================
// From TestPolygons.cpp - TestIntersectInt32SpanBeyondIntMax
// Rust only intersects Point64, so this runs C++'s int32 coordinates there
// ==========================================================================

#[test]
fn test_intersect_int32_span_beyond_int_max() {
    let mut ip = Point64::new(1, 1);
    assert!(get_line_intersect_pt(
        Point64::new(-2_000_000_000, -1_000_000_000),
        Point64::new(2_000_000_000, 1_000_000_000),
        Point64::new(-1_000_000_000, 2_000_000_000),
        Point64::new(1_000_000_000, -2_000_000_000),
        &mut ip
    ));
    assert_eq!(ip, Point64::new(0, 0));
}

// ==========================================================================
// From TestPolygons.cpp - TestUnionKeepsIntersectionInScanbeam
// ==========================================================================

#[test]
fn test_union_keeps_intersection_in_scanbeam() {
    // the clip edge leaving -28785,-61 starts almost on the subject's flat edge,
    // so their intersection is computed just below the scanbeam, and clamping it
    // used to leave it 6 units before that vertex
    let subject = vec![clipper2_rust::make_path64(&[
        -69425, 73, -33569, -35, -24000, -87,
    ])];
    let clip = vec![clipper2_rust::make_path64(&[
        -3862, 183, -33569, -35, -28785, -61, -26393, -75, -24000, -87,
    ])];
    let solution = clipper2_rust::union_64(&subject, &clip, FillRule::EvenOdd);

    assert_eq!(solution.len(), 1);
    assert_eq!(solution[0].len(), 4);
    assert_eq!(area_paths(&solution), 2230933.0);
}

// ==========================================================================
// From TestPolygons.cpp - TestReusedClipperMatchesFreshClipper
// ==========================================================================

#[test]
fn test_reused_clipper_matches_fresh_clipper() {
    // a clipper's working objects are released after each Execute, so executing
    // again on the same clipper must give the same results
    let path = test_data_path("Polygons.txt");
    for test_number in 1..=100 {
        let Some(data) = file_io::load_test_num(&path, test_number) else {
            break;
        };
        let load = || {
            let mut c = Clipper64::new();
            c.add_subject(&data.subj);
            c.add_open_subject(&data.subj_open);
            c.add_clip(&data.clip);
            c
        };
        let mut reused = load();
        for clip_type in [
            ClipType::Intersection,
            ClipType::Union,
            ClipType::Difference,
            ClipType::Xor,
        ] {
            let (mut closed, mut open) = (Paths64::new(), Paths64::new());
            let (mut fresh_closed, mut fresh_open) = (Paths64::new(), Paths64::new());
            reused.execute(clip_type, data.fill_rule, &mut closed, Some(&mut open));
            load().execute(
                clip_type,
                data.fill_rule,
                &mut fresh_closed,
                Some(&mut fresh_open),
            );
            assert_eq!(closed, fresh_closed, "in test {}", test_number);
            assert_eq!(open, fresh_open, "in test {}", test_number);

            let (mut tree, mut fresh_tree) = (PolyTree64::new(), PolyTree64::new());
            reused.execute_tree(clip_type, data.fill_rule, &mut tree, &mut open);
            load().execute_tree(clip_type, data.fill_rule, &mut fresh_tree, &mut fresh_open);
            assert_eq!(
                clipper2_rust::poly_tree_to_paths64(&tree),
                clipper2_rust::poly_tree_to_paths64(&fresh_tree),
                "in test {}",
                test_number
            );
            assert_eq!(open, fresh_open, "in test {}", test_number);
        }
    }
}

// From TestPolygons.cpp - TestUnionKeepsHoleBetweenTouchingContours (#17)
#[test]
fn test_union_keeps_hole_between_touching_contours() {
    // the subject's vertex at 8467159,-916142 lies 0.35 units right of the clip's edge, so the
    // output ring passed through it from both sides and crossed itself there. The notch beyond the
    // crossing was discarded as a twist.
    let subject = vec![clipper2_rust::make_path64(&[
        9035040, -1518829, 8467159, -916142, 3130000, 0, 3351655, 4512897, 2983653, 4903454,
        -4290000, 1480000, 2860000, -7470000,
    ])];
    let clip = vec![clipper2_rust::make_path64(&[
        6864912, 5923282, -155381, 8234882, 9645694, -2166911,
    ])];
    let notch = Point64::new(4982938, 1198918);

    let solution = clipper2_rust::union_64(&subject, &clip, clipper2_rust::FillRule::NonZero);
    assert_eq!(solution.len(), 2);
    for path in &solution {
        assert_eq!(
            point_in_polygon(notch, path),
            PointInPolygonResult::IsInside
        );
    }
    assert_ne!(is_positive(&solution[0]), is_positive(&solution[1]));
}

// Not in TestPolygons.cpp: the crate is ahead of C++ here, where c9ed35b loses the hole
// (PolyClipping/Clipper2#24)
#[test]
fn test_union_keeps_hole_beside_remote_crossing() {
    // the remote triangles cross at a point that rounds to MAX_COORD + 1. The hole of
    // TestUnionKeepsHoleBetweenTouchingContours was discarded because the ring through that point
    // was out of range, though it lies nowhere near the hole.
    let path = clipper2_rust::make_path64;
    let x = clipper2_rust::core::constants::MAX_COORD - 16;
    let subject = vec![
        path(&[
            9035040, -1518829, 8467159, -916142, 3130000, 0, 3351655, 4512897, 2983653, 4903454,
            -4290000, 1480000, 2860000, -7470000,
        ]),
        path(&[x - 127, -1000, x, 1000, x - 4096, 1000]),
    ];
    let clip = vec![
        path(&[6864912, 5923282, -155381, 8234882, 9645694, -2166911]),
        path(&[x, -900, x - 120, 1100, x - 1024, 1100]),
    ];
    let notch = Point64::new(4982938, 1198918);

    let mut clipper = Clipper64::new();
    clipper.add_subject(&subject);
    clipper.add_clip(&clip);
    let mut solution = Paths64::new();
    clipper.execute(
        ClipType::Union,
        clipper2_rust::FillRule::NonZero,
        &mut solution,
        None,
    );
    let (mut rings, mut winding) = (0, 0);

    for path in &solution {
        if point_in_polygon(notch, path) != PointInPolygonResult::IsInside {
            continue;
        }

        rings += 1;
        winding += if is_positive(path) { 1 } else { -1 };
    }

    assert_eq!(rings, 2);
    assert_eq!(winding, 0);

    let mut tree = PolyTree64::new();
    let mut open = Paths64::new();
    clipper.execute_tree(
        ClipType::Union,
        clipper2_rust::FillRule::NonZero,
        &mut tree,
        &mut open,
    );
    let mut holes = 0;

    for &outer in tree.nodes[0].children() {
        for &hole in tree.nodes[outer].children() {
            holes += usize::from(
                point_in_polygon(notch, tree.nodes[hole].polygon())
                    == PointInPolygonResult::IsInside,
            );
        }
    }

    assert_eq!(holes, 1);
}

// Not in TestPolygons.cpp: the fixture above with the remote triangles at x = M-16, where a
// crossing rounds to (M+1,-786), and at x = M-8192, where it stays in range, pinned to the crate's
// output. Either way the #17 hole near the origin is kept, as a hole of the outer ring in the
// PolyTree. C++ c9ed35b loses it at M-16 (PolyClipping/Clipper2#24); with the fix proposed
// there (Dexus/Clipper2@bd1c619) its output is the one pinned.
#[test]
fn test_union_keeps_hole_whether_remote_crossing_is_in_range() {
    let path = clipper2_rust::make_path64;
    // (depth, is_hole, polygon) of every node, in preorder
    fn nodes(tree: &PolyTree64, idx: usize, depth: usize, out: &mut Vec<(usize, bool, Path64)>) {
        for &child in tree.nodes[idx].children() {
            out.push((
                depth,
                tree.is_hole(child),
                tree.nodes[child].polygon().clone(),
            ));
            nodes(tree, child, depth + 1, out);
        }
    }
    let check = |offset: i64, flat: Paths64, preorder: &[(usize, bool, usize)]| {
        let x = clipper2_rust::core::constants::MAX_COORD - offset;
        let subject = vec![
            path(&[
                9035040, -1518829, 8467159, -916142, 3130000, 0, 3351655, 4512897, 2983653,
                4903454, -4290000, 1480000, 2860000, -7470000,
            ]),
            path(&[x - 127, -1000, x, 1000, x - 4096, 1000]),
        ];
        let clip = vec![
            path(&[6864912, 5923282, -155381, 8234882, 9645694, -2166911]),
            path(&[x, -900, x - 120, 1100, x - 1024, 1100]),
        ];

        let solution = clipper2_rust::union_64(&subject, &clip, clipper2_rust::FillRule::NonZero);
        assert_eq!(solution, flat, "x = M-{}", offset);

        let mut clipper = Clipper64::new();
        clipper.add_subject(&subject);
        clipper.add_clip(&clip);
        let (mut tree, mut open) = (PolyTree64::new(), Paths64::new());
        assert!(clipper.execute_tree(
            ClipType::Union,
            clipper2_rust::FillRule::NonZero,
            &mut tree,
            &mut open
        ));
        assert!(open.is_empty());
        let mut actual = Vec::new();
        nodes(&tree, 0, 0, &mut actual);
        // each node's polygon is one of the flat paths, named here by its index
        let expected: Vec<_> = preorder
            .iter()
            .map(|&(depth, hole, i)| (depth, hole, flat[i].clone()))
            .collect();
        assert_eq!(actual, expected, "x = M-{}", offset);
    };
    check(
        16,
        vec![
            path(&[
                9035040, -1518829, 9645694, -2166911, 6864912, 5923282, -155381, 8234882, 2983653,
                4903454, -4290000, 1480000, 2860000, -7470000,
            ]),
            path(&[
                2305843009213693952,
                -786,
                2305843009213693696,
                77,
                2305843009213693935,
                1000,
                2305843009213693821,
                1000,
                2305843009213693815,
                1100,
                2305843009213692911,
                1100,
                2305843009213692962,
                1000,
                2305843009213689839,
                1000,
                2305843009213693808,
                -1000,
            ]),
            path(&[3130000, 0, 3351655, 4512896, 8467159, -916142]),
            path(&[
                2305843009213693952,
                -690,
                2305843009213693935,
                -900,
                2305843009213693952,
                -786,
            ]),
        ],
        &[(0, false, 0), (1, true, 2), (0, false, 1), (0, false, 3)],
    );
    check(
        8192,
        vec![
            path(&[
                9035040, -1518829, 9645694, -2166911, 6864912, 5923282, -155381, 8234882, 2983653,
                4903454, -4290000, 1480000, 2860000, -7470000,
            ]),
            path(&[
                2305843009213685760,
                -692,
                2305843009213685760,
                77,
                2305843009213685759,
                1000,
                2305843009213685645,
                1000,
                2305843009213685639,
                1100,
                2305843009213684735,
                1100,
                2305843009213684786,
                1000,
                2305843009213681663,
                1000,
                2305843009213685632,
                -1000,
            ]),
            path(&[3130000, 0, 3351655, 4512896, 8467159, -916142]),
            path(&[
                2305843009213685760,
                -690,
                2305843009213685759,
                -900,
                2305843009213685760,
                -692,
            ]),
        ],
        &[(0, false, 0), (1, true, 2), (0, false, 1), (0, false, 3)],
    );
}

// From TestPolygons.cpp - TestDifferenceKeepsCornerWhereRingsJoin
#[test]
fn test_difference_keeps_corner_where_rings_join() {
    // the edges into 10,6 bound one filled region but belonged to different output rings when they
    // were joined near 14,8, so the ring ran straight from 68,35 to 239,97 and dropped the 634.5
    // square units between them
    let path = clipper2_rust::make_path64;
    let subject = vec![
        path(&[239, 97, 10, 6, 148, 76]),
        path(&[93, 48, 86, 44, 0, 3, 19, 17]),
    ];
    let clip = vec![path(&[92, 48, 56, 48, 6, 0])];
    let solution = clipper2_rust::difference_64(&subject, &clip, clipper2_rust::FillRule::Negative);

    assert_eq!(solution.len(), 1);
    assert_eq!(
        point_in_polygon(Point64::new(107, 47), &solution[0]),
        PointInPolygonResult::IsInside
    );
}

/// Subject and clip of TestUnionKeepsHoleAroundIsland
fn hole_around_island_paths() -> (Paths64, Paths64) {
    let path = clipper2_rust::make_path64;
    let subject = vec![
        path(&[
            9035040, -1518829, 8467159, -916142, 3130000, 0, 3351655, 4512897, 2983653, 4903454,
            -4290000, 1480000, 2860000, -7470000,
        ]),
        path(&[
            4950453, 1244003, 4855102, 1105348, 4910564, 1067208, 5005915, 1205863,
        ]),
    ];
    let clip = vec![path(&[
        6864912, 5923282, -155381, 8234882, 9645694, -2166911,
    ])];
    (subject, clip)
}

// From TestPolygons.cpp - TestUnionKeepsHoleAroundIsland
#[test]
fn test_union_keeps_hole_around_island() {
    // the notch of TestUnionKeepsHoleBetweenTouchingContours is again a twisted loop, now with an
    // island inside it, which used to stop the input from proving the notch a hole
    let (subject, clip) = hole_around_island_paths();
    let solution = clipper2_rust::union_64(&subject, &clip, clipper2_rust::FillRule::NonZero);
    let winding = |pt: Point64| -> i32 {
        solution
            .iter()
            .filter(|path| point_in_polygon(pt, path) == PointInPolygonResult::IsInside)
            .map(|path| if is_positive(path) { 1 } else { -1 })
            .sum()
    };

    assert_eq!(winding(Point64::new(4000000, 1000000)), 0);
    assert_eq!(winding(Point64::new(4930000, 1150000)), 1);
}

// From TestPolygons.cpp - TestUnionKeepsThinLobe
#[test]
fn test_union_keeps_thin_lobe() {
    // the crossing rounds onto a vertex beside it, leaving one lobe a triangle about 140 long and
    // 1.4 wide that two close vertices made look like an artefact
    let subject = vec![clipper2_rust::make_path64(&[
        4983885, 1171476, 4983984, 1171376, 4983788, 1171580, 4983894, 1171485,
    ])];
    let solution = clipper2_rust::union_subjects_64(&subject, clipper2_rust::FillRule::NonZero);
    let winding: i32 = solution
        .iter()
        .filter(|path| {
            point_in_polygon(Point64::new(4983888, 1171474), path) == PointInPolygonResult::IsInside
        })
        .map(|path| if is_positive(path) { 1 } else { -1 })
        .sum();

    assert_eq!(winding, 1);
}

// From TestPolygons.cpp - TestSelfClipKeepsConvergingEdges (PolyClipping/Clipper2#22)
#[test]
fn test_self_clip_keeps_converging_edges() {
    // the edges from 1,4 and 1,2 meet at 0,0 and lie half a unit apart at y = 2, where rounding
    // gave them one x
    let subject = vec![clipper2_rust::make_path64(&[0, 0, 1, 4, 1, 2])];

    assert_eq!(
        clipper2_rust::area_paths(&clipper2_rust::intersect_64(
            &subject,
            &subject,
            clipper2_rust::FillRule::NonZero
        )),
        1.0
    );
    assert!(clipper2_rust::xor_64(&subject, &subject, clipper2_rust::FillRule::NonZero).is_empty());
}

// Not in TestPolygons.cpp: C++ c9ed35b returns nothing for each of these triangles
// (PolyClipping/Clipper2#27). Two corners of each are within a unit of each other, and a triangle
// like that was kept only with room for a point 0.7 from every side, as if rounding had made it.
// Every side here is an input edge, so no rounding is involved.
#[test]
fn test_clip_keeps_input_triangle_with_two_close_corners() {
    use clipper2_rust::FillRule::{EvenOdd, NonZero};
    let triangles: [[i64; 6]; 11] = [
        [0, 0, 1, 0, 0, 1],
        [3, 1, 8, 7, 9, 7],
        [0, 8, 8, 3, 9, 2],
        [4, 6, 5, 7, 9, 9],
        [0, 1, 1, 0, 10, 10],
        [3, 4, 4, 5, 10, 10],
        [6, 5, 9, 8, 9, 9],
        [4, 6, 8, 4, 9, 5],
        [2, 1, 10, 7, 10, 8],
        [1, 8, 1, 9, 6, 5],
        [0, 5, 8, 9, 9, 8],
    ];
    let none = Paths64::new();

    for triangle in &triangles {
        let subject = vec![clipper2_rust::make_path64(triangle)];
        let expected = area_paths(&subject).abs();

        for fill_rule in [NonZero, EvenOdd] {
            for solution in [
                clipper2_rust::union_64(&subject, &none, fill_rule),
                clipper2_rust::union_64(&subject, &subject, fill_rule),
                clipper2_rust::intersect_64(&subject, &subject, fill_rule),
            ] {
                assert_eq!(solution.len(), 1, "{:?}", triangle);
                assert_eq!(solution[0].len(), 3, "{:?}", triangle);
                assert_eq!(area_paths(&solution), expected, "{:?}", triangle);
            }

            assert!(clipper2_rust::xor_64(&subject, &subject, fill_rule).is_empty());
            assert!(clipper2_rust::difference_64(&subject, &subject, fill_rule).is_empty());
        }
    }
}

// Not in TestPolygons.cpp: every triangle with corners on a 6 x 6 grid, in both orientations,
// comes back from a union with itself (PolyClipping/Clipper2#27)
#[test]
fn test_union_keeps_every_small_lattice_triangle() {
    let points: Vec<Point64> = (0..36).map(|i| Point64::new(i % 6, i / 6)).collect();
    let none = Paths64::new();
    let mut count = 0;

    for (i, &a) in points.iter().enumerate() {
        for (j, &b) in points.iter().enumerate().skip(i + 1) {
            for &c in points.iter().skip(j + 1) {
                if (b.x - a.x) * (c.y - a.y) == (b.y - a.y) * (c.x - a.x) {
                    continue;
                }

                for triangle in [vec![a, b, c], vec![c, b, a]] {
                    let subject = vec![triangle];
                    let expected = area_paths(&subject).abs();

                    for solution in [
                        clipper2_rust::union_64(&subject, &none, clipper2_rust::FillRule::NonZero),
                        clipper2_rust::union_64(
                            &subject,
                            &subject,
                            clipper2_rust::FillRule::EvenOdd,
                        ),
                    ] {
                        assert_eq!(solution.len(), 1, "{:?}", subject);
                        assert_eq!(area_paths(&solution).abs(), expected, "{:?}", subject);
                    }
                }
                count += 1;
            }
        }
    }

    assert_eq!(count, 6768);
}

/// The check that keeps an input triangle takes differences of input coordinates. Input beyond
/// the permitted range, which Clipper64 doesn't refuse, must not overflow them: the check then
/// keeps nothing, as in C++.
#[test]
fn test_union_with_out_of_range_input_drops_small_triangle() {
    let far = i64::MAX - 10;
    let subjects = vec![
        vec![Point64::new(0, 0), Point64::new(1, 0), Point64::new(0, 1)],
        vec![
            Point64::new(-far, -far),
            Point64::new(-far + 5, -far),
            Point64::new(-far + 5, -far + 5),
            Point64::new(-far, -far + 5),
        ],
        vec![
            Point64::new(far - 5, far - 5),
            Point64::new(far, far - 5),
            Point64::new(far, far),
            Point64::new(far - 5, far),
        ],
    ];
    let solution = clipper2_rust::union_64(&subjects, &Paths64::new(), FillRule::NonZero);

    assert!(solution.iter().all(|path| path.len() == 4));
}

// Not in TestPolygons.cpp: C++ c9ed35b loses area from the first, third and fourth of these
// simple polygons when it clips them alone or with themselves (PolyClipping/Clipper2#28). Each has an edge, the far
// edge, whose top is also the end of a run of edges in line with it from a local minimum: in the
// first, (7,5) (8,3) (9,1) runs to the top of (6,8) (9,1). At the local minimum's y the far edge
// is under half a unit away, so its rounded x is the local minimum's, and the run was put on the
// wrong side of it, flattening the spike between them. Every polygon comes back as it is.
#[test]
fn test_clip_keeps_spike_in_line_with_far_edge_top() {
    use clipper2_rust::FillRule::{EvenOdd, NonZero};
    let polygons: [&[i64]; 4] = [
        &[1, 1, 1, 8, 4, 5, 6, 8, 9, 1, 8, 3, 7, 5],
        // the same, mirrored, so the run is a left bound; C++ already keeps this one
        &[9, 1, 9, 8, 6, 5, 4, 8, 1, 1, 2, 3, 3, 5],
        &[20, 23, 60, 65, 8, 3, 18, 15, 28, 27],
        &[2, 8, 13, 18, 11, 14, 4, 0, 14, 19],
    ];
    let none = Paths64::new();

    for polygon in &polygons {
        let subject = vec![clipper2_rust::make_path64(polygon)];
        let expected = area_paths(&subject).abs();
        let mut corners: Vec<Point64> = subject[0].clone();
        corners.sort_by_key(|p| (p.x, p.y));

        for fill_rule in [NonZero, EvenOdd] {
            for solution in [
                clipper2_rust::union_64(&subject, &none, fill_rule),
                clipper2_rust::union_64(&subject, &subject, fill_rule),
                clipper2_rust::intersect_64(&subject, &subject, fill_rule),
            ] {
                assert_eq!(solution.len(), 1, "{:?}", polygon);
                assert_eq!(area_paths(&solution).abs(), expected, "{:?}", polygon);
                let mut found = solution[0].clone();
                found.sort_by_key(|p| (p.x, p.y));
                assert_eq!(found, corners, "{:?}", polygon);
            }
        }
    }
}

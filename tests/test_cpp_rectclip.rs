// Copyright 2025 - Clipper2 Rust port
// Ported from C++ tests: TestRectClip.cpp
//
// These are integration tests matching the original GoogleTest suite.

use clipper2_rust::core::*;
use clipper2_rust::rectclip::*;

#[test]
fn test_rectclip_basic() {
    let rect = Rect64::new(100, 100, 700, 500);
    let clp = vec![rect.as_path()];

    // Subject == rect -> solution area == subject area
    let sub = vec![clipper2_rust::make_path64(&[
        100, 100, 700, 100, 700, 500, 100, 500,
    ])];
    let sol = clipper2_rust::rect_clip_64(&rect, &sub);
    assert_eq!(area_paths(&sol), area_paths(&sub));

    // Subject slightly inside -> solution area == subject area
    let sub = vec![clipper2_rust::make_path64(&[
        110, 110, 700, 100, 700, 500, 100, 500,
    ])];
    let sol = clipper2_rust::rect_clip_64(&rect, &sub);
    assert_eq!(area_paths(&sol), area_paths(&sub));

    // Subject extends outside -> solution area == clip area
    let sub = vec![clipper2_rust::make_path64(&[
        90, 90, 700, 100, 700, 500, 100, 500,
    ])];
    let sol = clipper2_rust::rect_clip_64(&rect, &sub);
    assert_eq!(area_paths(&sol), area_paths(&clp));

    // Subject fully inside rect
    let sub = vec![clipper2_rust::make_path64(&[
        110, 110, 690, 110, 690, 490, 110, 490,
    ])];
    let sol = clipper2_rust::rect_clip_64(&rect, &sub);
    assert_eq!(area_paths(&sol), area_paths(&sub));

    // Subject touching rect edge (outside) -> empty
    let rect2 = Rect64::new(390, 290, 410, 310);
    let sub = vec![clipper2_rust::make_path64(&[
        410, 290, 500, 290, 500, 310, 410, 310,
    ])];
    let sol = clipper2_rust::rect_clip_64(&rect2, &sub);
    assert!(sol.is_empty());

    // Triangle outside rect
    let sub = vec![clipper2_rust::make_path64(&[430, 290, 470, 330, 390, 330])];
    let sol = clipper2_rust::rect_clip_64(&rect2, &sub);
    assert!(sol.is_empty());

    // Another triangle outside rect
    let sub = vec![clipper2_rust::make_path64(&[450, 290, 480, 330, 450, 330])];
    let sol = clipper2_rust::rect_clip_64(&rect2, &sub);
    assert!(sol.is_empty());

    // Complex polygon intersecting rect
    let sub = vec![clipper2_rust::make_path64(&[
        208, 66, 366, 112, 402, 303, 234, 332, 233, 262, 243, 140, 215, 126, 40, 172,
    ])];
    let rect3 = Rect64::new(237, 164, 322, 248);
    let sol = clipper2_rust::rect_clip_64(&rect3, &sub);
    let sol_bounds = get_bounds_paths(&sol);
    assert_eq!(sol_bounds.width(), rect3.width());
    assert_eq!(sol_bounds.height(), rect3.height());
}

#[test]
fn test_rectclip2_issue_597() {
    let rect = Rect64::new(54690, 0, 65628, 6000);
    let subject = vec![vec![
        Point64::new(700000, 6000),
        Point64::new(0, 6000),
        Point64::new(0, 5925),
        Point64::new(700000, 5925),
    ]];
    let solution = clipper2_rust::rect_clip_64(&rect, &subject);
    assert_eq!(solution.len(), 1);
    assert_eq!(solution[0].len(), 4);
}

#[test]
fn test_rectclip3_issue_637() {
    let r = Rect64::new(-1800000000, -137573171, -1741475021, 3355443);
    let subject = vec![clipper2_rust::make_path64(&[
        -1800000000,
        10005000,
        -1800000000,
        -5000,
        -1789994999,
        -5000,
        -1789994999,
        10005000,
    ])];
    let solution = clipper2_rust::rect_clip_64(&r, &subject);
    assert_eq!(solution.len(), 1);
}

#[test]
fn test_rectclip_orientation_issue_864() {
    let rect = Rect64::new(1222, 1323, 3247, 3348);
    let subject = clipper2_rust::make_path64(&[375, 1680, 1915, 4716, 5943, 586, 3987, 152]);
    let mut clip = RectClip64::new(rect);
    let paths = vec![subject.clone()];
    let solution = clip.execute(&paths);
    assert_eq!(solution.len(), 1);
    assert_eq!(is_positive(&subject), is_positive(&solution[0]));
}

// ==========================================================================
// From TestRectClip.cpp - TestRectClipSharedEdge
// ==========================================================================

#[test]
fn test_rect_clip_shared_edge() {
    // the shared edge crosses the top of the rect at exactly x = 7.5, and the
    // two triangles give it in opposite directions, so both must round that
    // crossing to the same point
    let rect = Rect64::new(-10, 115, 30, 150);
    let adjacent = vec![
        clipper2_rust::make_path64(&[0, 100, 11, 122, 0, 144]),
        clipper2_rust::make_path64(&[11, 122, 0, 100, 11, 78]),
    ];
    let separate = clipper2_rust::rect_clip_64(&rect, &adjacent);
    let merged = clipper2_rust::rect_clip_64(
        &rect,
        &clipper2_rust::union_subjects_64(&adjacent, clipper2_rust::FillRule::NonZero),
    );
    assert_eq!(area_paths(&separate), area_paths(&merged));
}

// ==========================================================================
// RectClip64::GetPath keeps a ring that collinear removal reduces to one point
// ==========================================================================

/// Expected outputs come from C++ Clipper2 3.0.0 (733d8da), plain and USINGZ:
/// C++ GetPath rejects only an initially degenerate ring, so a ring that
/// collinear-point removal reduces to a single node is still returned.
#[test]
fn test_rect_clip_singleton_after_collinear_removal() {
    use clipper2_rust::{make_path64, make_path_d, rect_clip_64, rect_clip_d, rect_clip_path_64};
    use clipper2_rust::{rect_clip_path_d, PathD, RectD};

    let rect = Rect64::new(0, 0, 8, 8);
    // simple quadrilateral, signed area 17.5
    let simple = make_path64(&[7, 3, 9, 4, 7, -2, 16, 14]);
    // four vertices that backtrack along one segment
    let backtrack = make_path64(&[13, -1, -3, 4, 13, -1, 3, 8]);

    let cases = [
        (&simple, Point64::new(8, 4)),
        (&backtrack, Point64::new(8, 1)),
    ];
    for (path, pt) in cases {
        let expected = vec![vec![pt]];
        assert_eq!(RectClip64::new(rect).execute(&vec![path.clone()]), expected);
        assert_eq!(rect_clip_64(&rect, &vec![path.clone()]), expected);
        assert_eq!(rect_clip_path_64(&rect, path), expected);
    }

    let rect_d = RectD::new(0.0, 0.0, 8.0, 8.0);
    let simple_d = make_path_d(&[7.0, 3.0, 9.0, 4.0, 7.0, -2.0, 16.0, 14.0]);
    let backtrack_d = make_path_d(&[13.0, -1.0, -3.0, 4.0, 13.0, -1.0, 3.0, 8.0]);
    let pd = |x: f64, y: f64| -> PathD { vec![PointD::new(x, y)] };
    assert_eq!(
        rect_clip_d(&rect_d, &vec![simple_d.clone()], 0),
        vec![pd(8.0, 4.0)]
    );
    assert_eq!(
        rect_clip_d(&rect_d, &vec![backtrack_d.clone()], 0),
        vec![pd(8.0, 1.0)]
    );
    assert_eq!(
        rect_clip_path_d(&rect_d, &backtrack_d, 2),
        vec![pd(8.0, 0.56)]
    );
    // at precision 2 the simple ring keeps two non-degenerate pieces in C++
    assert_eq!(
        rect_clip_path_d(&rect_d, &simple_d, 2),
        vec![
            make_path_d(&[8.0, 1.0, 7.67, 0.0, 8.0, 0.0]),
            make_path_d(&[8.0, 4.22, 7.0, 3.0, 8.0, 3.5]),
        ]
    );
    let small_rect = RectD::new(0.0, 0.0, 0.08, 0.08);
    let small = make_path_d(&[0.07, 0.03, 0.09, 0.04, 0.07, -0.02, 0.16, 0.14]);
    assert_eq!(
        rect_clip_d(&small_rect, &vec![small], 2),
        vec![pd(0.08, 0.04)]
    );
}

/// The singleton RectClip64 returns is an original vertex, so under USINGZ it
/// keeps that vertex's z: C++ GetPath copies the whole point. Expected value
/// from a C++ 733d8da USINGZ driver
#[cfg(feature = "using_z")]
#[test]
fn test_rect_clip_singleton_keeps_original_z() {
    use clipper2_rust::{rect_clip_64, rect_clip_path_64};

    let rect = Rect64::new(0, 0, 8, 8);
    let xy = [(13, -1), (8, 1), (-3, 4), (13, -1), (3, 8)];
    let path: Path64 = (1000..)
        .zip(xy)
        .map(|(z, (x, y))| Point64::new_z(x, y, z))
        .collect();
    for result in [
        RectClip64::new(rect).execute(&vec![path.clone()]),
        rect_clip_64(&rect, &vec![path.clone()]),
        rect_clip_path_64(&rect, &path),
    ] {
        let got: Vec<_> = result.iter().flatten().map(|p| (p.x, p.y, p.z)).collect();
        assert_eq!((result.len(), got), (1, vec![(8, 1, 1001)]));
    }
}

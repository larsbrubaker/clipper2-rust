// Ported from C++ tests: TestOffsetOrientation.cpp (Orientation1 and 2 are in
// test_cpp_offsets.rs)

#![forbid(unsafe_code)]

use clipper2_rust::core::*;
use clipper2_rust::engine_public::PolyTree64;
use clipper2_rust::offset::*;

fn pts(coords: &[i64]) -> Path64 {
    clipper2_rust::make_path64(coords)
}

fn inflate(paths: &[Path64], delta: f64, jt: JoinType) -> Paths64 {
    clipper2_rust::inflate_paths_64(&paths.to_vec(), delta, jt, EndType::Polygon, 2.0, 0.0)
}

fn reversed(path: &Path64) -> Path64 {
    path.iter().rev().copied().collect()
}

/// Direct port from TestOffsetOrientation.cpp MakeSquare
fn make_square(left: i64, top: i64, size: i64, clockwise: bool) -> Path64 {
    let mut result = pts(&[
        left,
        top,
        left + size,
        top,
        left + size,
        top + size,
        left,
        top + size,
    ]);
    if clockwise {
        result.reverse();
    }
    result
}

fn sorted_areas(paths: &Paths64) -> Vec<f64> {
    let mut result: Vec<f64> = paths.iter().map(area).collect();
    result.sort_by(f64::total_cmp);
    result
}

/// Direct port from TestOffsetOrientation.cpp OffsetAreas
fn offset_areas(groups: &[Path64], delta: f64) -> Vec<f64> {
    let mut co = ClipperOffset::new_default();
    for path in groups {
        co.add_path(path, JoinType::Round, EndType::Polygon);
    }
    let mut solution = Paths64::new();
    co.execute(delta, &mut solution);
    sorted_areas(&solution)
}

/// Direct port from TestOffsetOrientation.cpp OneGroupAreas
fn one_group_areas(paths: &[Path64], delta: f64) -> Vec<f64> {
    sorted_areas(&inflate(paths, delta, JoinType::Round))
}

/// Direct port from TestOffsetOrientation.cpp OffsetGroups
fn offset_groups(groups: &[Paths64], delta: f64) -> Paths64 {
    let mut co = ClipperOffset::new_default();
    for group in groups {
        co.add_paths(group, JoinType::Miter, EndType::Polygon);
    }
    let mut solution = Paths64::new();
    co.execute(delta, &mut solution);
    solution
}

#[test]
fn test_offsetting_orientation3() {
    // PolyClipping/Clipper2#13: a stray negative sliver lower than the outer path must not reverse
    // the group
    let subject = vec![
        pts(&[33621, 18600, 33889, 18931, 33622, 18601, 33118, 18033]),
        pts(&[
            33058, 3177, 33032, 3337, 33017, 3570, 33040, 17609, 33118, 18033, 32723, 17588, 32698,
            3608, 32710, 3376, 32737, 3177,
        ]),
    ];
    let solution = inflate(&subject, -8.0, JoinType::Round);
    assert_eq!(solution.len(), 1);
    // the sliver is a hole, so the result is the outer path's own inward offset
    assert_eq!(
        area_paths(&solution),
        area_paths(&inflate(&subject[1..], -8.0, JoinType::Round))
    );
}

#[test]
fn test_offsetting_orientation4() {
    // a group holding only holes takes its orientation from the outer in another group
    let mut outer = pts(&[0, 0, 300, 0, 300, 300, 0, 300]);
    let mut hole = pts(&[100, 100, 100, 200, 200, 200, 200, 100]);

    for _mirror in 0..2 {
        for outer_first in [true, false] {
            let (first, second) = if outer_first {
                (&outer, &hole)
            } else {
                (&hole, &outer)
            };
            let mut co = ClipperOffset::new_default();
            co.add_path(first, JoinType::Miter, EndType::Polygon);
            co.add_path(second, JoinType::Miter, EndType::Polygon);
            let mut solution = Paths64::new();
            co.execute(10.0, &mut solution);
            assert_eq!(area_paths(&solution), (320 * 320 - 80 * 80) as f64);
        }
        outer.reverse();
        hole.reverse();
    }
}

#[test]
fn test_offsetting_orientation5() {
    // a group wound against another is its own outer, unless it lies inside that group's outer
    let outer = make_square(0, 0, 1000, false);
    let disjoint = make_square(2000, 0, 100, true);
    let hole = make_square(400, 400, 200, true);

    for outer_first in [true, false] {
        let groups = |other: &Path64| {
            if outer_first {
                vec![outer.clone(), other.clone()]
            } else {
                vec![other.clone(), outer.clone()]
            }
        };

        assert_eq!(offset_areas(&groups(&disjoint), 10.0), [14308.0, 1040308.0]);
        assert_eq!(offset_areas(&groups(&disjoint), -10.0), [6400.0, 960400.0]);
        assert_eq!(offset_areas(&groups(&hole), 10.0), [-32400.0, 1040308.0]);
        assert_eq!(offset_areas(&groups(&hole), -10.0), [-48308.0, 960400.0]);
    }
}

#[test]
fn test_offsetting_orientation6() {
    // the innermost enclosing path decides, so a group inside another group's hole is an island
    let chain = [
        make_square(0, 0, 1000, false),
        make_square(200, 200, 500, true),
        make_square(300, 300, 100, false),
    ];

    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let groups: Paths64 = order.iter().map(|&i| chain[i].clone()).collect();
        assert_eq!(
            offset_areas(&groups, 10.0),
            [-230400.0, 14308.0, 1040308.0],
            "{:?}",
            order
        );
    }
}

#[test]
fn test_offsetting_orientation7() {
    // separate groups behave like one group when their paths' roles are unambiguous
    let outer = make_square(0, 0, 1000, false);
    let ring_hole = make_square(500, 500, 400, true);
    let touching = make_square(0, 400, 200, true); // first vertex on the outer's edge
    let inscribed = pts(&[0, 500, 500, 1000, 1000, 500, 500, 0]);
    let island = make_square(600, 600, 100, false);
    let hole = make_square(100, 100, 100, true);

    assert_eq!(
        offset_areas(&[touching.clone(), outer.clone()], 10.0),
        one_group_areas(&[outer.clone(), touching], 10.0)
    );
    assert_eq!(
        offset_areas(&[inscribed.clone(), outer.clone()], 10.0),
        one_group_areas(&[outer.clone(), inscribed], 10.0)
    );

    // a group of an outer and its hole encloses an island in the hole and a hole in the ring
    let mut co = ClipperOffset::new_default();
    co.add_path(&island, JoinType::Round, EndType::Polygon);
    co.add_path(&hole, JoinType::Round, EndType::Polygon);
    co.add_paths(
        &vec![outer.clone(), ring_hole.clone()],
        JoinType::Round,
        EndType::Polygon,
    );
    let mut solution = Paths64::new();
    co.execute(10.0, &mut solution);
    assert_eq!(
        sorted_areas(&solution),
        one_group_areas(&[outer.clone(), ring_hole, island, hole.clone()], 10.0)
    );

    // the hole lies in an outer and in another group's hole of the same area, and the outer decides
    let frame = make_square(-500, -500, 2000, false);
    let frame_hole = make_square(0, 0, 1000, true);

    for outer_first in [true, false] {
        let mut tie = ClipperOffset::new_default();
        tie.add_path(&hole, JoinType::Round, EndType::Polygon);
        if outer_first {
            tie.add_path(&outer, JoinType::Round, EndType::Polygon);
        }
        tie.add_paths(
            &vec![frame.clone(), frame_hole.clone()],
            JoinType::Round,
            EndType::Polygon,
        );
        if !outer_first {
            tie.add_path(&outer, JoinType::Round, EndType::Polygon);
        }
        tie.execute(10.0, &mut solution);
        assert_eq!(
            sorted_areas(&solution),
            one_group_areas(
                &[
                    frame.clone(),
                    frame_hole.clone(),
                    outer.clone(),
                    hole.clone()
                ],
                10.0
            )
        );
    }
}

#[test]
fn test_offsetting_orientation8() {
    // a container with many collinear vertices is searched through an index of its edges
    let corners = pts(&[0, 0, 1000, 0, 1000, 400, 400, 400, 400, 1000, 0, 1000]);
    let mut l_shape = Path64::new();

    for i in 0..corners.len() {
        let a = corners[i];
        let b = corners[(i + 1) % corners.len()];
        let steps = ((b.x - a.x).abs() + (b.y - a.y).abs()) / 50;
        for k in 0..steps {
            l_shape.push(Point64::new(
                a.x + (b.x - a.x) * k / steps,
                a.y + (b.y - a.y) * k / steps,
            ));
        }
    }

    assert!(l_shape.len() >= 64);
    let in_arm = make_square(100, 100, 100, true);
    let touching = make_square(0, 500, 100, true); // first vertex on an edge's vertex
    let in_notch = make_square(600, 600, 100, true); // inside the bounds only
    let notch_outer = reversed(&in_notch);

    for delta in [10.0, -10.0] {
        assert_eq!(
            offset_areas(
                &[
                    in_notch.clone(),
                    in_arm.clone(),
                    touching.clone(),
                    l_shape.clone()
                ],
                delta
            ),
            one_group_areas(
                &[
                    l_shape.clone(),
                    in_arm.clone(),
                    touching.clone(),
                    notch_outer.clone()
                ],
                delta
            )
        );
    }
}

#[test]
fn test_offsetting_stray_holes() {
    // a hole that no outer encloses contributes nothing, not even the loops of its concave joins
    let outer = make_square(0, 0, 100, false);
    let stray = make_square(500, 500, 50, true);
    let cw_outer = make_square(0, 0, 100, true);
    let ccw_stray = make_square(500, 500, 50, false);

    for join_type in [JoinType::Miter, JoinType::Round] {
        for delta in [10.0, -10.0] {
            assert_eq!(
                inflate(&[outer.clone(), stray.clone()], delta, join_type),
                inflate(std::slice::from_ref(&outer), delta, join_type)
            );
            assert_eq!(
                inflate(&[cw_outer.clone(), ccw_stray.clone()], delta, join_type),
                inflate(std::slice::from_ref(&cw_outer), delta, join_type)
            );
        }
    }

    // a hole around another group's island is still stray, since none of its vertices is inside an
    // outer
    let far_outer = make_square(0, 0, 1000, false);
    let around = make_square(2000, 0, 300, true);
    let island = make_square(2100, 100, 50, false);
    let mut co = ClipperOffset::new_default();
    co.add_path(&island, JoinType::Round, EndType::Polygon);
    co.add_paths(
        &vec![far_outer.clone(), around],
        JoinType::Round,
        EndType::Polygon,
    );
    let mut solution = Paths64::new();
    co.execute(10.0, &mut solution);
    assert_eq!(
        solution,
        inflate(&[far_outer, island], 10.0, JoinType::Round)
    );

    // a hole poking out of its outer still cuts it
    let poking = make_square(80, 40, 40, true);
    assert!(area_paths(&inflate(&[outer, poking], 10.0, JoinType::Miter)) < (120 * 120) as f64);

    // round joins keep the loops of its concave corners too, since non_negative_input is off by
    // default
    let outer = make_square(0, 0, 100, false);
    let poking = make_square(80, 40, 40, true);
    let rounded = inflate(&[outer, poking], 10.0, JoinType::Round);
    assert_eq!(rounded.len(), 1);
    assert_eq!(
        point_in_polygon(Point64::new(115, 45), &rounded[0]),
        PointInPolygonResult::IsInside
    );
}

#[test]
fn test_offsetting_stray_hole_does_not_orient() {
    // the stray strip crosses the middle square without enclosing any of its vertices, so it must
    // not decide that the small square inside it is an island rather than the middle square's hole
    let mut far_outer = make_square(5000, 5000, 10000, false);
    let mut strip = pts(&[-100, 600, 1100, 600, 1100, 400, -100, 400]);
    let mut middle = make_square(0, 0, 1000, false);
    let mut hole = make_square(450, 450, 100, true);

    for _mirror in 0..2 {
        for delta in [0.0, 10.0, -10.0] {
            assert_eq!(
                offset_groups(
                    &[
                        vec![far_outer.clone(), strip.clone()],
                        vec![middle.clone()],
                        vec![hole.clone()]
                    ],
                    delta
                ),
                offset_groups(
                    &[
                        vec![far_outer.clone()],
                        vec![middle.clone()],
                        vec![hole.clone()]
                    ],
                    delta
                )
            );
        }
        for path in [&mut far_outer, &mut strip, &mut middle, &mut hole] {
            path.reverse();
        }
    }
}

#[test]
fn test_offsetting_stray_hole_chain() {
    // each strip is stray only once the hole beside the previous strip is known to be a hole, so
    // the whole chain must settle, however long
    for mirror in [false, true] {
        let far_outer = make_square(-300000000, -50000000, 100000000, mirror);
        let mut with_strips = vec![vec![far_outer.clone()]];
        let mut without_strips = vec![vec![far_outer]];
        let mut strip_group = 0;
        let mut size: i64 = 10000000;

        for i in 1..=6i64 {
            let x = i * 300000000;
            let mut strip = pts(&[
                x - size * 6 / 10,
                -size / 10,
                x + size * 6 / 10,
                -size / 10,
                x + size * 6 / 10,
                size / 10,
                x - size * 6 / 10,
                size / 10,
            ]);
            if !mirror {
                strip.reverse();
            }

            let small = make_square(x - size / 20, -size / 20, size / 10, !mirror);
            let middle = make_square(x - size / 2, -size / 2, size, mirror);
            // the strip sits in the group of the previous level's small square
            with_strips[strip_group].push(strip);
            strip_group = with_strips.len();
            with_strips.push(vec![small.clone()]);
            with_strips.push(vec![middle.clone()]);
            without_strips.push(vec![small]);
            without_strips.push(vec![middle]);
            size /= 10;
        }

        for delta in [0.0, 10.0, -10.0] {
            assert_eq!(
                offset_groups(&with_strips, delta),
                offset_groups(&without_strips, delta)
            );
        }
    }
}

#[test]
fn test_offsetting_hole_sizes_compare_exactly() {
    // area() rounds both of these, and a hole compared as larger than its outer was dropped as stray
    let far_outer = make_square(-300000000, -300000000, 200000000, false);
    let outer = pts(&[
        7786030, 124989629, 13919251, 42104456, 167208900, 68570499, 199121929, 96243643,
        185340413, 198615010, 66854563, 174207781,
    ]);
    let coincident = reversed(&outer);

    // a thin outer and a thin hole strictly inside it, whose areas are exactly 36 and 16
    let thin_outer = pts(&[
        -310414360, -251832566, 13677104, 72258904, 337768562, 396350368, 13677098, 72258898,
    ]);
    let thin_hole = pts(&[
        13677099, 72258899, 229738075, 288319879, 13677103, 72258903, -202383873, -143802077,
    ]);
    let small_outer = make_square(-1000000, -1000000, 100000, false);

    for delta in [0.0, 10.0, -10.0] {
        assert_eq!(
            offset_groups(
                &[vec![far_outer.clone(), outer.clone(), coincident.clone()]],
                delta
            ),
            offset_groups(
                &[
                    vec![far_outer.clone()],
                    vec![outer.clone(), coincident.clone()]
                ],
                delta
            )
        );
        assert_eq!(
            offset_groups(
                &[vec![
                    small_outer.clone(),
                    thin_outer.clone(),
                    thin_hole.clone()
                ]],
                delta
            ),
            offset_groups(
                &[
                    vec![small_outer.clone()],
                    vec![thin_outer.clone(), thin_hole.clone()]
                ],
                delta
            )
        );
    }
}

#[test]
fn test_offsetting_zero_delta_normalizes() {
    // a zero delta is insignificant like any other below half a unit, so it normalizes the winding
    // too
    let square = make_square(0, 0, 100, true);
    let solution = inflate(std::slice::from_ref(&square), 0.0, JoinType::Miter);
    assert_eq!(
        solution,
        inflate(std::slice::from_ref(&square), 0.3, JoinType::Miter)
    );
    assert_eq!(area_paths(&solution), (100 * 100) as f64);

    let square_d = vec![clipper2_rust::make_path_d(&[
        0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0,
    ])];
    let inflate_d = |delta: f64| {
        clipper2_rust::inflate_paths_d(
            &square_d,
            delta,
            JoinType::Miter,
            EndType::Polygon,
            2.0,
            2,
            0.0,
        )
    };
    let solution_d = inflate_d(0.0);
    assert_eq!(solution_d, inflate_d(0.003));
    // EXPECT_DOUBLE_EQ: within 4 ULPs, which are half as wide below 1.0 as above it
    assert!(area_paths(&solution_d).to_bits().abs_diff(1.0f64.to_bits()) <= 4);
}

// ==========================================================================
// Branches the C++ tests don't reach; every path below is exact C++ 64a9ecc
// output
// ==========================================================================

fn paths(coords: &[&[i64]]) -> Paths64 {
    coords.iter().map(|c| pts(c)).collect()
}

fn cw_square() -> Path64 {
    pts(&[0, 0, 0, 100, 100, 100, 100, 0])
}

fn inner_square() -> Path64 {
    pts(&[20, 20, 80, 20, 80, 80, 20, 80])
}

fn execute(co: &mut ClipperOffset, delta: f64) -> Paths64 {
    let mut solution = Paths64::new();
    co.execute(delta, &mut solution);
    solution
}

#[test]
fn test_cpp_parity_reverse_solution_of_reversed_group() {
    let mut co = ClipperOffset::new(2.0, 0.0, false, true);
    co.add_paths(
        &vec![cw_square(), inner_square()],
        JoinType::Miter,
        EndType::Polygon,
    );
    assert_eq!(
        execute(&mut co, 10.0),
        paths(&[
            &[110, -10, -10, -10, -10, 110, 110, 110],
            &[70, 30, 70, 70, 30, 70, 30, 30],
        ])
    );
    // an insignificant delta normalizes the group before reverse_solution applies
    assert_eq!(
        execute(&mut co, 0.0),
        paths(&[
            &[100, 0, 0, 0, 0, 100, 100, 100],
            &[20, 20, 80, 20, 80, 80, 20, 80],
        ])
    );
}

#[test]
fn test_cpp_parity_preserve_collinear_of_reversed_group() {
    let mut co = ClipperOffset::new(2.0, 0.0, true, false);
    co.add_path(
        &pts(&[0, 0, 0, 50, 0, 100, 100, 100, 100, 0]),
        JoinType::Miter,
        EndType::Polygon,
    );
    assert_eq!(
        execute(&mut co, 10.0),
        paths(&[&[110, 110, -10, 110, -10, 50, -10, -10, 110, -10]])
    );
}

#[test]
fn test_cpp_parity_tree_of_mixed_groups_with_stray() {
    let mut co = ClipperOffset::new_default();
    let stray = pts(&[500, 500, 550, 500, 550, 550, 500, 550]);
    co.add_paths(
        &vec![cw_square(), inner_square(), stray],
        JoinType::Miter,
        EndType::Polygon,
    );
    co.add_path(
        &pts(&[200, 0, 300, 0, 300, 100, 200, 100]),
        JoinType::Miter,
        EndType::Polygon,
    );
    co.add_path(
        &pts(&[40, 40, 40, 60, 60, 60, 60, 40]),
        JoinType::Miter,
        EndType::Polygon,
    );
    let mut tree = PolyTree64::new();
    co.execute_tree(2.0, &mut tree);

    fn walk(tree: &PolyTree64, idx: usize, depth: usize, out: &mut Vec<(usize, Path64)>) {
        for &child in tree.nodes[idx].children() {
            out.push((depth, tree.nodes[child].polygon().clone()));
            walk(tree, child, depth + 1, out);
        }
    }
    let mut nodes = Vec::new();
    walk(&tree, 0, 1, &mut nodes);
    assert_eq!(
        nodes,
        vec![
            (1, pts(&[102, 102, -2, 102, -2, -2, 102, -2])),
            (2, pts(&[22, 22, 22, 78, 78, 78, 78, 22])),
            (3, pts(&[62, 62, 38, 62, 38, 38, 62, 38])),
            (1, pts(&[302, 102, 198, 102, 198, -2, 302, -2])),
        ]
    );
}

#[test]
fn test_cpp_parity_delta_callback_on_reversed_group() {
    let mut co = ClipperOffset::new_default();
    co.add_paths(
        &vec![cw_square(), inner_square(), pts(&[300, 300])],
        JoinType::Miter,
        EndType::Polygon,
    );
    let mut solution = Paths64::new();
    co.execute_with_callback(
        Box::new(|path, _, j, _| {
            if path.len() == 1 {
                7.0
            } else {
                5.0 + 3.0 * j as f64
            }
        }),
        &mut solution,
    );
    assert_eq!(
        solution,
        paths(&[
            &[307, 307, 293, 307, 293, 293, 307, 293],
            &[111, 111, -8, 108, -5, -5, 114, -14],
            &[32, 67, 70, 68, 72, 28, 26, 25],
        ])
    );
    // the point can only grow, so a negative callback delta drops it
    co.execute_with_callback(
        Box::new(|path, _, _, _| if path.len() == 1 { -7.0 } else { -5.0 }),
        &mut solution,
    );
    assert_eq!(
        solution,
        paths(&[
            &[95, 5, 95, 95, 5, 95, 5, 5],
            &[15, 85, 85, 85, 85, 15, 15, 15],
        ])
    );
}

#[test]
fn test_cpp_parity_delta_callback_keeps_grown_regions() {
    let callback = || -> DeltaCallback64 {
        Box::new(|path, _, j, _| {
            if path.len() != 2 {
                0.0
            } else if j == 0 {
                -20.0
            } else {
                10.0
            }
        })
    };
    let line = pts(&[0, 0, 100, 0]);
    let mut co = ClipperOffset::new_default();
    co.add_path(&line, JoinType::Miter, EndType::Polygon);
    let mut solution = Paths64::new();
    co.execute_with_callback(callback(), &mut solution);
    assert_eq!(solution, paths(&[&[110, 10, 67, 0, 110, -10]]));

    // beside a clockwise polygon the line is in a reversed group
    co.clear();
    co.add_paths(
        &vec![cw_square(), pts(&[200, 50, 300, 50])],
        JoinType::Miter,
        EndType::Polygon,
    );
    co.execute_with_callback(callback(), &mut solution);
    assert_eq!(
        solution,
        paths(&[
            &[100, 100, 0, 100, 0, 0, 100, 0],
            &[310, 60, 267, 50, 310, 40],
        ])
    );
}

#[test]
fn test_cpp_parity_orientations_are_redetected_on_each_execute() {
    let mut co = ClipperOffset::new_default();
    co.add_path(&inner_square(), JoinType::Miter, EndType::Polygon);
    assert_eq!(
        execute(&mut co, 5.0),
        paths(&[&[85, 85, 15, 85, 15, 15, 85, 15]])
    );
    // the first group turns into the new group's hole
    co.add_path(
        &pts(&[0, 0, 0, 100, 100, 100, 100, 0]),
        JoinType::Miter,
        EndType::Polygon,
    );
    assert_eq!(
        execute(&mut co, 5.0),
        paths(&[
            &[105, 105, -5, 105, -5, -5, 105, -5],
            &[25, 25, 25, 75, 75, 75, 75, 25],
        ])
    );
    co.add_path(
        &pts(&[-100, -100, 300, -100, 300, 300, -100, 300]),
        JoinType::Miter,
        EndType::Polygon,
    );
    assert_eq!(
        execute(&mut co, 5.0),
        paths(&[
            &[305, 305, -105, 305, -105, -105, 305, -105],
            &[5, 5, 5, 95, 95, 95, 95, 5],
            &[85, 85, 15, 85, 15, 15, 85, 15],
        ])
    );
}

#[test]
fn test_cpp_parity_insignificant_delta_drops_stray_and_normalizes() {
    let mut co = ClipperOffset::new_default();
    co.add_paths(
        &vec![pts(&[500, 500, 550, 500, 550, 550, 500, 550]), cw_square()],
        JoinType::Miter,
        EndType::Polygon,
    );
    assert_eq!(
        execute(&mut co, 0.25),
        paths(&[&[100, 100, 0, 100, 0, 0, 100, 0]])
    );
}

#[test]
fn test_cpp_parity_many_small_strays_in_one_group() {
    // every path is too short to be indexed, yet each takes a slot in the point locator
    let stray = pts(&[500, 500, 500, 510, 510, 510, 510, 500]);
    let mut group = vec![stray; 1000];
    group[0] = pts(&[0, 0, 100, 0, 100, 100, 0, 100]);
    let mut co = ClipperOffset::new_default();
    co.add_paths(&group, JoinType::Miter, EndType::Polygon);
    assert_eq!(
        execute(&mut co, 0.0),
        paths(&[&[100, 100, 0, 100, 0, 0, 100, 0]])
    );
    assert_eq!(
        execute(&mut co, 10.0),
        paths(&[&[110, 110, -10, 110, -10, -10, 110, -10]])
    );
}

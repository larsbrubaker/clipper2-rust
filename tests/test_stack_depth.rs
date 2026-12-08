// Work whose depth follows the input takes none of the thread's stack for it.
//
// A PolyTree can nest as deep as its input has rings inside rings, and
// Ramer-Douglas-Peucker can halve a path one point at a time. A call per level, as C++
// makes, ends a deep enough input in a stack overflow, which a caller can't catch and
// which comes early on a small stack (wasm has about 1 MB, a spawned thread what it was
// given). Each test here runs on a 128 KiB stack with an input many times deeper than
// that stack could hold as calls.
//
// The clipping engine's own nesting is checked the same way, against the C++ output, by
// `deep_nesting_matches_cpp_on_a_small_stack` in test_cpp_parity.rs.

use clipper2_rust::*;

fn on_a_small_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap()
}

/// The square of half-width `half` about the origin
fn square(half: i64) -> Path64 {
    vec![
        Point64::new(-half, -half),
        Point64::new(half, -half),
        Point64::new(half, half),
        Point64::new(-half, half),
    ]
}

fn square_d(half: f64) -> PathD {
    vec![
        PointD::new(-half, -half),
        PointD::new(half, -half),
        PointD::new(half, half),
        PointD::new(-half, half),
    ]
}

/// `depth` squares, each the only child of the one around it
fn nested_squares(depth: i64) -> PolyTree64 {
    let mut tree = PolyTree64::new();
    let mut parent = 0;
    for level in 0..depth {
        parent = tree.add_child(parent, square(depth - level));
    }
    tree
}

fn nested_squares_d(depth: i64) -> PolyTreeD {
    let mut tree = PolyTreeD::new();
    let mut parent = 0;
    for level in 0..depth {
        parent = tree.add_child(parent, square_d((depth - level) as f64));
    }
    tree
}

#[test]
fn poly_tree_to_paths64_walks_a_tree_100_000_deep() {
    const DEPTH: i64 = 100_000;
    let paths = on_a_small_stack(|| poly_tree_to_paths64(&nested_squares(DEPTH)));
    let expected: Paths64 = (0..DEPTH).map(|level| square(DEPTH - level)).collect();
    assert!(paths == expected);
}

#[test]
fn poly_tree_to_paths_d_walks_a_tree_100_000_deep() {
    const DEPTH: i64 = 100_000;
    let paths = on_a_small_stack(|| poly_tree_to_paths_d(&nested_squares_d(DEPTH)));
    let expected: PathsD = (0..DEPTH)
        .map(|level| square_d((DEPTH - level) as f64))
        .collect();
    assert!(paths == expected);
}

#[test]
fn poly_tree_to_faces64_walks_a_tree_3_000_deep() {
    const DEPTH: i64 = 3_000;
    let faces = on_a_small_stack(|| poly_tree_to_faces64(&nested_squares(DEPTH)));

    // every other square is filled, and the one inside it is its hole
    assert_eq!(faces.len() as i64, DEPTH / 2);
    for (i, face) in faces.iter().enumerate() {
        let level = 2 * i as i64;
        assert_eq!(face.node_index as i64, level + 1);
        assert_eq!(face.depth as i64, level + 1);
        assert_eq!(face.outer, square(DEPTH - level));
        assert_eq!(face.holes, vec![square(DEPTH - level - 1)]);
        assert_eq!(face.hole_node_indices, vec![face.node_index + 1]);
    }
}

#[test]
fn check_polytree_fully_contains_children_walks_a_tree_30_000_deep() {
    const DEPTH: i64 = 30_000;
    assert!(on_a_small_stack(|| {
        check_polytree_fully_contains_children(&nested_squares(DEPTH))
    }));

    // a child at the very bottom that lies outside its parent
    assert!(!on_a_small_stack(|| {
        let mut tree = nested_squares(DEPTH);
        let stray = square(1)
            .iter()
            .map(|pt| *pt + Point64::new(10, 0))
            .collect();
        tree.add_child(DEPTH as usize, stray);
        check_polytree_fully_contains_children(&tree)
    }));
}

#[test]
fn area_of_adds_up_a_tree_100_000_deep() {
    const DEPTH: i64 = 100_000;
    // the squares' areas are whole numbers whose sum a double holds exactly
    let expected: f64 = (1..=DEPTH).map(|half| (4 * half * half) as f64).sum();

    assert_eq!(
        on_a_small_stack(|| nested_squares(DEPTH).area_of(0)),
        expected
    );
    assert_eq!(
        on_a_small_stack(|| nested_squares_d(DEPTH).area_of(0)),
        expected
    );
}

/// C++ adds to a node's area the whole area of each child's subtree in turn. Sums of
/// doubles depend on that grouping: taking the nodes one by one gives another total
#[test]
fn area_of_adds_each_childs_subtree_as_one_number() {
    let big = 1e16;
    // a 1e8 x 1e8 square, then three unit squares: a child with a child of its own, then
    // a second child
    let unit = square_d(0.5);
    let mut tree = PolyTreeD::new();
    let outer = tree.add_child(0, square_d(5e7));
    let first = tree.add_child(outer, unit.clone());
    tree.add_child(first, unit.clone());
    tree.add_child(outer, unit.clone());

    assert_eq!(tree.area_of(outer), (big + (1.0 + 1.0)) + 1.0);
    assert_ne!(tree.area_of(outer), ((big + 1.0) + 1.0) + 1.0);

    let unit = square(1);
    let mut tree = PolyTree64::new();
    let (w, h) = (1 << 27, 1 << 28);
    let outer = tree.add_child(
        0,
        vec![
            Point64::new(0, 0),
            Point64::new(w, 0),
            Point64::new(w, h),
            Point64::new(0, h),
        ],
    );
    let first = tree.add_child(outer, unit.clone());
    tree.add_child(first, unit.clone());
    tree.add_child(outer, unit.clone());
    let big = (1u64 << 55) as f64;

    assert_eq!(tree.area_of(outer), (big + (4.0 + 4.0)) + 4.0);
    assert_ne!(tree.area_of(outer), ((big + 4.0) + 4.0) + 4.0);
}

/// A zigzag that dies away: the point furthest from the line between any point and the
/// last is always the very next one, so the path is cut one point at a time
#[test]
fn ramer_douglas_peucker_cuts_a_path_one_point_at_a_time_6_000_deep() {
    const LEN: i64 = 6_000;
    let zigzag: Path64 = (0..LEN)
        .map(|i| Point64::new(i, if i % 2 == 0 { LEN - i } else { i - LEN }))
        .collect();
    let path = zigzag.clone();
    let simplified = on_a_small_stack(move || ramer_douglas_peucker(&path, 0.5));
    // every point is further than 0.5 from the line that would replace it
    assert!(simplified == zigzag);

    let zigzag: PathD = zigzag
        .iter()
        .map(|pt| PointD::new(pt.x as f64, pt.y as f64))
        .collect();
    let path = zigzag.clone();
    let simplified = on_a_small_stack(move || ramer_douglas_peucker(&path, 0.5));
    assert!(simplified == zigzag);
}

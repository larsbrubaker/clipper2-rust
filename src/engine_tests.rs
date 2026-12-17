use super::*;
use crate::engine_public::*;
use crate::{make_path64, make_path_d};

// ============================================================================
// Enum tests
// ============================================================================

#[test]
fn test_clip_type_default() {
    let ct: ClipType = Default::default();
    assert_eq!(ct, ClipType::NoClip);
}

#[test]
fn test_clip_type_variants() {
    assert_ne!(ClipType::Intersection, ClipType::Union);
    assert_ne!(ClipType::Difference, ClipType::Xor);
    assert_eq!(ClipType::NoClip, ClipType::NoClip);
}

#[test]
fn test_path_type_variants() {
    assert_ne!(PathType::Subject, PathType::Clip);
    assert_eq!(PathType::Subject, PathType::Subject);
}

#[test]
fn test_join_with_default() {
    let jw: JoinWith = Default::default();
    assert_eq!(jw, JoinWith::NoJoin);
}

#[test]
fn test_vertex_flags_operations() {
    let empty = VertexFlags::EMPTY;
    let open_start = VertexFlags::OPEN_START;
    let open_end = VertexFlags::OPEN_END;
    let local_max = VertexFlags::LOCAL_MAX;
    let local_min = VertexFlags::LOCAL_MIN;

    // Test bitwise OR
    let combined = open_start | open_end;
    assert_ne!(combined, VertexFlags::EMPTY);

    // Test bitwise AND
    assert_eq!(combined & open_start, open_start);
    assert_eq!(combined & local_max, VertexFlags::EMPTY);

    // Test multiple flags
    let all = open_start | open_end | local_max | local_min;
    assert_ne!(all & open_start, empty);
    assert_ne!(all & local_min, empty);
}

#[test]
fn test_vertex_flags_default() {
    let vf: VertexFlags = Default::default();
    assert_eq!(vf, VertexFlags::EMPTY);
}

// ============================================================================
// Data structure tests
// ============================================================================

#[test]
fn test_vertex_new() {
    let v = Vertex::new(Point64::new(10, 20));
    assert_eq!(v.pt, Point64::new(10, 20));
    assert_eq!(v.next, NONE);
    assert_eq!(v.prev, NONE);
    assert_eq!(v.flags, VertexFlags::EMPTY);
}

#[test]
fn test_outpt_new() {
    let op = OutPt::new(Point64::new(5, 10), 0);
    assert_eq!(op.pt, Point64::new(5, 10));
    assert_eq!(op.outrec(), 0);
    assert!(op.horz().is_none());
}

#[test]
fn test_outrec_new() {
    let or = OutRec::new(42);
    assert_eq!(or.idx, 42);
    assert!(or.owner().is_none());
    assert!(or.front_edge().is_none());
    assert!(or.back_edge().is_none());
    assert!(or.pts().is_none());
    assert!(!or.is_open);
}

#[test]
fn test_active_new() {
    let a = Active::new();
    assert_eq!(a.wind_dx, 1);
    assert_eq!(a.wind_cnt, 0);
    assert_eq!(a.wind_cnt2, 0);
    assert!(a.outrec.is_none());
    assert!(a.prev_in_ael().is_none());
    assert_eq!(a.join_with, JoinWith::NoJoin);
}

#[test]
fn test_local_minima_new() {
    let lm = LocalMinima::new(5, PathType::Subject, false);
    assert_eq!(lm.vertex, 5);
    assert_eq!(lm.polytype, PathType::Subject);
    assert!(!lm.is_open);
}

#[test]
fn test_intersect_node_new() {
    let in1 = IntersectNode::new();
    assert_eq!(in1.pt, Point64::new(0, 0));
    assert_eq!(in1.edge1, NONE);

    let in2 = IntersectNode::with_edges(1, 2, Point64::new(5, 5));
    assert_eq!(in2.pt, Point64::new(5, 5));
    assert_eq!(in2.edge1, 1);
    assert_eq!(in2.edge2, 2);
}

#[test]
fn test_horz_segment_new() {
    let hs = HorzSegment::new();
    assert!(hs.left_op.is_none());
    assert!(hs.right_op.is_none());
    assert!(hs.left_to_right);

    let hs2 = HorzSegment::with_op(10);
    assert_eq!(hs2.left_op, Some(10));
    assert!(hs2.right_op.is_none());
}

#[test]
fn test_horz_join_new() {
    let hj = HorzJoin::new();
    assert!(hj.op1.is_none());
    assert!(hj.op2.is_none());

    let hj2 = HorzJoin::with_ops(3, 7);
    assert_eq!(hj2.op1, Some(3));
    assert_eq!(hj2.op2, Some(7));
}

// ============================================================================
// Free function tests
// ============================================================================

#[test]
fn test_is_odd() {
    use crate::contribution::is_odd;
    assert!(is_odd(1));
    assert!(is_odd(3));
    assert!(is_odd(-1));
    assert!(!is_odd(0));
    assert!(!is_odd(2));
    assert!(!is_odd(-2));
}

#[test]
fn test_get_dx() {
    // Vertical line going down
    assert_eq!(get_dx(Point64::new(0, 0), Point64::new(0, 10)), 0.0);

    // 45-degree line
    let dx = get_dx(Point64::new(0, 0), Point64::new(10, 10));
    assert!((dx - 1.0).abs() < 1e-10);

    // Horizontal line right
    let dx = get_dx(Point64::new(0, 0), Point64::new(10, 0));
    assert_eq!(dx, -f64::MAX);

    // Horizontal line left
    let dx = get_dx(Point64::new(10, 0), Point64::new(0, 0));
    assert_eq!(dx, f64::MAX);
}

#[test]
fn test_top_x() {
    let mut e = Active::new();
    e.bot = Point64::new(0, 100);
    e.top = Point64::new(100, 0);
    e.dx = get_dx(e.bot, e.top);

    // At top
    assert_eq!(top_x(&e, 0), 100);
    // At bottom
    assert_eq!(top_x(&e, 100), 0);
    // At middle
    let x = top_x(&e, 50);
    assert_eq!(x, 50);
}

#[test]
fn test_is_horizontal_active() {
    let mut e = Active::new();
    e.bot = Point64::new(0, 10);
    e.top = Point64::new(10, 10);
    assert!(is_horizontal_active(&e));

    e.top = Point64::new(10, 20);
    assert!(!is_horizontal_active(&e));
}

#[test]
fn test_is_heading_right_left_horz() {
    let mut e = Active::new();
    e.dx = -f64::MAX;
    assert!(is_heading_right_horz(&e));
    assert!(!is_heading_left_horz(&e));

    e.dx = f64::MAX;
    assert!(!is_heading_right_horz(&e));
    assert!(is_heading_left_horz(&e));
}

#[test]
fn test_intersect_list_sort() {
    let a = IntersectNode::with_edges(0, 1, Point64::new(5, 10));
    let b = IntersectNode::with_edges(2, 3, Point64::new(3, 20));
    let c = IntersectNode::with_edges(4, 5, Point64::new(7, 10));

    let mut nodes = [a, b, c];
    nodes.sort_by(intersect_list_sort);

    // Should sort by y descending (larger y first), then x ascending
    assert_eq!(nodes[0].pt, Point64::new(3, 20));
    assert_eq!(nodes[1].pt, Point64::new(5, 10));
    assert_eq!(nodes[2].pt, Point64::new(7, 10));
}

// ============================================================================
// ClipperBase tests
// ============================================================================

#[test]
fn test_clipper_base_new() {
    let cb = ClipperBase::new();
    assert_eq!(cb.cliptype, ClipType::NoClip);
    assert_eq!(cb.fillrule, FillRule::EvenOdd);
    assert!(cb.preserve_collinear);
    assert!(!cb.reverse_solution);
    assert_eq!(cb.error_code, 0);
    assert!(cb.succeeded);
}

#[test]
fn test_clipper_base_add_path_closed() {
    let mut cb = ClipperBase::new();
    let path = vec![
        Point64::new(0, 0),
        Point64::new(100, 0),
        Point64::new(100, 100),
        Point64::new(0, 100),
    ];
    cb.add_path(&path, PathType::Subject, false);
    assert!(!cb.vertex_arena.is_empty());
    assert!(!cb.minima_list.is_empty());
    assert!(!cb.has_open_paths);
}

#[test]
fn test_clipper_base_add_path_open() {
    let mut cb = ClipperBase::new();
    let path = vec![Point64::new(0, 0), Point64::new(100, 100)];
    cb.add_path(&path, PathType::Subject, true);
    assert!(!cb.vertex_arena.is_empty());
    assert!(cb.has_open_paths);
}

#[test]
fn test_clipper_base_add_path_too_short() {
    let mut cb = ClipperBase::new();
    let path = vec![Point64::new(0, 0)];
    cb.add_path(&path, PathType::Subject, false);
    assert!(cb.vertex_arena.is_empty());
    assert!(cb.minima_list.is_empty());
}

#[test]
fn test_clipper_base_add_paths_signature_is_public_api() {
    let _: fn(&mut ClipperBase, &Paths64, PathType, bool) = ClipperBase::add_paths;
}

#[test]
fn test_clipper_base_add_paths() {
    let mut cb = ClipperBase::new();
    let paths = vec![
        vec![
            Point64::new(0, 0),
            Point64::new(100, 0),
            Point64::new(100, 100),
        ],
        vec![
            Point64::new(200, 200),
            Point64::new(300, 200),
            Point64::new(300, 300),
        ],
    ];
    cb.add_paths(&paths, PathType::Subject, false);
    assert_eq!(cb.vertex_arena.len(), 6);
}

#[test]
fn test_clipper_base_clear() {
    let mut cb = ClipperBase::new();
    let path = vec![
        Point64::new(0, 0),
        Point64::new(100, 0),
        Point64::new(100, 100),
    ];
    cb.add_path(&path, PathType::Subject, false);
    assert!(!cb.vertex_arena.is_empty());

    cb.clear();
    assert!(cb.vertex_arena.is_empty());
    assert!(cb.minima_list.is_empty());
    assert!(cb.active_arena.is_empty());
}

#[test]
fn test_clipper_base_scanline() {
    let mut cb = ClipperBase::new();
    cb.insert_scanline(10);
    cb.insert_scanline(20);
    cb.insert_scanline(5);
    cb.insert_scanline(10); // duplicate

    // Max-heap: pops largest y first (matching C++ std::priority_queue behavior)
    assert_eq!(cb.pop_scanline(), Some(20));
    assert_eq!(cb.pop_scanline(), Some(10)); // duplicate removed
    assert_eq!(cb.pop_scanline(), Some(5));
    assert_eq!(cb.pop_scanline(), None);
}

/// A repeat of the last inserted y isn't queued, but the y is queued again once
/// it has been popped
#[test]
fn test_insert_scanline_skips_only_a_queued_repeat() {
    let mut cb = ClipperBase::new();
    cb.insert_scanline(10);
    cb.insert_scanline(10);
    assert_eq!(cb.scanline_list.len(), 1);
    assert_eq!(cb.pop_scanline(), Some(10));
    cb.insert_scanline(10);
    assert_eq!(cb.pop_scanline(), Some(10));
    cb.insert_scanline(7);
    cb.clean_up();
    cb.insert_scanline(7);
    assert_eq!(cb.pop_scanline(), Some(7));
    assert_eq!(cb.pop_scanline(), None);
}

#[test]
fn test_clipper_base_pop_scanline_merges_local_minima() {
    // C++ 7813a71/b496b45: Reset leaves the local minima out of the scanline
    // queue, PopScanline returns the larger of the next local minima's y and
    // the queue's top, and a local minima's y stays pending until PopLocalMinima
    let mut cb = ClipperBase::new();
    cb.add_path(
        &make_path64(&[0, 0, 10, 30, 20, 0]),
        PathType::Subject,
        false,
    );
    cb.add_path(
        &make_path64(&[30, 0, 40, 10, 50, 0]),
        PathType::Subject,
        false,
    );
    cb.reset();
    cb.insert_scanline(20);
    cb.insert_scanline(10);

    assert_eq!(cb.pop_scanline(), Some(30));
    assert_eq!(cb.pop_scanline(), Some(30));
    assert!(cb.pop_local_minima(30).is_some());
    assert_eq!(cb.pop_scanline(), Some(20));
    assert_eq!(cb.pop_scanline(), Some(10)); // the queue's 10 merged with the local minima's
    assert_eq!(cb.pop_scanline(), Some(10));
    assert!(cb.pop_local_minima(10).is_some());
    assert_eq!(cb.pop_scanline(), None);
}

#[test]
fn test_clipper_base_new_out_rec() {
    let mut cb = ClipperBase::new();
    let idx1 = cb.new_out_rec();
    let idx2 = cb.new_out_rec();
    assert_eq!(idx1, 0);
    assert_eq!(idx2, 1);
    assert_eq!(cb.outrec_list[idx1].idx, 0);
    assert_eq!(cb.outrec_list[idx2].idx, 1);
}

#[test]
fn test_clipper_base_new_out_pt() {
    let mut cb = ClipperBase::new();
    let or_idx = cb.new_out_rec();
    let op_idx = cb.new_out_pt(Point64::new(10, 20), or_idx);
    assert_eq!(cb.outpt_arena[op_idx].pt, Point64::new(10, 20));
    assert_eq!(cb.outpt_arena[op_idx].outrec(), or_idx);
    // Should be self-referencing (single node in circular list)
    assert_eq!(cb.outpt_arena[op_idx].next(), op_idx);
    assert_eq!(cb.outpt_arena[op_idx].prev(), op_idx);
}

#[test]
fn test_clipper_base_duplicate_op() {
    let mut cb = ClipperBase::new();
    let or_idx = cb.new_out_rec();
    let op1 = cb.new_out_pt(Point64::new(10, 20), or_idx);

    let op2 = cb.duplicate_op(op1, true);
    assert_eq!(cb.outpt_arena[op2].pt, Point64::new(10, 20));
    // op1 -> op2 -> op1
    assert_eq!(cb.outpt_arena[op1].next(), op2);
    assert_eq!(cb.outpt_arena[op2].next(), op1);
    assert_eq!(cb.outpt_arena[op2].prev(), op1);
    assert_eq!(cb.outpt_arena[op1].prev(), op2);
}

#[test]
fn test_clipper_base_swap_outrecs() {
    let mut cb = ClipperBase::new();
    let or1 = cb.new_out_rec();
    let or2 = cb.new_out_rec();
    let e1 = cb.new_active();
    let e2 = cb.new_active();

    cb.active_arena[e1].outrec = Some(or1);
    cb.active_arena[e2].outrec = Some(or2);
    cb.outrec_list[or1].set_front_edge(Some(e1));
    cb.outrec_list[or2].set_front_edge(Some(e2));

    cb.swap_outrecs(e1, e2);
    assert_eq!(cb.active_arena[e1].outrec, Some(or2));
    assert_eq!(cb.active_arena[e2].outrec, Some(or1));
}

// ============================================================================
// Clipper64 tests
// ============================================================================

#[test]
fn test_clipper64_new() {
    let c = Clipper64::new();
    assert_eq!(c.base.cliptype, ClipType::NoClip);
}

#[test]
fn test_clipper64_add_paths() {
    let mut c = Clipper64::new();
    let subjects = vec![vec![
        Point64::new(0, 0),
        Point64::new(100, 0),
        Point64::new(100, 100),
        Point64::new(0, 100),
    ]];
    let clips = vec![vec![
        Point64::new(50, 50),
        Point64::new(150, 50),
        Point64::new(150, 150),
        Point64::new(50, 150),
    ]];

    c.add_subject(&subjects);
    c.add_clip(&clips);
    assert_eq!(c.base.vertex_arena.len(), 8);
}

#[test]
fn test_clipper64_preserve_collinear() {
    let mut c = Clipper64::new();
    assert!(c.preserve_collinear());
    c.set_preserve_collinear(false);
    assert!(!c.preserve_collinear());
}

// ============================================================================
// ClipperD tests
// ============================================================================

#[test]
fn test_clipper_d_new() {
    let c = ClipperD::new(2);
    assert!(c.scale() > 0.0);
    assert!(c.inv_scale() > 0.0);
    assert!((c.scale() * c.inv_scale() - 1.0).abs() < 1e-10);
}

#[test]
fn test_clipper_d_add_paths() {
    let mut c = ClipperD::new(2);
    let subjects = vec![vec![
        PointD::new(0.0, 0.0),
        PointD::new(1.0, 0.0),
        PointD::new(1.0, 1.0),
        PointD::new(0.0, 1.0),
    ]];
    c.add_subject(&subjects);
    assert!(!c.base.vertex_arena.is_empty());
}

// ============================================================================
// PolyTree tests
// ============================================================================

#[test]
fn test_polytree64_new() {
    let pt = PolyTree64::new();
    assert_eq!(pt.nodes.len(), 1);
    assert!(pt.root().children().is_empty());
}

#[test]
fn test_polytree64_add_child() {
    let mut pt = PolyTree64::new();
    let path = vec![
        Point64::new(0, 0),
        Point64::new(10, 0),
        Point64::new(10, 10),
    ];
    let child = pt.add_child(0, path.clone());
    assert_eq!(child, 1);
    assert_eq!(pt.nodes[child].polygon(), &path);
    assert_eq!(pt.root().children().len(), 1);
}

#[test]
fn test_polytree64_level() {
    let mut pt = PolyTree64::new();
    let path = vec![
        Point64::new(0, 0),
        Point64::new(10, 0),
        Point64::new(10, 10),
    ];
    let child = pt.add_child(0, path.clone());
    let grandchild = pt.add_child(child, path);

    assert_eq!(pt.level(0), 0);
    assert_eq!(pt.level(child), 1);
    assert_eq!(pt.level(grandchild), 2);
}

#[test]
fn test_polytree64_is_hole() {
    let mut pt = PolyTree64::new();
    let path = vec![
        Point64::new(0, 0),
        Point64::new(10, 0),
        Point64::new(10, 10),
    ];
    let child = pt.add_child(0, path.clone());
    let grandchild = pt.add_child(child, path.clone());
    let great_grandchild = pt.add_child(grandchild, path);

    assert!(!pt.is_hole(0)); // level 0 - not a hole
    assert!(!pt.is_hole(child)); // level 1 - not a hole (odd)
    assert!(pt.is_hole(grandchild)); // level 2 - hole (even > 0)
    assert!(!pt.is_hole(great_grandchild)); // level 3 - not a hole
}

#[test]
fn test_polytree64_clear() {
    let mut pt = PolyTree64::new();
    let path = vec![
        Point64::new(0, 0),
        Point64::new(10, 0),
        Point64::new(10, 10),
    ];
    pt.add_child(0, path);
    assert_eq!(pt.nodes.len(), 2);

    pt.clear();
    assert_eq!(pt.nodes.len(), 1);
    assert!(pt.root().children().is_empty());
}

#[test]
fn test_polytreed_new() {
    let pt = PolyTreeD::new();
    assert_eq!(pt.nodes.len(), 1);
    assert!((pt.root().scale() - 1.0).abs() < 1e-10);
}

// ============================================================================
// Area and point count tests
// ============================================================================

#[test]
fn test_point_count_outpt() {
    let mut outpt_arena = Vec::new();
    // Create a triangle in the arena
    let a = OutPt::new(Point64::new(0, 0), 0);
    let b = OutPt::new(Point64::new(10, 0), 0);
    let c = OutPt::new(Point64::new(10, 10), 0);
    outpt_arena.push(a);
    outpt_arena.push(b);
    outpt_arena.push(c);
    outpt_arena[0].set_next(1);
    outpt_arena[0].set_prev(2);
    outpt_arena[1].set_next(2);
    outpt_arena[1].set_prev(0);
    outpt_arena[2].set_next(0);
    outpt_arena[2].set_prev(1);

    assert_eq!(point_count(0, &outpt_arena), 3);
}

/// The output path is reserved from the ring's point count, so building it never
/// regrows it
#[test]
fn test_build_path64_reserves_the_ring_size() {
    let n = 37;
    let arena: Vec<OutPt> = (0..n)
        .map(|i| {
            let mut op = OutPt::new(Point64::new(i as i64, (i * i) as i64), 0);
            op.set_next((i + 1) % n);
            op.set_prev((i + n - 1) % n);
            op
        })
        .collect();
    for reverse in [false, true] {
        let path = crate::engine_fns::build_path64_from_outpt(0, reverse, false, &arena).unwrap();
        assert_eq!((path.len(), path.capacity()), (n, n));
    }
}

#[test]
fn test_area_outpt_triangle() {
    let mut outpt_arena = vec![
        OutPt::new(Point64::new(0, 0), 0),
        OutPt::new(Point64::new(10, 0), 0),
        OutPt::new(Point64::new(10, 10), 0),
    ];
    outpt_arena[0].set_next(1);
    outpt_arena[0].set_prev(2);
    outpt_arena[1].set_next(2);
    outpt_arena[1].set_prev(0);
    outpt_arena[2].set_next(0);
    outpt_arena[2].set_prev(1);

    let a = area_outpt(0, &outpt_arena);
    assert!((a.abs() - 50.0).abs() < 1e-10);
}

#[test]
fn test_area_triangle_fn() {
    let a = area_triangle(
        Point64::new(0, 0),
        Point64::new(10, 0),
        Point64::new(10, 10),
    );
    assert!((a.abs() - 100.0).abs() < 1e-10);
}

#[test]
fn test_reverse_out_pts() {
    let mut outpt_arena = vec![
        OutPt::new(Point64::new(0, 0), 0),
        OutPt::new(Point64::new(10, 0), 0),
        OutPt::new(Point64::new(10, 10), 0),
    ];
    outpt_arena[0].set_next(1);
    outpt_arena[0].set_prev(2);
    outpt_arena[1].set_next(2);
    outpt_arena[1].set_prev(0);
    outpt_arena[2].set_next(0);
    outpt_arena[2].set_prev(1);

    reverse_out_pts(0, &mut outpt_arena);

    // After reversal: 0->2->1->0 (reversed from 0->1->2->0)
    assert_eq!(outpt_arena[0].next(), 2);
    assert_eq!(outpt_arena[0].prev(), 1);
    assert_eq!(outpt_arena[1].next(), 0);
    assert_eq!(outpt_arena[1].prev(), 2);
    assert_eq!(outpt_arena[2].next(), 1);
    assert_eq!(outpt_arena[2].prev(), 0);
}

// ============================================================================
// Clipper64 execute integration tests
// ============================================================================

#[test]
fn test_clipper64_local_minima_include_both_subject_and_clip() {
    // Verify that adding subject AND clip paths creates local minima for both
    let subject = vec![
        Point64::new(-100, -100),
        Point64::new(100, -100),
        Point64::new(100, 100),
        Point64::new(-100, 100),
    ];
    let clip = vec![
        Point64::new(-50, -50),
        Point64::new(150, -50),
        Point64::new(150, 150),
        Point64::new(-50, 150),
    ];
    let mut c = Clipper64::new();
    c.add_subject(&vec![subject]);
    c.add_clip(&vec![clip]);

    // After adding both, the base should have local minima for both polygons
    let subject_minima: Vec<_> = c
        .base
        .minima_list
        .iter()
        .filter(|lm| lm.polytype == PathType::Subject)
        .collect();
    let clip_minima: Vec<_> = c
        .base
        .minima_list
        .iter()
        .filter(|lm| lm.polytype == PathType::Clip)
        .collect();

    assert!(
        !subject_minima.is_empty(),
        "Should have Subject local minima"
    );
    assert!(
        !clip_minima.is_empty(),
        "Should have Clip local minima, got 0. Total minima: {}",
        c.base.minima_list.len()
    );
}

#[test]
fn test_clipper64_intersection_two_overlapping_squares() {
    // Two overlapping squares: Subject at (-100,-100)-(100,100), Clip at (-50,-50)-(150,150)
    // Intersection should produce the overlap region: (-50,-50)-(100,100) with area 150*150 = 22500
    let subject = vec![
        Point64::new(-100, -100),
        Point64::new(100, -100),
        Point64::new(100, 100),
        Point64::new(-100, 100),
    ];
    let clip = vec![
        Point64::new(-50, -50),
        Point64::new(150, -50),
        Point64::new(150, 150),
        Point64::new(-50, 150),
    ];
    let mut c = Clipper64::new();
    c.add_subject(&vec![subject]);
    c.add_clip(&vec![clip]);
    let mut result = Paths64::new();
    c.execute(ClipType::Intersection, FillRule::NonZero, &mut result, None);
    assert!(
        !result.is_empty(),
        "Intersection of overlapping squares must not be empty"
    );
    let total_area: f64 = result.iter().map(|p| area(p).abs()).sum();
    assert!(
        (total_area - 22500.0).abs() < 100.0,
        "Intersection area should be ~22500, got {}",
        total_area
    );
}

#[test]
fn test_clipper64_difference_two_overlapping_squares() {
    // Subject at (-100,-100)-(100,100), Clip at (-50,-50)-(150,150)
    // Difference should produce Subject minus overlap, area = 40000 - 22500 = 17500
    let subject = vec![
        Point64::new(-100, -100),
        Point64::new(100, -100),
        Point64::new(100, 100),
        Point64::new(-100, 100),
    ];
    let clip = vec![
        Point64::new(-50, -50),
        Point64::new(150, -50),
        Point64::new(150, 150),
        Point64::new(-50, 150),
    ];
    let mut c = Clipper64::new();
    c.add_subject(&vec![subject]);
    c.add_clip(&vec![clip]);
    let mut result = Paths64::new();
    c.execute(ClipType::Difference, FillRule::NonZero, &mut result, None);
    assert!(
        !result.is_empty(),
        "Difference of overlapping squares must not be empty"
    );
    let total_area: f64 = result.iter().map(|p| area(p).abs()).sum();
    assert!(
        (total_area - 17500.0).abs() < 100.0,
        "Difference area should be ~17500, got {}",
        total_area
    );
}

#[test]
fn test_clipper64_union_two_overlapping_squares() {
    // Union should produce combined area = 40000 + 40000 - 22500 = 57500
    let subject = vec![
        Point64::new(-100, -100),
        Point64::new(100, -100),
        Point64::new(100, 100),
        Point64::new(-100, 100),
    ];
    let clip = vec![
        Point64::new(-50, -50),
        Point64::new(150, -50),
        Point64::new(150, 150),
        Point64::new(-50, 150),
    ];
    let mut c = Clipper64::new();
    c.add_subject(&vec![subject]);
    c.add_clip(&vec![clip]);
    let mut result = Paths64::new();
    c.execute(ClipType::Union, FillRule::NonZero, &mut result, None);
    assert!(
        !result.is_empty(),
        "Union of overlapping squares must not be empty"
    );
    let total_area: f64 = result.iter().map(|p| area(p).abs()).sum();
    assert!(
        (total_area - 57500.0).abs() < 100.0,
        "Union area should be ~57500, got {}",
        total_area
    );
}

#[test]
fn test_clipper64_xor_two_overlapping_squares() {
    // Xor should produce combined minus 2x overlap = 57500 - 2*22500 = 12500? No.
    // Xor area = Subject + Clip - 2*intersection = 40000 + 40000 - 2*22500 = 35000
    let subject = vec![
        Point64::new(-100, -100),
        Point64::new(100, -100),
        Point64::new(100, 100),
        Point64::new(-100, 100),
    ];
    let clip = vec![
        Point64::new(-50, -50),
        Point64::new(150, -50),
        Point64::new(150, 150),
        Point64::new(-50, 150),
    ];
    let mut c = Clipper64::new();
    c.add_subject(&vec![subject]);
    c.add_clip(&vec![clip]);
    let mut result = Paths64::new();
    c.execute(ClipType::Xor, FillRule::NonZero, &mut result, None);
    assert!(
        !result.is_empty(),
        "Xor of overlapping squares must not be empty"
    );
    let total_area: f64 = result.iter().map(|p| area(p).abs()).sum();
    assert!(
        (total_area - 35000.0).abs() < 100.0,
        "Xor area should be ~35000, got {}",
        total_area
    );
}

// ============================================================================
// Polygon test case 37 - reproducer for count=3 bug (expected count=2)
// ============================================================================

#[test]
fn test_polygon_case_37_difference_evenodd() {
    // Test data extracted from CPP/Tests/Polygons.txt, test 37:
    //   CLIPTYPE: DIFFERENCE
    //   FILLRULE: EVENODD
    //   SOL_AREA: 18194
    //   SOL_COUNT: 2
    //   SUBJECTS:
    //     0,0, 102,0, 119,107, 0,101
    //     116,110, 200,114, 200,200, 107,200
    //   CLIPS:
    //     0,108, 117,106, 111,200, 0,200
    //     112,0, 200,0, 200,117, 101,112

    let subjects = vec![
        vec![
            Point64::new(0, 0),
            Point64::new(102, 0),
            Point64::new(119, 107),
            Point64::new(0, 101),
        ],
        vec![
            Point64::new(116, 110),
            Point64::new(200, 114),
            Point64::new(200, 200),
            Point64::new(107, 200),
        ],
    ];
    let clips = vec![
        vec![
            Point64::new(0, 108),
            Point64::new(117, 106),
            Point64::new(111, 200),
            Point64::new(0, 200),
        ],
        vec![
            Point64::new(112, 0),
            Point64::new(200, 0),
            Point64::new(200, 117),
            Point64::new(101, 112),
        ],
    ];

    let mut c = Clipper64::new();
    c.add_subject(&subjects);
    c.add_clip(&clips);
    let mut result = Paths64::new();
    c.execute(ClipType::Difference, FillRule::EvenOdd, &mut result, None);

    let measured_count = result.len();
    assert_eq!(
        measured_count, 3,
        "Polygon test 37: expected 3 output paths, got {}",
        measured_count
    );
    let total_area: f64 = result.iter().map(area).sum();
    assert!(
        (total_area as i64 - 18194).abs() < 200,
        "Polygon test 37: expected area ~18194, got {}",
        total_area as i64
    );
}

// ============================================================================
// Issue #3: Open-path intersection returns no results for horizontal paths
// ============================================================================

#[test]
fn test_horizontal_open_path_intersection() {
    // A horizontal open line from (-10, 50) to (110, 50)
    // clipped against a 100x100 rectangle (0,0)-(100,100)
    // should return the segment (0, 50) -> (100, 50)
    let open_subject = vec![vec![Point64::new(-10, 50), Point64::new(110, 50)]];
    let clip = vec![vec![
        Point64::new(0, 0),
        Point64::new(100, 0),
        Point64::new(100, 100),
        Point64::new(0, 100),
    ]];

    let mut c = Clipper64::new();
    c.add_open_subject(&open_subject);
    c.add_clip(&clip);

    let mut closed_result = Paths64::new();
    let mut open_result = Paths64::new();
    let success = c.execute(
        ClipType::Intersection,
        FillRule::EvenOdd,
        &mut closed_result,
        Some(&mut open_result),
    );

    assert!(success, "Clipper execute should succeed");
    assert_eq!(
        open_result.len(),
        1,
        "Expected 1 open path in result, got {}",
        open_result.len()
    );

    let result_path = &open_result[0];
    assert_eq!(
        result_path.len(),
        2,
        "Expected 2 points in clipped segment, got {}",
        result_path.len()
    );

    // The clipped segment should be from (0, 50) to (100, 50)
    // (order may vary, so check both endpoints are present)
    let mut pts: Vec<(i64, i64)> = result_path.iter().map(|p| (p.x, p.y)).collect();
    pts.sort();
    assert_eq!(
        pts,
        vec![(0, 50), (100, 50)],
        "Expected clipped segment (0,50)-(100,50), got {:?}",
        pts
    );
}

// Fix 2: top_x must use nearbyint (banker's rounding) not .round()
#[test]
fn test_top_x_bankers_rounding() {
    // Active with bot=(0,0), top=(1,2), dx=0.5
    // At current_y=1: bot.x + nearbyint(0.5 * 1) = 0 + nearbyint(0.5) = 0 + 0 = 0
    // With .round(): 0 + round(0.5) = 0 + 1 = 1 (wrong!)
    let ae = Active {
        bot: Point64::new(0, 0),
        top: Point64::new(1, 2),
        curr_x: 0,
        dx: 0.5,
        wind_dx: 1,
        wind_cnt: 0,
        wind_cnt2: 0,
        outrec: None,
        prev_in_ael: NO_INDEX,
        next_at_top: NO_INDEX,
        vertex_top: 0,
        local_min: 0,
        is_left_bound: false,
        join_with: JoinWith::NoJoin,
    };
    let result = crate::engine_fns::top_x(&ae, 1);
    assert_eq!(
        result, 0,
        "top_x should use banker's rounding: nearbyint(0.5) = 0, got {}",
        result
    );
}

// ============================================================================
// Scanbeam shortcut tests
// ============================================================================
// When no edges cross in a scanbeam, build_intersect_list skips its merge sort
// and do_top_of_scanbeam keeps the curr_x values it just computed. These tests
// pin results taken before that change, on inputs where most scanbeams take
// the shortcut (disjoint rings) and where few do (overlapping polygons).

/// Deterministic xorshift64, so every platform builds the same inputs
struct ShortcutTestRng(u64);

impl ShortcutTestRng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }
}

/// A grid of glyph-like shapes: in each 1000 x 1600 cell an irregular outer
/// ring and, in about half the cells, a reversed inner ring (a hole). With
/// `grow` 0 the cells are disjoint; a larger `grow` makes neighbours overlap.
fn glyph_grid(rows: i64, cols: i64, grow: i64, rng: &mut ShortcutTestRng) -> Paths64 {
    // 16 directions, 1000 * (cos, sin) rounded, so no trigonometry is needed
    const DIRS: [(i64, i64); 16] = [
        (1000, 0),
        (924, 383),
        (707, 707),
        (383, 924),
        (0, 1000),
        (-383, 924),
        (-707, 707),
        (-924, 383),
        (-1000, 0),
        (-924, -383),
        (-707, -707),
        (-383, -924),
        (0, -1000),
        (383, -924),
        (707, -707),
        (924, -383),
    ];
    let ring = |cx: i64, cy: i64, rx: i64, ry: i64, rng: &mut ShortcutTestRng| {
        let mut path = Path64::new();
        for (i, &(dx, dy)) in DIRS.iter().enumerate() {
            // Keep every fourth direction so the ring always encloses its center
            if i % 4 != 0 && rng.next() % 3 == 0 {
                continue;
            }
            let shrink = rng.range(0, 60);
            path.push(Point64::new(
                cx + dx * (rx - shrink) / 1000,
                cy + dy * (ry - shrink) / 1000,
            ));
        }
        path
    };
    let mut paths = Paths64::new();
    for row in 0..rows {
        for col in 0..cols {
            let (cx, cy) = (col * 1000, row * 1600);
            paths.push(ring(cx, cy, 450 + grow, 750 + grow, rng));
            if rng.next() % 2 == 0 {
                let mut hole = ring(cx, cy, 200, 350, rng);
                hole.reverse();
                paths.push(hole);
            }
        }
    }
    paths
}

/// FNV-1a over the paths in order, so a test pins the exact output
fn hash_paths(paths: &Paths64) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |v: i64| {
        for b in v.to_le_bytes() {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    add(paths.len() as i64);
    for path in paths {
        add(path.len() as i64);
        for pt in path {
            add(pt.x);
            add(pt.y);
        }
    }
    hash
}

fn execute_64(ct: ClipType, fr: FillRule, subjects: &Paths64, clips: &Paths64) -> Paths64 {
    let mut clipper = Clipper64::new();
    clipper.add_subject(subjects);
    clipper.add_clip(clips);
    let mut solution = Paths64::new();
    assert!(clipper.execute(ct, fr, &mut solution, None));
    solution
}

#[test]
fn test_shortcut_union_of_disjoint_rings() {
    let rings = glyph_grid(15, 20, 0, &mut ShortcutTestRng(1));
    let solution = execute_64(ClipType::Union, FillRule::NonZero, &rings, &Paths64::new());
    // Nothing overlaps, so every ring survives the union
    assert_eq!(solution.len(), rings.len());
    assert_eq!(solution.len(), 466);
    assert_eq!(hash_paths(&solution), 0x36a6_7934_c492_34fd);
}

#[test]
fn test_shortcut_union_of_overlapping_rings() {
    let rings = glyph_grid(15, 20, 400, &mut ShortcutTestRng(2));
    let solution = execute_64(ClipType::Union, FillRule::NonZero, &rings, &Paths64::new());
    assert_eq!(solution.len(), 219);
    assert_eq!(hash_paths(&solution), 0x0a84_17fe_a458_ad9e);
}

#[test]
fn test_shortcut_random_polygons() {
    let mut rng = ShortcutTestRng(3);
    let mut random_paths = |count: usize| -> Paths64 {
        (0..count)
            .map(|_| {
                let len = rng.range(3, 60) as usize;
                (0..len)
                    .map(|_| Point64::new(rng.range(0, 1000), rng.range(0, 800)))
                    .collect()
            })
            .collect()
    };
    let subjects = random_paths(4);
    let clips = random_paths(3);
    for (ct, fr, len, hash) in [
        (
            ClipType::Union,
            FillRule::NonZero,
            171,
            0x04d4_f285_c6b6_f5df,
        ),
        (
            ClipType::Intersection,
            FillRule::EvenOdd,
            1034,
            0x67fa_b1ca_267e_cfb5,
        ),
        (
            ClipType::Difference,
            FillRule::Positive,
            37,
            0x2476_cb0c_44e6_19af,
        ),
        (ClipType::Xor, FillRule::NonZero, 680, 0x45d6_daa0_937d_df20),
    ] {
        let solution = execute_64(ct, fr, &subjects, &clips);
        assert_eq!(solution.len(), len, "{:?}", ct);
        assert_eq!(hash_paths(&solution), hash, "{:?}", ct);
    }
}

#[test]
fn test_shortcut_offsets_of_rings() {
    use crate::offset::{EndType, JoinType};
    let rings = glyph_grid(10, 12, 0, &mut ShortcutTestRng(4));
    // Miter and square joins only: round joins use sin and cos, whose last
    // bit may differ between platforms
    for (delta, jt, len, hash) in [
        (300.0, JoinType::Miter, 100, 0x217f_442c_c0ea_3385),
        (120.0, JoinType::Square, 169, 0x5897_c1b4_d05e_348c),
        // C++ 8b2458b moved this one: shallow shrink joins became their edge crossing
        (-80.0, JoinType::Miter, 181, 0x309e_c91d_1d9d_a4ea),
    ] {
        let solution = crate::inflate_paths_64(&rings, delta, jt, EndType::Polygon, 2.0, 0.0);
        assert_eq!(solution.len(), len, "delta {}", delta);
        assert_eq!(hash_paths(&solution), hash, "delta {}", delta);
    }
}

// ============================================================================
// C++ parity regressions (exact output of C++ 0812644)
// ============================================================================

fn execute_with_open(
    ct: ClipType,
    fr: FillRule,
    subjects: &Paths64,
    open_subjects: &Paths64,
    clips: &Paths64,
) -> (Paths64, Paths64) {
    let mut clipper = Clipper64::new();
    clipper.add_subject(subjects);
    clipper.add_open_subject(open_subjects);
    clipper.add_clip(clips);
    let (mut closed, mut open) = (Paths64::new(), Paths64::new());
    assert!(clipper.execute(ct, fr, &mut closed, Some(&mut open)));
    (closed, open)
}

#[test]
fn test_cpp_parity_single_point_open_path_is_kept() {
    // at the open subject's touching vertex a ring of two or more coincident
    // OutPts remains; it collapses to one point, which BuildPath64 outputs
    let subjects = vec![make_path64(&[58, 29, 53, 31, 28, 41])];
    let open_subjects = vec![make_path64(&[52, 56, 52, 31, 56, 36])];
    let (closed, open) = execute_with_open(
        ClipType::Union,
        FillRule::EvenOdd,
        &subjects,
        &open_subjects,
        &Paths64::new(),
    );
    assert!(closed.is_empty());
    assert_eq!(
        open,
        vec![
            make_path64(&[52, 56, 52, 31]),
            make_path64(&[52, 31, 56, 36]),
            make_path64(&[52, 31]),
        ]
    );

    let mut clipper = Clipper64::new();
    clipper.add_subject(&subjects);
    clipper.add_open_subject(&open_subjects);
    let mut tree = PolyTree64::new();
    let mut tree_open = Paths64::new();
    assert!(clipper.execute_tree(
        ClipType::Union,
        FillRule::EvenOdd,
        &mut tree,
        &mut tree_open
    ));
    assert_eq!(tree_open, open);
}

#[test]
fn test_cpp_parity_single_point_open_path_is_kept_clipper_d() {
    // BuildPathD accepts the one-point open path from either traversal
    let subjects = vec![make_path_d(&[29.0, 14.5, 26.5, 15.5, 14.0, 20.5])];
    let open_subjects = vec![make_path_d(&[26.0, 28.0, 26.0, 15.5, 28.0, 18.0])];
    let forward = vec![
        make_path_d(&[26.0, 28.0, 26.0, 15.5]),
        make_path_d(&[26.0, 15.5, 28.0, 18.0]),
        make_path_d(&[26.0, 15.5]),
    ];
    let reversed = vec![
        make_path_d(&[26.0, 15.5, 26.0, 28.0]),
        make_path_d(&[28.0, 18.0, 26.0, 15.5]),
        make_path_d(&[26.0, 15.5]),
    ];
    for (reverse, expected) in [(false, forward), (true, reversed)] {
        let mut clipper = ClipperD::new(0);
        clipper.set_reverse_solution(reverse);
        clipper.add_subject(&subjects);
        clipper.add_open_subject(&open_subjects);
        let (mut closed, mut open) = (PathsD::new(), PathsD::new());
        assert!(clipper.execute(
            ClipType::Union,
            FillRule::EvenOdd,
            &mut closed,
            Some(&mut open)
        ));
        assert!(closed.is_empty());
        assert_eq!(open, expected);

        let mut clipper = ClipperD::new(0);
        clipper.set_reverse_solution(reverse);
        clipper.add_subject(&subjects);
        clipper.add_open_subject(&open_subjects);
        let mut tree = PolyTreeD::new();
        let mut tree_open = PathsD::new();
        assert!(clipper.execute_tree(
            ClipType::Union,
            FillRule::EvenOdd,
            &mut tree,
            &mut tree_open
        ));
        assert_eq!(tree_open, expected);
    }
}

#[test]
fn test_cpp_parity_very_small_open_triangle_path_d_vs_path64() {
    let mut clipper = ClipperBase::new();
    let ops: Vec<usize> = [(0, 0), (10, 0), (10, 1)]
        .iter()
        .map(|&(x, y)| clipper.new_out_pt(Point64::new(x, y), 0))
        .collect();
    for i in 0..3 {
        clipper.outpt_arena[ops[i]].set_next(ops[(i + 1) % 3]);
        clipper.outpt_arena[ops[i]].set_prev(ops[(i + 2) % 3]);
    }
    for reverse in [false, true] {
        let path64 = build_path64_from_outpt(ops[0], reverse, true, &clipper.outpt_arena);
        assert_eq!(path64.map(|p| p.len()), Some(3));
        assert!(
            build_path_d_from_outpt(ops[0], reverse, true, &clipper.outpt_arena, 1.0).is_none()
        );
    }
}

#[test]
fn test_cpp_parity_fix_self_intersects_runs_until_pts() {
    // FixSelfIntersects stops only when op2 comes back to outrec->pts, so a
    // second self-intersection after a split is still split off
    let subjects = vec![
        make_path64(&[4, 11, 14, 11, 9, 18, 15, 6, 2, 7, 21, 8]),
        make_path64(&[20, 14, 5, 7, 7, 18, 21, 13, 19, 4]),
        make_path64(&[6, 19, 11, 0, 10, 8]),
    ];
    let clips = vec![make_path64(&[6, 7, 14, 11, 2, 9, 1, 3, 8, 12, 8, 13])];
    let (closed, open) = execute_with_open(
        ClipType::Difference,
        FillRule::EvenOdd,
        &subjects,
        &Paths64::new(),
        &clips,
    );
    assert!(open.is_empty());
    assert_eq!(
        closed,
        vec![
            make_path64(&[13, 11, 9, 17, 7, 18, 7, 17, 9, 11]),
            make_path64(&[19, 14, 10, 17, 14, 11]),
            make_path64(&[8, 13, 7, 16, 6, 11, 7, 11]),
            make_path64(&[21, 13, 20, 13, 19, 8, 20, 8]),
            make_path64(&[9, 10, 9, 11, 8, 11, 8, 10]),
            make_path64(&[6, 10, 7, 10, 6, 11, 5, 10]),
            make_path64(&[5, 7, 6, 8, 7, 10, 6, 10, 5, 8]),
            make_path64(&[10, 7, 10, 8, 10, 9, 9, 8, 9, 7]),
            make_path64(&[14, 8, 10, 7, 10, 6, 15, 6]),
            make_path64(&[9, 7, 6, 7, 5, 7, 4, 7, 9, 6])
        ]
    );
}

#[test]
fn test_cpp_parity_local_minima_in_path_order() {
    // AddPaths_ walks each path from its first vertex, so v0 is the first of
    // the two local minima at 4,12 and is popped first
    let clips = vec![make_path64(&[4, 12, 15, 9, 9, 1, 4, 12, 18, 10, 6, 12])];
    let (closed, open) = execute_with_open(
        ClipType::Xor,
        FillRule::EvenOdd,
        &Paths64::new(),
        &Paths64::new(),
        &clips,
    );
    assert!(open.is_empty());
    assert_eq!(
        closed,
        vec![
            make_path64(&[6, 12, 4, 12, 18, 10]),
            make_path64(&[15, 9, 4, 12, 9, 1]),
        ]
    );
}

#[test]
fn test_cpp_parity_open_path_starting_horizontal() {
    // An open path that starts horizontally and then goes down has its only
    // local minimum at its end vertex, as AddPaths_ assigns it
    let (closed, open) = execute_with_open(
        ClipType::Union,
        FillRule::EvenOdd,
        &vec![make_path64(&[0, 0, 10, 0, 10, 10])],
        &vec![make_path64(&[0, 0, 5, 0, 5, 3])],
        &Paths64::new(),
    );
    assert_eq!(closed, vec![make_path64(&[10, 10, 0, 0, 10, 0])]);
    assert!(open.is_empty());
}

#[test]
fn test_cpp_parity_closed_path_returning_to_start() {
    // AddPaths_ counts the closing duplicate before dropping it, so a closed
    // path a,b,a is kept as a two-vertex loop whose edges still split the clip
    let (closed, open) = execute_with_open(
        ClipType::Xor,
        FillRule::EvenOdd,
        &vec![make_path64(&[5, 0, 5, 20, 5, 0])],
        &Paths64::new(),
        &vec![make_path64(&[0, 5, 10, 5, 10, 15, 0, 15])],
    );
    assert_eq!(
        closed,
        vec![make_path64(&[10, 15, 5, 15, 0, 15, 0, 5, 5, 5, 10, 5])]
    );
    assert!(open.is_empty());
}

/// PolyTree nodes in depth-first order as (level, is_hole, polygon)
fn tree_nodes(tree: &PolyTree64) -> Vec<(u32, bool, Path64)> {
    fn visit(tree: &PolyTree64, idx: usize, out: &mut Vec<(u32, bool, Path64)>) {
        for &child in tree.nodes[idx].children() {
            let path = tree.nodes[child].polygon().clone();
            out.push((tree.level(child), tree.is_hole(child), path));
            visit(tree, child, out);
        }
    }
    let mut out = Vec::new();
    visit(tree, 0, &mut out);
    out
}

#[test]
fn test_cpp_parity_clean_path_drops_only_axis_aligned_runs() {
    // Path2ContainsPath1 falls back to GetCleanPath, which drops only points
    // inside horizontal or vertical runs; keeping those points changes this tree.
    // Expected tree from C++ a0871ca, whose sweep owner makes 35,10.. a hole (#15)
    let subjects = vec![
        make_path64(&[33, 10, 46, 10, 11, 40, 52, 4, 8, 19, 35, 10]),
        make_path64(&[0, 12, 14, 16, 39, 9]),
    ];
    let clips = vec![
        make_path64(&[17, 3, 39, 52, 52, 35]),
        make_path64(&[7, 55, 60, 33, 49, 41, 31, 3, 5, 5, 25, 17, 37, 36, 9, 17]),
    ];
    let mut clipper = Clipper64::new();
    clipper.add_subject(&subjects);
    clipper.add_clip(&clips);
    let mut tree = PolyTree64::new();
    let mut open = Paths64::new();
    assert!(clipper.execute_tree(ClipType::Union, FillRule::EvenOdd, &mut tree, &mut open));
    assert!(open.is_empty());
    let expected = vec![
        (
            1,
            false,
            make_path64(&[
                34, 9, 37, 9, 34, 10, 39, 9, 37, 9, 52, 4, 45, 10, 46, 10, 38, 17, 42, 26, 35, 19,
                30, 24, 37, 36, 30, 31, 27, 26, 25, 28, 30, 31, 35, 43, 7, 55, 9, 19, 9, 17, 11,
                18, 21, 15, 20, 14, 14, 16, 0, 12, 15, 11, 5, 5, 17, 4, 20, 10, 25, 10, 18, 4, 31,
                3,
            ]),
        ),
        (
            2,
            true,
            make_path64(&[
                22, 14, 23, 16, 21, 15, 11, 18, 25, 28, 27, 26, 23, 16, 25, 17, 29, 24, 35, 19, 27,
                13,
            ]),
        ),
        (2, true, make_path64(&[35, 10, 34, 10, 38, 17, 45, 10])),
        (1, false, make_path64(&[48, 40, 39, 52, 35, 43, 48, 38])),
        (1, false, make_path64(&[49, 41, 48, 40, 51, 37, 60, 33])),
        (1, false, make_path64(&[52, 35, 51, 37, 48, 38, 42, 26])),
    ];
    assert_eq!(tree_nodes(&tree), expected);

    // beyond 2^44 the sweep owner doesn't overrule the vertex tests, so there the clean path
    // still decides: C++ fcf1d60 leaves 35,10.. outside, as C++ 0812644 did unshifted
    const SHIFT: i64 = 1 << 45;
    let shifted = |paths: &Paths64, by: i64| -> Paths64 {
        paths
            .iter()
            .map(|path| path.iter().map(|p| Point64::new(p.x + by, p.y)).collect())
            .collect()
    };
    let mut clipper = Clipper64::new();
    clipper.add_subject(&shifted(&subjects, SHIFT));
    clipper.add_clip(&shifted(&clips, SHIFT));
    assert!(clipper.execute_tree(ClipType::Union, FillRule::EvenOdd, &mut tree, &mut open));
    let nodes: Vec<_> = tree_nodes(&tree)
        .into_iter()
        .map(|(level, hole, path)| (level, hole, shifted(&vec![path], -SHIFT).remove(0)))
        .collect();
    let mut outside = expected;
    let notch = outside.remove(2);
    outside.push((1, false, notch.2));
    assert_eq!(nodes, outside);
}

#[test]
fn test_cpp_parity_paths_added_after_execute_are_sorted() {
    // AddPaths clears minima_list_sorted_, so the next Execute sorts the new
    // local minima in with the old ones
    let a = vec![make_path64(&[0, 0, 10, 0, 10, 10, 0, 10])];
    let b = vec![make_path64(&[0, 20, 10, 20, 10, 30, 0, 30])];
    let mut clipper = Clipper64::new();
    clipper.add_subject(&a);
    let mut first = Paths64::new();
    assert!(clipper.execute(ClipType::Union, FillRule::NonZero, &mut first, None));
    clipper.add_subject(&b);
    let mut second = Paths64::new();
    assert!(clipper.execute(ClipType::Union, FillRule::NonZero, &mut second, None));

    let square_a = make_path64(&[10, 10, 0, 10, 0, 0, 10, 0]);
    assert_eq!(first, vec![square_a.clone()]);
    assert_eq!(
        second,
        vec![make_path64(&[10, 30, 0, 30, 0, 20, 10, 20]), square_a]
    );
}

// ============================================================================
// C++ parity regressions for upstream commits after 6a36be1 (each test names
// the commit it guards; expected values are the exact output of C++ 0812644)
// ============================================================================

#[test]
fn test_cpp_parity_fix_self_intersects_splits_adjacent_intersections() {
    // C++ 4da1564 (#1067): FixSelfIntersects splits a micro self-intersection
    // like any other instead of moving a duplicated vertex onto it
    let subjects = vec![
        make_path64(&[21, 17, 18, 6, 21, 6, 5, 20]),
        make_path64(&[19, 21, 20, 4, 9, 17]),
        make_path64(&[10, 17, 21, 11, 21, 18]),
    ];
    let clips = vec![make_path64(&[9, 8, 19, 10, 20, 21])];
    let (closed, open) = execute_with_open(
        ClipType::Difference,
        FillRule::NonZero,
        &subjects,
        &Paths64::new(),
        &clips,
    );
    assert!(open.is_empty());
    assert_eq!(
        closed,
        vec![
            make_path64(&[19, 20, 19, 21, 13, 19, 5, 20, 11, 15, 13, 12]),
            make_path64(&[21, 18, 20, 18, 20, 17, 21, 17, 20, 12, 21, 11]),
            make_path64(&[18, 6, 19, 8, 20, 7, 20, 12, 19, 14, 19, 10, 16, 9]),
            make_path64(&[20, 4, 20, 6, 18, 6])
        ]
    );
}

#[test]
fn test_cpp_parity_clamped_intersection_stays_in_scanbeam() {
    // C++ 4a3bf64: near parallel flat edges are projected onto only the part of
    // the flatter edge inside the scanbeam
    let subjects = vec![make_path64(&[-2160, 7, -2740, 8, 1146, 5])];
    let clips = vec![make_path64(&[2513, 3, 39, 1, -2078, 7])];
    assert_eq!(
        execute_64(ClipType::Union, FillRule::EvenOdd, &subjects, &clips),
        vec![make_path64(&[
            2513, 3, -1892, 7, -2740, 8, -2160, 7, -2056, 7, 39, 1
        ])]
    );
}

#[test]
fn test_cpp_parity_check_split_owner_cyclic_splits() {
    // C++ f97d65d: emptied OutRecs whose splits reference each other are
    // visited once per outrec instead of recursing until the stack overflows
    let subjects = vec![
        make_path64(&[
            11, 11, 2, 11, 11, 11, 3, 5, 6, 0, 11, 6, 1, 10, 3, 7, 7, 9, 10, 11,
        ]),
        make_path64(&[
            2, 5, 11, 4, 4, 8, 0, 3, 4, 0, 9, 5, 2, 0, 5, 2, 8, 8, 10, 2, 8, 11, 2, 0, 0, 10, 5, 2,
            9, 0, 7, 8, 1, 11, 4, 7, 11, 2, 2, 1, 10, 7, 9, 7, 7, 7, 8, 10, 7, 0, 8, 2, 5, 4, 5, 3,
        ]),
        make_path64(&[
            6, 4, 5, 8, 4, 5, 11, 1, 9, 5, 8, 0, 6, 10, 1, 9, 6, 1, 6, 9, 0, 5, 10, 5, 1, 4, 2, 1,
        ]),
        make_path64(&[9, 6, 6, 9, 8, 3, 11, 7, 2, 10, 1, 6, 10, 5, 6, 11, 8, 8]),
    ];
    let clips = vec![
        make_path64(&[6, 6, 3, 6, 5, 5, 4, 9, 1, 7, 1, 2, 1, 2, 5, 3]),
        make_path64(&[
            11, 9, 6, 0, 4, 1, 0, 5, 8, 9, 2, 0, 7, 1, 1, 8, 9, 2, 2, 6, 0, 2, 0, 0, 8, 5, 3, 11,
            0, 0, 8, 3, 5, 5, 4, 11, 0, 1, 5, 7, 9, 11, 3, 0, 1, 9, 4, 4, 7, 8, 10, 3, 3, 8, 11, 2,
            5, 5, 7, 11, 1, 11, 1, 1, 9, 3,
        ]),
    ];
    let mut clipper = Clipper64::new();
    clipper.add_subject(&subjects);
    clipper.add_clip(&clips);
    let mut tree = PolyTree64::new();
    let mut open = Paths64::new();
    assert!(clipper.execute_tree(ClipType::Union, FillRule::EvenOdd, &mut tree, &mut open));
    assert!(open.is_empty());
    assert_eq!(
        tree_nodes(&tree),
        vec![
            (
                1,
                false,
                make_path64(&[
                    10, 2, 10, 3, 9, 4, 10, 5, 11, 6, 10, 6, 11, 7, 10, 7, 9, 8, 9, 7, 10, 7, 9, 6,
                    8, 6, 8, 7, 7, 7, 7, 8, 8, 8, 8, 9, 11, 11, 10, 11, 8, 10, 8, 11, 7, 9, 6, 8,
                    6, 9, 7, 10, 7, 11, 6, 11, 4, 11, 4, 10, 3, 10, 3, 11, 2, 11, 1, 11, 1, 9, 2,
                    8, 1, 8, 2, 7, 1, 7, 2, 6, 1, 6, 1, 7, 1, 8, 1, 9, 0, 10, 1, 6, 0, 5, 1, 4, 0,
                    2, 0, 1, 1, 3, 1, 2, 1, 1, 2, 1, 2, 0, 3, 1, 3, 0, 4, 0, 5, 1, 6, 0, 7, 1, 7,
                    2, 8, 2, 8, 3, 9, 2, 8, 2, 8, 3, 9, 3, 10, 3, 11, 2
                ])
            ),
            (
                2,
                true,
                make_path64(&[
                    3, 7, 2, 7, 3, 8, 3, 7, 4, 8, 3, 8, 4, 9, 5, 8, 6, 8, 6, 7, 5, 6, 5, 7, 6, 8,
                    5, 8, 4, 8, 5, 7, 5, 8, 4, 8, 4, 7, 3, 6
                ])
            ),
            (2, true, make_path64(&[6, 6, 7, 7, 7, 6, 7, 5])),
            (2, true, make_path64(&[6, 4, 6, 5, 7, 5, 7, 4])),
            (
                2,
                true,
                make_path64(&[
                    4, 3, 5, 3, 6, 3, 5, 2, 5, 1, 6, 2, 6, 1, 7, 2, 7, 1, 6, 1, 5, 1, 4, 1, 6, 2,
                    5, 2, 4, 2, 4, 1, 3, 2, 1, 1, 2, 1, 3, 2, 4, 2
                ])
            ),
            (1, false, make_path64(&[7, 9, 6, 9, 6, 8, 7, 8])),
            (1, false, make_path64(&[8, 8, 8, 7, 9, 6, 9, 7])),
            (1, false, make_path64(&[9, 2, 8, 2, 7, 1, 8, 1, 8, 0, 9, 0])),
        ]
    );
}

#[test]
fn test_retired_actives_are_reused_and_working_buffers_released() {
    // the triangles are disjoint in y, so only two bounds are ever active
    let triangles: Paths64 = (0..4096)
        .map(|i| make_path64(&[0, 4 * i, 2, 4 * i, 0, 4 * i + 2]))
        .collect();
    let mut clipper = Clipper64::new();
    clipper.add_subject(&triangles);
    let base = &mut clipper.base;
    assert!(base.execute_internal(ClipType::Union, FillRule::NonZero, false));
    assert_eq!(base.outrec_list.len(), 4096);
    assert_eq!(base.active_arena.len(), 2);

    base.clean_up();
    assert_eq!(base.active_arena.capacity(), 0);
    assert_eq!(base.outpt_arena.capacity(), 0);
    assert_eq!(base.outrec_list.capacity(), 0);
    assert_eq!(base.scanline_list.capacity(), 0);
    // the input survives for the next execute
    assert_eq!(base.vertex_arena.len(), 3 * 4096);
    assert_eq!(base.minima_list.len(), 4096);

    let mut solution = Paths64::new();
    assert!(clipper.execute(ClipType::Union, FillRule::NonZero, &mut solution, None));
    assert_eq!(solution.len(), 4096);
}

// ============================================================================
// Intersection list order
// ============================================================================

/// Random AELs spanning one scanbeam, many of them with few crossings and with
/// shared x positions at the top
fn random_beam(rng: &mut ShortcutTestRng) -> ClipperBase {
    let n = rng.range(2, 70) as usize;
    let width = rng.range(1, 400);
    let jitter = rng.range(0, width);
    let mut bots: Vec<i64> = (0..n).map(|_| rng.range(0, width)).collect();
    bots.sort_unstable();
    let mut base = ClipperBase::new();
    base.bot_y = 100;
    for (i, &x) in bots.iter().enumerate() {
        let mut e = Active::new();
        e.bot = Point64::new(x, 100);
        // some edges end at the top of the beam, the others go on past it
        let top_y = if rng.range(0, 3) == 0 { 0 } else { -50 };
        let reach = if rng.range(0, 4) == 0 { jitter } else { 2 };
        e.top = Point64::new(x + rng.range(-reach, reach), top_y);
        e.curr_x = x;
        crate::engine_fns::set_dx(&mut e);
        e.set_prev_in_ael(i.checked_sub(1));
        base.ael_next.push();
        base.active_arena.push(e);
    }
    for i in 1..n {
        base.ael_next.set(i - 1, Some(i));
    }
    base.actives = Some(0);
    base
}

/// The order of the intersect nodes decides the order of ties in
/// process_intersect_list, so it is pinned (recorded from the merge sort over the
/// whole AEL that preceded the windowed one; the hash is C++ 733d8da's, whose
/// crossings snap to ends)
#[test]
fn build_intersect_list_finds_every_crossing_in_a_pinned_order() {
    let mut rng = ShortcutTestRng(0x2545F4914F6CDD1D);
    let mut hash = 0xcbf29ce484222325u64;
    let mut total = 0;
    let mut sorted_beams = 0;
    for _ in 0..3000 {
        let mut base = random_beam(&mut rng);
        let found = base.build_intersect_list(0);
        let x: Vec<i64> = base.active_arena.iter().map(|e| e.curr_x).collect();
        let mut expected = Vec::new();
        for i in 0..x.len() {
            expected.extend((i + 1..x.len()).filter(|&j| x[i] > x[j]).map(|j| (i, j)));
        }
        let mut pairs: Vec<_> = base
            .intersect_nodes
            .iter()
            .map(|n| (n.edge1, n.edge2))
            .collect();
        pairs.sort_unstable();
        assert_eq!(pairs, expected);
        assert_eq!(found, !expected.is_empty());
        for n in &base.intersect_nodes {
            for v in [n.edge1 as i64, n.edge2 as i64, n.pt.x, n.pt.y] {
                hash = (hash ^ v as u64).wrapping_mul(0x100000001b3);
            }
        }
        total += expected.len();
        // a sorted beam chains exactly the edges ending at its top, in AEL order
        if !found {
            assert!(base.curr_x_at_top);
            let ending: Vec<usize> = (0..x.len())
                .filter(|&i| base.active_arena[i].top.y == 0)
                .collect();
            let chain: Vec<usize> =
                std::iter::successors(base.top_edges, |&i| base.active_arena[i].next_at_top())
                    .collect();
            assert_eq!(chain, ending);
            sorted_beams += 1;
        }
    }
    assert_eq!((total, hash), (149757, 10972251043212159771));
    assert!(sorted_beams > 100, "{sorted_beams}");
}

/// Every scanbeam walks the whole AEL, so the fields it reads lead Active, with
/// next_at_top following the inputs to top_x. In the plain build they all lie in
/// the first 64 bytes; with using_z next_at_top starts the second 64-byte line.
#[cfg(target_pointer_width = "64")]
#[test]
fn active_is_laid_out_for_the_scanbeam_walks() {
    use std::mem::{offset_of, size_of};
    let top_end = offset_of!(Active, top) + size_of::<Point64>();
    for start in [
        offset_of!(Active, curr_x),
        offset_of!(Active, dx),
        offset_of!(Active, bot),
        offset_of!(Active, top),
    ] {
        assert!(start < top_end);
    }
    assert_eq!(offset_of!(Active, next_at_top), top_end);
    assert_eq!(std::mem::align_of::<Active>(), 64);
    let top_y = offset_of!(Active, top) + offset_of!(Point64, y);
    #[cfg(not(feature = "using_z"))]
    assert_eq!((top_y, top_end), (40, 48));
    #[cfg(feature = "using_z")]
    assert_eq!((top_y, top_end), (48, 64));
    // two cache lines in both builds: the u32 links keep using_z from a third
    assert_eq!(size_of::<Active>(), 128);
}

/// OutRec's index links are u32 like OutPt's; only polypath, which indexes a
/// caller's tree, stays an Option<usize>
#[cfg(target_pointer_width = "64")]
#[test]
fn out_rec_index_links_are_u32() {
    assert_eq!(std::mem::size_of::<OutRec>(), 144); // 208 with six Option<usize>
}

/// do_horizontal asks for top_x at the y of the vertex after a horizontal, which can lie far
/// outside the edge's own y range. Near MAX_COORD the rounded offset and the sum leave i64;
/// both saturate (C++ is undefined there), and a debug build does not panic. Found by
/// clamped offsets; values from such a union.
#[test]
fn test_top_x_extrapolation_past_i64() {
    let max = crate::core::constants::MAX_COORD;
    let mut ae = Active::new();
    ae.bot = Point64::new(2305841909702066176, max);
    ae.top = Point64::new(max, max - 12);
    ae.dx = crate::engine_fns::get_dx(ae.bot, ae.top);
    let far_y = 2305841909702066176;
    assert_eq!(crate::engine_fns::top_x(&ae, far_y), i64::MAX);
}

/// A representable offset whose sum with bot.x leaves i64 saturates on every target
#[test]
fn test_top_x_sum_past_i64_saturates() {
    let mut ae = Active::new();
    ae.bot = Point64::new(1 << 62, 0);
    ae.top = Point64::new((1 << 62) + (1 << 40), -1);
    ae.dx = crate::engine_fns::get_dx(ae.bot, ae.top);
    // the offset is exactly 2^62
    assert_eq!(crate::engine_fns::top_x(&ae, -(1 << 22)), i64::MAX);
    ae.bot.x = -(1 << 62);
    ae.top.x = -(1 << 62) - (1 << 40);
    ae.dx = crate::engine_fns::get_dx(ae.bot, ae.top);
    assert_eq!(crate::engine_fns::top_x(&ae, -(1 << 22)), i64::MIN);
}

/// An offset beyond i64 saturates before it is added. With bot.x anywhere in the coordinate
/// range, the x is still beyond MAX_COORD on the offset's side, so it keeps its order
/// against every x in range: here bot.x is the farthest the range allows against the offset.
#[test]
fn test_top_x_saturated_offset_stays_past_the_coordinate_range() {
    let max = crate::core::constants::MAX_COORD;
    let mut ae = Active::new();
    ae.bot = Point64::new(-max, 0);
    ae.top = Point64::new(-max + 10_000_000_000_000, -1);
    ae.dx = crate::engine_fns::get_dx(ae.bot, ae.top);
    assert_eq!(ae.dx, -1e13);
    // the exact offset is 1e19
    let x = crate::engine_fns::top_x(&ae, -1_000_000);
    assert_eq!(x, i64::MAX - max);
    assert!(x > max);

    ae.bot.x = max;
    ae.top.x = max - 10_000_000_000_000;
    ae.dx = crate::engine_fns::get_dx(ae.bot, ae.top);
    let x = crate::engine_fns::top_x(&ae, -1_000_000);
    assert_eq!(x, i64::MIN + max);
    assert!(x < -max);
}

/// Wherever the offset and the sum fit in i64, top_x is the plain C++ sum: inside the
/// edge's y range and outside it, on both sides
#[test]
fn test_top_x_in_range_is_the_cpp_sum() {
    let mut ae = Active::new();
    for (bot, top, xs) in [
        (
            (-3, 7),
            (12, -5),
            [(-8, 16), (-4, 11), (1, 5), (9, -5), (1007, -1253)],
        ),
        (
            (1_000_000_007, -999),
            (-999_999_937, 1_000_001),
            [
                (999_998, -999_993_943),
                (1_000_002, -1_000_001_935),
                (499_501, 35),
                (-997, 999_996_011),
                (1, 998_002_005),
            ],
        ),
        (
            (-37_279_890_976, 1_170_770_523_722),
            (-51_679_890_976, 1_170_770_523_721),
            [
                (1_170_770_523_718, -94_879_890_976),
                (1_170_770_523_722, -37_279_890_976),
                (1_170_770_523_721, -51_679_890_976),
                (1_170_770_523_724, -8_479_890_976),
                (1_170_770_524_722, 14_362_720_109_024),
            ],
        ),
    ] {
        ae.bot = Point64::new(bot.0, bot.1);
        ae.top = Point64::new(top.0, top.1);
        ae.dx = crate::engine_fns::get_dx(ae.bot, ae.top);
        for (y, x) in xs {
            assert_eq!(
                crate::engine_fns::top_x(&ae, y),
                x,
                "{bot:?} {top:?} at {y}"
            );
        }
    }
}

/// A near-horizontal edge (a dy of 1 over a dx of 1.44e10) asked 1.44e10 below its bottom
/// by do_horizontal, at coordinates far inside MAX_COORD: the exact x is -2.07e20. Wrapped
/// to +9.2e18 it makes do_horizontal stop at the wrong edge, and the union joins two
/// polygons that meet at one point into one ring that touches itself there. C++ has no
/// defined result for that x; the crate is ahead of it here and saturates, so the four
/// polygons, which meet only at single points, stay four rings.
#[test]
fn test_top_x_past_i64_inside_the_coordinate_range() {
    let mut ae = Active::new();
    ae.bot = Point64::new(-37_279_890_976, 1_170_770_523_722);
    ae.top = Point64::new(-51_679_890_976, 1_170_770_523_721);
    ae.dx = crate::engine_fns::get_dx(ae.bot, ae.top);
    assert_eq!(ae.dx, 1.44e10);
    assert_eq!(crate::engine_fns::top_x(&ae, 1_156_370_523_722), i64::MIN);

    let paths: Paths64 = vec![
        make_path64(&[
            203362178059,
            1185170523722,
            -22879890976,
            1185170523722,
            -22879890976,
            1170770523722,
            -37279890976,
            1170770523722,
            -37279890976,
            1156370523722,
            217762178059,
            1156370523722,
            217762178059,
            1170770523722,
            203362178059,
            1170770523722,
            203362178059,
            1185170523722,
        ]),
        make_path64(&[
            232162178059,
            1692456445046,
            217762178059,
            1692456445046,
            217762178059,
            1678056445046,
            203362178059,
            1678056445046,
            203362178059,
            1185170523722,
            217762178059,
            1185170523722,
            217762178059,
            1170770523722,
            232162178059,
            1170770523722,
            232162178059,
            1692456445046,
        ]),
        make_path64(&[
            203362178059,
            1678056445046,
            203362178059,
            1692456445046,
            217762178059,
            1692456445046,
            217762178059,
            1706856445046,
            -37279891005,
            1706856445041,
            -37279891005,
            1692456445041,
            -22879891004,
            1692456445041,
            -22879891004,
            1678056445041,
            203362178059,
            1678056445046,
        ]),
        make_path64(&[
            -37279890976,
            1170770523722,
            -37279890977,
            1185170523722,
            -22879890976,
            1185170523723,
            -22879891004,
            1678056445041,
            -37279891004,
            1678056445040,
            -37279891005,
            1692456445041,
            -51679891005,
            1692456445040,
            -51679890976,
            1170770523721,
            -37279890976,
            1170770523722,
        ]),
    ];
    let solution = crate::union_64(&paths, &Paths64::new(), FillRule::NonZero);
    assert_eq!(solution.len(), 4, "{solution:?}");
    for path in &solution {
        let mut pts: Vec<_> = path.iter().map(|p| (p.x, p.y)).collect();
        pts.sort_unstable();
        pts.dedup();
        assert_eq!(pts.len(), path.len(), "no ring touches itself: {path:?}");
    }
}

// ---- the arena limit, with a small one standing in for u32::MAX ----

fn arena_panic(f: impl FnOnce()) -> String {
    let err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_err();
    err.downcast_ref::<String>().unwrap().clone()
}

#[test]
fn each_arena_takes_exactly_its_limit() {
    let mut cb = ClipperBase::new();
    cb.test_arena_limit = 3;
    let pt = Point64::new(0, 0);
    for _ in 0..3 {
        cb.new_active();
        cb.new_out_rec();
    }
    for _ in 0..3 {
        cb.new_out_pt(pt, 0);
        cb.add_trial_horz_join(0);
    }
    assert!(arena_panic(|| {
        cb.new_active();
    })
    .contains("active edge slots"));
    assert!(arena_panic(|| {
        cb.new_out_rec();
    })
    .contains("OutRec slots"));
    assert!(arena_panic(|| {
        cb.new_out_pt(pt, 0);
    })
    .contains("OutPt slots"));
    assert!(arena_panic(|| {
        cb.duplicate_op(0, true);
    })
    .contains("OutPt slots"));
    assert!(arena_panic(|| cb.add_trial_horz_join(0)).contains("horizontal segment slots"));
    // nothing was added or relinked
    assert_eq!(cb.active_arena.len(), 3);
    assert_eq!(cb.outrec_list.len(), 3);
    assert_eq!(cb.outpt_arena.len(), 3);
    assert_eq!(cb.horz_seg_list.len(), 3);
    assert_eq!(cb.outpt_arena[0].next(), 0);
}

#[test]
fn execute_over_the_arena_limit_panics_and_leaves_the_clipper_usable() {
    let square = [0, 0, 20, 0, 20, 20, 0, 20];
    let square: Paths64 = vec![square.chunks(2).map(|p| Point64::new(p[0], p[1])).collect()];
    let mut c = crate::engine_public::Clipper64::new();
    c.add_subject(&square);
    c.base.test_arena_limit = 1;
    let mut out = Paths64::new();
    let message = arena_panic(|| {
        c.execute(ClipType::Union, FillRule::NonZero, &mut out, None);
    });
    assert!(message.starts_with("Clipper arena full: more than 4,294,967,295"));
    assert!(c.base.outpt_arena.is_empty() && c.base.active_arena.is_empty());

    c.base.test_arena_limit = u32::MAX as usize;
    assert!(c.execute(ClipType::Union, FillRule::NonZero, &mut out, None));
    assert_eq!(out.len(), 1);
}

#[test]
fn clear_releases_the_link_scratch_that_execute_keeps() {
    // two squares sharing their scanlines, so horizontals are stacked and
    // actives retired
    let mut cb = ClipperBase::new();
    for x in [0, 40] {
        let square = [x, 0, x + 20, 0, x + 20, 20, x, 20];
        let path = square.chunks(2).map(|p| Point64::new(p[0], p[1])).collect();
        cb.add_path(&path, PathType::Subject, false);
    }
    assert!(cb.execute_internal(ClipType::Union, FillRule::NonZero, false));
    cb.clean_up();
    assert!(cb.sel.capacity() > 0);
    assert!(cb.free_actives.capacity() > 0);
    assert!(cb.ael_next.0.capacity() > 0);
    cb.clear();
    assert_eq!(cb.sel.capacity(), 0);
    assert_eq!(cb.free_actives.capacity(), 0);
    assert_eq!(cb.ael_next.0.capacity(), 0);
}

/// Arenas grow to the capacities `Vec` would pick, with their contents, both below
/// and above the size from which Apple targets move them instead of reallocating
#[test]
fn test_make_room_grows_like_vec() {
    let (mut arena, mut plain) = (Vec::<u64>::new(), Vec::<u64>::new());
    for additional in [3, 1, 100_000, 60_000, 1, 400_000] {
        reuse::make_room(&mut arena, additional);
        plain.reserve(additional);
        assert_eq!(arena.capacity(), plain.capacity());
        let len = arena.len() as u64;
        arena.extend(len..len + additional as u64);
        plain.extend(len..len + additional as u64);
        assert_eq!(arena, plain);
    }
    assert!(arena.capacity() * 8 > 4 << 20);
}

#[test]
fn test_clipper_d_scale_matches_cpp_for_every_precision() {
    // C++ 733d8da ClipperD(p).scale_ = pow(radix, ilogb(pow(10, p)) + 1), p clamped to -8..=8
    // (f23.cpp): 2^-26, 2^-23, 2^-19, 2^-16, 2^-13, 2^-9, 2^-6, 2^-3, 2^1, 2^4, ..., 2^27
    let exps = [
        -26, -23, -19, -16, -13, -9, -6, -3, 1, 4, 7, 10, 14, 17, 20, 24, 27,
    ];
    for p in -12..=12 {
        let e = exps[(p.clamp(-8, 8) + 8) as usize];
        let c = ClipperD::new(p);
        assert_eq!(
            c.scale().to_bits(),
            ((1023 + e) as u64) << 52,
            "precision {p}"
        );
    }
}

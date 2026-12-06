/*******************************************************************************
 * Author    :  Angus Johnson (original C++), Rust port                        *
 * Date      :  2025                                                           *
 * Website   :  https://www.angusj.com                                         *
 * Copyright :  Angus Johnson 2010-2025                                        *
 * Purpose   :  Path Offset (Inflate/Shrink) group orientations                *
 * License   :  https://www.boost.org/LICENSE_1_0.txt                          *
 *******************************************************************************/

//! The path groups of `ClipperOffset` and the detection of their orientations:
//! which groups are wound against the others, and which holes are stray.
//!
//! Port from clipper.offset.h / clipper.offset.cpp. No result here depends on
//! the order in which a search visits candidates, so the sorts and the heap need
//! not break ties as the C++ standard library does.

use crate::core::{
    cross_product_sign, get_bounds_path, point_in_polygon, strip_duplicates_path, Path64, Paths64,
    Point64, PointInPolygonResult, Rect64,
};
use crate::offset::{is_closed_path, paths_range_bits, saturate_to_coord_range, EndType, JoinType};
use std::cell::Cell;
use std::cmp::Reverse;

// ---------------------------------------------------------------------------
// Group
// ---------------------------------------------------------------------------

/// A path's area, exactly, as its sign and twice its magnitude.
/// Port from clipper.offset.cpp ClipperOffset::Group::ExactArea; unlike C++,
/// it sums in an i128 and keeps the magnitude in a u128, where C++ uses two
/// 64-bit halves (and so needs no AddProduct).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExactArea {
    pub(crate) sign: i32,
    pub(crate) twice_magnitude: u128,
}

impl ExactArea {
    /// Port from clipper.offset.cpp ClipperOffset::Group::ExactArea::ExactArea
    pub(crate) fn new(path: &Path64) -> Self {
        // the shoelace sum may wrap around on the way, but it ends exact whenever twice the area
        // fits in 127 bits, as it does within Clipper's coordinate range unless the path winds
        // around often
        let mut sum = 0i128;
        let Some(mut prev) = path.last() else {
            return ExactArea {
                sign: 0,
                twice_magnitude: 0,
            };
        };
        for pt in path {
            sum = sum
                .wrapping_add(prev.x as i128 * pt.y as i128)
                .wrapping_sub(pt.x as i128 * prev.y as i128);
            prev = pt;
        }
        ExactArea {
            sign: sum.signum() as i32,
            // i128::MIN has the magnitude 2^127, as in C++
            twice_magnitude: sum.unsigned_abs(),
        }
    }
}

/// Internal grouping of paths with shared join/end types.
/// Direct port from clipper.offset.h ClipperOffset::Group
pub(crate) struct Group {
    pub(crate) paths_in: Paths64,
    /// of each path in a polygon group
    areas: Vec<ExactArea>,
    /// the largest closed path
    outer_idx: usize,
    /// sign of the largest closed path's area, 0 if none
    pub(crate) outer_sign: i32,
    /// holes no outer encloses, empty if there are none
    is_stray: Vec<bool>,
    pub(crate) is_reversed: bool,
    /// the input reached beyond the coordinate range, and `paths_in` holds it saturated
    pub(crate) out_of_range: bool,
    pub(crate) join_type: JoinType,
    pub(crate) end_type: EndType,
}

impl Group {
    /// Construct a new Group, stripping duplicates and finding its largest path.
    /// Direct port from clipper.offset.cpp ClipperOffset::Group::Group
    pub(crate) fn new(paths: &Paths64, join_type: JoinType, end_type: EndType) -> Self {
        let mut paths_in = paths.clone();

        // the offset's integer arithmetic can overflow beyond the coordinate range, so such
        // input is saturated before any geometry reads it, and execute fails unless
        // clamp_to_range accepts it
        let out_of_range = paths_range_bits(&paths_in) >> 63 != 0;
        if out_of_range {
            saturate_to_coord_range(&mut paths_in);
        }

        let is_joined = is_closed_path(end_type);

        for p in paths_in.iter_mut() {
            strip_duplicates_path(p, is_joined);
        }

        // the offset code assumes every path has at least one vertex
        paths_in.retain(|p| !p.is_empty());

        let areas: Vec<ExactArea> = if end_type == EndType::Polygon {
            paths_in.iter().map(ExactArea::new).collect()
        } else {
            Vec::new()
        };

        // sizes compare exactly, so paths of nearly equal size rank the same however they're
        // wound. The first path wins a tie.
        let (mut largest, mut outer_idx, mut outer_sign) = (0u128, 0, 0);
        for (i, a) in areas.iter().enumerate() {
            if a.twice_magnitude > largest {
                largest = a.twice_magnitude;
                outer_sign = a.sign;
                outer_idx = i;
            }
        }

        Group {
            paths_in,
            areas,
            outer_idx,
            outer_sign,
            is_stray: Vec::new(),
            is_reversed: false,
            out_of_range,
            join_type,
            end_type,
        }
    }

    /// Direct port from clipper.offset.h ClipperOffset::Group::IsStray
    pub(crate) fn is_stray(&self, path_idx: usize) -> bool {
        !self.is_stray.is_empty() && self.is_stray[path_idx]
    }
}

// ---------------------------------------------------------------------------
// Containment tests
// ---------------------------------------------------------------------------

/// True when path lies inside a container, judged by the first of its vertices
/// that `locate` doesn't put on the container's edge. A path touching it at
/// every vertex counts as inside.
/// Direct port from clipper.offset.cpp IsInside
fn is_inside(path: &Path64, mut locate: impl FnMut(Point64) -> PointInPolygonResult) -> bool {
    for &pt in path {
        let pip = locate(pt);
        if pip != PointInPolygonResult::IsOn {
            return pip == PointInPolygonResult::IsInside;
        }
    }
    true
}

/// True when any vertex of path is inside a container, or all of them are on
/// its edge.
/// Direct port from clipper.offset.cpp HasVertexInside
fn has_vertex_inside(
    path: &Path64,
    mut locate: impl FnMut(Point64) -> PointInPolygonResult,
) -> bool {
    let mut all_on = true;
    for &pt in path {
        match locate(pt) {
            PointInPolygonResult::IsInside => return true,
            PointInPolygonResult::IsOutside => all_on = false,
            PointInPolygonResult::IsOn => {}
        }
    }
    all_on
}

// ---------------------------------------------------------------------------
// BoundsTree
// ---------------------------------------------------------------------------

const NODE_SIZE: usize = 16;

struct Node {
    bounds: Rect64,
    first: usize,
    count: usize,
    active_count: usize,
}

/// Each node covers a run of items, which index the nodes of the level below,
/// or the boxes, and parents maps each of those to the node covering it.
struct Level {
    items: Vec<usize>,
    parents: Vec<usize>,
    nodes: Vec<Node>,
}

/// A static R-tree, packed by sorting the boxes into tiles. Tiling by rank
/// rather than by coordinate keeps it balanced however the boxes cluster. Boxes
/// can be marked active, and each node counts its active boxes, so a query for
/// active boxes skips whole subtrees of the others.
/// Direct port from clipper.offset.cpp BoundsTree
struct BoundsTree {
    boxes: Vec<Rect64>,
    is_active: Vec<bool>,
    levels: Vec<Level>,
}

impl BoundsTree {
    /// Direct port from clipper.offset.cpp BoundsTree::BoundsTree
    fn new(boxes: Vec<Rect64>) -> Self {
        let mut levels = Vec::new();
        let mut rects = boxes.clone();

        while !rects.is_empty() {
            let items = Self::tile_order(&rects);
            let mut parents = vec![0; rects.len()];
            let mut nodes: Vec<Node> = Vec::new();
            let mut node_rects = Vec::new();

            for (n, run) in items.chunks(NODE_SIZE).enumerate() {
                let mut bounds = Rect64::invalid();
                for &item in run {
                    let r = &rects[item];
                    bounds.left = bounds.left.min(r.left);
                    bounds.top = bounds.top.min(r.top);
                    bounds.right = bounds.right.max(r.right);
                    bounds.bottom = bounds.bottom.max(r.bottom);
                    parents[item] = n;
                }
                nodes.push(Node {
                    bounds,
                    first: n * NODE_SIZE,
                    count: run.len(),
                    active_count: 0,
                });
                node_rects.push(bounds);
            }

            levels.push(Level {
                items,
                parents,
                nodes,
            });

            if node_rects.len() == 1 {
                break;
            }
            rects = node_rects;
        }

        let is_active = vec![false; boxes.len()];
        BoundsTree {
            boxes,
            is_active,
            levels,
        }
    }

    /// Direct port from clipper.offset.cpp BoundsTree::SetActive
    fn set_active(&mut self, box_idx: usize, is_active: bool) {
        if self.is_active[box_idx] == is_active {
            return;
        }
        self.is_active[box_idx] = is_active;
        let mut item = box_idx;
        for level in &mut self.levels {
            item = level.parents[item];
            let node = &mut level.nodes[item];
            if is_active {
                node.active_count += 1;
            } else {
                node.active_count -= 1;
            }
        }
    }

    /// Calls `f` with the index of every box that meets, or of every active
    /// one, where `meets` must also hold for every box enclosing one that it
    /// holds for.
    /// Direct port from clipper.offset.cpp BoundsTree::Query
    fn query(&self, meets: impl Fn(&Rect64) -> bool, mut f: impl FnMut(usize), active_only: bool) {
        let Some(top) = self.levels.last() else {
            return;
        };
        let mut stack: Vec<(usize, usize)> = (0..top.nodes.len())
            .map(|i| (self.levels.len() - 1, i))
            .collect(); // level and node

        while let Some((level_idx, node_idx)) = stack.pop() {
            let level = &self.levels[level_idx];
            let node = &level.nodes[node_idx];

            if (active_only && node.active_count == 0) || !meets(&node.bounds) {
                continue;
            }

            for &item in &level.items[node.first..node.first + node.count] {
                if level_idx > 0 {
                    stack.push((level_idx - 1, item));
                } else if (!active_only || self.is_active[item]) && meets(&self.boxes[item]) {
                    f(item);
                }
            }
        }
    }

    /// Sorts by x into vertical slices about as many as there are tiles per
    /// slice, then by y.
    /// Port from clipper.offset.cpp BoundsTree::TileOrder; unlike C++, ties may
    /// order differently, which no result depends on.
    fn tile_order(rects: &[Rect64]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..rects.len()).collect();
        let mid_x = |i: usize| rects[i].left as f64 / 2.0 + rects[i].right as f64 / 2.0;
        let mid_y = |i: usize| rects[i].top as f64 / 2.0 + rects[i].bottom as f64 / 2.0;
        order.sort_unstable_by(|&a, &b| mid_x(a).total_cmp(&mid_x(b)));
        let tiles = rects.len().div_ceil(NODE_SIZE);
        let slices = (tiles as f64).sqrt().ceil() as usize;
        let slice_len = tiles.div_ceil(slices) * NODE_SIZE;

        for slice in order.chunks_mut(slice_len) {
            slice.sort_unstable_by(|&a, &b| mid_y(a).total_cmp(&mid_y(b)));
        }

        order
    }
}

// ---------------------------------------------------------------------------
// Point location
// ---------------------------------------------------------------------------

/// Locates points in one polygon with the same result as `point_in_polygon`,
/// but visits only the edges whose bounds hold the point, then those crossing
/// the point's y to its left. The even-odd parity of a point off the edges
/// doesn't depend on which ray counts the crossings.
/// Direct port from clipper.offset.cpp PolygonIndex
struct PolygonIndex<'a> {
    polygon: &'a Path64,
    edges: BoundsTree,
}

impl<'a> PolygonIndex<'a> {
    /// Direct port from clipper.offset.cpp PolygonIndex::PolygonIndex and
    /// PolygonIndex::EdgeBounds
    fn new(polygon: &'a Path64) -> Self {
        let edge_bounds = (0..polygon.len())
            .map(|i| {
                let a = polygon[i];
                let b = polygon[(i + 1) % polygon.len()];
                Rect64::new(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y))
            })
            .collect();
        PolygonIndex {
            polygon,
            edges: BoundsTree::new(edge_bounds),
        }
    }

    /// Direct port from clipper.offset.cpp PolygonIndex::Vertex
    fn vertex(&self, i: usize) -> Point64 {
        self.polygon[if i == self.polygon.len() { 0 } else { i }]
    }

    /// Direct port from clipper.offset.cpp PolygonIndex::Locate
    fn locate(&self, pt: Point64) -> PointInPolygonResult {
        let is_on = Cell::new(false);

        self.edges.query(
            |r| {
                !is_on.get()
                    && r.left <= pt.x
                    && r.right >= pt.x
                    && r.top <= pt.y
                    && r.bottom >= pt.y
            },
            |i| is_on.set(cross_product_sign(self.vertex(i), self.vertex(i + 1), pt) == 0),
            false,
        );

        if is_on.get() {
            return PointInPolygonResult::IsOn;
        }

        // with a half-open rule, an edge lying along the ray never crosses it
        let mut is_inside = false;

        self.edges.query(
            |r| r.left <= pt.x && r.top <= pt.y && r.bottom > pt.y,
            |i| {
                let a = self.vertex(i);
                let b = self.vertex(i + 1);
                let d = cross_product_sign(a, b, pt);
                if (a.y > pt.y) != (b.y > pt.y) && (if a.y < b.y { d < 0 } else { d > 0 }) {
                    is_inside = !is_inside;
                }
            },
            false,
        );

        if is_inside {
            PointInPolygonResult::IsInside
        } else {
            PointInPolygonResult::IsOutside
        }
    }
}

/// Polygons with fewer vertices than this are searched edge by edge
const MIN_INDEXED_SIZE: usize = 64;

/// Locates points in a set of polygons. A large polygon gets an edge index on
/// its first use, since many small paths may be tested against it.
/// Direct port from clipper.offset.cpp PolygonLocator
struct PolygonLocator<'a> {
    /// boxed, so a polygon never indexed costs one pointer, as C++'s `unique_ptr` does
    indexes: Vec<Option<Box<PolygonIndex<'a>>>>,
}

impl<'a> PolygonLocator<'a> {
    fn new(count: usize) -> Self {
        PolygonLocator {
            indexes: (0..count).map(|_| None).collect(),
        }
    }

    /// Direct port from clipper.offset.cpp PolygonLocator::Locate
    fn locate(
        &mut self,
        pt: Point64,
        polygon: &'a Path64,
        polygon_idx: usize,
    ) -> PointInPolygonResult {
        if polygon.len() < MIN_INDEXED_SIZE {
            return point_in_polygon(pt, polygon);
        }
        self.indexes[polygon_idx]
            .get_or_insert_with(|| Box::new(PolygonIndex::new(polygon)))
            .locate(pt)
    }
}

// ---------------------------------------------------------------------------
// Group orientations
// ---------------------------------------------------------------------------

/// An area's magnitude as (high, low) limbs, which order as the u128 does
type Limbs = (u64, u64);

fn limbs(magnitude: u128) -> Limbs {
    ((magnitude >> 64) as u64, magnitude as u64)
}

/// A path with an area, and where it came from
struct PathRef {
    /// not a u128, whose 16-byte alignment pads the record on some 32-bit targets
    size: Limbs,
    group_idx: usize,
    path_idx: usize,
}

/// Moves the candidate at `root` down until neither child indexes a smaller path
fn sift_down(heap: &mut [usize], mut root: usize, paths: &[PathRef]) {
    let size = |i: usize| paths[i].size;
    loop {
        let mut child = 2 * root + 1;
        if child >= heap.len() {
            return;
        }
        if child + 1 < heap.len() && size(heap[child + 1]) < size(heap[child]) {
            child += 1;
        }
        if size(heap[root]) <= size(heap[child]) {
            return;
        }
        heap.swap(root, child);
        root = child;
    }
}

/// Orders indices of paths into a heap with a smallest path first, in linear
/// time. `BinaryHeap` would have to hold each size beside its index.
/// Stands in for std::make_heap in clipper.offset.cpp SetGroupOrientations
fn make_heap(heap: &mut [usize], paths: &[PathRef]) {
    for root in (0..heap.len() / 2).rev() {
        sift_down(heap, root, paths);
    }
}

/// Takes an index of a smallest path off a heap built by `make_heap`.
/// Stands in for std::pop_heap in clipper.offset.cpp SetGroupOrientations
fn pop_heap(heap: &mut Vec<usize>, paths: &[PathRef]) -> Option<usize> {
    if heap.is_empty() {
        return None;
    }
    let smallest = heap.swap_remove(0);
    sift_down(heap, 0, paths);
    Some(smallest)
}

/// Sets `is_reversed` and the stray holes of every group.
/// Port from clipper.offset.cpp ClipperOffset::SetGroupOrientations; unlike
/// C++, it takes the groups as a parameter, and stores the decisions that
/// depend on other paths once all are made.
///
/// Accepted allocation differences: where C++ writes its decisions into its
/// groups, `find_orientations` (run with mixed windings or any hole) allocates for
/// its decisions (1 + size_of::<Vec<bool>>()) bytes per group in two blocks, a
/// decision byte and an empty stray-flag `Vec`; and each execute gives a group with
/// stray holes a fresh flag buffer, one byte per path, where C++ keeps its capacity.
/// Writing the decisions into the groups would need the geometry borrowed apart
/// from them. Each offset workload of the timing harness is a single group; its
/// ring-offset workloads (2,000 positive and 986 negative rings) take the decision
/// allocations, and none has stray holes.
pub(crate) fn set_group_orientations(groups: &mut [Group]) {
    for g in groups.iter_mut() {
        g.is_reversed = g.outer_sign < 0;
        g.is_stray.clear();
    }

    if let Some((is_reversed, is_stray)) = find_orientations(groups) {
        for ((g, reversed), stray) in groups.iter_mut().zip(is_reversed).zip(is_stray) {
            g.is_reversed = reversed;
            g.is_stray = stray;
        }
    }
}

/// Each group's `is_reversed` and `is_stray`, or None when every group keeps the
/// ones it has: wound as its largest path, with no strays.
/// Port from clipper.offset.cpp ClipperOffset::SetGroupOrientations; unlike
/// C++, it returns the decisions instead of storing them as it goes, and orders
/// paths with `sort_by_key`.
fn find_orientations(groups: &[Group]) -> Option<(Vec<bool>, Vec<Vec<bool>>)> {
    // a group's outers share the orientation of its largest closed path, which a hole touching
    // its outer or a stray sliver left by clipping can't outweigh. Flagging groups as 'reversed'
    // (negating delta etc.) is much more efficient than reversing every path.
    let mut paths: Vec<PathRef> = Vec::new();
    let mut group_ends: Vec<usize> = Vec::new(); // where each group's paths end in paths
    let mut outer_refs = vec![0; groups.len()]; // each group's largest path in paths
    let (mut has_ccw, mut has_cw, mut has_holes) = (false, false, false);

    for (i, g) in groups.iter().enumerate() {
        has_ccw = has_ccw || g.outer_sign > 0;
        has_cw = has_cw || g.outer_sign < 0;

        for (j, a) in g.areas.iter().enumerate() {
            if a.sign == 0 {
                continue;
            }
            has_holes = has_holes || a.sign != g.outer_sign;
            if j == g.outer_idx {
                outer_refs[i] = paths.len();
            }
            paths.push(PathRef {
                size: limbs(a.twice_magnitude),
                group_idx: i,
                path_idx: j,
            });
        }

        group_ends.push(paths.len());
    }

    // only a group wound against another can hold that group's holes
    let is_mixed = has_ccw && has_cw;

    if !is_mixed && !has_holes {
        return None;
    }

    // only nesting needs the paths' bounds
    let bounds: Vec<Rect64> = paths
        .iter()
        .map(|p| get_bounds_path(&groups[p.group_idx].paths_in[p.path_idx]))
        .collect();

    let mut is_reversed: Vec<bool> = groups.iter().map(|g| g.is_reversed).collect();
    let mut is_stray: Vec<Vec<bool>> = vec![Vec::new(); groups.len()];

    // A group wound against another holds that group's holes when its largest path lies inside
    // one of that group's outers, and the innermost enclosing path decides, so a group inside
    // another group's hole stays an island. A hole that no outer at least as large encloses is
    // stray and contributes nothing, since offsetting it alone would leave the loops its concave
    // joins add. Each decision depends only on paths at least as large, so settling from the
    // largest path down, with a group's own largest path first among equals, settles everything
    // in one pass whatever the AddPaths order. Without mixed orientations no group turns into
    // holes, so any order will do.
    let is_group_outer = |p: &PathRef| p.path_idx == groups[p.group_idx].outer_idx;
    let mut order: Vec<usize> = (0..paths.len()).collect();

    if is_mixed {
        order.sort_by_key(|&i| (Reverse(paths[i].size), !is_group_outer(&paths[i])));
    }

    let path_of = |i: usize| &groups[paths[i].group_idx].paths_in[paths[i].path_idx];
    let sign_of = |i: usize| groups[paths[i].group_idx].areas[paths[i].path_idx].sign;
    let is_outer =
        |i: usize, is_reversed: &[bool]| (sign_of(i) < 0) == is_reversed[paths[i].group_idx];
    let stray =
        |p: &PathRef, is_stray: &[Vec<bool>]| is_stray[p.group_idx].get(p.path_idx) == Some(&true);

    // the outers are active, so a hole looking for one skips the holes around it. Holes inside
    // their own group's outer don't need the tree at all.
    let mut tree: Option<BoundsTree> = None;
    let new_tree = |is_reversed: &[bool]| {
        let mut tree = BoundsTree::new(bounds.clone());
        for i in 0..paths.len() {
            tree.set_active(i, is_outer(i, is_reversed));
        }
        tree
    };

    let mut locator = PolygonLocator::new(paths.len());
    let mut enclosers: Vec<usize> = Vec::new(); // kept, so each search reuses its buffer

    for k in order {
        let group_idx = paths[k].group_idx;
        let g = &groups[group_idx];
        let path = path_of(k);
        let path_bounds = bounds[k];

        if is_group_outer(&paths[k]) {
            if !is_mixed {
                continue;
            }

            let tree = tree.get_or_insert_with(|| new_tree(&is_reversed));
            enclosers.clear();

            tree.query(
                |r| r.contains_rect(&path_bounds),
                |i| {
                    if paths[i].group_idx != group_idx
                        && paths[i].size > paths[k].size
                        && !stray(&paths[i], &is_stray)
                    {
                        enclosers.push(i);
                    }
                },
                false,
            );

            // a heap, since only the smallest few enclosers are usually needed
            make_heap(&mut enclosers, &paths);
            let mut innermost_size: Option<Limbs> = None;
            let mut is_hole = false;

            while let Some(i) = pop_heap(&mut enclosers, &paths) {
                let size = paths[i].size;
                if innermost_size.is_some_and(|innermost| size > innermost) {
                    break;
                }
                if !is_inside(path, |pt| locator.locate(pt, path_of(i), i)) {
                    continue;
                }
                innermost_size = Some(size);
                // the enclosing path must be one of its group's outers, wound against this group
                if is_outer(i, &is_reversed) && sign_of(i) != g.outer_sign {
                    is_hole = true;
                }
            }

            if !is_hole {
                continue;
            }

            is_reversed[group_idx] = !is_reversed[group_idx];
            let first = if group_idx > 0 {
                group_ends[group_idx - 1]
            } else {
                0
            };
            for i in first..group_ends[group_idx] {
                tree.set_active(i, is_outer(i, &is_reversed));
            }
            continue;
        }

        if is_outer(k, &is_reversed) {
            continue;
        }

        // a hole with a vertex inside an outer counts as enclosed, so one poking out still cuts it
        let own_outer = outer_refs[group_idx];
        let is_enclosed = Cell::new(
            is_outer(own_outer, &is_reversed)
                && has_vertex_inside(path, |pt| locator.locate(pt, path_of(own_outer), own_outer)),
        );

        if !is_enclosed.get() {
            tree.get_or_insert_with(|| new_tree(&is_reversed)).query(
                |r| !is_enclosed.get() && r.intersects(&path_bounds),
                |i| {
                    if paths[i].size >= paths[k].size {
                        is_enclosed.set(has_vertex_inside(path, |pt| {
                            locator.locate(pt, path_of(i), i)
                        }));
                    }
                },
                true,
            );
        }

        if is_enclosed.get() {
            continue;
        }

        if is_stray[group_idx].is_empty() {
            is_stray[group_idx] = vec![false; g.paths_in.len()];
        }
        is_stray[group_idx][paths[k].path_idx] = true;
    }

    Some((is_reversed, is_stray))
}

#[cfg(test)]
#[path = "offset_orientation_tests.rs"]
mod tests;

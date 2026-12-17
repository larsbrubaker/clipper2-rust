//! Public polygon clipper API types
//!
//! Contains PolyPath/PolyTree types, Clipper64, and ClipperD.
//! Direct port from clipper.engine.h
//! Copyright (c) Angus Johnson 2010-2025

use crate::core::*;
use crate::engine::*;
use crate::engine_fns::*;

// ============================================================================
// PolyPath - Tree structure for polygon results
// Direct port from clipper.engine.h line 298
// ============================================================================

/// PolyPath64 - Integer coordinate polytree node
/// Direct port from clipper.engine.h line 334
#[derive(Debug, Clone)]
pub struct PolyPath64 {
    parent: Option<usize>, // index into polytree arena
    children: Vec<usize>,  // indices into polytree arena
    pub(crate) polygon: Path64,
}

impl PolyPath64 {
    pub fn new() -> Self {
        Self {
            parent: None,
            children: Vec::new(),
            polygon: Path64::new(),
        }
    }

    pub fn with_parent(parent_idx: usize) -> Self {
        Self {
            parent: Some(parent_idx),
            children: Vec::new(),
            polygon: Path64::new(),
        }
    }

    pub fn with_path(parent_idx: usize, path: Path64) -> Self {
        Self {
            parent: Some(parent_idx),
            children: Vec::new(),
            polygon: path,
        }
    }

    pub fn polygon(&self) -> &Path64 {
        &self.polygon
    }

    pub fn count(&self) -> usize {
        self.children.len()
    }

    pub fn parent(&self) -> Option<usize> {
        self.parent
    }

    pub fn children(&self) -> &[usize] {
        &self.children
    }
}

impl Default for PolyPath64 {
    fn default() -> Self {
        Self::new()
    }
}

/// PolyTree64 arena - stores all PolyPath64 nodes
/// Direct port from clipper.engine.h PolyTree64
pub struct PolyTree64 {
    pub nodes: Vec<PolyPath64>,
}

impl PolyTree64 {
    pub fn new() -> Self {
        // Root node is always at index 0
        let root = PolyPath64::new();
        Self { nodes: vec![root] }
    }

    /// Add a child path to a parent node
    pub fn add_child(&mut self, parent_idx: usize, path: Path64) -> usize {
        assert!(parent_idx < self.nodes.len(), "parent must already exist");
        let child_idx = self.nodes.len();
        self.nodes.push(PolyPath64::with_path(parent_idx, path));
        self.nodes[parent_idx].children.push(child_idx);
        child_idx
    }

    /// Get the root node
    pub fn root(&self) -> &PolyPath64 {
        &self.nodes[0]
    }

    /// Clear the tree
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.nodes.push(PolyPath64::new());
    }

    /// Distance to the root.
    ///
    /// # Panics
    /// If the parent chain cycles, has a missing node or exceeds u32 depth.
    pub fn level(&self, node_idx: usize) -> u32 {
        crate::tree_depth::level(self.nodes.len(), node_idx, |i| self.nodes[i].parent)
            .expect("invalid polygon parent chain")
    }

    /// Check if a node is a hole
    pub fn is_hole(&self, node_idx: usize) -> bool {
        crate::tree_depth::hole(self.level(node_idx))
    }

    /// Area of a node and everything below it
    /// Port from clipper.engine.h PolyPath64::Area. However deep the tree, it takes no
    /// more of the stack
    pub fn area_of(&self, node_idx: usize) -> f64 {
        subtree_area(
            node_idx,
            |node_idx| area(&self.nodes[node_idx].polygon),
            |node_idx| &self.nodes[node_idx].children,
        )
    }
}

impl Default for PolyTree64 {
    fn default() -> Self {
        Self::new()
    }
}

/// The area of a node plus, for each child in turn, the area of the child's whole
/// subtree, given a node's own area and its children.
/// C++'s PolyPath64::Area and PolyPathD::Area call themselves for each child. Sums of
/// doubles depend on how they are grouped, so this adds a subtree's total to its parent's
/// running sum just as they do; unlike them, it keeps the sums of the nodes it is below
/// in a `Vec`, so a tree as deep as its input has rings inside rings can't overflow the
/// stack
fn subtree_area<'a>(
    node_idx: usize,
    area_of_node: impl Fn(usize) -> f64,
    children: impl Fn(usize) -> &'a [usize],
) -> f64 {
    // for each node above the current one: the node, its next child, and its sum so far
    let mut above: Vec<(usize, usize, f64)> = Vec::new();
    let (mut node_idx, mut next_child, mut sum) = (node_idx, 0, area_of_node(node_idx));

    loop {
        if let Some(&child_idx) = children(node_idx).get(next_child) {
            above.push((node_idx, next_child + 1, sum));
            (node_idx, next_child, sum) = (child_idx, 0, area_of_node(child_idx));
        } else if let Some((parent_idx, parent_next, parent_sum)) = above.pop() {
            (node_idx, next_child, sum) = (parent_idx, parent_next, parent_sum + sum);
        } else {
            return sum;
        }
    }
}

/// PolyPathD - Double coordinate polytree node
/// Direct port from clipper.engine.h line 385
#[derive(Debug, Clone)]
pub struct PolyPathD {
    parent: Option<usize>,
    children: Vec<usize>,
    polygon: PathD,
    pub(crate) scale: f64,
}

impl PolyPathD {
    pub fn new() -> Self {
        Self {
            parent: None,
            children: Vec::new(),
            polygon: PathD::new(),
            scale: 1.0,
        }
    }

    pub fn with_parent(parent_idx: usize, scale: f64) -> Self {
        Self {
            parent: Some(parent_idx),
            children: Vec::new(),
            polygon: PathD::new(),
            scale,
        }
    }

    pub fn polygon(&self) -> &PathD {
        &self.polygon
    }

    pub fn set_polygon(&mut self, polygon: PathD) {
        self.polygon = polygon;
    }

    pub fn count(&self) -> usize {
        self.children.len()
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale;
    }

    pub fn parent(&self) -> Option<usize> {
        self.parent
    }

    pub fn children(&self) -> &[usize] {
        &self.children
    }
}

impl Default for PolyPathD {
    fn default() -> Self {
        Self::new()
    }
}

/// PolyTreeD arena
pub struct PolyTreeD {
    pub nodes: Vec<PolyPathD>,
}

impl PolyTreeD {
    pub fn new() -> Self {
        Self {
            nodes: vec![PolyPathD::new()],
        }
    }

    pub fn add_child(&mut self, parent_idx: usize, path: PathD) -> usize {
        let scale = self.nodes[parent_idx].scale;
        let child_idx = self.nodes.len();
        let mut node = PolyPathD::with_parent(parent_idx, scale);
        node.polygon = path;
        self.nodes.push(node);
        self.nodes[parent_idx].children.push(child_idx);
        child_idx
    }

    pub fn add_child_from_path64(&mut self, parent_idx: usize, path: &Path64) -> usize {
        let scale = self.nodes[parent_idx].scale;
        let child_idx = self.nodes.len();
        let mut node = PolyPathD::with_parent(parent_idx, scale);
        let mut error_code = 0;
        node.polygon = scale_path(path, scale, scale, &mut error_code);
        self.nodes.push(node);
        self.nodes[parent_idx].children.push(child_idx);
        child_idx
    }

    pub fn root(&self) -> &PolyPathD {
        &self.nodes[0]
    }

    /// Drop all descendants; the root keeps its scale.
    /// Direct port from clipper.engine.h PolyPathD::Clear
    pub fn clear(&mut self) {
        self.nodes.truncate(1);
        match self.nodes.first_mut() {
            Some(root) => root.children.clear(),
            None => self.nodes.push(PolyPathD::new()),
        }
    }

    pub fn set_scale(&mut self, scale: f64) {
        self.nodes[0].scale = scale;
    }

    /// Distance to the root.
    ///
    /// # Panics
    /// If the parent chain cycles, has a missing node or exceeds u32 depth.
    pub fn level(&self, node_idx: usize) -> u32 {
        crate::tree_depth::level(self.nodes.len(), node_idx, |i| self.nodes[i].parent)
            .expect("invalid polygon parent chain")
    }

    pub fn is_hole(&self, node_idx: usize) -> bool {
        crate::tree_depth::hole(self.level(node_idx))
    }

    /// Area of a node and everything below it
    /// Port from clipper.engine.h PolyPathD::Area. However deep the tree, it takes no
    /// more of the stack
    pub fn area_of(&self, node_idx: usize) -> f64 {
        subtree_area(
            node_idx,
            |node_idx| area(&self.nodes[node_idx].polygon),
            |node_idx| &self.nodes[node_idx].children,
        )
    }
}

impl Default for PolyTreeD {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// CleanUpOnExit - cleans up however an execute call exits
// Direct port from clipper.engine.h ClipperBase::CleanUpOnExit
// ============================================================================

/// A clipper that owns a `ClipperBase` ([`CleanUpOnExit`] cleans it up).
/// No C++ counterpart: C++'s guard holds `ClipperBase&`, while Rust's must
/// borrow the whole clipper so execute can still call its `build_*` functions.
trait OwnsClipperBase {
    fn clipper_base(&mut self) -> &mut ClipperBase;
}

impl OwnsClipperBase for Clipper64 {
    fn clipper_base(&mut self) -> &mut ClipperBase {
        &mut self.base
    }
}

impl OwnsClipperBase for ClipperD {
    fn clipper_base(&mut self) -> &mut ClipperBase {
        &mut self.base
    }
}

/// Calls `clean_up` when an execute call returns or unwinds (a z callback can
/// panic), so a clipper is never left holding the state of an unfinished operation.
/// Port from clipper.engine.h ClipperBase::CleanUpOnExit; unlike C++, the guard
/// holds the clipper's only `&mut` borrow, so execute reaches the clipper through it.
struct CleanUpOnExit<'a, C: OwnsClipperBase>(&'a mut C);

impl<C: OwnsClipperBase> Drop for CleanUpOnExit<'_, C> {
    fn drop(&mut self) {
        self.0.clipper_base().clean_up();
    }
}

// ============================================================================
// Clipper64 - Public int64 clipper
// Direct port from clipper.engine.h line 459
// ============================================================================

/// Main integer-coordinate polygon clipper
/// Direct port from clipper.engine.h line 459
pub struct Clipper64 {
    pub(crate) base: ClipperBase,
}

impl Clipper64 {
    /// The size of one slot of the vertex arena. Not part of the API: the allocation
    /// tests under `tests/` read it, and it may change or go in any release.
    #[doc(hidden)]
    pub const VERTEX_SIZE: usize = std::mem::size_of::<crate::engine::Vertex>();

    /// The number of slots the vertex arena has reserved. Not part of the API: the
    /// allocation tests under `tests/` read it, and it may change or go in any release.
    #[doc(hidden)]
    pub fn vertex_arena_capacity(&self) -> usize {
        self.base.vertex_arena.capacity()
    }

    pub fn new() -> Self {
        Self {
            base: ClipperBase::new(),
        }
    }

    /// Set the callback invoked at each intersection to assign the z value
    /// Direct port from clipper.engine.h line 466 (Clipper64::SetZCallback)
    #[cfg(feature = "using_z")]
    pub fn set_z_callback(&mut self, cb: impl ZCallback64 + 'static) {
        self.base.z_callback = Some(Box::new(cb));
    }

    /// Remove the z callback, keeping the added paths
    /// Port from clipper.engine.h Clipper64::SetZCallback(nullptr); unlike C++,
    /// `set_z_callback` takes a callback by value, so removal is its own method
    #[cfg(feature = "using_z")]
    pub fn clear_z_callback(&mut self) {
        self.base.z_callback = None;
    }

    /// Add subject paths
    pub fn add_subject(&mut self, subjects: &Paths64) {
        self.base.add_paths(subjects, PathType::Subject, false);
    }

    /// Add open subject paths
    pub fn add_open_subject(&mut self, open_subjects: &Paths64) {
        self.base.add_paths(open_subjects, PathType::Subject, true);
    }

    /// Add clip paths
    pub fn add_clip(&mut self, clips: &Paths64) {
        self.base.add_paths(clips, PathType::Clip, false);
    }

    /// Add the paths prepared in `data`
    /// Copies the vertices, O(vertices), where C++ is O(minima): see
    /// [`ReuseableDataContainer64`]
    /// Port from clipper.engine.h ClipperBase::AddReuseableData
    pub fn add_reuseable_data(&mut self, data: &ReuseableDataContainer64) {
        self.base.add_reuseable_data(data);
    }

    /// Get error code
    pub fn error_code(&self) -> i32 {
        self.base.error_code
    }

    /// Set/get preserve collinear
    pub fn set_preserve_collinear(&mut self, val: bool) {
        self.base.preserve_collinear = val;
    }

    pub fn preserve_collinear(&self) -> bool {
        self.base.preserve_collinear
    }

    /// Set/get reverse solution
    pub fn set_reverse_solution(&mut self, val: bool) {
        self.base.reverse_solution = val;
    }

    pub fn reverse_solution(&self) -> bool {
        self.base.reverse_solution
    }

    /// Ring edge count above which PolyTree nesting indexes a ring for its
    /// point-in-polygon tests; the output doesn't depend on it. A testing knob:
    /// high forces brute force, low forces indexing.
    /// Direct port from clipper.engine.h PipIndexThreshold
    pub fn set_pip_index_threshold(&mut self, val: usize) {
        self.base.pip_index_threshold = val;
    }

    /// Direct port from clipper.engine.h PipIndexThreshold
    pub fn pip_index_threshold(&self) -> usize {
        self.base.pip_index_threshold
    }

    /// Clear the clipper
    pub fn clear(&mut self) {
        self.base.clear();
    }

    /// Execute a clipping operation, returning closed and open paths
    /// Direct port from clipper.engine.h Clipper64::Execute
    ///
    /// # Panics
    /// If it outgrows the [arena limit](crate#arena-limit) of 4,294,967,295
    /// slots per arena. Outputs are left empty or untouched; the clipper is cleaned up
    /// and keeps its paths
    pub fn execute(
        &mut self,
        clip_type: ClipType,
        fill_rule: FillRule,
        solution_closed: &mut Paths64,
        mut solution_open: Option<&mut Paths64>,
    ) -> bool {
        let clean_up = CleanUpOnExit(self);
        let this = &mut *clean_up.0;
        solution_closed.clear();
        if let Some(ref mut open) = solution_open {
            open.clear();
        }

        if this.base.execute_internal(clip_type, fill_rule, false) {
            this.build_paths64(solution_closed, solution_open);
        }

        this.base.succeeded
    }

    /// Execute a clipping operation, returning a polytree and open paths
    /// Direct port from clipper.engine.h Clipper64::Execute (polytree version)
    ///
    /// # Panics
    /// If it outgrows the [arena limit](crate#arena-limit) of 4,294,967,295
    /// slots per arena. Outputs are left empty or untouched; the clipper is cleaned up
    /// and keeps its paths
    pub fn execute_tree(
        &mut self,
        clip_type: ClipType,
        fill_rule: FillRule,
        polytree: &mut PolyTree64,
        open_paths: &mut Paths64,
    ) -> bool {
        let clean_up = CleanUpOnExit(self);
        let this = &mut *clean_up.0;
        // build_tree64 clears the outputs, so a failed sweep leaves them alone
        if this.base.execute_internal(clip_type, fill_rule, true) {
            this.build_tree64(polytree, open_paths);
        }

        this.base.succeeded
    }

    /// Build output paths from outrec list
    /// Direct port from clipper.engine.cpp Clipper64::BuildPaths64 (line 2992)
    fn build_paths64(
        &mut self,
        solution_closed: &mut Paths64,
        mut solution_open: Option<&mut Paths64>,
    ) {
        solution_closed.clear();
        solution_closed.reserve(self.base.outrec_list.len());
        if let Some(open) = solution_open.as_deref_mut() {
            open.clear();
            open.reserve(self.base.outrec_list.len());
        }

        let mut i = 0;
        while i < self.base.outrec_list.len() {
            if self.base.outrec_list[i].pts().is_none() {
                i += 1;
                continue;
            }

            if self.base.outrec_list[i].is_open {
                let op = self.base.outrec_list[i].pts().unwrap();
                if let Some(path) = build_path64_from_outpt(
                    op,
                    self.base.reverse_solution,
                    true,
                    &self.base.outpt_arena,
                ) {
                    if let Some(open) = solution_open.as_deref_mut() {
                        open.push(path);
                    }
                }
            } else {
                self.base.clean_collinear(i);
                if self.base.outrec_list[i].pts().is_some() {
                    let op = self.base.outrec_list[i].pts().unwrap();
                    if let Some(path) = build_path64_from_outpt(
                        op,
                        self.base.reverse_solution,
                        false,
                        &self.base.outpt_arena,
                    ) {
                        solution_closed.push(path);
                    }
                }
            }
            i += 1;
        }
    }

    /// Build polytree output
    /// Direct port from clipper.engine.cpp Clipper64::BuildTree64 (line 3027)
    fn build_tree64(&mut self, polytree: &mut PolyTree64, open_paths: &mut Paths64) {
        polytree.clear();
        open_paths.clear();
        if self.base.has_open_paths {
            open_paths.reserve(self.base.outrec_list.len());
        }

        let mut i = 0;
        while i < self.base.outrec_list.len() {
            if self.base.outrec_list[i].pts().is_none() {
                i += 1;
                continue;
            }

            if self.base.outrec_list[i].is_open {
                let op = self.base.outrec_list[i].pts().unwrap();
                if let Some(path) = build_path64_from_outpt(
                    op,
                    self.base.reverse_solution,
                    true,
                    &self.base.outpt_arena,
                ) {
                    open_paths.push(path);
                }
                i += 1;
                continue;
            }

            if self.base.check_bounds(i) {
                self.base.recursive_check_owners(i, polytree);
            }
            i += 1;
        }
    }
}

impl Default for Clipper64 {
    fn default() -> Self {
        Self::new()
    }
}

/// Double-precision polygon clipper that scales to int64 internally. Input coordinates
/// must be finite (see `scale_paths`)
/// Direct port from clipper.engine.h line 520
pub struct ClipperD {
    pub(crate) base: ClipperBase,
    scale: f64,
    inv_scale: f64,
}

/// Precision 2, the default argument of clipper.engine.h ClipperD(int precision = 2)
impl Default for ClipperD {
    fn default() -> Self {
        Self::new(2)
    }
}

impl ClipperD {
    pub fn new(precision: i32) -> Self {
        let mut prec = precision;
        let mut error_code = 0;
        check_precision_range(&mut prec, &mut error_code);

        // Set the scale to a power of double's radix (2): pow(radix, ilogb(pow(10, prec)) + 1).
        // ilogb is the unbiased exponent, exact here since 10^prec, prec in -8..=8, is normal.
        let ilogb = ((10f64.powf(f64::from(prec)).to_bits() >> 52) & 0x7ff) as i32 - 1023;
        let scale = 2f64.powf(f64::from(ilogb + 1));
        let inv_scale = 1.0 / scale;

        let mut base = ClipperBase::new();
        base.error_code = error_code;

        Self {
            base,
            scale,
            inv_scale,
        }
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    pub fn inv_scale(&self) -> f64 {
        self.inv_scale
    }

    /// Set the callback invoked at each intersection to assign the z value.
    /// The user callback sees de-scaled (double) coordinates; the stored proxy
    /// closure replaces C++'s ZCB member + std::bind indirection.
    /// Direct port from clipper.engine.h lines 540-556 (ClipperD::SetZCallback/ZCB)
    #[cfg(feature = "using_z")]
    pub fn set_z_callback(&mut self, mut cb: impl ZCallbackD + 'static) {
        let inv_scale = self.inv_scale;
        self.base.z_callback = Some(Box::new(move |e1bot, e1top, e2bot, e2top, pt| {
            // de-scale (x & y)
            // temporarily convert integers to their initial float values
            // this will slow clipping marginally but will make it much easier
            // to understand the coordinates passed to the callback function
            let mut tmp = PointD::from(pt as &Point64).scale(inv_scale);
            let e1b = PointD::from(e1bot).scale(inv_scale);
            let e1t = PointD::from(e1top).scale(inv_scale);
            let e2b = PointD::from(e2bot).scale(inv_scale);
            let e2t = PointD::from(e2top).scale(inv_scale);
            cb(&e1b, &e1t, &e2b, &e2t, &mut tmp);
            pt.z = tmp.z; // only update 'z'
        }));
    }

    /// Remove the z callback, keeping the added paths
    /// Port from clipper.engine.h ClipperD::SetZCallback(nullptr); unlike C++,
    /// `set_z_callback` takes a callback by value, so removal is its own method
    #[cfg(feature = "using_z")]
    pub fn clear_z_callback(&mut self) {
        self.base.z_callback = None;
    }

    /// Add subject paths (double precision)
    pub fn add_subject(&mut self, subjects: &PathsD) {
        let scaled: Paths64 =
            scale_paths(subjects, self.scale, self.scale, &mut self.base.error_code);
        self.base.add_paths(&scaled, PathType::Subject, false);
    }

    /// Add open subject paths (double precision)
    pub fn add_open_subject(&mut self, open_subjects: &PathsD) {
        let scaled: Paths64 = scale_paths(
            open_subjects,
            self.scale,
            self.scale,
            &mut self.base.error_code,
        );
        self.base.add_paths(&scaled, PathType::Subject, true);
    }

    /// Add clip paths (double precision)
    pub fn add_clip(&mut self, clips: &PathsD) {
        let scaled: Paths64 = scale_paths(clips, self.scale, self.scale, &mut self.base.error_code);
        self.base.add_paths(&scaled, PathType::Clip, false);
    }

    /// Add the paths prepared in `data`, whose integer coordinates
    /// are taken as already scaled
    /// Copies the vertices, O(vertices), where C++ is O(minima): see
    /// [`ReuseableDataContainer64`]
    /// Port from clipper.engine.h ClipperBase::AddReuseableData
    pub fn add_reuseable_data(&mut self, data: &ReuseableDataContainer64) {
        self.base.add_reuseable_data(data);
    }

    pub fn error_code(&self) -> i32 {
        self.base.error_code
    }

    pub fn set_preserve_collinear(&mut self, val: bool) {
        self.base.preserve_collinear = val;
    }

    pub fn preserve_collinear(&self) -> bool {
        self.base.preserve_collinear
    }

    pub fn set_reverse_solution(&mut self, val: bool) {
        self.base.reverse_solution = val;
    }

    pub fn reverse_solution(&self) -> bool {
        self.base.reverse_solution
    }

    /// Ring edge count above which PolyTree nesting indexes a ring for its
    /// point-in-polygon tests; the output doesn't depend on it. A testing knob:
    /// high forces brute force, low forces indexing.
    /// Direct port from clipper.engine.h PipIndexThreshold
    pub fn set_pip_index_threshold(&mut self, val: usize) {
        self.base.pip_index_threshold = val;
    }

    /// Direct port from clipper.engine.h PipIndexThreshold
    pub fn pip_index_threshold(&self) -> usize {
        self.base.pip_index_threshold
    }

    pub fn clear(&mut self) {
        self.base.clear();
    }

    /// Execute a clipping operation with double-precision paths
    /// Direct port from clipper.engine.h ClipperD::Execute
    ///
    /// # Panics
    /// If it outgrows the [arena limit](crate#arena-limit) of 4,294,967,295
    /// slots per arena. Outputs are left empty or untouched; the clipper is cleaned up
    /// and keeps its paths
    pub fn execute(
        &mut self,
        clip_type: ClipType,
        fill_rule: FillRule,
        solution_closed: &mut PathsD,
        solution_open: Option<&mut PathsD>,
    ) -> bool {
        let clean_up = CleanUpOnExit(self);
        let this = &mut *clean_up.0;

        // build_paths_d clears the outputs, so a failed sweep leaves them alone
        if this.base.execute_internal(clip_type, fill_rule, false) {
            this.build_paths_d(solution_closed, solution_open);
        }

        this.base.succeeded
    }

    /// Execute returning polytree with double-precision
    ///
    /// # Panics
    /// If it outgrows the [arena limit](crate#arena-limit) of 4,294,967,295
    /// slots per arena. Outputs are left empty or untouched; the clipper is cleaned up
    /// and keeps its paths
    pub fn execute_tree(
        &mut self,
        clip_type: ClipType,
        fill_rule: FillRule,
        polytree: &mut PolyTreeD,
        open_paths: &mut PathsD,
    ) -> bool {
        let clean_up = CleanUpOnExit(self);
        let this = &mut *clean_up.0;

        if this.base.execute_internal(clip_type, fill_rule, true) {
            this.build_tree_d(polytree, open_paths);
        }

        this.base.succeeded
    }

    /// Build output paths for double-precision
    /// Direct port from clipper.engine.cpp ClipperD::BuildPathsD (line 3101)
    fn build_paths_d(
        &mut self,
        solution_closed: &mut PathsD,
        mut solution_open: Option<&mut PathsD>,
    ) {
        solution_closed.clear();
        solution_closed.reserve(self.base.outrec_list.len());
        if let Some(open) = solution_open.as_deref_mut() {
            open.clear();
            open.reserve(self.base.outrec_list.len());
        }

        let mut i = 0;
        while i < self.base.outrec_list.len() {
            if self.base.outrec_list[i].pts().is_none() {
                i += 1;
                continue;
            }

            if self.base.outrec_list[i].is_open {
                let op = self.base.outrec_list[i].pts().unwrap();
                if let Some(path) = build_path_d_from_outpt(
                    op,
                    self.base.reverse_solution,
                    true,
                    &self.base.outpt_arena,
                    self.inv_scale,
                ) {
                    if let Some(open) = solution_open.as_deref_mut() {
                        open.push(path);
                    }
                }
            } else {
                self.base.clean_collinear(i);
                if self.base.outrec_list[i].pts().is_some() {
                    let op = self.base.outrec_list[i].pts().unwrap();
                    if let Some(path) = build_path_d_from_outpt(
                        op,
                        self.base.reverse_solution,
                        false,
                        &self.base.outpt_arena,
                        self.inv_scale,
                    ) {
                        solution_closed.push(path);
                    }
                }
            }
            i += 1;
        }
    }

    /// Build polytree for double-precision
    /// Direct port from clipper.engine.cpp ClipperD::BuildTreeD (line 3135)
    fn build_tree_d(&mut self, polytree: &mut PolyTreeD, open_paths: &mut PathsD) {
        polytree.clear();
        polytree.set_scale(self.inv_scale);
        open_paths.clear();
        if self.base.has_open_paths {
            open_paths.reserve(self.base.outrec_list.len());
        }

        let mut i = 0;
        while i < self.base.outrec_list.len() {
            if self.base.outrec_list[i].pts().is_none() {
                i += 1;
                continue;
            }

            if self.base.outrec_list[i].is_open {
                let op = self.base.outrec_list[i].pts().unwrap();
                if let Some(path) = build_path_d_from_outpt(
                    op,
                    self.base.reverse_solution,
                    true,
                    &self.base.outpt_arena,
                    self.inv_scale,
                ) {
                    open_paths.push(path);
                }
                i += 1;
                continue;
            }

            if self.base.check_bounds(i) {
                self.base
                    .recursive_check_owners_into(i, &mut |parent, path| {
                        polytree.add_child_from_path64(parent, path)
                    });
            }
            i += 1;
        }
    }
}

#[cfg(test)]
#[path = "engine_public_tests.rs"]
mod tests;

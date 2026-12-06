//! Main polygon clipping engine
//!
//! Direct port from clipper.engine.h and clipper.engine.cpp
//! Copyright (c) Angus Johnson 2010-2026
//! This is the core clipping module implementing the Vatti sweep-line algorithm

use crate::core::*;
use crate::engine_fns::*;
use crate::stripe_index::StripeIndex;
use std::collections::BinaryHeap;

#[path = "engine_nesting.rs"]
mod nesting;
#[path = "engine_reuse.rs"]
mod reuse;
#[path = "engine_sel.rs"]
mod sel;
#[path = "engine_twists.rs"]
mod twists;

pub use reuse::ReuseableDataContainer64;

// ============================================================================
// Sentinel value for null indices in arena-based structures
// ============================================================================
pub const NONE: usize = usize::MAX;

// ============================================================================
// Enums - Direct port from clipper.engine.h lines 29-36
// ============================================================================

/// Type of clipping operation
/// Direct port from clipper.engine.h line 29
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(C)]
pub enum ClipType {
    #[default]
    NoClip,
    Intersection,
    Union,
    Difference,
    Xor,
}

/// Whether a path is Subject or Clip
/// Direct port from clipper.engine.h line 31
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum PathType {
    Subject,
    Clip,
}

/// How an edge joins with another (for horizontal processing)
/// Direct port from clipper.engine.h line 32
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum JoinWith {
    #[default]
    NoJoin,
    Left,
    Right,
}

/// Vertex flags (bitflags)
/// Direct port from clipper.engine.h line 34
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct VertexFlags(u32);

impl VertexFlags {
    pub const EMPTY: VertexFlags = VertexFlags(0);
    pub const OPEN_START: VertexFlags = VertexFlags(1);
    pub const OPEN_END: VertexFlags = VertexFlags(2);
    pub const LOCAL_MAX: VertexFlags = VertexFlags(4);
    pub const LOCAL_MIN: VertexFlags = VertexFlags(8);
}

impl std::ops::BitAnd for VertexFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        VertexFlags(self.0 & rhs.0)
    }
}

impl std::ops::BitOr for VertexFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        VertexFlags(self.0 | rhs.0)
    }
}

impl std::ops::BitAndAssign for VertexFlags {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

impl std::ops::BitOrAssign for VertexFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

// ============================================================================
// Core Data Structures - Arena-indexed
// ============================================================================

/// Input polygon vertex (circular doubly-linked list via arena indices)
/// Direct port from clipper.engine.h line 48
#[derive(Debug, Clone)]
pub struct Vertex {
    pub pt: Point64,
    pub next: usize, // index into vertex arena
    pub prev: usize, // index into vertex arena
    pub flags: VertexFlags,
}

impl Vertex {
    pub fn new(pt: Point64) -> Self {
        Self {
            pt,
            next: NONE,
            prev: NONE,
            flags: VertexFlags::EMPTY,
        }
    }
}

/// Output point in the clipping result (circular doubly-linked list)
/// Port from clipper.engine.h OutPt; unlike C++, it links by arena index
///
/// The links and indices are 32 bits wide, which halves what the walks over
/// output rings load; ClipperBase keeps outpt_arena, outrec_list and
/// horz_seg_list within the [arena limit](crate#arena-limit). The accessors take
/// and give usize: an unlinked next or prev reads as [`NONE`], and the setters
/// panic, in every build, on an index of u32::MAX or more, NONE included.
#[derive(Debug, Clone)]
pub struct OutPt {
    pub pt: Point64,
    next: u32,   // index into outpt arena
    prev: u32,   // index into outpt arena
    outrec: u32, // index into outrec list
    horz: u32,   // index into horz_seg_list, or NO_INDEX
}

/// an unset 32-bit index
const NO_INDEX: u32 = u32::MAX;

/// i as a stored index
#[inline]
fn narrow(i: usize) -> u32 {
    if i >= NO_INDEX as usize {
        unstorable(i);
    }
    i as u32
}

#[cold]
#[inline(never)]
fn unstorable(i: usize) -> ! {
    panic!("index {i} doesn't fit a 32-bit link: it must be below u32::MAX")
}

/// a stored link as usize, NO_INDEX widening to NONE
#[inline]
fn widen(link: u32) -> usize {
    // branchless, for the ring walks: NO_INDEX wraps to 0 and then to usize::MAX
    (link.wrapping_add(1) as usize).wrapping_sub(1)
}

/// Panics unless an arena holding len slots may take one more
#[inline]
fn check_slot(len: usize, limit: usize, what: &str) {
    if len >= limit {
        arena_full(what);
    }
}

#[cold]
#[inline(never)]
fn arena_full(what: &str) -> ! {
    panic!("Clipper arena full: more than 4,294,967,295 (u32::MAX) {what} slots")
}

impl OutPt {
    /// An unlinked OutPt: next and prev are [`NONE`] until set
    ///
    /// # Panics
    /// If outrec_idx isn't below u32::MAX
    pub fn new(pt: Point64, outrec_idx: usize) -> Self {
        Self {
            pt,
            next: NO_INDEX,
            prev: NO_INDEX,
            outrec: narrow(outrec_idx),
            horz: NO_INDEX,
        }
    }

    /// exchanges next and prev
    #[inline]
    pub fn swap_links(&mut self) {
        std::mem::swap(&mut self.next, &mut self.prev);
    }

    /// index into the outpt arena of the point after this one, or [`NONE`]
    #[inline]
    pub fn next(&self) -> usize {
        widen(self.next)
    }

    /// index into the outpt arena of the point before this one, or [`NONE`]
    #[inline]
    pub fn prev(&self) -> usize {
        widen(self.prev)
    }

    /// next() of a linked point, which every point of the engine is. The ring
    /// walks use it: decoding NONE lengthens their pointer chase, 9% of a
    /// PolyTree union
    #[inline]
    pub(crate) fn next_idx(&self) -> usize {
        self.next as usize
    }

    /// prev() of a linked point, as next_idx
    #[inline]
    pub(crate) fn prev_idx(&self) -> usize {
        self.prev as usize
    }

    /// index into outrec_list of the ring's record
    #[inline]
    pub fn outrec(&self) -> usize {
        self.outrec as usize
    }

    /// index into horz_seg_list of the segment starting here
    #[inline]
    pub fn horz(&self) -> Option<usize> {
        (self.horz != NO_INDEX).then_some(self.horz as usize)
    }

    /// op must be an index into the outpt arena
    ///
    /// # Panics
    /// If op isn't below u32::MAX
    #[inline]
    pub fn set_next(&mut self, op: usize) {
        self.next = narrow(op);
    }

    /// op must be an index into the outpt arena
    ///
    /// # Panics
    /// If op isn't below u32::MAX
    #[inline]
    pub fn set_prev(&mut self, op: usize) {
        self.prev = narrow(op);
    }

    /// outrec must be an index into outrec_list
    ///
    /// # Panics
    /// If outrec isn't below u32::MAX
    #[inline]
    pub fn set_outrec(&mut self, outrec: usize) {
        self.outrec = narrow(outrec);
    }

    /// seg must be None or an index into horz_seg_list
    ///
    /// # Panics
    /// If seg holds an index that isn't below u32::MAX
    #[inline]
    pub fn set_horz(&mut self, seg: Option<usize>) {
        self.horz = seg.map_or(NO_INDEX, narrow);
    }
}

/// Output polygon record
/// Direct port from clipper.engine.h line 79
#[derive(Debug, Clone)]
pub struct OutRec {
    pub idx: usize,
    /// index into outrec list or NO_INDEX; see owner()
    owner: u32,
    /// index into active arena or NO_INDEX; see front_edge()
    front_edge: u32,
    /// index into active arena or NO_INDEX; see back_edge()
    back_edge: u32,
    /// index into outpt arena or NO_INDEX; see pts()
    pts: u32,
    /// index into outrec list or NO_INDEX; see recursive_split()
    recursive_split: u32,
    /// index into the PolyTree's nodes; kept wide, as a caller's tree has no
    /// u32 cap (ClipperBase::recursive_check_owners)
    pub polypath: Option<usize>,
    pub splits: Option<Vec<usize>>, // indices of split outrecs
    pub bounds: Rect64,
    pub path: Path64,
    pub is_open: bool,
    /// a loop split off as a twist lies inside its owner
    pub(crate) is_twist: bool,
    /// a twist not yet judged by clean_collinear
    pub(crate) is_pending: bool,
    /// whether polypath is a hole; unlike C++, which asks the PolyPath, kept here
    /// as ClipperBase holds no tree
    pub(crate) polypath_is_hole: bool,
    /// the sweep's type for a ring it closed, until a split or redirect makes it
    /// stale
    pub(crate) is_sweep_ring: bool,
    pub(crate) is_sweep_outer: bool,
    /// placed where the sweep nests it, so rings the sweep put beside it can share
    /// its parent
    pub(crate) nests_as_sweep: bool,
    /// joined into its owner before closing, so the sweep nests rings beside it as
    /// beside its owner
    pub(crate) is_joined: bool,
    /// emptied other than by a join, so its owner doesn't stand in for it
    pub(crate) is_disposed: bool,
    /// built lazily during PolyTree nesting, once pts is stable
    pub(crate) pip_index: Option<Box<StripeIndex>>,
}

impl OutRec {
    pub fn new(idx: usize) -> Self {
        Self {
            idx,
            owner: NO_INDEX,
            front_edge: NO_INDEX,
            back_edge: NO_INDEX,
            pts: NO_INDEX,
            recursive_split: NO_INDEX,
            polypath: None,
            splits: None,
            bounds: Rect64::new(0, 0, 0, 0),
            path: Path64::new(),
            is_open: false,
            is_twist: false,
            is_pending: false,
            polypath_is_hole: false,
            is_sweep_ring: false,
            is_sweep_outer: false,
            nests_as_sweep: false,
            is_joined: false,
            is_disposed: false,
            pip_index: None,
        }
    }
}

/// The index links of an OutRec. They are u32, as in OutPt: the arenas they
/// index hold at most u32::MAX slots (largest valid index u32::MAX - 1, as
/// u32::MAX is NO_INDEX)
impl OutRec {
    /// index into the outrec list, if any
    #[inline]
    pub fn owner(&self) -> Option<usize> {
        (self.owner != NO_INDEX).then_some(self.owner as usize)
    }

    /// i must be None or an index into the outrec list
    ///
    /// # Panics
    /// If i holds an index that isn't below u32::MAX
    #[inline]
    pub fn set_owner(&mut self, i: Option<usize>) {
        self.owner = i.map_or(NO_INDEX, narrow);
    }

    /// index into the active arena, if any
    #[inline]
    pub fn front_edge(&self) -> Option<usize> {
        (self.front_edge != NO_INDEX).then_some(self.front_edge as usize)
    }

    /// i must be None or an index into the active arena
    ///
    /// # Panics
    /// If i holds an index that isn't below u32::MAX
    #[inline]
    pub fn set_front_edge(&mut self, i: Option<usize>) {
        self.front_edge = i.map_or(NO_INDEX, narrow);
    }

    /// index into the active arena, if any
    #[inline]
    pub fn back_edge(&self) -> Option<usize> {
        (self.back_edge != NO_INDEX).then_some(self.back_edge as usize)
    }

    /// i must be None or an index into the active arena
    ///
    /// # Panics
    /// If i holds an index that isn't below u32::MAX
    #[inline]
    pub fn set_back_edge(&mut self, i: Option<usize>) {
        self.back_edge = i.map_or(NO_INDEX, narrow);
    }

    /// index into the outpt arena, if any
    #[inline]
    pub fn pts(&self) -> Option<usize> {
        (self.pts != NO_INDEX).then_some(self.pts as usize)
    }

    /// i must be None or an index into the outpt arena
    ///
    /// # Panics
    /// If i holds an index that isn't below u32::MAX
    #[inline]
    pub fn set_pts(&mut self, i: Option<usize>) {
        self.pts = i.map_or(NO_INDEX, narrow);
    }

    /// index into the outrec list, if any
    #[inline]
    pub fn recursive_split(&self) -> Option<usize> {
        (self.recursive_split != NO_INDEX).then_some(self.recursive_split as usize)
    }

    /// i must be None or an index into the outrec list
    ///
    /// # Panics
    /// If i holds an index that isn't below u32::MAX
    #[inline]
    pub fn set_recursive_split(&mut self, i: Option<usize>) {
        self.recursive_split = i.map_or(NO_INDEX, narrow);
    }
}

/// The AEL's forward links, the C++ Active::next_in_ael, indexed like
/// active_arena. Every scanbeam chases them, so they are apart from Active:
/// loading the next index straight from a dense array costs what C++'s pointer
/// load does, where finding it inside an arena element first costs the address
/// arithmetic for that element on every step.
#[derive(Debug, Clone, Default)]
pub struct AelNext(Vec<u32>);

impl AelNext {
    /// ends the list; never a slot, as push keeps the arena shorter
    pub(crate) const END: u32 = u32::MAX;

    /// The edge to the right of e
    #[inline]
    pub fn get(&self, e: usize) -> Option<usize> {
        let next = self.0[e];
        (next != Self::END).then_some(next as usize)
    }

    /// Links e to next
    ///
    /// # Panics
    /// If e or next isn't a slot
    #[inline]
    pub fn set(&mut self, e: usize, next: Option<usize>) {
        let next = next.map_or(Self::END, |n| {
            assert!(n < self.0.len(), "AelNext::set: next isn't a slot");
            n as u32 // push keeps len within u32::MAX
        });
        self.0[e] = next;
    }

    /// Adds the unlinked slot of a new Active
    ///
    /// # Panics
    /// If there are 4,294,967,295 (u32::MAX) slots already
    pub fn push(&mut self) {
        self.push_within(Self::END as usize);
    }

    #[inline]
    fn push_within(&mut self, limit: usize) {
        check_slot(self.0.len(), limit, "active edge");
        self.0.push(Self::END);
    }

    /// Drops every slot. Unlike the arenas it keeps its capacity, 4 bytes per
    /// slot, which spares each execution an allocation
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// next of every slot, END ending the list
    #[inline]
    pub(crate) fn as_slice(&self) -> &[u32] {
        &self.0
    }
}

/// Active edge in the sweep line
/// Port from clipper.engine.h Active; unlike C++, the AEL's forward links are
/// ClipperBase::ael_next, and the horizontal and free lists are Vecs on
/// ClipperBase
///
/// Every scanbeam walks the whole AEL, so the fields are in C++'s order and each
/// Active starts on a 64-byte boundary. On 64-bit builds without using_z the
/// inputs to top_x and next_at_top fit in the first 64 bytes. With using_z
/// next_at_top starts the second 64-byte line. The AEL links are u32, as in
/// AelNext, so an Active is 128 bytes in both builds.
#[derive(Debug, Clone)]
#[repr(C, align(64))]
pub struct Active {
    // AEL: active edge list; the forward links are ClipperBase::ael_next
    pub curr_x: i64,
    pub dx: f64,
    pub bot: Point64,
    pub top: Point64,
    /// see ClipperBase::top_edges; index into the active arena or NO_INDEX
    next_at_top: u32,
    /// index into the active arena or NO_INDEX
    prev_in_ael: u32,
    pub wind_dx: i32, // 1 or -1 depending on winding direction
    pub wind_cnt: i32,
    pub wind_cnt2: i32, // winding count of the opposite polytype
    pub is_left_bound: bool,
    pub join_with: JoinWith,
    pub outrec: Option<usize>, // index into outrec list
    pub vertex_top: usize,     // index into vertex arena
    pub local_min: usize,      // index into local_minima list
}

impl Active {
    pub fn new() -> Self {
        Self {
            bot: Point64::new(0, 0),
            top: Point64::new(0, 0),
            curr_x: 0,
            dx: 0.0,
            wind_dx: 1,
            wind_cnt: 0,
            wind_cnt2: 0,
            outrec: None,
            prev_in_ael: NO_INDEX,
            next_at_top: NO_INDEX,
            vertex_top: NONE,
            local_min: NONE,
            is_left_bound: false,
            join_with: JoinWith::NoJoin,
        }
    }
}

impl Active {
    /// The next edge of ClipperBase::top_edges
    #[inline]
    pub fn next_at_top(&self) -> Option<usize> {
        (self.next_at_top != NO_INDEX).then_some(self.next_at_top as usize)
    }

    /// The edge to the left of this one in the AEL
    #[inline]
    pub fn prev_in_ael(&self) -> Option<usize> {
        (self.prev_in_ael != NO_INDEX).then_some(self.prev_in_ael as usize)
    }

    /// e must be None or an index into the active arena
    ///
    /// # Panics
    /// If e holds an index that isn't below u32::MAX
    #[inline]
    pub fn set_next_at_top(&mut self, e: Option<usize>) {
        self.next_at_top = e.map_or(NO_INDEX, narrow);
    }

    /// e must be None or an index into the active arena
    ///
    /// # Panics
    /// If e holds an index that isn't below u32::MAX
    #[inline]
    pub fn set_prev_in_ael(&mut self, e: Option<usize>) {
        self.prev_in_ael = e.map_or(NO_INDEX, narrow);
    }
}

impl Default for Active {
    fn default() -> Self {
        Self::new()
    }
}

/// Local minimum vertex where ascending and descending bounds meet
/// Direct port from clipper.engine.h line 131
#[derive(Debug, Clone)]
pub struct LocalMinima {
    pub vertex: usize, // index into vertex arena
    pub polytype: PathType,
    pub is_open: bool,
}

impl LocalMinima {
    pub fn new(vertex: usize, polytype: PathType, is_open: bool) -> Self {
        Self {
            vertex,
            polytype,
            is_open,
        }
    }
}

/// Intersection between two active edges
/// Direct port from clipper.engine.h line 139
#[derive(Debug, Clone)]
pub struct IntersectNode {
    pub pt: Point64,
    pub edge1: usize, // index into active arena
    pub edge2: usize, // index into active arena
}

impl IntersectNode {
    pub fn new() -> Self {
        Self {
            pt: Point64::new(0, 0),
            edge1: NONE,
            edge2: NONE,
        }
    }

    pub fn with_edges(edge1: usize, edge2: usize, pt: Point64) -> Self {
        Self { pt, edge1, edge2 }
    }
}

impl Default for IntersectNode {
    fn default() -> Self {
        Self::new()
    }
}

/// Horizontal segment for horizontal edge processing
/// Direct port from clipper.engine.h line 148
#[derive(Debug, Clone)]
pub struct HorzSegment {
    pub left_op: Option<usize>,  // index into outpt arena
    pub right_op: Option<usize>, // index into outpt arena
    pub left_to_right: bool,
}

impl HorzSegment {
    pub fn new() -> Self {
        Self {
            left_op: None,
            right_op: None,
            left_to_right: true,
        }
    }

    pub fn with_op(op_idx: usize) -> Self {
        Self {
            left_op: Some(op_idx),
            right_op: None,
            left_to_right: true,
        }
    }
}

impl Default for HorzSegment {
    fn default() -> Self {
        Self::new()
    }
}

/// Horizontal join between two output points
/// Direct port from clipper.engine.h line 156
#[derive(Debug, Clone)]
pub struct HorzJoin {
    pub op1: Option<usize>, // index into outpt arena
    pub op2: Option<usize>, // index into outpt arena
}

impl HorzJoin {
    pub fn new() -> Self {
        Self {
            op1: None,
            op2: None,
        }
    }

    pub fn with_ops(ltr: usize, rtl: usize) -> Self {
        Self {
            op1: Some(ltr),
            op2: Some(rtl),
        }
    }
}

impl Default for HorzJoin {
    fn default() -> Self {
        Self::new()
    }
}

/// Callback invoked at each intersection so callers can assign the z value:
/// (e1bot, e1top, e2bot, e2top, intersect_pt)
/// Direct port from clipper.engine.h line 163 (ZCallback64 std::function)
#[cfg(feature = "using_z")]
pub trait ZCallback64: FnMut(&Point64, &Point64, &Point64, &Point64, &mut Point64) {}
#[cfg(feature = "using_z")]
impl<T: FnMut(&Point64, &Point64, &Point64, &Point64, &mut Point64)> ZCallback64 for T {}

/// Double-precision variant of [`ZCallback64`]
/// Direct port from clipper.engine.h line 167 (ZCallbackD std::function)
#[cfg(feature = "using_z")]
pub trait ZCallbackD: FnMut(&PointD, &PointD, &PointD, &PointD, &mut PointD) {}
#[cfg(feature = "using_z")]
impl<T: FnMut(&PointD, &PointD, &PointD, &PointD, &mut PointD)> ZCallbackD for T {}

// ============================================================================
// ClipperBase - Main clipping engine struct
// Direct port from clipper.engine.h line 192
// ============================================================================

/// A y range of input that the sweep crosses without the active edge list
/// emptying
/// Direct port from clipper.engine.h SweepBand
#[derive(Debug, Clone, Copy)]
struct SweepBand {
    top: i64,
    bottom: i64,
    is_small: bool,
}

/// Main clipping engine. Manages all arenas and the sweep-line algorithm state.
/// Direct port from clipper.engine.h line 192
pub struct ClipperBase {
    // Configuration
    pub cliptype: ClipType,
    pub fillrule: FillRule,
    pub preserve_collinear: bool,
    pub reverse_solution: bool,
    pub error_code: i32,
    pub has_open_paths: bool,
    pub succeeded: bool,
    using_polytree: bool,
    /// built on first use by PolyTree nesting
    sweep_bands: Vec<SweepBand>,
    /// ring edge count at or below which PolyTree nesting uses brute force rather
    /// than a StripeIndex; 64 is an empirical break-even
    pub(crate) pip_index_threshold: usize,

    // Sweep-line state
    bot_y: i64,
    minima_list_sorted: bool,

    // Arenas - all nodes are stored here, referenced by indices
    pub vertex_arena: Vec<Vertex>,
    pub active_arena: Vec<Active>,
    /// the AEL's forward links, one slot for each of active_arena
    pub ael_next: AelNext,
    pub outpt_arena: Vec<OutPt>,

    // Lists referencing arena indices
    pub outrec_list: Vec<OutRec>,
    pub minima_list: Vec<LocalMinima>,
    current_locmin_idx: usize,

    /// stands in for the arena limit, which tests can't allocate up to
    #[cfg(test)]
    test_arena_limit: usize,

    // Active edge list head
    pub actives: Option<usize>, // index into active_arena
    /// horizontals waiting to be processed, the C++ sel_ list, last pushed on top
    pub sel: Vec<usize>, // indices into active_arena

    /// Retired slots of active_arena, last retired on top
    free_actives: Vec<usize>,

    // Scanline priority queue (max-heap, like C++ std::priority_queue)
    scanline_list: BinaryHeap<i64>,
    /// the y last put into scanline_list, while it is still in there
    last_scanline: Option<i64>,

    // Intersection and horizontal processing
    pub intersect_nodes: Vec<IntersectNode>,
    /// the edges of the windows being merge sorted, by AEL position
    sel_order: Vec<usize>,
    sel_windows: Vec<sel::SelWindow>,
    /// Every active edge's curr_x is already top_x(top_y). Set by do_intersections
    /// and only valid for the do_top_of_scanbeam call that immediately follows it.
    curr_x_at_top: bool,
    /// Edges ending at the top of the scanbeam, chained in AEL order through
    /// next_at_top. Used only by the sorted-beam do_top_of_scanbeam that follows.
    top_edges: Option<usize>, // index into active arena
    pub horz_seg_list: Vec<HorzSegment>,
    pub horz_join_list: Vec<HorzJoin>,

    // 'static boxed FnMut mirrors C++ std::function, which has no borrow
    // semantics either; callers capture external state via move closures.
    #[cfg(feature = "using_z")]
    pub(crate) z_callback: Option<Box<dyn ZCallback64 + 'static>>,
    /// while a crossing is processed, new out-points are collected in crossing_ops
    #[cfg(feature = "using_z")]
    collect_crossing_ops: bool,
    /// points allocated while a crossing is processed that no ordinary set_z has
    /// reached
    #[cfg(feature = "using_z")]
    crossing_ops: Vec<Option<usize>>, // indices into outpt arena

    /// z assigned to intersection points that match no input vertex
    /// Direct port from clipper.engine.h line 287 (DefaultZ)
    #[cfg(feature = "using_z")]
    pub default_z: i64,
}

impl ClipperBase {
    pub fn new() -> Self {
        Self {
            cliptype: ClipType::NoClip,
            fillrule: FillRule::EvenOdd,
            preserve_collinear: true,
            reverse_solution: false,
            error_code: 0,
            has_open_paths: false,
            succeeded: true,
            using_polytree: false,
            sweep_bands: Vec::new(),
            pip_index_threshold: 64,
            bot_y: 0,
            minima_list_sorted: false,
            vertex_arena: Vec::new(),
            active_arena: Vec::new(),
            ael_next: AelNext::default(),
            outpt_arena: Vec::new(),
            outrec_list: Vec::new(),
            minima_list: Vec::new(),
            current_locmin_idx: 0,
            actives: None,
            #[cfg(test)]
            test_arena_limit: NO_INDEX as usize,
            sel: Vec::new(),
            free_actives: Vec::new(),
            scanline_list: BinaryHeap::new(),
            last_scanline: None,
            intersect_nodes: Vec::new(),
            sel_order: Vec::new(),
            sel_windows: Vec::new(),
            curr_x_at_top: false,
            top_edges: None,
            horz_seg_list: Vec::new(),
            horz_join_list: Vec::new(),

            #[cfg(feature = "using_z")]
            z_callback: None,
            #[cfg(feature = "using_z")]
            collect_crossing_ops: false,
            #[cfg(feature = "using_z")]
            crossing_ops: Vec::new(),
            #[cfg(feature = "using_z")]
            default_z: 0,
        }
    }

    /// The slots each arena may hold: see the crate's Arena limit
    #[inline]
    fn arena_limit(&self) -> usize {
        #[cfg(test)]
        return self.test_arena_limit;
        #[cfg(not(test))]
        return NO_INDEX as usize;
    }

    /// Clear all data
    /// Direct port from clipper.engine.h line 284
    pub fn clear(&mut self) {
        self.clean_up();
        // C++ releases the arena that holds these lists' links; clean_up keeps
        // their capacity for the next execution
        self.sel = Vec::new();
        self.free_actives = Vec::new();
        self.ael_next = AelNext::default();
        self.vertex_arena = Vec::new(); // C++ deletes the vertex arrays
        self.minima_list.clear();
        self.current_locmin_idx = 0;
        self.minima_list_sorted = false;
        self.has_open_paths = false;
    }

    /// Insert a scanline y-value
    /// Port from clipper.engine.cpp InsertScanline; unlike C++, a repeat of the
    /// value inserted last isn't queued, as pop_scanline drops duplicates anyway
    #[inline]
    pub fn insert_scanline(&mut self, y: i64) {
        if self.last_scanline != Some(y) {
            self.last_scanline = Some(y);
            self.scanline_list.push(y);
        }
    }

    /// The y of the next local minima, if any
    /// Direct port from clipper.engine.cpp PeekLocMinY
    #[inline]
    fn peek_loc_min_y(&self) -> Option<i64> {
        self.minima_list
            .get(self.current_locmin_idx)
            .map(|lm| self.vertex_arena[lm.vertex].pt.y)
    }

    /// Pop the next scanline y-value: the larger of the next local minima's y
    /// (local minima are sorted by descending y) and the top of scanline_list.
    /// A y that comes from a local minima isn't consumed here. It stays pending
    /// until pop_local_minima, so insert_local_minima_into_ael must run before
    /// the next pop.
    /// Direct port from clipper.engine.cpp PopScanline
    #[inline]
    pub fn pop_scanline(&mut self) -> Option<i64> {
        // None < Some, so this is None only when both sources are empty
        let y = self
            .peek_loc_min_y()
            .max(self.scanline_list.peek().copied())?;
        // Pop duplicates
        while self.scanline_list.peek() == Some(&y) {
            self.scanline_list.pop();
        }
        if self.last_scanline == Some(y) {
            self.last_scanline = None;
        }
        Some(y)
    }

    /// Pop a local minimum at a given y-value
    /// Direct port from clipper.engine.cpp PopLocalMinima
    #[inline]
    pub fn pop_local_minima(&mut self, y: i64) -> Option<usize> {
        if self.peek_loc_min_y() != Some(y) {
            return None;
        }
        let idx = self.current_locmin_idx;
        self.current_locmin_idx += 1;
        Some(idx)
    }

    /// Create a new OutRec
    /// Direct port from clipper.engine.cpp NewOutRec
    pub fn new_out_rec(&mut self) -> usize {
        let idx = self.outrec_list.len();
        check_slot(idx, self.arena_limit(), "OutRec");
        reuse::make_room(&mut self.outrec_list, 1);
        self.outrec_list.push(OutRec::new(idx));
        idx
    }

    /// Create a new OutPt in the arena
    pub fn new_out_pt(&mut self, pt: Point64, outrec_idx: usize) -> usize {
        let idx = self.outpt_arena.len();
        check_slot(idx, self.arena_limit(), "OutPt"); // before idx is stored
        let mut op = OutPt::new(pt, outrec_idx);
        op.set_next(idx);
        op.set_prev(idx);
        self.push_out_pt(op)
    }

    /// Every OutPt allocation goes through here
    /// Port from clipper.engine.cpp NewOutPt; unlike C++, the caller sets the links
    #[inline]
    fn push_out_pt(&mut self, op: OutPt) -> usize {
        let idx = self.outpt_arena.len();
        check_slot(idx, self.arena_limit(), "OutPt");
        reuse::make_room(&mut self.outpt_arena, 1);
        self.outpt_arena.push(op);
        #[cfg(feature = "using_z")]
        if self.collect_crossing_ops {
            self.crossing_ops.push(Some(idx));
        }
        idx
    }

    /// A fresh Active, reusing a retired slot of the arena when there is one
    /// Port from clipper.engine.cpp NewActive; unlike C++, retired slots wait on a Vec
    pub fn new_active(&mut self) -> usize {
        let Some(idx) = self.free_actives.pop() else {
            self.ael_next.push_within(self.arena_limit());
            self.active_arena.push(Active::new());
            return self.active_arena.len() - 1;
        };
        self.active_arena[idx] = Active::new();
        self.ael_next.set(idx, None);
        idx
    }

    /// Add a local minimum, once per vertex
    /// Direct port from clipper.engine.cpp AddLocMin
    pub fn add_loc_min(&mut self, vert_idx: usize, polytype: PathType, is_open: bool) {
        reuse::add_loc_min(
            &mut self.vertex_arena,
            &mut self.minima_list,
            vert_idx,
            polytype,
            is_open,
        );
    }

    /// Add a path for clipping
    /// Direct port from clipper.engine.cpp ClipperBase::AddPath
    pub fn add_path(&mut self, path: &Path64, polytype: PathType, is_open: bool) {
        self.add_path_slice(std::slice::from_ref(path), polytype, is_open);
    }

    /// Add paths for clipping
    /// Direct port from clipper.engine.cpp ClipperBase::AddPaths
    pub fn add_paths(&mut self, paths: &Paths64, polytype: PathType, is_open: bool) {
        self.add_path_slice(paths, polytype, is_open);
    }

    /// Port from ClipperBase::AddPaths; unlike C++, it takes a slice so that
    /// AddPath needs no one-element Paths64
    fn add_path_slice(&mut self, paths: &[Path64], polytype: PathType, is_open: bool) {
        if is_open {
            self.has_open_paths = true;
        }
        self.minima_list_sorted = false;
        reuse::add_paths_(
            paths,
            polytype,
            is_open,
            &mut self.vertex_arena,
            &mut self.minima_list,
        );
    }

    /// Sort the local minima list
    pub fn sort_minima_list(&mut self) {
        if !self.minima_list_sorted {
            // Sort by y descending (bottom first), then by x ascending
            let vertex_arena = &self.vertex_arena;
            self.minima_list.sort_by(|a, b| {
                let a_pt = vertex_arena[a.vertex].pt;
                let b_pt = vertex_arena[b.vertex].pt;
                if a_pt.y != b_pt.y {
                    b_pt.y.cmp(&a_pt.y) // descending by y (larger y = lower on screen)
                } else {
                    a_pt.x.cmp(&b_pt.x) // ascending by x
                }
            });
            self.minima_list_sorted = true;
        }
    }

    /// Duplicate an OutPt, inserting after or before
    /// Direct port from clipper.engine.cpp DuplicateOp
    pub fn duplicate_op(&mut self, op_idx: usize, insert_after: bool) -> usize {
        let pt = self.outpt_arena[op_idx].pt;
        let outrec = self.outpt_arena[op_idx].outrec();
        let new_idx = self.outpt_arena.len();
        let mut result = OutPt::new(pt, outrec);

        if insert_after {
            let next = self.outpt_arena[op_idx].next_idx();
            result.set_next(next);
            result.set_prev(op_idx);
            self.push_out_pt(result);
            self.outpt_arena[next].set_prev(new_idx);
            self.outpt_arena[op_idx].set_next(new_idx);
        } else {
            let prev = self.outpt_arena[op_idx].prev_idx();
            result.set_prev(prev);
            result.set_next(op_idx);
            self.push_out_pt(result);
            self.outpt_arena[prev].set_next(new_idx);
            self.outpt_arena[op_idx].set_prev(new_idx);
        }

        new_idx
    }

    /// Dispose (unlink) an OutPt, return the next
    /// Direct port from clipper.engine.cpp DisposeOutPt
    pub fn dispose_out_pt(&mut self, op_idx: usize) -> usize {
        let result = self.outpt_arena[op_idx].next_idx();
        let prev = self.outpt_arena[op_idx].prev_idx();
        self.outpt_arena[prev].set_next(result);
        self.outpt_arena[result].set_prev(prev);
        // Note: we don't actually free the arena slot, just unlink
        result
    }

    /// Dispose all OutPts in a circular list, setting outrec.pts() to None. The
    /// arena slots stay linked
    /// Direct port from clipper.engine.cpp DisposeOutPts
    pub fn dispose_out_pts(&mut self, outrec_idx: usize) {
        self.outrec_list[outrec_idx].set_pts(None);
        self.outrec_list[outrec_idx].is_disposed = true;
    }

    /// Set the front and back edges of an OutRec
    /// Direct port from clipper.engine.cpp SetSides
    ///
    /// # Panics
    /// If start_edge or end_edge isn't below u32::MAX; the OutRec is then
    /// unchanged. Also if outrec_idx is outside `outrec_list` (C++ takes a
    /// reference to an existing OutRec)
    #[inline]
    pub fn set_sides(&mut self, outrec_idx: usize, start_edge: usize, end_edge: usize) {
        // both narrowed before either is stored, so a refusal leaves no half update
        let (front, back) = (narrow(start_edge), narrow(end_edge));
        let outrec = &mut self.outrec_list[outrec_idx];
        outrec.front_edge = front;
        outrec.back_edge = back;
    }

    /// Swap OutRecs between two active edges
    /// Direct port from clipper.engine.cpp SwapOutrecs
    pub fn swap_outrecs(&mut self, e1_idx: usize, e2_idx: usize) {
        let or1 = self.active_arena[e1_idx].outrec;
        let or2 = self.active_arena[e2_idx].outrec;

        if or1 == or2 {
            if let Some(or_idx) = or1 {
                let fe = self.outrec_list[or_idx].front_edge();
                let be = self.outrec_list[or_idx].back_edge();
                self.outrec_list[or_idx].set_front_edge(be);
                self.outrec_list[or_idx].set_back_edge(fe);
            }
            return;
        }

        if let Some(or1_idx) = or1 {
            if self.outrec_list[or1_idx].front_edge() == Some(e1_idx) {
                self.outrec_list[or1_idx].set_front_edge(Some(e2_idx));
            } else {
                self.outrec_list[or1_idx].set_back_edge(Some(e2_idx));
            }
        }

        if let Some(or2_idx) = or2 {
            if self.outrec_list[or2_idx].front_edge() == Some(e2_idx) {
                self.outrec_list[or2_idx].set_front_edge(Some(e1_idx));
            } else {
                self.outrec_list[or2_idx].set_back_edge(Some(e1_idx));
            }
        }

        self.active_arena[e1_idx].outrec = or2;
        self.active_arena[e2_idx].outrec = or1;
    }

    /// Check if an active edge is the front edge of its outrec
    /// Direct port from clipper.engine.cpp IsFront
    #[inline]
    pub fn is_front(&self, e_idx: usize) -> bool {
        if let Some(or_idx) = self.active_arena[e_idx].outrec {
            self.outrec_list[or_idx].front_edge() == Some(e_idx)
        } else {
            false
        }
    }

    /// Get the previous hot edge in AEL
    /// Direct port from clipper.engine.cpp GetPrevHotEdge
    pub fn get_prev_hot_edge(&self, e_idx: usize) -> Option<usize> {
        let mut prev = self.active_arena[e_idx].prev_in_ael();
        while let Some(p_idx) = prev {
            if is_open_active(&self.active_arena[p_idx], &self.minima_list)
                || !is_hot_edge(&self.active_arena[p_idx])
            {
                prev = self.active_arena[p_idx].prev_in_ael();
            } else {
                return Some(p_idx);
            }
        }
        None
    }

    /// Add a trial horizontal join
    /// Direct port from clipper.engine.cpp AddTrialHorzJoin
    #[inline]
    pub fn add_trial_horz_join(&mut self, op_idx: usize) {
        // Match C++: check is_open, then just push to the list.
        // Do NOT check or set op.horz here - that is only done inside
        // convert_horz_segs_to_joins (via UpdateHorzSegment logic).
        let or_idx = self.outpt_arena[op_idx].outrec();
        if self.outrec_list[or_idx].is_open {
            return;
        }
        check_slot(
            self.horz_seg_list.len(),
            self.arena_limit(),
            "horizontal segment",
        );
        self.horz_seg_list.push(HorzSegment::with_op(op_idx));
    }

    /// Push a horizontal edge onto the horz stack
    /// Port from clipper.engine.cpp PushHorz; unlike C++, the stack is a Vec
    #[inline]
    pub fn push_horz(&mut self, e_idx: usize) {
        self.sel.push(e_idx);
    }

    /// Pop a horizontal edge from the horz stack
    /// Port from clipper.engine.cpp PopHorz; unlike C++, the stack is a Vec
    #[inline]
    pub fn pop_horz(&mut self) -> Option<usize> {
        self.sel.pop()
    }

    /// Build a Path64 from an OutRec's output points
    ///
    /// Rust-only helper, not a port of C++ `BuildPath64` and not used by the clipper; the
    /// port is [`build_path64_from_outpt`] (engine_fns.rs).
    /// It differs from that port: the winding is chosen from the area (positive unless
    /// `reverse_solution`) instead of a `reverse` argument; a closed loop of zero area
    /// returns `None`, even with three distinct collinear vertices; successive equal points
    /// are not skipped as such, but unless `preserve_collinear` a pass removes collinear
    /// vertices (duplicates included), treating even an open path as closed, so an open path
    /// can lose an endpoint. Returns `None` for fewer than two points.
    pub fn build_path64(&self, outrec: &OutRec) -> Option<Path64> {
        let op_start = outrec.pts()?;
        let cnt = point_count(op_start, &self.outpt_arena);
        if cnt < 2 {
            return None;
        }

        let reverse = if outrec.is_open {
            false
        } else {
            let area = area_outpt(op_start, &self.outpt_arena);
            if area == 0.0 {
                return None;
            }
            (area < 0.0) != self.reverse_solution
        };

        let mut result = Path64::with_capacity(cnt);
        if reverse {
            let mut op = op_start;
            loop {
                result.push(self.outpt_arena[op].pt);
                op = self.outpt_arena[op].prev_idx();
                if op == op_start {
                    break;
                }
            }
        } else {
            let op_next = self.outpt_arena[op_start].next_idx();
            let mut op = op_next;
            loop {
                result.push(self.outpt_arena[op].pt);
                op = self.outpt_arena[op].next_idx();
                if op == op_next {
                    break;
                }
            }
        }

        // Remove collinear if not preserving
        if !self.preserve_collinear {
            // Strip collinear points
            let mut i = 0;
            while i < result.len() && result.len() > 2 {
                let prev = if i == 0 { result.len() - 1 } else { i - 1 };
                let next = (i + 1) % result.len();
                if is_collinear(result[prev], result[i], result[next]) {
                    result.remove(i);
                    i = i.saturating_sub(1);
                } else {
                    i += 1;
                }
            }
        }

        if result.len() < 2 {
            None
        } else {
            Some(result)
        }
    }
}

impl Default for ClipperBase {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// ClipperBase - Sweep-line algorithm methods
// Direct port from clipper.engine.cpp
// ============================================================================

impl ClipperBase {
    // ---- Helper methods for arena-based access ----

    /// Check if an active edge is part of an open path
    #[inline]
    fn is_open_idx(&self, e_idx: usize) -> bool {
        self.minima_list[self.active_arena[e_idx].local_min].is_open
    }

    /// Check if an active edge is at a local maximum
    #[inline]
    fn is_maxima_idx(&self, e_idx: usize) -> bool {
        is_maxima_vertex(&self.vertex_arena[self.active_arena[e_idx].vertex_top])
    }

    /// Check if an active edge is horizontal
    #[inline]
    fn is_horizontal_idx(&self, e_idx: usize) -> bool {
        self.active_arena[e_idx].top.y == self.active_arena[e_idx].bot.y
    }

    /// Check if an active edge is the open end
    #[inline]
    fn is_open_end_idx(&self, e_idx: usize) -> bool {
        is_open_end_vertex(&self.vertex_arena[self.active_arena[e_idx].vertex_top])
    }

    /// Get polytype for an active edge
    #[inline]
    fn get_poly_type_idx(&self, e_idx: usize) -> PathType {
        self.minima_list[self.active_arena[e_idx].local_min].polytype
    }

    /// Check if two edges have same polytype
    #[inline]
    fn is_same_poly_type_idx(&self, e1: usize, e2: usize) -> bool {
        self.minima_list[self.active_arena[e1].local_min].polytype
            == self.minima_list[self.active_arena[e2].local_min].polytype
    }

    /// Get next vertex index for an active
    #[inline]
    fn next_vertex_idx(&self, e_idx: usize) -> usize {
        if self.active_arena[e_idx].wind_dx > 0 {
            self.vertex_arena[self.active_arena[e_idx].vertex_top].next
        } else {
            self.vertex_arena[self.active_arena[e_idx].vertex_top].prev
        }
    }

    // ---- Reset ----

    /// Reset for a new execution
    /// Direct port from clipper.engine.cpp Reset (line 786)
    pub fn reset(&mut self) {
        self.sort_minima_list();
        // the local minima aren't added to scanline_list since they're already
        // sorted, instead pop_scanline() merges them with scanline_list
        self.current_locmin_idx = 0;
        self.actives = None;
        self.sel.clear();
        self.succeeded = true;
    }

    /// Assign z to the out-point at ip_idx (inheriting from any matching edge
    /// vertex, else default_z), then invoke the user callback
    /// Direct port from clipper.engine.cpp line 805 (ClipperBase::SetZ)
    #[cfg(feature = "using_z")]
    pub(crate) fn set_z(&mut self, e1_idx: usize, e2_idx: usize, ip_idx: usize) {
        if self.z_callback.is_none() {
            return;
        }
        for op in &mut self.crossing_ops {
            if *op == Some(ip_idx) {
                *op = None;
            }
        }
        let e1 = &self.active_arena[e1_idx];
        let e2 = &self.active_arena[e2_idx];
        // prioritize subject over clip vertices by passing
        // subject vertices before clip vertices in the callback
        if self.get_poly_type_idx(e1_idx) == PathType::Subject {
            let ip = &mut self.outpt_arena[ip_idx].pt;
            if *ip == e1.bot {
                ip.z = e1.bot.z;
            } else if *ip == e1.top {
                ip.z = e1.top.z;
            } else if *ip == e2.bot {
                ip.z = e2.bot.z;
            } else if *ip == e2.top {
                ip.z = e2.top.z;
            } else {
                ip.z = self.default_z;
            }
            self.z_callback.as_mut().unwrap()(&e1.bot, &e1.top, &e2.bot, &e2.top, ip);
        } else {
            let ip = &mut self.outpt_arena[ip_idx].pt;
            if *ip == e2.bot {
                ip.z = e2.bot.z;
            } else if *ip == e2.top {
                ip.z = e2.top.z;
            } else if *ip == e1.bot {
                ip.z = e1.bot.z;
            } else if *ip == e1.top {
                ip.z = e1.top.z;
            } else {
                ip.z = self.default_z;
            }
            self.z_callback.as_mut().unwrap()(&e2.bot, &e2.top, &e1.bot, &e1.top, ip);
        }
    }

    /// Give each point made at the crossing of e1 and e2 that has had no callback
    /// one, once the crossing is done
    /// Direct port from clipper.engine.cpp ClipperBase::SetCrossingZ
    #[cfg(feature = "using_z")]
    fn set_crossing_z(&mut self, e1_idx: usize, e2_idx: usize) {
        self.collect_crossing_ops = false;
        // IntersectEdges passes the open edge first
        let (first, second) = if self.is_open_idx(e2_idx) {
            (e2_idx, e1_idx)
        } else {
            (e1_idx, e2_idx)
        };

        for i in 0..self.crossing_ops.len() {
            if let Some(op) = self.crossing_ops[i] {
                self.set_z(first, second, op);
            }
        }

        self.crossing_ops.clear();
    }

    /// Dispose of the working objects of an execution, keeping the input
    /// Port from clipper.engine.cpp CleanUp; unlike C++, which releases one
    /// arena, each arena of Actives, OutPts and OutRecs is dropped
    pub fn clean_up(&mut self) {
        self.actives = None;
        self.sel.clear();
        self.free_actives.clear();
        self.scanline_list = BinaryHeap::new();
        self.last_scanline = None;
        // like C++, these three keep their capacity
        self.intersect_nodes.clear();
        self.sel_order.clear();
        self.horz_seg_list.clear();
        self.horz_join_list.clear();
        self.active_arena = Vec::new();
        self.ael_next.clear();
        self.outpt_arena = Vec::new();
        self.outrec_list = Vec::new();
        self.sweep_bands.clear();
        #[cfg(feature = "using_z")]
        {
            self.collect_crossing_ops = false;
            self.crossing_ops.clear();
        }
    }

    // ---- Wind count and contributing checks ----

    /// Check if a closed path edge is contributing to the solution
    /// Direct port from clipper.engine.cpp IsContributingClosed (line 908)
    fn is_contributing_closed(&self, e_idx: usize) -> bool {
        let e = &self.active_arena[e_idx];
        match self.fillrule {
            FillRule::EvenOdd => {}
            FillRule::NonZero => {
                if e.wind_cnt.abs() != 1 {
                    return false;
                }
            }
            FillRule::Positive => {
                if e.wind_cnt != 1 {
                    return false;
                }
            }
            FillRule::Negative => {
                if e.wind_cnt != -1 {
                    return false;
                }
            }
        }

        match self.cliptype {
            ClipType::NoClip => false,
            ClipType::Intersection => match self.fillrule {
                FillRule::Positive => e.wind_cnt2 > 0,
                FillRule::Negative => e.wind_cnt2 < 0,
                _ => e.wind_cnt2 != 0,
            },
            ClipType::Union => match self.fillrule {
                FillRule::Positive => e.wind_cnt2 <= 0,
                FillRule::Negative => e.wind_cnt2 >= 0,
                _ => e.wind_cnt2 == 0,
            },
            ClipType::Difference => {
                let result = match self.fillrule {
                    FillRule::Positive => e.wind_cnt2 <= 0,
                    FillRule::Negative => e.wind_cnt2 >= 0,
                    _ => e.wind_cnt2 == 0,
                };
                if self.get_poly_type_idx(e_idx) == PathType::Subject {
                    result
                } else {
                    !result
                }
            }
            ClipType::Xor => true,
        }
    }

    /// Check if an open path edge is contributing to the solution
    /// Direct port from clipper.engine.cpp IsContributingOpen (line 984)
    fn is_contributing_open(&self, e_idx: usize) -> bool {
        let e = &self.active_arena[e_idx];
        let (is_in_clip, is_in_subj) = match self.fillrule {
            FillRule::Positive => (e.wind_cnt2 > 0, e.wind_cnt > 0),
            FillRule::Negative => (e.wind_cnt2 < 0, e.wind_cnt < 0),
            _ => (e.wind_cnt2 != 0, e.wind_cnt != 0),
        };

        match self.cliptype {
            ClipType::Intersection => is_in_clip,
            ClipType::Union => !is_in_subj && !is_in_clip,
            _ => !is_in_clip,
        }
    }

    /// Set wind count for a closed path edge
    /// Direct port from clipper.engine.cpp SetWindCountForClosedPathEdge (line 1011)
    fn set_wind_count_for_closed_path_edge(&mut self, e_idx: usize) {
        let pt = self.get_poly_type_idx(e_idx);
        let e_wind_dx = self.active_arena[e_idx].wind_dx;

        // Find nearest closed path edge of same PolyType in AEL (heading left)
        let mut e2_opt = self.active_arena[e_idx].prev_in_ael();
        while let Some(e2_idx) = e2_opt {
            if self.get_poly_type_idx(e2_idx) == pt && !self.is_open_idx(e2_idx) {
                break;
            }
            e2_opt = self.active_arena[e2_idx].prev_in_ael();
        }

        let e2_start; // where to start scanning for wind_cnt2
        if let Some(e2_idx) = e2_opt {
            if self.fillrule == FillRule::EvenOdd {
                self.active_arena[e_idx].wind_cnt = e_wind_dx;
                self.active_arena[e_idx].wind_cnt2 = self.active_arena[e2_idx].wind_cnt2;
                e2_start = self.ael_next.get(e2_idx);
            } else {
                let e2_wind_cnt = self.active_arena[e2_idx].wind_cnt;
                let e2_wind_dx = self.active_arena[e2_idx].wind_dx;
                // NonZero, Positive, or Negative filling
                if e2_wind_cnt * e2_wind_dx < 0 {
                    // opposite directions: 'e' is outside 'e2'
                    if e2_wind_cnt.abs() > 1 {
                        if e2_wind_dx * e_wind_dx < 0 {
                            self.active_arena[e_idx].wind_cnt = e2_wind_cnt;
                        } else {
                            self.active_arena[e_idx].wind_cnt = e2_wind_cnt + e_wind_dx;
                        }
                    } else {
                        self.active_arena[e_idx].wind_cnt = if self.is_open_idx(e_idx) {
                            1
                        } else {
                            e_wind_dx
                        };
                    }
                } else {
                    // 'e' must be inside 'e2'
                    if e2_wind_dx * e_wind_dx < 0 {
                        self.active_arena[e_idx].wind_cnt = e2_wind_cnt;
                    } else {
                        self.active_arena[e_idx].wind_cnt = e2_wind_cnt + e_wind_dx;
                    }
                }
                self.active_arena[e_idx].wind_cnt2 = self.active_arena[e2_idx].wind_cnt2;
                e2_start = self.ael_next.get(e2_idx);
            }
        } else {
            self.active_arena[e_idx].wind_cnt = e_wind_dx;
            e2_start = self.actives;
        }

        // Update wind_cnt2
        let mut e2_cur = e2_start;
        if self.fillrule == FillRule::EvenOdd {
            while e2_cur != Some(e_idx) {
                if let Some(e2i) = e2_cur {
                    if self.get_poly_type_idx(e2i) != pt && !self.is_open_idx(e2i) {
                        let wc2 = self.active_arena[e_idx].wind_cnt2;
                        self.active_arena[e_idx].wind_cnt2 = if wc2 == 0 { 1 } else { 0 };
                    }
                    e2_cur = self.ael_next.get(e2i);
                } else {
                    break;
                }
            }
        } else {
            while e2_cur != Some(e_idx) {
                if let Some(e2i) = e2_cur {
                    if self.get_poly_type_idx(e2i) != pt && !self.is_open_idx(e2i) {
                        let e2_wd = self.active_arena[e2i].wind_dx;
                        self.active_arena[e_idx].wind_cnt2 += e2_wd;
                    }
                    e2_cur = self.ael_next.get(e2i);
                } else {
                    break;
                }
            }
        }
    }

    /// Set wind count for an open path edge
    /// Direct port from clipper.engine.cpp SetWindCountForOpenPathEdge (line 1089)
    fn set_wind_count_for_open_path_edge(&mut self, e_idx: usize) {
        let mut e2_opt = self.actives;
        if self.fillrule == FillRule::EvenOdd {
            let mut cnt1 = 0i32;
            let mut cnt2 = 0i32;
            while e2_opt != Some(e_idx) {
                if let Some(e2i) = e2_opt {
                    if self.get_poly_type_idx(e2i) == PathType::Clip {
                        cnt2 += 1;
                    } else if !self.is_open_idx(e2i) {
                        cnt1 += 1;
                    }
                    e2_opt = self.ael_next.get(e2i);
                } else {
                    break;
                }
            }
            self.active_arena[e_idx].wind_cnt = if is_odd(cnt1) { 1 } else { 0 };
            self.active_arena[e_idx].wind_cnt2 = if is_odd(cnt2) { 1 } else { 0 };
        } else {
            while e2_opt != Some(e_idx) {
                if let Some(e2i) = e2_opt {
                    if self.get_poly_type_idx(e2i) == PathType::Clip {
                        self.active_arena[e_idx].wind_cnt2 += self.active_arena[e2i].wind_dx;
                    } else if !self.is_open_idx(e2i) {
                        self.active_arena[e_idx].wind_cnt += self.active_arena[e2i].wind_dx;
                    }
                    e2_opt = self.ael_next.get(e2i);
                } else {
                    break;
                }
            }
        }
    }

    // ---- Edge insertion ----

    /// Insert a left-bound edge into the AEL
    /// `finger` is the left bound inserted just before e at the same y. The scan
    /// resumes there when it and its predecessor lie strictly left of e, since only
    /// a skipped join partner can precede the finger with a larger curr_x.
    /// Direct port from clipper.engine.cpp InsertLeftEdge
    fn insert_left_edge(&mut self, e_idx: usize, finger: Option<usize>) {
        if let Some(actives_idx) = self.actives {
            if !is_valid_ael_order(
                &self.active_arena[actives_idx],
                &self.active_arena[e_idx],
                &self.vertex_arena,
                &self.minima_list,
            ) {
                self.active_arena[e_idx].set_prev_in_ael(None);
                self.ael_next.set(e_idx, self.actives);
                self.active_arena[actives_idx].set_prev_in_ael(Some(e_idx));
                self.actives = Some(e_idx);
            } else {
                let curr_x = self.active_arena[e_idx].curr_x;
                let is_left = |i: usize| self.active_arena[i].curr_x < curr_x;
                let mut e2 = finger
                    .filter(|&f| {
                        is_left(f) && self.active_arena[f].prev_in_ael().map_or(true, is_left)
                    })
                    .unwrap_or(actives_idx);
                while let Some(next) = self.ael_next.get(e2) {
                    if !is_valid_ael_order(
                        &self.active_arena[next],
                        &self.active_arena[e_idx],
                        &self.vertex_arena,
                        &self.minima_list,
                    ) {
                        break;
                    }
                    e2 = next;
                }
                if self.active_arena[e2].join_with == JoinWith::Right {
                    if let Some(next) = self.ael_next.get(e2) {
                        e2 = next;
                    } else {
                        return;
                    }
                }
                let next = self.ael_next.get(e2);
                self.ael_next.set(e_idx, next);
                if let Some(next_idx) = next {
                    self.active_arena[next_idx].set_prev_in_ael(Some(e_idx));
                }
                self.active_arena[e_idx].set_prev_in_ael(Some(e2));
                self.ael_next.set(e2, Some(e_idx));
            }
        } else {
            self.active_arena[e_idx].set_prev_in_ael(None);
            self.ael_next.set(e_idx, None);
            self.actives = Some(e_idx);
        }
    }

    /// Insert a right-bound edge into AEL after its left-bound partner
    /// Direct port from clipper.engine.cpp InsertRightEdge (line 1189)
    fn insert_right_edge(&mut self, e_idx: usize, e2_idx: usize) {
        let next = self.ael_next.get(e_idx);
        self.ael_next.set(e2_idx, next);
        if let Some(next_idx) = next {
            self.active_arena[next_idx].set_prev_in_ael(Some(e2_idx));
        }
        self.active_arena[e2_idx].set_prev_in_ael(Some(e_idx));
        self.ael_next.set(e_idx, Some(e2_idx));
    }

    // ---- Output management ----

    /// Add an output point for an active edge
    /// Direct port from clipper.engine.cpp AddOutPt (line 1497)
    fn add_out_pt(&mut self, e_idx: usize, pt: Point64) -> usize {
        let or_idx = self.active_arena[e_idx].outrec.unwrap();
        let to_front = self.is_front(e_idx);
        let op_front = self.outrec_list[or_idx].pts().unwrap();
        let op_back = self.outpt_arena[op_front].next_idx();

        if to_front {
            if pt == self.outpt_arena[op_front].pt {
                return op_front;
            }
        } else if pt == self.outpt_arena[op_back].pt {
            return op_back;
        }

        let new_idx = self.outpt_arena.len();
        let mut new_op = OutPt::new(pt, or_idx);
        new_op.set_prev(op_front);
        new_op.set_next(op_back);
        self.push_out_pt(new_op);
        self.outpt_arena[op_back].set_prev(new_idx);
        self.outpt_arena[op_front].set_next(new_idx);

        if to_front {
            self.outrec_list[or_idx].set_pts(Some(new_idx));
        }
        new_idx
    }

    /// Start an open path output
    /// Direct port from clipper.engine.cpp StartOpenPath (line 1696)
    fn start_open_path(&mut self, e_idx: usize, pt: Point64) -> usize {
        let outrec_idx = self.new_out_rec();
        self.outrec_list[outrec_idx].is_open = true;

        if self.active_arena[e_idx].wind_dx > 0 {
            self.outrec_list[outrec_idx].set_front_edge(Some(e_idx));
            self.outrec_list[outrec_idx].set_back_edge(None);
        } else {
            self.outrec_list[outrec_idx].set_front_edge(None);
            self.outrec_list[outrec_idx].set_back_edge(Some(e_idx));
        }

        self.active_arena[e_idx].outrec = Some(outrec_idx);

        let op_idx = self.new_out_pt(pt, outrec_idx);
        self.outrec_list[outrec_idx].set_pts(Some(op_idx));
        op_idx
    }

    /// Add a local minimum polygon
    /// Direct port from clipper.engine.cpp AddLocalMinPoly (line 1332)
    fn add_local_min_poly(
        &mut self,
        e1_idx: usize,
        e2_idx: usize,
        pt: Point64,
        is_new: bool,
    ) -> usize {
        let outrec_idx = self.new_out_rec();
        self.active_arena[e1_idx].outrec = Some(outrec_idx);
        self.active_arena[e2_idx].outrec = Some(outrec_idx);

        if self.is_open_idx(e1_idx) {
            self.outrec_list[outrec_idx].set_owner(None);
            self.outrec_list[outrec_idx].is_open = true;
            if self.active_arena[e1_idx].wind_dx > 0 {
                self.set_sides(outrec_idx, e1_idx, e2_idx);
            } else {
                self.set_sides(outrec_idx, e2_idx, e1_idx);
            }
        } else {
            let prev_hot = self.get_prev_hot_edge(e1_idx);
            if let Some(prev_hot_idx) = prev_hot {
                if self.using_polytree {
                    if let Some(prev_or) = self.active_arena[prev_hot_idx].outrec {
                        set_owner(&mut self.outrec_list, outrec_idx, prev_or);
                    }
                }
                if outrec_is_ascending(prev_hot_idx, &self.outrec_list, &self.active_arena)
                    == is_new
                {
                    self.set_sides(outrec_idx, e2_idx, e1_idx);
                } else {
                    self.set_sides(outrec_idx, e1_idx, e2_idx);
                }
            } else {
                self.outrec_list[outrec_idx].set_owner(None);
                if is_new {
                    self.set_sides(outrec_idx, e1_idx, e2_idx);
                } else {
                    self.set_sides(outrec_idx, e2_idx, e1_idx);
                }
            }
        }

        let op_idx = self.new_out_pt(pt, outrec_idx);
        self.outrec_list[outrec_idx].set_pts(Some(op_idx));
        op_idx
    }

    /// Add a local maximum polygon (close a polygon)
    /// Direct port from clipper.engine.cpp AddLocalMaxPoly (line 1380)
    fn add_local_max_poly(&mut self, e1_idx: usize, e2_idx: usize, pt: Point64) -> Option<usize> {
        if is_joined(&self.active_arena[e1_idx]) {
            self.split(e1_idx, pt);
        }
        if is_joined(&self.active_arena[e2_idx]) {
            self.split(e2_idx, pt);
        }

        if self.is_front(e1_idx) == self.is_front(e2_idx) {
            if self.is_open_end_idx(e1_idx) {
                let or_idx = self.active_arena[e1_idx].outrec.unwrap();
                swap_front_back_sides(or_idx, &mut self.outrec_list, &self.outpt_arena);
            } else if self.is_open_end_idx(e2_idx) {
                let or_idx = self.active_arena[e2_idx].outrec.unwrap();
                swap_front_back_sides(or_idx, &mut self.outrec_list, &self.outpt_arena);
            } else {
                self.succeeded = false;
                return None;
            }
        }

        let result = self.add_out_pt(e1_idx, pt);
        let or1 = self.active_arena[e1_idx].outrec;
        let or2 = self.active_arena[e2_idx].outrec;

        if or1 == or2 {
            let or_idx = or1.unwrap();
            self.outrec_list[or_idx].set_pts(Some(result));

            if self.using_polytree {
                let prev_hot = self.get_prev_hot_edge(e1_idx);
                self.outrec_list[or_idx].is_sweep_ring = true;
                self.outrec_list[or_idx].is_sweep_outer = self.is_front(e1_idx);
                if prev_hot.is_none() {
                    self.outrec_list[or_idx].set_owner(None);
                } else if let Some(prev_hot_idx) = prev_hot {
                    if let Some(prev_or) = self.active_arena[prev_hot_idx].outrec {
                        set_owner(&mut self.outrec_list, or_idx, prev_or);
                    }
                }
            }

            uncouple_outrec(e1_idx, &mut self.active_arena, &mut self.outrec_list);
            let final_result = self.outrec_list[or_idx].pts();
            if let Some(owner) = self.outrec_list[or_idx].owner() {
                if self.outrec_list[owner].front_edge().is_none() {
                    let new_owner = get_real_outrec(&self.outrec_list, owner);
                    self.outrec_list[or_idx].set_owner(new_owner);
                }
            }
            return final_result;
        } else if self.is_open_idx(e1_idx) {
            if self.active_arena[e1_idx].wind_dx < 0 {
                self.join_outrec_paths(e1_idx, e2_idx);
            } else {
                self.join_outrec_paths(e2_idx, e1_idx);
            }
        } else {
            let or1_idx = or1.unwrap();
            let or2_idx = or2.unwrap();
            if self.outrec_list[or1_idx].idx < self.outrec_list[or2_idx].idx {
                self.join_outrec_paths(e1_idx, e2_idx);
            } else {
                self.join_outrec_paths(e2_idx, e1_idx);
            }
        }
        Some(result)
    }

    /// Join two outrec paths
    /// Direct port from clipper.engine.cpp JoinOutrecPaths (line 1435)
    fn join_outrec_paths(&mut self, e1_idx: usize, e2_idx: usize) {
        let or1 = self.active_arena[e1_idx].outrec.unwrap();
        let or2 = self.active_arena[e2_idx].outrec.unwrap();

        let p1_st = self.outrec_list[or1].pts().unwrap();
        let p2_st = self.outrec_list[or2].pts().unwrap();
        let p1_end = self.outpt_arena[p1_st].next_idx();
        let p2_end = self.outpt_arena[p2_st].next_idx();

        if self.is_front(e1_idx) {
            self.outpt_arena[p2_end].set_prev(p1_st);
            self.outpt_arena[p1_st].set_next(p2_end);
            self.outpt_arena[p2_st].set_next(p1_end);
            self.outpt_arena[p1_end].set_prev(p2_st);
            self.outrec_list[or1].set_pts(Some(p2_st));
            let new_front_edge = self.outrec_list[or2].front_edge();
            self.outrec_list[or1].set_front_edge(new_front_edge);
            if let Some(fe) = self.outrec_list[or1].front_edge() {
                self.active_arena[fe].outrec = Some(or1);
            }
        } else {
            self.outpt_arena[p1_end].set_prev(p2_st);
            self.outpt_arena[p2_st].set_next(p1_end);
            self.outpt_arena[p1_st].set_next(p2_end);
            self.outpt_arena[p2_end].set_prev(p1_st);
            let new_back_edge = self.outrec_list[or2].back_edge();
            self.outrec_list[or1].set_back_edge(new_back_edge);
            if let Some(be) = self.outrec_list[or1].back_edge() {
                self.active_arena[be].outrec = Some(or1);
            }
        }

        self.outrec_list[or2].set_front_edge(None);
        self.outrec_list[or2].set_back_edge(None);
        self.outrec_list[or2].set_pts(None);

        if self.is_open_end_idx(e1_idx) {
            let new_pts = self.outrec_list[or1].pts();
            self.outrec_list[or2].set_pts(new_pts);
            self.outrec_list[or1].set_pts(None);
        } else {
            set_owner(&mut self.outrec_list, or2, or1);
            self.outrec_list[or2].is_joined = !self.outrec_list[or2].is_open;
        }

        self.active_arena[e1_idx].outrec = None;
        self.active_arena[e2_idx].outrec = None;
    }

    /// Split joined edges
    /// Direct port from clipper.engine.cpp Split (line 2796)
    fn split(&mut self, e_idx: usize, pt: Point64) {
        if self.active_arena[e_idx].join_with == JoinWith::Right {
            self.active_arena[e_idx].join_with = JoinWith::NoJoin;
            let next = self.ael_next.get(e_idx).unwrap();
            self.active_arena[next].join_with = JoinWith::NoJoin;
            self.add_local_min_poly(e_idx, next, pt, true);
        } else {
            self.active_arena[e_idx].join_with = JoinWith::NoJoin;
            let prev = self.active_arena[e_idx].prev_in_ael().unwrap();
            self.active_arena[prev].join_with = JoinWith::NoJoin;
            self.add_local_min_poly(prev, e_idx, pt, true);
        }
    }

    // ---- AEL management ----

    /// Delete an active from the AEL
    /// Direct port from clipper.engine.cpp DeleteFromAEL (line 2099)
    fn delete_from_ael(&mut self, e_idx: usize) {
        let prev = self.active_arena[e_idx].prev_in_ael();
        let next = self.ael_next.get(e_idx);
        if prev.is_none() && next.is_none() && self.actives != Some(e_idx) {
            return; // already deleted
        }
        if let Some(prev_idx) = prev {
            self.ael_next.set(prev_idx, next);
        } else {
            self.actives = next;
        }
        if let Some(next_idx) = next {
            self.active_arena[next_idx].set_prev_in_ael(prev);
        }
        // cleared so that a repeat call still sees the edge as deleted
        self.active_arena[e_idx].set_prev_in_ael(None);
        self.ael_next.set(e_idx, None);
        self.free_actives.push(e_idx);
    }

    /// Swap positions of two adjacent active edges in the AEL
    /// Direct port from clipper.engine.cpp SwapPositionsInAEL (line 2482)
    fn swap_positions_in_ael(&mut self, e1_idx: usize, e2_idx: usize) {
        // precondition: e1 must be immediately to the left of e2
        let next = self.ael_next.get(e2_idx);
        if let Some(next_idx) = next {
            self.active_arena[next_idx].set_prev_in_ael(Some(e1_idx));
        }
        let prev = self.active_arena[e1_idx].prev_in_ael();
        if let Some(prev_idx) = prev {
            self.ael_next.set(prev_idx, Some(e2_idx));
        }
        self.active_arena[e2_idx].set_prev_in_ael(prev);
        self.ael_next.set(e2_idx, Some(e1_idx));
        self.active_arena[e1_idx].set_prev_in_ael(Some(e2_idx));
        self.ael_next.set(e1_idx, next);
        if self.active_arena[e2_idx].prev_in_ael().is_none() {
            self.actives = Some(e2_idx);
        }
    }

    // ---- Trim horizontal ----

    /// Trim horizontal edge
    /// Direct port from clipper.engine.cpp TrimHorz (line 1719)
    fn trim_horz(&mut self, e_idx: usize) {
        let mut was_trimmed = false;
        let nv = self.next_vertex_idx(e_idx);
        let mut pt = self.vertex_arena[nv].pt;

        while pt.y == self.active_arena[e_idx].top.y {
            if self.preserve_collinear
                && (pt.x < self.active_arena[e_idx].top.x)
                    != (self.active_arena[e_idx].bot.x < self.active_arena[e_idx].top.x)
            {
                break;
            }

            self.active_arena[e_idx].vertex_top = self.next_vertex_idx(e_idx);
            self.active_arena[e_idx].top = pt;
            was_trimmed = true;
            if self.is_maxima_idx(e_idx) {
                break;
            }
            let nv2 = self.next_vertex_idx(e_idx);
            pt = self.vertex_arena[nv2].pt;
        }

        if was_trimmed {
            set_dx(&mut self.active_arena[e_idx]);
        }
    }

    /// Update edge into AEL (advance to next segment)
    /// Direct port from clipper.engine.cpp UpdateEdgeIntoAEL (line 1742)
    fn update_edge_into_ael(&mut self, e_idx: usize) {
        self.active_arena[e_idx].bot = self.active_arena[e_idx].top;
        self.active_arena[e_idx].vertex_top = self.next_vertex_idx(e_idx);
        self.active_arena[e_idx].top = self.vertex_arena[self.active_arena[e_idx].vertex_top].pt;
        self.active_arena[e_idx].curr_x = self.active_arena[e_idx].bot.x;
        set_dx(&mut self.active_arena[e_idx]);

        if is_joined(&self.active_arena[e_idx]) {
            let bot = self.active_arena[e_idx].bot;
            self.split(e_idx, bot);
        }

        if self.is_horizontal_idx(e_idx) {
            if !self.is_open_idx(e_idx) {
                self.trim_horz(e_idx);
            }
            return;
        }

        let top_y = self.active_arena[e_idx].top.y;
        self.insert_scanline(top_y);
        self.order_edges_leaving_bot(e_idx);
        let bot = self.active_arena[e_idx].bot;
        self.check_join_left(e_idx, bot, false);
        self.check_join_right(e_idx, bot, true);
    }

    /// Restore the order of edges leaving e's bottom vertex: rounded TopX
    /// values can hide a wrong order, so it is fixed here rather than crossing
    /// them further on
    /// Port from clipper.engine.cpp UpdateEdgeIntoAEL; unlike C++, a separate fn
    fn order_edges_leaving_bot(&mut self, e_idx: usize) {
        let bot = self.active_arena[e_idx].bot;
        let top = self.active_arena[e_idx].top;
        while let Some(prev) = self.active_arena[e_idx].prev_in_ael() {
            let other = &self.active_arena[prev];
            if other.bot != bot
                || self.is_horizontal_idx(prev)
                || cross_product_sign(other.top, bot, top) <= 0
            {
                break;
            }
            self.intersect_edges(prev, e_idx, bot);
            self.swap_positions_in_ael(prev, e_idx);
        }
        while let Some(next) = self.ael_next.get(e_idx) {
            let other = &self.active_arena[next];
            if other.bot != bot
                || self.is_horizontal_idx(next)
                || cross_product_sign(other.top, bot, top) >= 0
            {
                break;
            }
            self.intersect_edges(e_idx, next, bot);
            self.swap_positions_in_ael(e_idx, next);
        }
    }

    /// Find edge with matching local min
    /// Direct port from clipper.engine.cpp FindEdgeWithMatchingLocMin (line 1763)
    fn find_edge_with_matching_loc_min(&self, e_idx: usize) -> Option<usize> {
        let local_min = self.active_arena[e_idx].local_min;

        // Search forward
        let mut result = self.ael_next.get(e_idx);
        while let Some(r_idx) = result {
            if self.active_arena[r_idx].local_min == local_min {
                return Some(r_idx);
            }
            if !self.is_horizontal_idx(r_idx)
                && self.active_arena[e_idx].bot != self.active_arena[r_idx].bot
            {
                result = None;
                break;
            }
            result = self.ael_next.get(r_idx);
        }

        // Search backward
        if result.is_none() {
            result = self.active_arena[e_idx].prev_in_ael();
            while let Some(r_idx) = result {
                if self.active_arena[r_idx].local_min == local_min {
                    return Some(r_idx);
                }
                if !self.is_horizontal_idx(r_idx)
                    && self.active_arena[e_idx].bot != self.active_arena[r_idx].bot
                {
                    return None;
                }
                result = self.active_arena[r_idx].prev_in_ael();
            }
        }
        result
    }

    // ---- Check Join ----

    /// Check join left
    /// Direct port from clipper.engine.cpp CheckJoinLeft (line 2812)
    fn check_join_left(&mut self, e_idx: usize, pt: Point64, check_curr_x: bool) {
        let prev = self.active_arena[e_idx].prev_in_ael();
        let prev_idx = match prev {
            Some(p) => p,
            None => return,
        };

        if !is_hot_edge(&self.active_arena[e_idx])
            || !is_hot_edge(&self.active_arena[prev_idx])
            || self.is_horizontal_idx(e_idx)
            || self.is_horizontal_idx(prev_idx)
            || self.is_open_idx(e_idx)
            || self.is_open_idx(prev_idx)
        {
            return;
        }

        let e_top = self.active_arena[e_idx].top;
        let p_top = self.active_arena[prev_idx].top;
        if (pt.y < e_top.y + 2 || pt.y < p_top.y + 2)
            && (self.active_arena[e_idx].bot.y > pt.y || self.active_arena[prev_idx].bot.y > pt.y)
        {
            return;
        }

        if check_curr_x {
            if perpendic_dist_from_line_sqrd(
                pt,
                self.active_arena[prev_idx].bot,
                self.active_arena[prev_idx].top,
            ) > 0.25
            {
                return;
            }
        } else if self.active_arena[e_idx].curr_x != self.active_arena[prev_idx].curr_x {
            return;
        }

        if !is_collinear(e_top, pt, p_top) {
            return;
        }

        let e_or = self.active_arena[e_idx].outrec.unwrap();
        let p_or = self.active_arena[prev_idx].outrec.unwrap();

        // when the region between the edges is filled, it ends at pt, and linking their ends
        // without pt would cut it off
        if e_or != p_or && self.is_front(prev_idx) {
            self.add_out_pt(e_idx, pt);
        }

        if self.outrec_list[e_or].idx == self.outrec_list[p_or].idx {
            self.add_local_max_poly(prev_idx, e_idx, pt);
        } else if self.outrec_list[e_or].idx < self.outrec_list[p_or].idx {
            self.join_outrec_paths(e_idx, prev_idx);
        } else {
            self.join_outrec_paths(prev_idx, e_idx);
        }
        self.active_arena[prev_idx].join_with = JoinWith::Right;
        self.active_arena[e_idx].join_with = JoinWith::Left;
    }

    /// Check join right
    /// Direct port from clipper.engine.cpp CheckJoinRight (line 2840)
    fn check_join_right(&mut self, e_idx: usize, pt: Point64, check_curr_x: bool) {
        let next = self.ael_next.get(e_idx);
        let next_idx = match next {
            Some(n) => n,
            None => return,
        };

        if !is_hot_edge(&self.active_arena[e_idx])
            || !is_hot_edge(&self.active_arena[next_idx])
            || self.is_horizontal_idx(e_idx)
            || self.is_horizontal_idx(next_idx)
            || self.is_open_idx(e_idx)
            || self.is_open_idx(next_idx)
        {
            return;
        }

        let e_top = self.active_arena[e_idx].top;
        let n_top = self.active_arena[next_idx].top;
        if (pt.y < e_top.y + 2 || pt.y < n_top.y + 2)
            && (self.active_arena[e_idx].bot.y > pt.y || self.active_arena[next_idx].bot.y > pt.y)
        {
            return;
        }

        if check_curr_x {
            if perpendic_dist_from_line_sqrd(
                pt,
                self.active_arena[next_idx].bot,
                self.active_arena[next_idx].top,
            ) > 0.35
            {
                return;
            }
        } else if self.active_arena[e_idx].curr_x != self.active_arena[next_idx].curr_x {
            return;
        }

        if !is_collinear(e_top, pt, n_top) {
            return;
        }

        let e_or = self.active_arena[e_idx].outrec.unwrap();
        let n_or = self.active_arena[next_idx].outrec.unwrap();

        // when the region between the edges is filled, it ends at pt, and linking their ends
        // without pt would cut it off
        if e_or != n_or && self.is_front(e_idx) {
            self.add_out_pt(e_idx, pt);
        }

        if self.outrec_list[e_or].idx == self.outrec_list[n_or].idx {
            self.add_local_max_poly(e_idx, next_idx, pt);
        } else if self.outrec_list[e_or].idx < self.outrec_list[n_or].idx {
            self.join_outrec_paths(e_idx, next_idx);
        } else {
            self.join_outrec_paths(next_idx, e_idx);
        }

        self.active_arena[e_idx].join_with = JoinWith::Right;
        self.active_arena[next_idx].join_with = JoinWith::Left;
    }

    // ---- Intersect edges ----

    /// Process intersection between two edges
    /// Port from clipper.engine.cpp IntersectEdges (line 1783); unlike C++, the
    /// winding counts are worked out in locals
    fn intersect_edges(&mut self, e1_idx: usize, e2_idx: usize, pt: Point64) {
        // MANAGE OPEN PATH INTERSECTIONS SEPARATELY
        if self.has_open_paths && (self.is_open_idx(e1_idx) || self.is_open_idx(e2_idx)) {
            if self.is_open_idx(e1_idx) && self.is_open_idx(e2_idx) {
                return;
            }
            let (edge_o, edge_c) = if self.is_open_idx(e1_idx) {
                (e1_idx, e2_idx)
            } else {
                (e2_idx, e1_idx)
            };

            if is_joined(&self.active_arena[edge_c]) {
                self.split(edge_c, pt);
            }

            if self.active_arena[edge_c].wind_cnt.abs() != 1 {
                return;
            }

            match self.cliptype {
                ClipType::Union => {
                    if !is_hot_edge(&self.active_arena[edge_c]) {
                        return;
                    }
                }
                _ => {
                    if self.minima_list[self.active_arena[edge_c].local_min].polytype
                        == PathType::Subject
                    {
                        return;
                    }
                }
            }

            match self.fillrule {
                FillRule::Positive => {
                    if self.active_arena[edge_c].wind_cnt != 1 {
                        return;
                    }
                }
                FillRule::Negative => {
                    if self.active_arena[edge_c].wind_cnt != -1 {
                        return;
                    }
                }
                _ => {
                    if self.active_arena[edge_c].wind_cnt.abs() != 1 {
                        return;
                    }
                }
            }

            let _result_op: usize;

            // toggle contribution
            if is_hot_edge(&self.active_arena[edge_o]) {
                _result_op = self.add_out_pt(edge_o, pt);
                if self.is_front(edge_o) {
                    let or = self.active_arena[edge_o].outrec.unwrap();
                    self.outrec_list[or].set_front_edge(None);
                } else {
                    let or = self.active_arena[edge_o].outrec.unwrap();
                    self.outrec_list[or].set_back_edge(None);
                }
                self.active_arena[edge_o].outrec = None;
            } else if pt == self.active_arena[edge_o].bot
                && pt
                    == self.vertex_arena
                        [self.minima_list[self.active_arena[edge_o].local_min].vertex]
                        .pt
                && !is_open_end_vertex(
                    &self.vertex_arena
                        [self.minima_list[self.active_arena[edge_o].local_min].vertex],
                )
            {
                let e3 = self.find_edge_with_matching_loc_min(edge_o);
                if let Some(e3_idx) = e3 {
                    if is_hot_edge(&self.active_arena[e3_idx]) {
                        let e3_or = self.active_arena[e3_idx].outrec.unwrap();
                        self.active_arena[edge_o].outrec = Some(e3_or);
                        if self.active_arena[edge_o].wind_dx > 0 {
                            self.set_sides(e3_or, edge_o, e3_idx);
                        } else {
                            self.set_sides(e3_or, e3_idx, edge_o);
                        }
                        return;
                    }
                }
                _result_op = self.start_open_path(edge_o, pt);
            } else {
                _result_op = self.start_open_path(edge_o, pt);
            }
            #[cfg(feature = "using_z")]
            if self.z_callback.is_some() {
                self.set_z(edge_o, edge_c, _result_op);
            }
            return;
        }

        // MANAGING CLOSED PATHS FROM HERE ON
        if is_joined(&self.active_arena[e1_idx]) {
            self.split(e1_idx, pt);
        }
        if is_joined(&self.active_arena[e2_idx]) {
            self.split(e2_idx, pt);
        }

        // UPDATE WINDING COUNTS
        // neither edge's polytype nor winding direction changes from here on
        let is_same_type = self.is_same_poly_type_idx(e1_idx, e2_idx);
        let fillrule = self.fillrule;
        let e1 = &self.active_arena[e1_idx];
        let (mut e1_wc, mut e1_wc2, e1_wd) = (e1.wind_cnt, e1.wind_cnt2, e1.wind_dx);
        let is_e1_hot = is_hot_edge(e1);
        let e2 = &self.active_arena[e2_idx];
        let (mut e2_wc, mut e2_wc2, e2_wd) = (e2.wind_cnt, e2.wind_cnt2, e2.wind_dx);
        let is_e2_hot = is_hot_edge(e2);

        if is_same_type {
            if fillrule == FillRule::EvenOdd {
                std::mem::swap(&mut e1_wc, &mut e2_wc);
            } else {
                let old_e1_wc = e1_wc;
                e1_wc = if old_e1_wc + e2_wd == 0 {
                    -old_e1_wc
                } else {
                    old_e1_wc + e2_wd
                };
                e2_wc = if e2_wc - e1_wd == 0 {
                    -e2_wc
                } else {
                    e2_wc - e1_wd
                };
            }
        } else if fillrule != FillRule::EvenOdd {
            e1_wc2 += e2_wd;
            e2_wc2 -= e1_wd;
        } else {
            e1_wc2 = if e1_wc2 == 0 { 1 } else { 0 };
            e2_wc2 = if e2_wc2 == 0 { 1 } else { 0 };
        }
        let e1 = &mut self.active_arena[e1_idx];
        (e1.wind_cnt, e1.wind_cnt2) = (e1_wc, e1_wc2);
        let e2 = &mut self.active_arena[e2_idx];
        (e2.wind_cnt, e2.wind_cnt2) = (e2_wc, e2_wc2);

        let (old_e1_windcnt, old_e2_windcnt) = match fillrule {
            FillRule::EvenOdd | FillRule::NonZero => (e1_wc.abs(), e2_wc.abs()),
            FillRule::Positive => (e1_wc, e2_wc),
            _ => (-e1_wc, -e2_wc),
        };

        let e1_wc_in_01 = old_e1_windcnt == 0 || old_e1_windcnt == 1;
        let e2_wc_in_01 = old_e2_windcnt == 0 || old_e2_windcnt == 1;

        if (!is_e1_hot && !e1_wc_in_01) || (!is_e2_hot && !e2_wc_in_01) {
            return;
        }

        // NOW PROCESS THE INTERSECTION
        let mut _result_op: Option<usize> = None;
        if is_e1_hot && is_e2_hot {
            if (old_e1_windcnt != 0 && old_e1_windcnt != 1)
                || (old_e2_windcnt != 0 && old_e2_windcnt != 1)
                || (!is_same_type && self.cliptype != ClipType::Xor)
            {
                _result_op = self.add_local_max_poly(e1_idx, e2_idx, pt);
                #[cfg(feature = "using_z")]
                if self.z_callback.is_some() {
                    if let Some(res_op) = _result_op {
                        self.set_z(e1_idx, e2_idx, res_op);
                    }
                }
            } else if self.is_front(e1_idx)
                || self.active_arena[e1_idx].outrec == self.active_arena[e2_idx].outrec
            {
                _result_op = self.add_local_max_poly(e1_idx, e2_idx, pt);
                let _op2 = self.add_local_min_poly(e1_idx, e2_idx, pt, false);
                #[cfg(feature = "using_z")]
                if self.z_callback.is_some() {
                    if let Some(res_op) = _result_op {
                        self.set_z(e1_idx, e2_idx, res_op);
                    }
                    self.set_z(e1_idx, e2_idx, _op2);
                }
            } else {
                _result_op = Some(self.add_out_pt(e1_idx, pt));
                let _op2 = self.add_out_pt(e2_idx, pt);
                #[cfg(feature = "using_z")]
                if self.z_callback.is_some() {
                    self.set_z(e1_idx, e2_idx, _result_op.unwrap());
                    self.set_z(e1_idx, e2_idx, _op2);
                }
                self.swap_outrecs(e1_idx, e2_idx);
            }
        } else if is_e1_hot {
            _result_op = Some(self.add_out_pt(e1_idx, pt));
            #[cfg(feature = "using_z")]
            if self.z_callback.is_some() {
                self.set_z(e1_idx, e2_idx, _result_op.unwrap());
            }
            self.swap_outrecs(e1_idx, e2_idx);
        } else if is_e2_hot {
            _result_op = Some(self.add_out_pt(e2_idx, pt));
            #[cfg(feature = "using_z")]
            if self.z_callback.is_some() {
                self.set_z(e1_idx, e2_idx, _result_op.unwrap());
            }
            self.swap_outrecs(e1_idx, e2_idx);
        } else {
            // neither edge is hot
            let (e1wc2, e2wc2) = match fillrule {
                FillRule::EvenOdd | FillRule::NonZero => (e1_wc2.abs() as i64, e2_wc2.abs() as i64),
                FillRule::Positive => (e1_wc2 as i64, e2_wc2 as i64),
                _ => (-(e1_wc2 as i64), -(e2_wc2 as i64)),
            };

            if !is_same_type {
                _result_op = Some(self.add_local_min_poly(e1_idx, e2_idx, pt, false));
                #[cfg(feature = "using_z")]
                if self.z_callback.is_some() {
                    self.set_z(e1_idx, e2_idx, _result_op.unwrap());
                }
            } else if old_e1_windcnt == 1 && old_e2_windcnt == 1 {
                _result_op = None;
                match self.cliptype {
                    ClipType::Union => {
                        if e1wc2 <= 0 && e2wc2 <= 0 {
                            _result_op = Some(self.add_local_min_poly(e1_idx, e2_idx, pt, false));
                        }
                    }
                    ClipType::Difference => {
                        if (self.get_poly_type_idx(e1_idx) == PathType::Clip
                            && e1wc2 > 0
                            && e2wc2 > 0)
                            || (self.get_poly_type_idx(e1_idx) == PathType::Subject
                                && e1wc2 <= 0
                                && e2wc2 <= 0)
                        {
                            _result_op = Some(self.add_local_min_poly(e1_idx, e2_idx, pt, false));
                        }
                    }
                    ClipType::Xor => {
                        _result_op = Some(self.add_local_min_poly(e1_idx, e2_idx, pt, false));
                    }
                    _ => {
                        // Intersection
                        if e1wc2 > 0 && e2wc2 > 0 {
                            _result_op = Some(self.add_local_min_poly(e1_idx, e2_idx, pt, false));
                        }
                    }
                }
                #[cfg(feature = "using_z")]
                if let Some(result_op) = _result_op {
                    if self.z_callback.is_some() {
                        self.set_z(e1_idx, e2_idx, result_op);
                    }
                }
            }
        }
    }

    // ---- Insert local minima into AEL ----

    /// Insert local minima into AEL at a given y
    /// Direct port from clipper.engine.cpp InsertLocalMinimaIntoAEL (line 1198)
    fn insert_local_minima_into_ael(&mut self, bot_y: i64) {
        let mut finger = None;
        while let Some(loc_min_idx) = self.pop_local_minima(bot_y) {
            let vert_idx = self.minima_list[loc_min_idx].vertex;
            let vert_flags = self.vertex_arena[vert_idx].flags;
            let vert_pt = self.vertex_arena[vert_idx].pt;

            // Create left bound if not open start
            let left_bound_opt = if (vert_flags & VertexFlags::OPEN_START) != VertexFlags::EMPTY {
                None
            } else {
                let lb_idx = self.new_active();
                let mut lb = Active::new();
                lb.bot = vert_pt;
                lb.curr_x = vert_pt.x;
                lb.wind_dx = -1;
                lb.vertex_top = self.vertex_arena[vert_idx].prev; // descending
                lb.top = self.vertex_arena[lb.vertex_top].pt;
                lb.local_min = loc_min_idx;
                set_dx(&mut lb);
                self.active_arena[lb_idx] = lb;
                Some(lb_idx)
            };

            // Create right bound if not open end
            let right_bound_opt = if (vert_flags & VertexFlags::OPEN_END) != VertexFlags::EMPTY {
                None
            } else {
                let rb_idx = self.new_active();
                let mut rb = Active::new();
                rb.bot = vert_pt;
                rb.curr_x = vert_pt.x;
                rb.wind_dx = 1;
                rb.vertex_top = self.vertex_arena[vert_idx].next; // ascending
                rb.top = self.vertex_arena[rb.vertex_top].pt;
                rb.local_min = loc_min_idx;
                set_dx(&mut rb);
                self.active_arena[rb_idx] = rb;
                Some(rb_idx)
            };

            // Determine which is actually left and which is right
            let (mut left_bound, mut right_bound) = (left_bound_opt, right_bound_opt);

            if let (Some(lb), Some(rb)) = (left_bound, right_bound) {
                if self.is_horizontal_idx(lb) {
                    if is_heading_right_horz(&self.active_arena[lb]) {
                        std::mem::swap(&mut left_bound, &mut right_bound);
                    }
                } else if self.is_horizontal_idx(rb) {
                    if is_heading_left_horz(&self.active_arena[rb]) {
                        std::mem::swap(&mut left_bound, &mut right_bound);
                    }
                } else if self.active_arena[lb].dx < self.active_arena[rb].dx {
                    std::mem::swap(&mut left_bound, &mut right_bound);
                }
            } else if left_bound.is_none() {
                left_bound = right_bound;
                right_bound = None;
            }

            let lb_idx = left_bound.unwrap();
            self.active_arena[lb_idx].is_left_bound = true;
            self.insert_left_edge(lb_idx, finger);
            finger = Some(lb_idx);

            let contributing = if self.is_open_idx(lb_idx) {
                self.set_wind_count_for_open_path_edge(lb_idx);
                self.is_contributing_open(lb_idx)
            } else {
                self.set_wind_count_for_closed_path_edge(lb_idx);
                self.is_contributing_closed(lb_idx)
            };

            if let Some(rb_idx) = right_bound {
                self.active_arena[rb_idx].is_left_bound = false;
                self.active_arena[rb_idx].wind_cnt = self.active_arena[lb_idx].wind_cnt;
                self.active_arena[rb_idx].wind_cnt2 = self.active_arena[lb_idx].wind_cnt2;
                self.insert_right_edge(lb_idx, rb_idx);

                if contributing {
                    let bot = self.active_arena[lb_idx].bot;
                    self.add_local_min_poly(lb_idx, rb_idx, bot, true);
                    if !self.is_horizontal_idx(lb_idx) {
                        let bot = self.active_arena[lb_idx].bot;
                        self.check_join_left(lb_idx, bot, false);
                    }
                }

                // Process any right-bound edge intersections
                while let Some(next) = self.ael_next.get(rb_idx) {
                    if !is_valid_ael_order(
                        &self.active_arena[next],
                        &self.active_arena[rb_idx],
                        &self.vertex_arena,
                        &self.minima_list,
                    ) {
                        break;
                    }
                    let bot = self.active_arena[rb_idx].bot;
                    self.intersect_edges(rb_idx, next, bot);
                    self.swap_positions_in_ael(rb_idx, next);
                }

                if self.is_horizontal_idx(rb_idx) {
                    self.push_horz(rb_idx);
                } else {
                    let bot = self.active_arena[rb_idx].bot;
                    self.check_join_right(rb_idx, bot, false);
                    let top_y = self.active_arena[rb_idx].top.y;
                    self.insert_scanline(top_y);
                }
            } else if contributing {
                let bot = self.active_arena[lb_idx].bot;
                self.start_open_path(lb_idx, bot);
            }

            if self.is_horizontal_idx(lb_idx) {
                self.push_horz(lb_idx);
            } else {
                let top_y = self.active_arena[lb_idx].top.y;
                self.insert_scanline(top_y);
            }
        }
    }

    // ---- Horizontal edge processing ----

    /// Reset horizontal direction for a horizontal edge
    /// Direct port from clipper.engine.cpp ResetHorzDirection (line 2511)
    fn reset_horz_direction(&self, horz_idx: usize, max_vertex: Option<usize>) -> (i64, i64, bool) {
        let horz = &self.active_arena[horz_idx];
        if horz.bot.x == horz.top.x {
            let horz_left = horz.curr_x;
            let horz_right = horz.curr_x;
            let mut e = self.ael_next.get(horz_idx);
            while let Some(e_idx) = e {
                if Some(self.active_arena[e_idx].vertex_top) == max_vertex {
                    return (horz_left, horz_right, true);
                }
                e = self.ael_next.get(e_idx);
            }
            (horz_left, horz_right, false)
        } else if horz.curr_x < horz.top.x {
            (horz.curr_x, horz.top.x, true)
        } else {
            (horz.top.x, horz.curr_x, false)
        }
    }

    /// Process a horizontal edge
    /// Direct port from clipper.engine.cpp DoHorizontal (line 2537)
    fn do_horizontal(&mut self, horz_idx: usize) {
        let horz_is_open = self.is_open_idx(horz_idx);
        let y = self.active_arena[horz_idx].bot.y;

        let vertex_max = if horz_is_open {
            get_curr_y_maxima_vertex_open(&self.active_arena[horz_idx], &self.vertex_arena)
        } else {
            get_curr_y_maxima_vertex(&self.active_arena[horz_idx], &self.vertex_arena)
        };

        let (mut horz_left, mut horz_right, mut is_left_to_right) =
            self.reset_horz_direction(horz_idx, vertex_max);

        if is_hot_edge(&self.active_arena[horz_idx]) {
            let curr_x = self.active_arena[horz_idx].curr_x;
            let op = self.add_out_pt(
                horz_idx,
                Point64 {
                    x: curr_x,
                    y,
                    #[cfg(feature = "using_z")]
                    z: self.active_arena[horz_idx].bot.z,
                },
            );
            let or = self.outpt_arena[op].outrec();
            if !self.outrec_list[or].is_open {
                self.add_trial_horz_join(op);
            }
        }

        loop {
            let e_start = if is_left_to_right {
                self.ael_next.get(horz_idx)
            } else {
                self.active_arena[horz_idx].prev_in_ael()
            };

            let mut e_opt = e_start;
            while let Some(e_idx) = e_opt {
                // Check if we've reached the maxima vertex pair
                if Some(self.active_arena[e_idx].vertex_top) == vertex_max {
                    if is_hot_edge(&self.active_arena[horz_idx])
                        && is_joined(&self.active_arena[e_idx])
                    {
                        let top = self.active_arena[e_idx].top;
                        self.split(e_idx, top);
                    }

                    if is_hot_edge(&self.active_arena[horz_idx]) {
                        while Some(self.active_arena[horz_idx].vertex_top) != vertex_max {
                            let top = self.active_arena[horz_idx].top;
                            self.add_out_pt(horz_idx, top);
                            self.update_edge_into_ael(horz_idx);
                        }
                        if is_left_to_right {
                            let top = self.active_arena[horz_idx].top;
                            self.add_local_max_poly(horz_idx, e_idx, top);
                        } else {
                            let top = self.active_arena[horz_idx].top;
                            self.add_local_max_poly(e_idx, horz_idx, top);
                        }
                    }
                    self.delete_from_ael(e_idx);
                    self.delete_from_ael(horz_idx);
                    return;
                }

                // Check break conditions for non-maxima
                if vertex_max != Some(self.active_arena[horz_idx].vertex_top)
                    || self.is_open_end_idx(horz_idx)
                {
                    if (is_left_to_right && self.active_arena[e_idx].curr_x > horz_right)
                        || (!is_left_to_right && self.active_arena[e_idx].curr_x < horz_left)
                    {
                        break;
                    }

                    if self.active_arena[e_idx].curr_x == self.active_arena[horz_idx].top.x
                        && !self.is_horizontal_idx(e_idx)
                    {
                        let nv_idx = self.next_vertex_idx(horz_idx);
                        let nv_pt = self.vertex_arena[nv_idx].pt;

                        if is_left_to_right {
                            if self.is_open_idx(e_idx)
                                && !self.is_same_poly_type_idx(e_idx, horz_idx)
                                && !is_hot_edge(&self.active_arena[e_idx])
                            {
                                if top_x(&self.active_arena[e_idx], nv_pt.y) > nv_pt.x {
                                    break;
                                }
                            } else if top_x(&self.active_arena[e_idx], nv_pt.y) >= nv_pt.x {
                                break;
                            }
                        } else if self.is_open_idx(e_idx)
                            && !self.is_same_poly_type_idx(e_idx, horz_idx)
                            && !is_hot_edge(&self.active_arena[e_idx])
                        {
                            if top_x(&self.active_arena[e_idx], nv_pt.y) < nv_pt.x {
                                break;
                            }
                        } else if top_x(&self.active_arena[e_idx], nv_pt.y) <= nv_pt.x {
                            break;
                        }
                    }
                }

                let pt = Point64::new(
                    self.active_arena[e_idx].curr_x,
                    self.active_arena[horz_idx].bot.y,
                );
                #[cfg(feature = "using_z")]
                {
                    self.collect_crossing_ops = self.z_callback.is_some();
                }
                if is_left_to_right {
                    self.intersect_edges(horz_idx, e_idx, pt);
                    self.swap_positions_in_ael(horz_idx, e_idx);
                    let pt2 = pt;
                    self.check_join_left(e_idx, pt2, false);
                    #[cfg(feature = "using_z")]
                    self.set_crossing_z(horz_idx, e_idx);
                    self.active_arena[horz_idx].curr_x = self.active_arena[e_idx].curr_x;
                    e_opt = self.ael_next.get(horz_idx);
                } else {
                    self.intersect_edges(e_idx, horz_idx, pt);
                    self.swap_positions_in_ael(e_idx, horz_idx);
                    let pt2 = pt;
                    self.check_join_right(e_idx, pt2, false);
                    #[cfg(feature = "using_z")]
                    self.set_crossing_z(e_idx, horz_idx);
                    self.active_arena[horz_idx].curr_x = self.active_arena[e_idx].curr_x;
                    e_opt = self.active_arena[horz_idx].prev_in_ael();
                }

                if self.active_arena[horz_idx].outrec.is_some() {
                    if let Some(last_op) = get_last_op(
                        horz_idx,
                        &self.active_arena,
                        &self.outrec_list,
                        &self.outpt_arena,
                    ) {
                        self.add_trial_horz_join(last_op);
                    }
                }
            }

            // Check if finished with consecutive horizontals
            if horz_is_open && self.is_open_end_idx(horz_idx) {
                if is_hot_edge(&self.active_arena[horz_idx]) {
                    let top = self.active_arena[horz_idx].top;
                    self.add_out_pt(horz_idx, top);
                    if self.is_front(horz_idx) {
                        let or = self.active_arena[horz_idx].outrec.unwrap();
                        self.outrec_list[or].set_front_edge(None);
                    } else {
                        let or = self.active_arena[horz_idx].outrec.unwrap();
                        self.outrec_list[or].set_back_edge(None);
                    }
                    self.active_arena[horz_idx].outrec = None;
                }
                self.delete_from_ael(horz_idx);
                return;
            }

            let nv_idx = self.next_vertex_idx(horz_idx);
            if self.vertex_arena[nv_idx].pt.y != self.active_arena[horz_idx].top.y {
                break;
            }

            // Still more horizontals in bound
            if is_hot_edge(&self.active_arena[horz_idx]) {
                let top = self.active_arena[horz_idx].top;
                self.add_out_pt(horz_idx, top);
            }
            self.update_edge_into_ael(horz_idx);

            let result = self.reset_horz_direction(horz_idx, vertex_max);
            horz_left = result.0;
            horz_right = result.1;
            is_left_to_right = result.2;
        }

        if is_hot_edge(&self.active_arena[horz_idx]) {
            let top = self.active_arena[horz_idx].top;
            let op = self.add_out_pt(horz_idx, top);
            self.add_trial_horz_join(op);
        }

        self.update_edge_into_ael(horz_idx);
    }

    // ---- Intersection list processing ----

    /// Add a new intersect node
    /// Direct port from clipper.engine.cpp AddNewIntersectNode (line 2356)
    fn add_new_intersect_node(&mut self, e1_idx: usize, e2_idx: usize, top_y: i64) {
        let e1 = &self.active_arena[e1_idx];
        let e2 = &self.active_arena[e2_idx];
        let mut ip = Point64::new(e1.curr_x, top_y);
        get_line_intersect_pt(e1.bot, e1.top, e2.bot, e2.top, &mut ip);

        if ip.y > self.bot_y || ip.y < top_y {
            let abs_dx1 = e1.dx.abs();
            let abs_dx2 = e2.dx.abs();
            if abs_dx1 > 100.0 || abs_dx2 > 100.0 {
                // move onto the flatter edge, using only its part inside the
                // scanbeam since near parallel edges can meet far beyond it
                let e = if abs_dx1 > abs_dx2 { e1 } else { e2 };
                ip = get_closest_point_on_segment(
                    ip,
                    Point64::new(top_x(e, self.bot_y), self.bot_y),
                    Point64::new(top_x(e, top_y), top_y),
                );
                // the projection is rounded in double, which can overshoot with
                // huge coordinates
                ip.y = ip.y.clamp(top_y, self.bot_y);
            } else {
                if ip.y < top_y {
                    ip.y = top_y;
                } else {
                    ip.y = self.bot_y;
                }
                if abs_dx1 < abs_dx2 {
                    ip.x = top_x(&self.active_arena[e1_idx], ip.y);
                } else {
                    ip.x = top_x(&self.active_arena[e2_idx], ip.y);
                }
            }
        }
        self.intersect_nodes
            .push(IntersectNode::with_edges(e1_idx, e2_idx, ip));
    }

    /// Do intersections
    /// Direct port from clipper.engine.cpp DoIntersections
    fn do_intersections(&mut self, top_y: i64) {
        self.curr_x_at_top = false;
        if self.build_intersect_list(top_y) {
            self.process_intersect_list();
            self.intersect_nodes.clear();
        }
    }

    /// Process the intersection list
    /// Direct port from clipper.engine.cpp ProcessIntersectList (line 2448)
    fn process_intersect_list(&mut self) {
        // Sort by y descending (bottom up), then x ascending
        self.intersect_nodes.sort_by(intersect_list_sort);

        let len = self.intersect_nodes.len();
        for i in 0..len {
            // Ensure edges are adjacent
            if !edges_adjacent_in_ael(&self.intersect_nodes[i], &self.active_arena, &self.ael_next)
            {
                let mut j = i + 1;
                while j < len
                    && !edges_adjacent_in_ael(
                        &self.intersect_nodes[j],
                        &self.active_arena,
                        &self.ael_next,
                    )
                {
                    j += 1;
                }
                if j < len {
                    self.intersect_nodes.swap(i, j);
                }
            }

            let e1 = self.intersect_nodes[i].edge1;
            let e2 = self.intersect_nodes[i].edge2;
            let pt = self.intersect_nodes[i].pt;

            #[cfg(feature = "using_z")]
            {
                self.collect_crossing_ops = self.z_callback.is_some();
            }
            self.intersect_edges(e1, e2, pt);
            self.swap_positions_in_ael(e1, e2);

            self.active_arena[e1].curr_x = pt.x;
            self.active_arena[e2].curr_x = pt.x;
            self.check_join_left(e2, pt, true);
            self.check_join_right(e1, pt, true);
            #[cfg(feature = "using_z")]
            self.set_crossing_z(e1, e2);
        }
    }

    // ---- Top of scanbeam ----

    /// An edge reaches an intermediate vertex of its bound
    /// Direct port from clipper.engine.cpp DoIntermediateVertex
    #[inline]
    fn do_intermediate_vertex(&mut self, e_idx: usize) {
        if is_hot_edge(&self.active_arena[e_idx]) {
            let top = self.active_arena[e_idx].top;
            self.add_out_pt(e_idx, top);
        }
        self.update_edge_into_ael(e_idx);
        if self.is_horizontal_idx(e_idx) {
            self.push_horz(e_idx); // horizontals are processed later
        }
    }

    /// Process the top of a scanbeam
    /// Direct port from clipper.engine.cpp DoTopOfScanbeam
    fn do_top_of_scanbeam(&mut self, y: i64) {
        if self.curr_x_at_top {
            // On a sorted beam every curr_x is already at y and only the edges
            // ending at y change. Nothing below reorders the edges still to be
            // visited, so visiting them in their AEL order matches the walk
            // further down.
            let mut e_opt = self.top_edges;
            while let Some(e_idx) = e_opt {
                let e = &self.active_arena[e_idx];
                e_opt = e.next_at_top();
                // a maxima partner deleted by an earlier do_maxima
                if e.prev_in_ael().is_none()
                    && self.ael_next.get(e_idx).is_none()
                    && self.actives != Some(e_idx)
                {
                    continue;
                }
                if self.is_maxima_idx(e_idx) {
                    self.do_maxima(e_idx);
                } else {
                    self.do_intermediate_vertex(e_idx);
                }
            }
            return;
        }

        let mut e_opt = self.actives;
        while let Some(e_idx) = e_opt {
            if self.active_arena[e_idx].top.y == y {
                self.active_arena[e_idx].curr_x = self.active_arena[e_idx].top.x;
                if self.is_maxima_idx(e_idx) {
                    e_opt = self.do_maxima(e_idx);
                    continue;
                }
                self.do_intermediate_vertex(e_idx);
            } else {
                // not the top of the edge
                // one borrow: indexing the arena afresh for each access made this walk
                // measurably slower on arm64
                let e = &mut self.active_arena[e_idx];
                e.curr_x = top_x(e, y);
                e_opt = self.ael_next.get(e_idx);
                continue;
            }
            e_opt = self.ael_next.get(e_idx);
        }
    }

    /// Process a maxima edge
    /// Direct port from clipper.engine.cpp DoMaxima (line 2740)
    fn do_maxima(&mut self, e_idx: usize) -> Option<usize> {
        let prev_e = self.active_arena[e_idx].prev_in_ael();
        let mut next_e = self.ael_next.get(e_idx);

        if self.is_open_end_idx(e_idx) {
            if is_hot_edge(&self.active_arena[e_idx]) {
                let top = self.active_arena[e_idx].top;
                self.add_out_pt(e_idx, top);
            }
            if !self.is_horizontal_idx(e_idx) {
                if is_hot_edge(&self.active_arena[e_idx]) {
                    if self.is_front(e_idx) {
                        let or = self.active_arena[e_idx].outrec.unwrap();
                        self.outrec_list[or].set_front_edge(None);
                    } else {
                        let or = self.active_arena[e_idx].outrec.unwrap();
                        self.outrec_list[or].set_back_edge(None);
                    }
                    self.active_arena[e_idx].outrec = None;
                }
                self.delete_from_ael(e_idx);
            }
            return next_e;
        }

        let max_pair = get_maxima_pair(e_idx, &self.active_arena, &self.ael_next);
        if max_pair.is_none() {
            return next_e;
        }
        let max_pair_idx = max_pair.unwrap();

        if is_joined(&self.active_arena[e_idx]) {
            let top = self.active_arena[e_idx].top;
            self.split(e_idx, top);
        }
        if is_joined(&self.active_arena[max_pair_idx]) {
            let top = self.active_arena[max_pair_idx].top;
            self.split(max_pair_idx, top);
        }

        // Process edges between maxima pair
        while next_e != Some(max_pair_idx) {
            if let Some(ne_idx) = next_e {
                let top = self.active_arena[e_idx].top;
                self.intersect_edges(e_idx, ne_idx, top);
                self.swap_positions_in_ael(e_idx, ne_idx);
                next_e = self.ael_next.get(e_idx);
            } else {
                break;
            }
        }

        if self.is_open_idx(e_idx) {
            if is_hot_edge(&self.active_arena[e_idx]) {
                let top = self.active_arena[e_idx].top;
                self.add_local_max_poly(e_idx, max_pair_idx, top);
            }
            self.delete_from_ael(max_pair_idx);
            self.delete_from_ael(e_idx);
            return if let Some(pe) = prev_e {
                self.ael_next.get(pe)
            } else {
                self.actives
            };
        }

        // non-open maxima
        if is_hot_edge(&self.active_arena[e_idx]) {
            let top = self.active_arena[e_idx].top;
            self.add_local_max_poly(e_idx, max_pair_idx, top);
        }

        self.delete_from_ael(e_idx);
        self.delete_from_ael(max_pair_idx);
        if let Some(pe) = prev_e {
            self.ael_next.get(pe)
        } else {
            self.actives
        }
    }

    // ---- Horizontal join processing ----

    /// Set horizontal segment heading forward
    /// Direct port from clipper.engine.cpp SetHorzSegHeadingForward (line 2775)
    fn set_horz_seg_heading_forward(&mut self, hs_idx: usize, op_p: usize, op_n: usize) -> bool {
        if self.outpt_arena[op_p].pt.x == self.outpt_arena[op_n].pt.x {
            return false;
        }
        if self.outpt_arena[op_p].pt.x < self.outpt_arena[op_n].pt.x {
            self.horz_seg_list[hs_idx].left_op = Some(op_p);
            self.horz_seg_list[hs_idx].right_op = Some(op_n);
            self.horz_seg_list[hs_idx].left_to_right = true;
        } else {
            self.horz_seg_list[hs_idx].left_op = Some(op_n);
            self.horz_seg_list[hs_idx].right_op = Some(op_p);
            self.horz_seg_list[hs_idx].left_to_right = false;
        }
        true
    }

    /// Convert horizontal segments to joins
    /// Direct port from clipper.engine.cpp ConvertHorzSegsToJoins (line 2218)
    fn convert_horz_segs_to_joins(&mut self) {
        // Update horizontal segments
        let mut valid_count = 0;
        for i in 0..self.horz_seg_list.len() {
            let op = match self.horz_seg_list[i].left_op {
                Some(op) => op,
                None => {
                    continue;
                }
            };
            let or_idx = self.outpt_arena[op].outrec();
            let real_or = get_real_outrec(&self.outrec_list, or_idx);
            if real_or.is_none() {
                continue;
            }
            let real_or_idx = real_or.unwrap();
            let has_edges = self.outrec_list[real_or_idx].front_edge().is_some();
            let curr_y = self.outpt_arena[op].pt.y;

            let mut op_p = op;
            let mut op_n = op;

            if has_edges {
                let op_a = self.outrec_list[real_or_idx].pts().unwrap();
                let op_z = self.outpt_arena[op_a].next_idx();
                while op_p != op_z
                    && self.outpt_arena[self.outpt_arena[op_p].prev_idx()].pt.y == curr_y
                {
                    op_p = self.outpt_arena[op_p].prev_idx();
                }
                while op_n != op_a
                    && self.outpt_arena[self.outpt_arena[op_n].next_idx()].pt.y == curr_y
                {
                    op_n = self.outpt_arena[op_n].next_idx();
                }
            } else {
                while self.outpt_arena[op_p].prev_idx() != op_n
                    && self.outpt_arena[self.outpt_arena[op_p].prev_idx()].pt.y == curr_y
                {
                    op_p = self.outpt_arena[op_p].prev_idx();
                }
                while self.outpt_arena[op_n].next_idx() != op_p
                    && self.outpt_arena[self.outpt_arena[op_n].next_idx()].pt.y == curr_y
                {
                    op_n = self.outpt_arena[op_n].next_idx();
                }
            }

            if !self.set_horz_seg_heading_forward(i, op_p, op_n) {
                self.horz_seg_list[i].right_op = None;
                continue;
            }

            // Check if left_op already has a horz
            let left_op = self.horz_seg_list[i].left_op.unwrap();
            if self.outpt_arena[left_op].horz().is_some() {
                self.horz_seg_list[i].right_op = None;
                continue;
            }

            self.outpt_arena[left_op].set_horz(Some(i));
            valid_count += 1;
        }

        if valid_count < 2 {
            return;
        }

        // Sort by left_op x coordinate
        self.horz_seg_list.sort_by(|a, b| {
            let a_valid = a.right_op.is_some();
            let b_valid = b.right_op.is_some();
            if a_valid != b_valid {
                return if a_valid {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                };
            }
            if !a_valid {
                return std::cmp::Ordering::Equal;
            }
            let a_x = self.outpt_arena[a.left_op.unwrap()].pt.x;
            let b_x = self.outpt_arena[b.left_op.unwrap()].pt.x;
            a_x.cmp(&b_x)
        });

        // Find pairs and create joins
        for i in 0..self.horz_seg_list.len() {
            if self.horz_seg_list[i].right_op.is_none() {
                break;
            }
            for j in (i + 1)..self.horz_seg_list.len() {
                if self.horz_seg_list[j].right_op.is_none() {
                    break;
                }

                let hs1_left_x = self.outpt_arena[self.horz_seg_list[i].left_op.unwrap()]
                    .pt
                    .x;
                let hs1_right_x = self.outpt_arena[self.horz_seg_list[i].right_op.unwrap()]
                    .pt
                    .x;
                let hs2_left_x = self.outpt_arena[self.horz_seg_list[j].left_op.unwrap()]
                    .pt
                    .x;
                let hs2_right_x = self.outpt_arena[self.horz_seg_list[j].right_op.unwrap()]
                    .pt
                    .x;

                if hs2_left_x >= hs1_right_x
                    || self.horz_seg_list[j].left_to_right == self.horz_seg_list[i].left_to_right
                    || hs2_right_x <= hs1_left_x
                {
                    continue;
                }

                let curr_y = self.outpt_arena[self.horz_seg_list[i].left_op.unwrap()]
                    .pt
                    .y;
                let hs1_ltr = self.horz_seg_list[i].left_to_right;

                if hs1_ltr {
                    // C++ modifies hs1->left_op persistently
                    let mut lo1 = self.horz_seg_list[i].left_op.unwrap();
                    while self.outpt_arena[self.outpt_arena[lo1].next_idx()].pt.y == curr_y
                        && self.outpt_arena[self.outpt_arena[lo1].next_idx()].pt.x <= hs2_left_x
                    {
                        lo1 = self.outpt_arena[lo1].next_idx();
                    }
                    self.horz_seg_list[i].left_op = Some(lo1);
                    let mut lo2 = self.horz_seg_list[j].left_op.unwrap();
                    while self.outpt_arena[self.outpt_arena[lo2].prev_idx()].pt.y == curr_y
                        && self.outpt_arena[self.outpt_arena[lo2].prev_idx()].pt.x
                            <= self.outpt_arena[lo1].pt.x
                    {
                        lo2 = self.outpt_arena[lo2].prev_idx();
                    }
                    self.horz_seg_list[j].left_op = Some(lo2);
                    let dup1 = self.duplicate_op(lo1, true);
                    let dup2 = self.duplicate_op(lo2, false);
                    self.horz_join_list.push(HorzJoin::with_ops(dup1, dup2));
                } else {
                    // C++ modifies hs1->left_op persistently
                    let mut lo1 = self.horz_seg_list[i].left_op.unwrap();
                    while self.outpt_arena[self.outpt_arena[lo1].prev_idx()].pt.y == curr_y
                        && self.outpt_arena[self.outpt_arena[lo1].prev_idx()].pt.x <= hs2_left_x
                    {
                        lo1 = self.outpt_arena[lo1].prev_idx();
                    }
                    self.horz_seg_list[i].left_op = Some(lo1);
                    let mut lo2 = self.horz_seg_list[j].left_op.unwrap();
                    while self.outpt_arena[self.outpt_arena[lo2].next_idx()].pt.y == curr_y
                        && self.outpt_arena[self.outpt_arena[lo2].next_idx()].pt.x
                            <= self.outpt_arena[lo1].pt.x
                    {
                        lo2 = self.outpt_arena[lo2].next_idx();
                    }
                    self.horz_seg_list[j].left_op = Some(lo2);
                    let dup1 = self.duplicate_op(lo2, true);
                    let dup2 = self.duplicate_op(lo1, false);
                    self.horz_join_list.push(HorzJoin::with_ops(dup1, dup2));
                }
            }
        }
    }

    /// Process horizontal joins
    /// Direct port from clipper.engine.cpp ProcessHorzJoins (line 2279)
    fn process_horz_joins(&mut self) {
        for idx in 0..self.horz_join_list.len() {
            let op1 = match self.horz_join_list[idx].op1 {
                Some(op) => op,
                None => continue,
            };
            let op2 = match self.horz_join_list[idx].op2 {
                Some(op) => op,
                None => continue,
            };

            let or1 = get_real_outrec(&self.outrec_list, self.outpt_arena[op1].outrec());
            let or2 = get_real_outrec(&self.outrec_list, self.outpt_arena[op2].outrec());
            if or1.is_none() || or2.is_none() {
                continue;
            }
            let or1 = or1.unwrap();
            let or2_orig = or2.unwrap();

            let op1b = self.outpt_arena[op1].next_idx();
            let op2b = self.outpt_arena[op2].prev_idx();
            self.outpt_arena[op1].set_next(op2);
            self.outpt_arena[op2].set_prev(op1);
            self.outpt_arena[op1b].set_prev(op2b);
            self.outpt_arena[op2b].set_next(op1b);

            if or1 == or2_orig {
                // 'join' is really a split
                self.outrec_list[or1].is_sweep_ring = false;
                let or2_new = self.new_out_rec();
                self.outrec_list[or2_new].set_pts(Some(op1b));
                fix_outrec_pts(or2_new, &self.outrec_list, &mut self.outpt_arena);

                if self.outrec_list[or1]
                    .pts()
                    .map(|p| self.outpt_arena[p].outrec())
                    == Some(or2_new)
                {
                    self.outrec_list[or1].set_pts(Some(op1));
                    self.outpt_arena[op1].set_outrec(or1);
                }

                if self.using_polytree {
                    if path2_contains_path1_outpt(
                        self.outrec_list[or1].pts().unwrap(),
                        self.outrec_list[or2_new].pts().unwrap(),
                        &self.outpt_arena,
                    ) {
                        let or1_pts = self.outrec_list[or1].pts();
                        let or2_pts = self.outrec_list[or2_new].pts();
                        self.outrec_list[or1].set_pts(or2_pts);
                        self.outrec_list[or2_new].set_pts(or1_pts);
                        fix_outrec_pts(or1, &self.outrec_list, &mut self.outpt_arena);
                        fix_outrec_pts(or2_new, &self.outrec_list, &mut self.outpt_arena);
                        self.outrec_list[or2_new].set_owner(Some(or1));
                    } else if path2_contains_path1_outpt(
                        self.outrec_list[or2_new].pts().unwrap(),
                        self.outrec_list[or1].pts().unwrap(),
                        &self.outpt_arena,
                    ) {
                        self.outrec_list[or2_new].set_owner(Some(or1));
                    } else {
                        let new_owner = self.outrec_list[or1].owner();
                        self.outrec_list[or2_new].set_owner(new_owner);
                    }

                    if self.outrec_list[or1].splits.is_none() {
                        self.outrec_list[or1].splits = Some(Vec::new());
                    }
                    self.outrec_list[or1].splits.as_mut().unwrap().push(or2_new);
                } else {
                    self.outrec_list[or2_new].set_owner(Some(or1));
                }
            } else {
                // joining, not splitting
                if !self.outrec_list[or2_orig].is_sweep_ring
                    || self.outrec_list[or1].is_sweep_outer
                        != self.outrec_list[or2_orig].is_sweep_outer
                {
                    self.outrec_list[or1].is_sweep_ring = false;
                }
                // the sweep's side tests against or2 say nothing about or1, so a chain through or2
                // must stop
                self.outrec_list[or2_orig].is_sweep_ring = false;
                self.outrec_list[or2_orig].set_pts(None);
                if self.using_polytree {
                    set_owner(&mut self.outrec_list, or2_orig, or1);
                    if self.outrec_list[or2_orig].splits.is_some() {
                        move_splits(&mut self.outrec_list, or2_orig, or1);
                    }
                } else {
                    self.outrec_list[or2_orig].set_owner(Some(or1));
                }
            }
        }
    }

    // ---- Clean collinear and self-intersection fixing ----

    /// Clean collinear points from an OutRec
    /// Direct port from clipper.engine.cpp CleanCollinear (line 1525)
    pub fn clean_collinear(&mut self, outrec_idx: usize) {
        let real_or = get_real_outrec(&self.outrec_list, outrec_idx);
        let or_idx = match real_or {
            Some(idx) => idx,
            None => return,
        };
        if self.outrec_list[or_idx].is_open {
            return;
        }
        // rings split off while cleaning are triangles, which cleaning leaves as they are, so by
        // a twist's turn every ring but the pending twists has its final winding
        let judged = self.outrec_list[or_idx].is_pending;

        if self.outrec_list[or_idx]
            .pts()
            .map_or(true, |op| is_degenerate_ring(op, &self.outpt_arena))
            || (judged && !self.is_twist_a_region(or_idx, None))
        {
            self.dispose_out_pts(or_idx);
            return;
        }

        self.outrec_list[or_idx].is_pending = false;

        let mut start_op = self.outrec_list[or_idx].pts().unwrap();
        let mut op2 = start_op;
        loop {
            let prev = self.outpt_arena[op2].prev_idx();
            let next = self.outpt_arena[op2].next_idx();
            let prev_pt = self.outpt_arena[prev].pt;
            let op2_pt = self.outpt_arena[op2].pt;
            let next_pt = self.outpt_arena[next].pt;

            if is_collinear(prev_pt, op2_pt, next_pt)
                && (op2_pt == prev_pt
                    || op2_pt == next_pt
                    || !self.preserve_collinear
                    || dot_product_three_points(prev_pt, op2_pt, next_pt) < 0.0)
            {
                if Some(op2) == self.outrec_list[or_idx].pts() {
                    self.outrec_list[or_idx].set_pts(Some(prev));
                }
                op2 = self.dispose_out_pt(op2);
                if is_degenerate_ring(op2, &self.outpt_arena) {
                    self.dispose_out_pts(or_idx);
                    return;
                }
                start_op = op2;
                continue;
            }
            op2 = next;
            if op2 == start_op {
                break;
            }
        }
        self.fix_self_intersects(or_idx);

        // a very small triangle, whether cleaning or splitting left it, stays only where the
        // input shows it's a region. It waits at the end of the list for a twist around it to be
        // judged, and then lies inside it if it stays.
        if judged {
            return;
        }
        let Some(pts) = self.outrec_list[or_idx]
            .pts()
            .filter(|&op| is_very_small_triangle(op, &self.outpt_arena))
        else {
            return;
        };

        let mut twist = None;

        if self.is_twist_a_region(or_idx, Some(&mut twist)) {
            return;
        }

        if twist.is_none() {
            self.dispose_out_pts(or_idx);
            return;
        }

        let later = self.new_out_rec();
        self.outrec_list[later].set_owner(twist);
        self.outrec_list[later].is_pending = true;
        self.outrec_list[later].set_pts(Some(pts));
        self.dispose_out_pts(or_idx);
        let mut op = pts;

        loop {
            self.outpt_arena[op].set_outrec(later);
            op = self.outpt_arena[op].next_idx();
            if op == pts {
                break;
            }
        }
    }

    /// Fix self-intersections in an OutRec
    /// Direct port from clipper.engine.cpp FixSelfIntersects (line 1646)
    fn fix_self_intersects(&mut self, outrec_idx: usize) {
        let start_op = match self.outrec_list[outrec_idx].pts() {
            Some(op) => op,
            None => return,
        };

        let prev = self.outpt_arena[start_op].prev_idx();
        let next = self.outpt_arena[start_op].next_idx();
        if prev == self.outpt_arena[next].next_idx() {
            return; // triangles can't self-intersect
        }

        let mut op2 = start_op;
        loop {
            let prev = self.outpt_arena[op2].prev_idx();
            let next = self.outpt_arena[op2].next_idx();
            let next_next = self.outpt_arena[next].next_idx();

            if segments_intersect(
                self.outpt_arena[prev].pt,
                self.outpt_arena[op2].pt,
                self.outpt_arena[next].pt,
                self.outpt_arena[next_next].pt,
                false,
            ) {
                if Some(op2) == self.outrec_list[outrec_idx].pts()
                    || Some(next) == self.outrec_list[outrec_idx].pts()
                {
                    let pts = self.outrec_list[outrec_idx].pts().unwrap();
                    self.outrec_list[outrec_idx].set_pts(Some(self.outpt_arena[pts].prev_idx()));
                }
                self.do_split_op(outrec_idx, op2);
                if self.outrec_list[outrec_idx].pts().is_none() {
                    break;
                }
                op2 = self.outrec_list[outrec_idx].pts().unwrap();
                let prev = self.outpt_arena[op2].prev_idx();
                let next = self.outpt_arena[op2].next_idx();
                if prev == self.outpt_arena[next].next_idx() {
                    break; // again, because triangles can't self-intersect
                }
                continue;
            } else {
                op2 = self.outpt_arena[op2].next_idx();
            }
            if Some(op2) == self.outrec_list[outrec_idx].pts() {
                break;
            }
        }
    }

    /// Do split operation on self-intersecting polygon
    /// Direct port from clipper.engine.cpp DoSplitOp (line 1562)
    fn do_split_op(&mut self, outrec_idx: usize, split_op: usize) {
        let prev_op = self.outpt_arena[split_op].prev_idx();
        let next_op = self.outpt_arena[split_op].next_idx();
        let next_next_op = self.outpt_arena[next_op].next_idx();
        self.outrec_list[outrec_idx].set_pts(Some(prev_op));

        let mut ip = self.outpt_arena[prev_op].pt;
        get_line_intersect_pt(
            self.outpt_arena[prev_op].pt,
            self.outpt_arena[split_op].pt,
            self.outpt_arena[next_op].pt,
            self.outpt_arena[next_next_op].pt,
            &mut ip,
        );

        #[cfg(feature = "using_z")]
        if let Some(z_cb) = &mut self.z_callback {
            let oa = &self.outpt_arena;
            z_cb(
                &oa[prev_op].pt,
                &oa[split_op].pt,
                &oa[oa[split_op].next_idx()].pt,
                &oa[next_next_op].pt,
                &mut ip,
            );
        }

        let area1 = area_outpt(
            self.outrec_list[outrec_idx].pts().unwrap(),
            &self.outpt_arena,
        );
        let abs_area1 = area1.abs();
        if abs_area1 < 2.0 {
            self.dispose_out_pts(outrec_idx);
            return;
        }

        let area2 = area_triangle(
            ip,
            self.outpt_arena[split_op].pt,
            self.outpt_arena[next_op].pt,
        );
        let abs_area2 = area2.abs();
        self.outrec_list[outrec_idx].is_sweep_ring = false;

        // De-link split_op and next_op, inserting intersection point
        if ip == self.outpt_arena[prev_op].pt || ip == self.outpt_arena[next_next_op].pt {
            self.outpt_arena[next_next_op].set_prev(prev_op);
            self.outpt_arena[prev_op].set_next(next_next_op);
        } else {
            let new_op2 = self.new_out_pt(ip, self.outpt_arena[prev_op].outrec());
            self.outpt_arena[new_op2].set_prev(prev_op);
            self.outpt_arena[new_op2].set_next(next_next_op);
            self.outpt_arena[next_next_op].set_prev(new_op2);
            self.outpt_arena[prev_op].set_next(new_op2);
        }

        // A smaller loop of the opposite sign is a twist. It becomes a candidate hole (or island)
        // of the ring, which clean_collinear discards unless the input shows it is a real region.
        let is_twist = abs_area2 <= abs_area1 && (area2 > 0.0) != (area1 > 0.0);

        if abs_area2 >= 1.0 {
            let new_or = self.new_out_rec();
            let new_owner = if is_twist {
                Some(outrec_idx)
            } else {
                self.outrec_list[outrec_idx].owner()
            };
            self.outrec_list[new_or].set_owner(new_owner);
            self.outrec_list[new_or].is_twist = is_twist;
            self.outrec_list[new_or].is_pending = is_twist;

            self.outpt_arena[split_op].set_outrec(new_or);
            self.outpt_arena[next_op].set_outrec(new_or);

            let new_op = self.new_out_pt(ip, new_or);
            self.outpt_arena[new_op].set_prev(next_op);
            self.outpt_arena[new_op].set_next(split_op);
            self.outrec_list[new_or].set_pts(Some(new_op));
            self.outpt_arena[split_op].set_prev(new_op);
            self.outpt_arena[next_op].set_next(new_op);

            if self.using_polytree && !is_twist {
                if path2_contains_path1_outpt(prev_op, new_op, &self.outpt_arena) {
                    self.outrec_list[new_or].splits = Some(vec![outrec_idx]);
                } else {
                    if self.outrec_list[outrec_idx].splits.is_none() {
                        self.outrec_list[outrec_idx].splits = Some(Vec::new());
                    }
                    self.outrec_list[outrec_idx]
                        .splits
                        .as_mut()
                        .unwrap()
                        .push(new_or);
                }
            }
        }
        // Otherwise the split triangle is too small, just discard split_op and next_op
    }

    // ---- ExecuteInternal ----

    /// Main execution loop of the sweep-line algorithm
    /// Direct port from clipper.engine.cpp ExecuteInternal (line 2129)
    ///
    /// Unlike `execute` on `Clipper64` and `ClipperD`, this installs no cleanup
    /// guard and cleans nothing up. After consuming a raw result, call
    /// [`clean_up`](Self::clean_up) before **any** further execution on this base,
    /// [`Clipper64::execute`](crate::engine_public::Clipper64::execute) and
    /// [`execute_tree`](crate::engine_public::Clipper64::execute_tree) included, or
    /// the earlier output records are built into that result as well. Call it also
    /// after catching a panic that unwound out of this method, before reusing the
    /// base.
    ///
    /// # Panics
    /// If an arena outgrows the [arena limit](crate#arena-limit) of 4,294,967,295
    /// slots. For output points and output records that counts everything made
    /// since the last cleanup; active edge slots are recycled and pending
    /// horizontal segments are cleared at every scanline
    pub fn execute_internal(
        &mut self,
        ct: ClipType,
        fillrule: FillRule,
        use_polytrees: bool,
    ) -> bool {
        self.cliptype = ct;
        self.fillrule = fillrule;
        self.using_polytree = use_polytrees;
        self.reset();

        if ct == ClipType::NoClip {
            return true;
        }

        let y = match self.pop_scanline() {
            Some(y) => y,
            None => return true,
        };

        let mut y = y;
        while self.succeeded {
            self.insert_local_minima_into_ael(y);

            while let Some(e) = self.pop_horz() {
                self.do_horizontal(e);
            }

            if !self.horz_seg_list.is_empty() {
                self.convert_horz_segs_to_joins();
                self.horz_seg_list.clear();
            }

            self.bot_y = y;

            match self.pop_scanline() {
                Some(new_y) => y = new_y,
                None => break,
            }

            self.do_intersections(y);
            self.do_top_of_scanbeam(y);

            while let Some(e) = self.pop_horz() {
                self.do_horizontal(e);
            }
        }

        if self.succeeded {
            self.process_horz_joins();
        }

        self.succeeded
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;

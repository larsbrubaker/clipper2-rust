/*******************************************************************************
 * Author    :  Angus Johnson (original C++), Rust port                        *
 * Date      :  2025                                                           *
 * Website   :  https://www.angusj.com                                         *
 * Copyright :  Angus Johnson 2010-2025                                        *
 * Purpose   :  Path Offset (Inflate/Shrink)                                   *
 * License   :  https://www.boost.org/LICENSE_1_0.txt                          *
 *******************************************************************************/

//! Path offset (inflate/shrink) module.
//!
//! Direct port from clipper.offset.h / clipper.offset.cpp.
//! Provides `ClipperOffset` for inflating/shrinking paths by a specified delta.

use crate::core::{
    constants, cross_product_sign, cross_product_two_vectors, distance_sqr,
    dot_product_two_vectors, ellipse_point64, ellipse_point_d, errors, get_line_intersect_pt_d,
    reflect_point, translate_point, Path64, PathD, Paths64, Point64, PointD, Rect64,
};
use crate::engine::ClipType;
#[cfg(feature = "using_z")]
use crate::engine::ZCallback64;
use crate::engine_public::{Clipper64, PolyTree64};
use crate::offset_orientation::{set_group_orientations, Group};
use crate::FillRule;
#[cfg(feature = "using_z")]
use std::{cell::RefCell, rc::Rc};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const FLOATING_POINT_TOLERANCE: f64 = 1e-12;

/// Default arc approximation constant (1/500).
/// When arc_tolerance is 0, the calculated default arc tolerance
/// (offset_radius * arc_const) generally produces good (smooth) arc
/// approximations without producing excessively small segment lengths.
/// See also: <https://github.com/PolyClipping/Clipper2/wiki/Trigonometry>
const ARC_CONST: f64 = 0.002;

/// The largest double below MAX_COORD_D (2^61 - 256), and so the largest delta magnitude,
/// which a clamped delta takes.
/// Direct port from clipper.offset.cpp max_delta
const MAX_DELTA: f64 = ((1u64 << 61) - 256) as f64;

/// Clamping caps a full circle's arc steps here, which still builds an arc of any delta and
/// fits an int.
/// Direct port from clipper.offset.cpp clamped_steps_per_360
const CLAMPED_STEPS_PER_360: f64 = (1u32 << 20) as f64;

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

/// Join type for path offsetting.
/// Direct port from clipper.offset.h line 19.
///
/// - `Square`: Joins are 'squared' at exactly the offset distance (more complex code)
/// - `Bevel`: Similar to Square, but offset distance varies with angle (simple & faster)
/// - `Round`: Joins are rounded (arc approximation)
/// - `Miter`: Joins extend to a point, limited by miter_limit
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JoinType {
    Square,
    Bevel,
    Round,
    Miter,
}

/// End type for open path offsetting.
/// Direct port from clipper.offset.h line 23.
///
/// - `Polygon`: Offsets only one side of a closed path
/// - `Joined`: Offsets both sides of a path, with joined ends
/// - `Butt`: Offsets both sides of a path, with square blunt ends
/// - `Square`: Offsets both sides of a path, with square extended ends
/// - `Round`: Offsets both sides of a path, with round extended ends
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndType {
    Polygon,
    Joined,
    Butt,
    Square,
    Round,
}

/// Delta callback type for variable offset.
/// Called for each vertex to determine the offset delta at that point.
/// Parameters: (path, path_normals, curr_idx, prev_idx) -> delta
/// It may keep state, which lasts as long as the offsetter holds the callback.
pub type DeltaCallback64 = Box<dyn FnMut(&Path64, &PathD, usize, usize) -> f64>;

// ---------------------------------------------------------------------------
// Helper functions (module-level, matching C++ file-scope functions)
// ---------------------------------------------------------------------------

/// Hypotenuse calculation.
/// Direct port from clipper.offset.cpp Hypot.
#[inline]
fn hypot_xy(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

/// Get unit normal vector between two points.
/// Direct port from clipper.offset.cpp GetUnitNormal.
#[inline]
fn get_unit_normal(pt1: &Point64, pt2: &Point64) -> PointD {
    if pt1 == pt2 {
        return PointD::new(0.0, 0.0);
    }
    let dx = (pt2.x - pt1.x) as f64;
    let dy = (pt2.y - pt1.y) as f64;
    let inverse_hypot = 1.0 / hypot_xy(dx, dy);
    PointD::new(dy * inverse_hypot, -dx * inverse_hypot)
}

/// Check if a floating-point value is approximately zero.
/// Direct port from clipper.offset.cpp AlmostZero.
#[inline]
fn almost_zero(value: f64, epsilon: f64) -> bool {
    value.abs() < epsilon
}

/// Normalize a 2D vector to unit length.
/// Direct port from clipper.offset.cpp NormalizeVector.
#[inline]
fn normalize_vector(vec: &PointD) -> PointD {
    let h = hypot_xy(vec.x, vec.y);
    if almost_zero(h, 0.001) {
        return PointD::new(0.0, 0.0);
    }
    let inverse_hypot = 1.0 / h;
    PointD::new(vec.x * inverse_hypot, vec.y * inverse_hypot)
}

/// Get the average of two unit vectors, normalized.
/// Direct port from clipper.offset.cpp GetAvgUnitVector.
#[inline]
fn get_avg_unit_vector(vec1: &PointD, vec2: &PointD) -> PointD {
    normalize_vector(&PointD::new(vec1.x + vec2.x, vec1.y + vec2.y))
}

/// Check if the end type represents a closed path.
/// Direct port from clipper.offset.cpp IsClosedPath; C++ repeats it inline in the Group
/// constructor, where the Rust port calls it.
#[inline]
pub(crate) fn is_closed_path(et: EndType) -> bool {
    et == EndType::Polygon || et == EndType::Joined
}

/// True when every vertex lies on one line, so the path encloses no area.
/// Direct port from clipper.offset.cpp IsFlat.
fn is_flat(path: &Path64) -> bool {
    let Some(first) = path.iter().position(|&pt| pt != path[0]) else {
        return true;
    };
    let pt1 = path[first];
    path[first + 1..]
        .iter()
        .all(|&pt| cross_product_sign(path[0], pt1, pt) == 0)
}

/// Get perpendicular offset point (returns Point64, rounds coordinates).
/// Direct port from clipper.offset.cpp GetPerpendic.
#[inline]
fn get_perpendic(pt: &Point64, norm: &PointD, delta: f64) -> Point64 {
    Point64 {
        x: (pt.x as f64 + norm.x * delta).round() as i64,
        y: (pt.y as f64 + norm.y * delta).round() as i64,
        #[cfg(feature = "using_z")]
        z: pt.z,
    }
}

/// Get perpendicular offset point (returns PointD, no rounding).
/// Direct port from clipper.offset.cpp GetPerpendicD.
#[inline]
fn get_perpendic_d(pt: &Point64, norm: &PointD, delta: f64) -> PointD {
    PointD {
        x: pt.x as f64 + norm.x * delta,
        y: pt.y as f64 + norm.y * delta,
        #[cfg(feature = "using_z")]
        z: pt.z,
    }
}

/// Negate all coordinates in a PathD.
/// Direct port from clipper.offset.cpp NegatePath.
#[inline]
fn negate_path(path: &mut PathD) {
    for pt in path.iter_mut() {
        pt.x = -pt.x;
        pt.y = -pt.y;
    }
}

/// A coordinate clamped here converts to int64 safely, to be saturated to the coordinate
/// range as an integer later.
/// Direct port from clipper.offset.cpp ClampCoord
#[inline]
fn clamp_coord(v: f64) -> f64 {
    v.clamp(constants::MIN_COORD_D, constants::MAX_COORD_D)
}

/// Adds an offset to a centre as Ellipse does, but keeps a large centre's precision and
/// saturates the sum to the coordinate range without overflowing.
/// Direct port from clipper.offset.cpp SaturatedSum
fn saturated_sum(centre: i64, offset: f64) -> i64 {
    const EXACT_LIMIT: i64 = 1 << 53;
    const MIN: i64 = constants::MIN_COORD;
    const MAX: i64 = constants::MAX_COORD;

    // a double holds such a centre exactly, so this is Ellipse's own sum
    if (-EXACT_LIMIT..=EXACT_LIMIT).contains(&centre) {
        return (clamp_coord(centre as f64 + offset).round() as i64).clamp(MIN, MAX);
    }

    // a double would drop this centre's low bits, so the origin's rounded offset is
    // translated in int64 instead
    let d = offset.round() as i64;
    centre.clamp(MIN - d, MAX - d) + d
}

/// Shifted by MAX_COORD, an in-range coordinate lies within 0..2 * MAX_COORD, and any
/// other makes it or its distance to 2 * MAX_COORD wrap and set the top bit. OR-ing them
/// has no branch, so the compiler can vectorise this pass.
/// Direct port from clipper.offset.cpp RangeBits (the Path64 overload)
fn range_bits(path: &Path64) -> u64 {
    const SHIFT: u64 = constants::MAX_COORD as u64;
    const SPAN: u64 = 2 * SHIFT;

    path.iter().fold(0, |bits, pt| {
        let x = (pt.x as u64).wrapping_add(SHIFT);
        let y = (pt.y as u64).wrapping_add(SHIFT);
        bits | x | SPAN.wrapping_sub(x) | y | SPAN.wrapping_sub(y)
    })
}

/// Direct port from clipper.offset.cpp RangeBits (the Paths64 overload)
pub(crate) fn paths_range_bits(paths: &Paths64) -> u64 {
    paths.iter().fold(0, |bits, path| bits | range_bits(path))
}

/// Direct port from clipper.offset.cpp SaturateToCoordRange
pub(crate) fn saturate_to_coord_range(paths: &mut Paths64) {
    for pt in paths.iter_mut().flatten() {
        pt.x = pt.x.clamp(constants::MIN_COORD, constants::MAX_COORD);
        pt.y = pt.y.clamp(constants::MIN_COORD, constants::MAX_COORD);
    }
}

// ---------------------------------------------------------------------------
// ClipperOffset
// ---------------------------------------------------------------------------

/// Path offset (inflate/shrink) engine.
/// Direct port from ClipperOffset class (clipper.offset.h / clipper.offset.cpp).
///
/// Inflates (or shrinks) both open and closed paths using the specified join type
/// and end type. After building the raw offset, a Clipper64 union is used to
/// clean up self-intersections.
pub struct ClipperOffset {
    // Internal state
    error_code: i32,
    delta: f64,
    group_delta: f64,
    temp_lim: f64,
    steps_per_rad: f64,
    step_sin: f64,
    step_cos: f64,
    norms: PathD,
    path_out: Path64,
    groups: Vec<Group>,
    join_type: JoinType,

    // User-configurable parameters
    miter_limit: f64,
    arc_tolerance: f64,
    preserve_collinear: bool,
    reverse_solution: bool,
    non_negative_input: bool,
    clamp_to_range: bool,
    /// this execution may emit concave round joins as their crossing point
    concave_crossings: bool,

    // Callbacks
    delta_callback: Option<DeltaCallback64>,

    // Rc<RefCell<..>> replaces C++'s std::bind(this): the ZCB proxy closure
    // installed on the finishing union must be 'static, so it can't borrow
    // self and instead shares ownership of the user callback.
    #[cfg(feature = "using_z")]
    z_callback: Option<Rc<RefCell<Box<dyn ZCallback64 + 'static>>>>,
}

/// The default arguments of the clipper.offset.h ClipperOffset constructor
impl Default for ClipperOffset {
    fn default() -> Self {
        Self::new_default()
    }
}

impl ClipperOffset {
    // ------------------------------------------------------------------
    // Construction / configuration
    // ------------------------------------------------------------------

    /// Create a new ClipperOffset with the given parameters.
    /// Direct port from ClipperOffset constructor (clipper.offset.h line 85-91).
    pub fn new(
        miter_limit: f64,
        arc_tolerance: f64,
        preserve_collinear: bool,
        reverse_solution: bool,
    ) -> Self {
        ClipperOffset {
            error_code: 0,
            delta: 0.0,
            group_delta: 0.0,
            temp_lim: 0.0,
            steps_per_rad: 0.0,
            step_sin: 0.0,
            step_cos: 0.0,
            norms: PathD::new(),
            path_out: Path64::new(),
            groups: Vec::new(),
            join_type: JoinType::Bevel,
            miter_limit,
            arc_tolerance,
            preserve_collinear,
            reverse_solution,
            non_negative_input: false,
            clamp_to_range: false,
            concave_crossings: false,
            delta_callback: None,
            #[cfg(feature = "using_z")]
            z_callback: None,
        }
    }

    /// Create a new ClipperOffset with default parameters.
    /// miter_limit = 2.0, arc_tolerance = 0.0,
    /// preserve_collinear = false, reverse_solution = false.
    pub fn new_default() -> Self {
        Self::new(2.0, 0.0, false, false)
    }

    /// Get the error code from the last operation.
    pub fn error_code(&self) -> i32 {
        self.error_code
    }

    /// Get the miter limit.
    pub fn miter_limit(&self) -> f64 {
        self.miter_limit
    }

    /// Set the miter limit.
    pub fn set_miter_limit(&mut self, miter_limit: f64) {
        self.miter_limit = miter_limit;
    }

    /// Get the arc tolerance.
    pub fn arc_tolerance(&self) -> f64 {
        self.arc_tolerance
    }

    /// Set the arc tolerance.
    /// Needed for rounded offsets. See offset_trigonometry2.svg.
    pub fn set_arc_tolerance(&mut self, arc_tolerance: f64) {
        self.arc_tolerance = arc_tolerance;
    }

    /// Get the preserve_collinear flag.
    pub fn preserve_collinear(&self) -> bool {
        self.preserve_collinear
    }

    /// Set the preserve_collinear flag.
    pub fn set_preserve_collinear(&mut self, preserve_collinear: bool) {
        self.preserve_collinear = preserve_collinear;
    }

    /// Get the reverse_solution flag.
    pub fn reverse_solution(&self) -> bool {
        self.reverse_solution
    }

    /// Set the reverse_solution flag.
    pub fn set_reverse_solution(&mut self, reverse_solution: bool) {
        self.reverse_solution = reverse_solution;
    }

    /// Get the non_negative_input flag.
    pub fn non_negative_input(&self) -> bool {
        self.non_negative_input
    }

    /// Enable only when the combined input winds nowhere negatively after group
    /// orientation, as for any boolean result. Growing round offsets then emit
    /// some concave joins as the single point where their offset edges cross.
    /// That rounds differently, so boundaries may move by about a unit and
    /// features narrower than that may open or close. Under `using_z`, output z
    /// values and z callback invocations may differ.
    /// Direct port from clipper.offset.h ClipperOffset::NonNegativeInput
    pub fn set_non_negative_input(&mut self, non_negative_input: bool) {
        self.non_negative_input = non_negative_input;
    }

    /// Get the clamp_to_range flag.
    /// Direct port from clipper.offset.h ClipperOffset::ClampToRange
    pub fn clamp_to_range(&self) -> bool {
        self.clamp_to_range
    }

    /// Enable to clamp what would otherwise fail with `RANGE_ERROR_I`. A delta whose
    /// magnitude reaches MAX_COORD, from `execute` or the delta callback, keeps its sign at
    /// the largest magnitude below MAX_COORD. Input and output coordinates beyond MIN_COORD
    /// or MAX_COORD saturate to that limit, which can cut across the region where an edge
    /// left the range. Arc steps are capped at a rate of 2^20 per full circle, so arcs can
    /// be coarser than the arc tolerance asks. A NaN delta can't be clamped and still fails.
    /// Direct port from clipper.offset.h ClipperOffset::ClampToRange
    pub fn set_clamp_to_range(&mut self, clamp_to_range: bool) {
        self.clamp_to_range = clamp_to_range;
    }

    /// Set the delta callback for variable offset.
    /// Direct port from ClipperOffset::SetDeltaCallback.
    pub fn set_delta_callback(&mut self, cb: Option<DeltaCallback64>) {
        self.delta_callback = cb;
    }

    /// Set the fallback callback used to assign z at intersections created
    /// by the finishing union when z inheritance finds no agreeing vertex
    /// Direct port from clipper.offset.h line 118 (ClipperOffset::SetZCallback)
    #[cfg(feature = "using_z")]
    pub fn set_z_callback(&mut self, cb: impl ZCallback64 + 'static) {
        self.z_callback = Some(Rc::new(RefCell::new(Box::new(cb))));
    }

    /// Remove the z callback, keeping the added paths
    /// Port from clipper.offset.h ClipperOffset::SetZCallback(nullptr); unlike C++,
    /// `set_z_callback` takes a callback by value, so removal is its own method
    #[cfg(feature = "using_z")]
    pub fn clear_z_callback(&mut self) {
        self.z_callback = None;
    }

    // ------------------------------------------------------------------
    // Path input
    // ------------------------------------------------------------------

    /// Add a single path with the given join type and end type.
    /// Direct port from ClipperOffset::AddPath (clipper.offset.cpp line 168-171).
    pub fn add_path(&mut self, path: &Path64, jt: JoinType, et: EndType) {
        self.groups.push(Group::new(&vec![path.clone()], jt, et));
    }

    /// Add multiple paths with the given join type and end type.
    /// Direct port from ClipperOffset::AddPaths (clipper.offset.cpp line 173-177).
    pub fn add_paths(&mut self, paths: &Paths64, jt: JoinType, et: EndType) {
        if paths.is_empty() {
            return;
        }
        self.groups.push(Group::new(paths, jt, et));
    }

    /// Clear all groups and normals.
    /// Direct port from ClipperOffset::Clear (clipper.offset.h line 98).
    pub fn clear(&mut self) {
        self.groups.clear();
        self.norms.clear();
    }

    // ------------------------------------------------------------------
    // Execution
    // ------------------------------------------------------------------

    /// Execute the offset operation, storing results in `paths`.
    /// Direct port from ClipperOffset::Execute(double, Paths64&)
    /// (clipper.offset.cpp line 636-642).
    ///
    /// # Panics
    /// If one execution outgrows the [arena limit](crate#arena-limit) of
    /// 4,294,967,295 slots per arena
    pub fn execute(&mut self, delta: f64, paths: &mut Paths64) {
        paths.clear();
        self.execute_internal(delta, paths, None);
    }

    /// Execute the offset operation, storing results in a `PolyTree64`.
    /// Direct port from ClipperOffset::Execute(double, PolyTree64&)
    /// (clipper.offset.cpp line 645-653).
    ///
    /// # Panics
    /// If one execution outgrows the [arena limit](crate#arena-limit) of
    /// 4,294,967,295 slots per arena
    pub fn execute_tree(&mut self, delta: f64, polytree: &mut PolyTree64) {
        polytree.clear();
        // local, so a panicking callback drops the finished paths
        let mut paths = Paths64::new();
        self.execute_internal(delta, &mut paths, Some(polytree));
    }

    /// Execute using a delta callback for variable offset.
    /// Direct port from ClipperOffset::Execute(DeltaCallback64, Paths64&)
    /// (clipper.offset.cpp line 655-659).
    ///
    /// # Panics
    /// If one execution outgrows the [arena limit](crate#arena-limit) of
    /// 4,294,967,295 slots per arena
    pub fn execute_with_callback(&mut self, delta_cb: DeltaCallback64, paths: &mut Paths64) {
        self.delta_callback = Some(delta_cb);
        self.execute(1.0, paths);
    }

    // ------------------------------------------------------------------
    // Internal execution
    // ------------------------------------------------------------------

    /// Calculate the expected solution capacity.
    /// Direct port from ClipperOffset::CalcSolutionCapacity (clipper.offset.cpp line 553-559).
    fn calc_solution_capacity(&self) -> usize {
        let mut result = 0;
        for g in &self.groups {
            result += if g.end_type == EndType::Joined {
                g.paths_in.len() * 2
            } else {
                g.paths_in.len()
            };
        }
        result
    }

    /// Direct port from clipper.offset.cpp ClipperOffset::InitClipper.
    fn init_clipper(&self, c: &mut Clipper64) {
        c.set_preserve_collinear(self.preserve_collinear);
        // C++ always installs the ZCB proxy under USINGZ (even with no user
        // callback) so offset z values survive the union
        // Direct port from clipper.offset.cpp ClipperOffset::ZCB
        #[cfg(feature = "using_z")]
        {
            let user_cb = self.z_callback.clone();
            c.set_z_callback(move |bot1, top1, bot2, top2, ip| {
                if bot1.z != 0 && (bot1.z == bot2.z || bot1.z == top2.z) {
                    ip.z = bot1.z;
                } else if bot2.z != 0 && bot2.z == top1.z {
                    ip.z = bot2.z;
                } else if top1.z != 0 && top1.z == top2.z {
                    ip.z = top1.z;
                } else if let Some(ref cb) = user_cb {
                    (*cb.borrow_mut())(bot1, top1, bot2, top2, ip);
                }
            });
        }
    }

    /// A delta past MAX_COORD, infinite or NaN can put offset points beyond what Point64
    /// holds. Returns the delta to use: clamping keeps its sign at the largest valid
    /// magnitude, but a NaN has no magnitude to clamp, so it fails either way. None once
    /// the offset has failed here.
    /// Port from clipper.offset.cpp ClipperOffset::CheckDelta; unlike C++, which takes a
    /// reference, it returns the delta
    fn check_delta(&mut self, delta: f64) -> Option<f64> {
        if delta.abs() < constants::MAX_COORD_D {
            return Some(delta);
        }

        if self.clamp_to_range && !delta.is_nan() {
            return Some(MAX_DELTA.copysign(delta));
        }

        self.error_code |= errors::RANGE_ERROR_I;
        None
    }

    /// The unions that tidy an offset need its points within MAX_COORD, which a large delta
    /// or miter can carry them past. Clamping saturates each coordinate beyond it instead,
    /// which only this rare path pays for.
    /// Direct port from clipper.offset.cpp ClipperOffset::FitToCoordRange
    fn fit_to_coord_range(&mut self, paths: &mut Paths64) -> bool {
        if paths_range_bits(paths) >> 63 == 0 {
            return true;
        }

        if !self.clamp_to_range {
            self.error_code |= errors::RANGE_ERROR_I;
            return false;
        }

        saturate_to_coord_range(paths);
        true
    }

    /// Replace the last solution path with the regions its positive winding
    /// encloses.
    /// Port from clipper.offset.cpp ClipperOffset::KeepGrownRegions; unlike
    /// C++, the `solution` is a parameter.
    fn keep_grown_regions(&mut self, solution: &mut Paths64) {
        let mut subject: Paths64 = solution.pop().into_iter().collect();
        if !self.fit_to_coord_range(&mut subject) {
            return;
        }

        // growth is always wound positively, so a positive union removes the eroded regions
        let mut c = Clipper64::new();
        self.init_clipper(&mut c);
        c.add_subject(&subject);
        let mut grown = Paths64::new();
        c.execute(ClipType::Union, FillRule::Positive, &mut grown, None);
        solution.append(&mut grown);
    }

    /// Core internal execution logic.
    /// Port from clipper.offset.cpp ClipperOffset::ExecuteInternal; unlike C++,
    /// the `solution` it writes into is a parameter (of this and the offset
    /// methods below), not a member.
    fn execute_internal(
        &mut self,
        delta: f64,
        solution: &mut Paths64,
        polytree: Option<&mut PolyTree64>,
    ) {
        self.error_code = 0;
        let Some(delta) = self.check_delta(delta) else {
            return;
        };
        if self.groups.is_empty() {
            return;
        }
        if !self.clamp_to_range && self.groups.iter().any(|g| g.out_of_range) {
            self.error_code |= errors::RANGE_ERROR_I;
            return;
        }
        solution.reserve(self.calc_solution_capacity());
        set_group_orientations(&mut self.groups);

        if delta.abs() < 0.5 {
            // offset is insignificant
            let mut sol_size = 0;
            for group in &self.groups {
                sol_size += group.paths_in.len();
            }
            solution.reserve(sol_size);
            for group in &self.groups {
                // an open path is only as wide as its delta, so an insignificant delta leaves
                // nothing
                if group.end_type != EndType::Polygon {
                    continue;
                }
                for (i, path) in group.paths_in.iter().enumerate() {
                    if group.is_stray(i) {
                        continue;
                    }
                    let mut path = path.clone();
                    if group.is_reversed {
                        path.reverse();
                    }
                    solution.push(path);
                }
            }
        } else {
            self.concave_crossings = self.non_negative_input
                && delta > 0.0
                && delta < (1u64 << 44) as f64
                && self.delta_callback.is_none()
                && self
                    .groups
                    .iter()
                    .all(|g| g.join_type == JoinType::Round && g.end_type == EndType::Polygon);

            self.temp_lim = if self.miter_limit <= 1.0 {
                2.0
            } else {
                2.0 / (self.miter_limit * self.miter_limit)
            };

            self.delta = delta;
            // Process each group - we need indices because do_group_offset
            // borrows self mutably
            for i in 0..self.groups.len() {
                self.do_group_offset(i, solution);
                if self.error_code != 0 {
                    solution.clear();
                    break;
                }
            }
        }

        if solution.is_empty() {
            return;
        }

        // an insignificant offset only copied the input, which its group already checked
        if delta.abs() >= 0.5 && !self.fit_to_coord_range(solution) {
            solution.clear();
            return;
        }

        // Clean up self-intersections using Clipper64 union
        let mut c = Clipper64::new();
        self.init_clipper(&mut c);
        c.set_reverse_solution(self.reverse_solution);
        c.add_subject(solution);

        // outers are wound positively, whatever the orientation of the input
        if let Some(tree) = polytree {
            let mut open_paths = Paths64::new();
            c.execute_tree(ClipType::Union, FillRule::Positive, tree, &mut open_paths);
        } else {
            c.execute(ClipType::Union, FillRule::Positive, solution, None);
        }
    }

    // ------------------------------------------------------------------
    // Build normals
    // ------------------------------------------------------------------

    /// Build unit normals for each edge of a path.
    /// Direct port from ClipperOffset::BuildNormals (clipper.offset.cpp line 179-188).
    fn build_normals(&mut self, path: &Path64) {
        self.norms.clear();
        if path.is_empty() {
            return;
        }
        self.norms.reserve(path.len());
        for i in 0..path.len() - 1 {
            self.norms.push(get_unit_normal(&path[i], &path[i + 1]));
        }
        self.norms
            .push(get_unit_normal(path.last().unwrap(), &path[0]));
    }

    /// Calculate the number of steps required to approximate a circle
    /// (see <https://github.com/PolyClipping/Clipper2/wiki/Trigonometry>).
    /// arc_tol - when arc_tolerance is undefined (0) then curve imprecision
    /// will be relative to the size of the offset (delta). Obviously very
    /// large offsets will almost always require much less precision.
    /// Direct port from ClipperOffset::SetArcSteps (clipper.offset.cpp).
    fn set_arc_steps(&mut self, delta: f64) {
        let abs_delta = delta.abs();
        let arc_tol = if self.arc_tolerance > FLOATING_POINT_TOLERANCE {
            abs_delta.min(self.arc_tolerance)
        } else {
            abs_delta * ARC_CONST
        };

        let mut steps_per_360 =
            (constants::PI / (1.0 - arc_tol / abs_delta).acos()).min(abs_delta * constants::PI);

        if self.clamp_to_range && steps_per_360 > CLAMPED_STEPS_PER_360 {
            steps_per_360 = CLAMPED_STEPS_PER_360;
        }

        self.step_sin = (2.0 * constants::PI / steps_per_360).sin();
        self.step_cos = (2.0 * constants::PI / steps_per_360).cos();
        if delta < 0.0 {
            self.step_sin = -self.step_sin;
        }
        self.steps_per_rad = steps_per_360 / (2.0 * constants::PI);
    }

    // ------------------------------------------------------------------
    // Join type implementations
    // ------------------------------------------------------------------

    /// Bevel join implementation.
    /// Direct port from ClipperOffset::DoBevel (clipper.offset.cpp line 190-216).
    fn do_bevel(&mut self, path: &Path64, j: usize, k: usize) {
        let pt1: PointD;
        let pt2: PointD;
        if j == k {
            let abs_delta = self.group_delta.abs();
            pt1 = PointD {
                x: path[j].x as f64 - abs_delta * self.norms[j].x,
                y: path[j].y as f64 - abs_delta * self.norms[j].y,
                #[cfg(feature = "using_z")]
                z: path[j].z,
            };
            pt2 = PointD {
                x: path[j].x as f64 + abs_delta * self.norms[j].x,
                y: path[j].y as f64 + abs_delta * self.norms[j].y,
                #[cfg(feature = "using_z")]
                z: path[j].z,
            };
        } else {
            pt1 = PointD {
                x: path[j].x as f64 + self.group_delta * self.norms[k].x,
                y: path[j].y as f64 + self.group_delta * self.norms[k].y,
                #[cfg(feature = "using_z")]
                z: path[j].z,
            };
            pt2 = PointD {
                x: path[j].x as f64 + self.group_delta * self.norms[j].x,
                y: path[j].y as f64 + self.group_delta * self.norms[j].y,
                #[cfg(feature = "using_z")]
                z: path[j].z,
            };
        }
        self.path_out.push(Point64::from(&pt1));
        self.path_out.push(Point64::from(&pt2));
    }

    /// Square join implementation.
    /// Direct port from ClipperOffset::DoSquare (clipper.offset.cpp line 218-256).
    fn do_square(&mut self, path: &Path64, j: usize, k: usize) {
        let vec: PointD = if j == k {
            PointD::new(self.norms[j].y, -self.norms[j].x)
        } else {
            get_avg_unit_vector(
                &PointD::new(-self.norms[k].y, self.norms[k].x),
                &PointD::new(self.norms[j].y, -self.norms[j].x),
            )
        };

        let abs_delta = self.group_delta.abs();

        // Now offset the original vertex delta units along unit vector.
        // pt_q carries path[j].z like C++'s PointD(path[j]) conversion; the
        // z survives translation.
        let pt_q = PointD {
            x: path[j].x as f64,
            y: path[j].y as f64,
            #[cfg(feature = "using_z")]
            z: path[j].z,
        };
        let pt_q = translate_point(&pt_q, abs_delta * vec.x, abs_delta * vec.y);
        // Get perpendicular vertices
        let pt1 = translate_point(&pt_q, self.group_delta * vec.y, self.group_delta * -vec.x);
        let pt2 = translate_point(&pt_q, self.group_delta * -vec.y, self.group_delta * vec.x);
        // Get 2 vertices along one edge offset
        let pt3 = get_perpendic_d(&path[k], &self.norms[k], self.group_delta);
        let pt4 = if j == k {
            PointD::new(
                pt3.x + vec.x * self.group_delta,
                pt3.y + vec.y * self.group_delta,
            )
        } else {
            get_perpendic_d(&path[j], &self.norms[k], self.group_delta)
        };
        let mut pt = pt_q;
        get_line_intersect_pt_d(pt1, pt2, pt3, pt4, &mut pt);
        // the intersection clears z, but this point belongs to path[j]
        #[cfg(feature = "using_z")]
        {
            pt.z = pt_q.z;
        }

        // Get the second intersect point through reflection
        let reflected = reflect_point(&pt, &pt_q);
        if j == k {
            self.path_out.push(Point64::from(&reflected));
            self.path_out.push(Point64::from(&pt));
        } else {
            self.path_out.push(Point64::from(&pt));
            self.path_out.push(Point64::from(&reflected));
        }
    }

    /// Miter join implementation.
    /// Direct port from ClipperOffset::DoMiter (clipper.offset.cpp line 258-271).
    fn do_miter(&mut self, path: &Path64, j: usize, k: usize, cos_a: f64) {
        let q = self.group_delta / (cos_a + 1.0);
        let mut x = path[j].x as f64 + (self.norms[k].x + self.norms[j].x) * q;
        let mut y = path[j].y as f64 + (self.norms[k].y + self.norms[j].y) * q;

        // a large miter limit can carry a sharp join's point past what Point64 holds, even
        // with delta in range
        let limit = (1u64 << 63) as f64;
        if !(x.abs() < limit && y.abs() < limit) {
            if !self.clamp_to_range {
                self.error_code |= errors::RANGE_ERROR_I;
                return;
            }

            x = clamp_coord(x);
            y = clamp_coord(y);
        }

        self.path_out.push(Point64 {
            x: x.round() as i64,
            y: y.round() as i64,
            #[cfg(feature = "using_z")]
            z: path[j].z,
        });
    }

    /// The steps an arc of `angle` radians takes, or None once the offset has
    /// failed, as its solution is then dropped.
    /// Port from clipper.offset.cpp ClipperOffset::DoRound; unlike C++, a helper
    fn arc_step_count(&mut self, angle: f64) -> Option<i32> {
        self.check_step_count((self.steps_per_rad * angle).ceil()) // #448, #456
    }

    /// `steps` as an int, or None once the offset has failed, here or before. An arc
    /// needing more steps than an int holds can't be built, so it fails the offset. As in
    /// C++, a failed offset returns before the int conversion: converting a rejected count
    /// can raise FE_INVALID.
    /// Port from clipper.offset.cpp ClipperOffset::DoRound and
    /// ClipperOffset::DoGroupOffset; unlike C++, a helper, as both write it inline
    fn check_step_count(&mut self, steps: f64) -> Option<i32> {
        if steps.is_nan() || steps > f64::from(i32::MAX) {
            self.error_code |= errors::RANGE_ERROR_I;
        }

        if self.error_code != 0 {
            return None;
        }

        Some(steps as i32)
    }

    /// Round join implementation.
    /// Direct port from ClipperOffset::DoRound (clipper.offset.cpp line 273-309).
    fn do_round(&mut self, path: &Path64, j: usize, k: usize, angle: f64) {
        // when delta_callback is assigned, group_delta won't be constant,
        // so the arc steps need recalculating for *every* vertex.
        if self.delta_callback.is_some() {
            self.set_arc_steps(self.group_delta);
        }

        let Some(step_count) = self.arc_step_count(angle.abs()) else {
            return;
        };

        let pt = path[j];
        let mut offset_vec = PointD::new(
            self.norms[k].x * self.group_delta,
            self.norms[k].y * self.group_delta,
        );

        if j == k {
            offset_vec.negate_in_place();
        }
        self.path_out.push(Point64 {
            x: (pt.x as f64 + offset_vec.x).round() as i64,
            y: (pt.y as f64 + offset_vec.y).round() as i64,
            #[cfg(feature = "using_z")]
            z: pt.z,
        });

        for _ in 1..step_count {
            // ie 1 less than steps
            offset_vec = PointD::new(
                offset_vec.x * self.step_cos - self.step_sin * offset_vec.y,
                offset_vec.x * self.step_sin + offset_vec.y * self.step_cos,
            );
            self.path_out.push(Point64 {
                x: (pt.x as f64 + offset_vec.x).round() as i64,
                y: (pt.y as f64 + offset_vec.y).round() as i64,
                #[cfg(feature = "using_z")]
                z: pt.z,
            });
        }
        self.path_out
            .push(get_perpendic(&path[j], &self.norms[j], self.group_delta));
    }

    // ------------------------------------------------------------------
    // Offset operations
    // ------------------------------------------------------------------

    /// Offset a single vertex.
    /// Direct port from ClipperOffset::OffsetPoint (clipper.offset.cpp line 311-370).
    fn offset_point(&mut self, group_idx: usize, path: &Path64, j: usize, k: usize) {
        // Let A = change in angle where edges join
        // A == 0: ie no change in angle (flat join)
        // A == PI: edges 'spike'
        // sin(A) < 0: right turning
        // cos(A) < 0: change in angle is more than 90 degree

        if path[j] == path[k] {
            return;
        }

        let sin_a = cross_product_two_vectors(self.norms[j], self.norms[k]);
        let cos_a = dot_product_two_vectors(self.norms[j], self.norms[k]);
        let sin_a = sin_a.clamp(-1.0, 1.0);

        // a failed group is dropped, so its callback isn't asked again
        if let Some(cb) = self
            .delta_callback
            .as_mut()
            .filter(|_| self.error_code == 0)
        {
            self.group_delta = cb(path, &self.norms, j, k);
            if self.groups[group_idx].is_reversed {
                self.group_delta = -self.group_delta;
            }

            // the error drops this group, and a zero delta takes the flat path below
            self.group_delta = self.check_delta(self.group_delta).unwrap_or(0.0);
        }
        if self.group_delta.abs() <= FLOATING_POINT_TOLERANCE {
            self.path_out.push(path[j]);
            return;
        }

        // A closed path loops at near reversals too, as no join type reliably cancels an
        // over-shrunk tip's inverted copy. There its points give the turn, since at an exact
        // reversal the normals' cross product can take either sign.
        let concave = if cos_a > -0.999 {
            sin_a * self.group_delta < 0.0
        } else {
            let next = if j + 1 == path.len() { 0 } else { j + 1 };
            self.groups[group_idx].end_type == EndType::Polygon
                && f64::from(cross_product_sign(path[k], path[j], path[next])) * self.group_delta
                    < 0.0
        };

        if concave {
            // test for concavity first (#593)
            // Is concave.
            // By far the simplest way to construct concave joins, especially those
            // joining very short segments, is to insert 3 points that produce negative
            // regions. These regions will be removed later by the finishing union
            // operation. This is also the best way to ensure that path reversals
            // (ie over-shrunk paths) are removed.
            self.path_out
                .push(get_perpendic(&path[j], &self.norms[k], self.group_delta));
            self.path_out.push(path[j]); // (#405, #873, #916)
            self.path_out
                .push(get_perpendic(&path[j], &self.norms[j], self.group_delta));
        } else if cos_a > 0.999 && self.join_type != JoinType::Round {
            // Almost straight - less than 2.5 degree (#424, #482, #526 & #724)
            self.do_miter(path, j, k, cos_a);
        } else if self.join_type == JoinType::Miter {
            // Miter unless the angle is sufficiently acute to exceed ML
            if cos_a > self.temp_lim - 1.0 {
                self.do_miter(path, j, k, cos_a);
            } else {
                self.do_square(path, j, k);
            }
        } else if self.join_type == JoinType::Round {
            self.do_round(path, j, k, sin_a.atan2(cos_a));
        } else if self.join_type == JoinType::Bevel {
            self.do_bevel(path, j, k);
        } else {
            self.do_square(path, j, k);
        }
    }

    /// Offset a closed polygon.
    /// Direct port from clipper.offset.cpp ClipperOffset::OffsetPolygon
    fn offset_polygon(&mut self, group_idx: usize, path: &Path64, solution: &mut Paths64) {
        self.path_out.clear();
        let len = path.len();
        if len == 0 {
            return;
        }
        // as with concave_crossings, a corner made from the crossing keeps its vertex's z and
        // skips the Z callback
        let shrinking = self.groups[group_idx].outer_sign != 0
            && self.delta < 0.0
            && self.delta > -((1u64 << 44) as f64)
            && self.delta_callback.is_none();

        if (!self.concave_crossings && !shrinking) || len < 3 {
            let mut k = len - 1;
            for j in 0..len {
                self.offset_point(group_idx, path, j, k);
                k = j;
            }
        } else {
            self.offset_polygon_crossings(group_idx, path);
        }
        let mut path_out = std::mem::take(&mut self.path_out);
        // a reversed group's outers come out negative, but the solution's outers are always
        // positive
        if self.groups[group_idx].is_reversed {
            path_out.reverse();
        }
        solution.push(path_out);
    }

    /// How far each edge must reach past vertex j for its join to become the
    /// crossing, 0 if it can't. `limit` is the largest coordinate magnitude
    /// allowed.
    /// Port from clipper.offset.cpp ClipperOffset::OffsetPolygonCrossings
    /// (its `reach` and `in_range` lambdas); unlike C++, a method
    fn crossing_reach(&self, path: &Path64, j: usize, k: usize, limit: f64) -> f64 {
        let sin_a = cross_product_two_vectors(self.norms[j], self.norms[k]);

        let cos_a = dot_product_two_vectors(self.norms[j], self.norms[k]);

        if sin_a * self.group_delta >= 0.0 || cos_a < 0.0 {
            return 0.0;
        }

        // when shrinking, only where rounding can move a tip across the other offset edge.
        // Rounding the crossing can still leave a sliver about a unit wide where a shape is
        // shrunk past its width.
        if !self.concave_crossings && self.group_delta.abs() * (1.0 - cos_a) >= 2.0 {
            return 0.0;
        }

        let next = if j + 1 == path.len() { 0 } else { j + 1 };
        let in_range = |pt: Point64| (pt.x as f64).abs() < limit && (pt.y as f64).abs() < limit;

        if !in_range(path[k]) || !in_range(path[j]) || !in_range(path[next]) {
            return 0.0;
        }

        (self.group_delta * sin_a).abs() + 1.0 // a unit for rounding
    }

    /// Offset a closed polygon, emitting a concave join as the point where its
    /// offset edges cross when both edges are long enough.
    /// Direct port from clipper.offset.cpp ClipperOffset::OffsetPolygonCrossings
    fn offset_polygon_crossings(&mut self, group_idx: usize, path: &Path64) {
        // Before rounding, both incident strips cover a concave join's loop, so dropping it
        // leaves the region unchanged unless another path's offset winds there. The reach sums
        // stop two dropped loops relying on one strip.
        let n = path.len();

        // beyond this a double can't place the crossing, or the sweep its edges, to within a unit
        let limit = (1u64 << 52) as f64 - 2.0 * self.group_delta.abs();

        let reach_first = self.crossing_reach(path, 0, n - 1, limit);
        let mut reach_k = self.crossing_reach(path, n - 1, n - 2, limit);
        let mut reach_j = reach_first;

        let mut k = n - 1;
        for j in 0..n {
            let next = if j + 1 == n { 0 } else { j + 1 };
            let reach_next = if next != 0 {
                self.crossing_reach(path, next, j, limit)
            } else {
                reach_first
            };

            if reach_j > 0.0
                && reach_k + reach_j <= distance_sqr(path[k], path[j]).sqrt()
                && reach_j + reach_next <= distance_sqr(path[j], path[next]).sqrt()
            {
                let cos_a = dot_product_two_vectors(self.norms[j], self.norms[k]);
                self.do_miter(path, j, k, cos_a);
            } else {
                self.offset_point(group_idx, path, j, k);
            }

            reach_k = reach_j;
            reach_j = reach_next;
            k = j;
        }
    }

    /// Offset an open path with joined ends.
    /// Direct port from ClipperOffset::OffsetOpenJoined (clipper.offset.cpp line 380-393).
    fn offset_open_joined(&mut self, group_idx: usize, path: &Path64, solution: &mut Paths64) {
        self.offset_polygon(group_idx, path, solution);
        let mut reverse_path = path.clone();
        reverse_path.reverse();

        // Rebuild normals
        self.norms.reverse();
        self.norms.push(self.norms[0]);
        self.norms.remove(0);
        negate_path(&mut self.norms);

        self.offset_polygon(group_idx, &reverse_path, solution);
    }

    /// Offset an open path.
    /// Direct port from ClipperOffset::OffsetOpenPath (clipper.offset.cpp line 395-453).
    fn offset_open_path(
        &mut self,
        group_idx: usize,
        path: &Path64,
        end_type: EndType,
        solution: &mut Paths64,
    ) {
        self.path_out.clear();

        // Do the line start cap
        if let Some(ref mut cb) = self.delta_callback {
            self.group_delta = cb(path, &self.norms, 0, 0);
        }

        let Some(delta) = self.check_delta(self.group_delta) else {
            return;
        };
        self.group_delta = delta;

        if self.group_delta.abs() <= FLOATING_POINT_TOLERANCE {
            self.path_out.push(path[0]);
        } else {
            match end_type {
                EndType::Butt => self.do_bevel(path, 0, 0),
                EndType::Round => self.do_round(path, 0, 0, constants::PI),
                _ => self.do_square(path, 0, 0),
            }
        }

        let high_i = path.len() - 1;
        // Offset the left side going forward
        let mut k = 0;
        for j in 1..high_i {
            self.offset_point(group_idx, path, j, k);
            k = j;
        }

        // Reverse normals
        for i in (1..=high_i).rev() {
            self.norms[i] = PointD::new(-self.norms[i - 1].x, -self.norms[i - 1].y);
        }
        self.norms[0] = self.norms[high_i];

        // Do the line end cap
        if let Some(cb) = self
            .delta_callback
            .as_mut()
            .filter(|_| self.error_code == 0)
        {
            self.group_delta = cb(path, &self.norms, high_i, high_i);
        }

        let Some(delta) = self.check_delta(self.group_delta) else {
            return;
        };
        self.group_delta = delta;

        if self.group_delta.abs() <= FLOATING_POINT_TOLERANCE {
            self.path_out.push(path[high_i]);
        } else {
            match end_type {
                EndType::Butt => self.do_bevel(path, high_i, high_i),
                EndType::Round => self.do_round(path, high_i, high_i, constants::PI),
                _ => self.do_square(path, high_i, high_i),
            }
        }

        // Offset the right side going backward
        let mut k = high_i;
        for j in (1..high_i).rev() {
            self.offset_point(group_idx, path, j, k);
            k = j;
        }
        let path_out = std::mem::take(&mut self.path_out);
        solution.push(path_out);
    }

    // ------------------------------------------------------------------
    // Group offset
    // ------------------------------------------------------------------

    /// Process a single group of paths.
    /// Direct port from ClipperOffset::DoGroupOffset (clipper.offset.cpp line 455-539).
    fn do_group_offset(&mut self, group_idx: usize, solution: &mut Paths64) {
        let group_end_type = self.groups[group_idx].end_type;
        let group_join_type = self.groups[group_idx].join_type;
        let group_is_reversed = self.groups[group_idx].is_reversed;
        let group_outer_sign = self.groups[group_idx].outer_sign;

        if group_end_type == EndType::Polygon {
            // A straight path (2 points) can now also be 'polygon' offset
            // where the ends will be treated as (180 deg.) joins
            let delta = if group_outer_sign != 0 {
                self.delta
            } else {
                self.delta.abs()
            };
            self.group_delta = if group_is_reversed { -delta } else { delta };
        } else {
            self.group_delta = self.delta.abs();
        }

        self.join_type = group_join_type;

        if group_join_type == JoinType::Round || group_end_type == EndType::Round {
            self.set_arc_steps(self.group_delta);
        }

        self.concave_crossings =
            self.concave_crossings && self.steps_per_rad * constants::PI >= 2.0;

        // Iterate over paths in the group
        let paths_count = self.groups[group_idx].paths_in.len();
        for path_idx in 0..paths_count {
            // a failed group is dropped, so its other paths aren't worth offsetting
            if self.error_code != 0 {
                return;
            }

            if self.groups[group_idx].is_stray(path_idx) {
                continue;
            }
            let path = self.groups[group_idx].paths_in[path_idx].clone();
            let path_len = path.len();
            self.path_out.clear();
            self.build_normals(&path);

            if path_len == 1 {
                // Single point
                let mut point_delta = if group_end_type == EndType::Polygon {
                    self.delta
                } else {
                    self.delta.abs()
                };
                if let Some(ref mut cb) = self.delta_callback {
                    let wanted = cb(&path, &self.norms, 0, 0);
                    let Some(checked) = self.check_delta(wanted) else {
                        return;
                    };
                    point_delta = checked;
                    self.group_delta = if group_is_reversed {
                        -point_delta
                    } else {
                        point_delta
                    };
                }

                // a point can only grow, so the caller's delta decides and not the group's
                // orientation
                if point_delta < 1.0 {
                    continue;
                }
                let pt = path[0];
                let abs_delta_local = self.group_delta.abs();

                // Single vertex: build a circle or square
                if group_join_type == JoinType::Round {
                    // do_round may have left the arc steps of another path's delta
                    if self.delta_callback.is_some() {
                        self.set_arc_steps(self.group_delta);
                    }

                    let radius = abs_delta_local;

                    // a point's circle is held to the limit do_round sets for an arc
                    let mut steps = (self.steps_per_rad * (2.0 * constants::PI)).ceil(); // #617

                    // clamping caps the circle, and Ellipse's own count for 2 steps or fewer,
                    // as it does an arc
                    if self.clamp_to_range {
                        let wanted = if steps > 2.0 {
                            steps
                        } else {
                            constants::PI * radius.sqrt()
                        };
                        steps = if CLAMPED_STEPS_PER_360 < wanted {
                            CLAMPED_STEPS_PER_360
                        } else {
                            wanted
                        };
                    }

                    let Some(steps) = self.check_step_count(steps) else {
                        return;
                    };

                    self.path_out = ellipse_point64(pt, radius, radius, steps as usize);

                    // an ellipse is empty for a circle with too many steps to build, or one
                    // reaching past MAX_COORD
                    if self.path_out.is_empty() {
                        if !self.clamp_to_range {
                            self.error_code |= errors::RANGE_ERROR_I;
                            return;
                        }

                        // each coordinate rounds as Ellipse's would for a centre within 2^53,
                        // and beyond it the origin's rounded circle is translated in int64, so
                        // a centre near MAX_COORD keeps its precision
                        let origin = PointD::new(0.0, 0.0);
                        self.path_out = ellipse_point_d(origin, radius, radius, steps as usize)
                            .iter()
                            .map(|p| {
                                Point64::new(saturated_sum(pt.x, p.x), saturated_sum(pt.y, p.y))
                            })
                            .collect();
                    }
                    #[cfg(feature = "using_z")]
                    for p in self.path_out.iter_mut() {
                        p.z = pt.z;
                    }
                } else {
                    let d = abs_delta_local.ceil() as i64;
                    let r = Rect64::new(pt.x - d, pt.y - d, pt.x + d, pt.y + d);
                    self.path_out = r.as_path();
                    #[cfg(feature = "using_z")]
                    for p in self.path_out.iter_mut() {
                        p.z = pt.z;
                    }
                }

                let path_out = std::mem::take(&mut self.path_out);
                solution.push(path_out);
                continue;
            } // end of offsetting a single point

            let mut end_type = group_end_type;

            if path_len == 2 && end_type == EndType::Joined {
                end_type = if group_join_type == JoinType::Round {
                    EndType::Round
                } else {
                    EndType::Square
                };
            }

            if end_type == EndType::Polygon {
                // a path without area can only grow, so a negative delta erodes it to nothing
                let flat = is_flat(&path);
                if flat && self.delta_callback.is_none() && self.delta < 0.0 {
                    continue;
                }
                self.offset_polygon(group_idx, &path, solution);
                // a callback can grow some vertices and erode others, so keep only what grew,
                // unless the group failed
                if flat && self.delta_callback.is_some() && self.error_code == 0 {
                    self.keep_grown_regions(solution);
                }
            } else if end_type == EndType::Joined {
                self.offset_open_joined(group_idx, &path, solution);
            } else {
                self.offset_open_path(group_idx, &path, end_type, solution);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "offset_tests.rs"]
mod tests;

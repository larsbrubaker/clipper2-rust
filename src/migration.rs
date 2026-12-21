//! Upgrading from clipper2-rust 1.3 to 2.0. This module holds documentation only.
//!
//! Crate 2.0 ports Clipper2 C++ 3.0.0 with the fixes upstream has made since
//! (PolyClipping/Clipper2 up to commit `c9ed35b`); crate 1.3 followed C++ 1.5.4. Crate versions follow semver for the Rust API and are separate
//! from upstream's numbers: [`CLIPPER2_VERSION`](crate::CLIPPER2_VERSION) gives the
//! upstream version, `"3.0.0"`.
//!
//! Code that uses [`Clipper64`](crate::Clipper64), [`ClipperD`](crate::ClipperD),
//! [`ClipperOffset`](crate::ClipperOffset) and the free functions compiles unchanged,
//! apart from the items under "Source changes". Its **output changes**: see "Output
//! changes" before comparing against results stored from 1.3.
//!
//! # Source changes
//!
//! - **The engine's working types are private.** `Active`, `OutPt`, `OutRec`, `AelNext`,
//!   `Vertex`, `VertexFlags`, `LocalMinima`, `IntersectNode`, `HorzSegment`, `HorzJoin`,
//!   `JoinWith`, `NONE` and `ClipperBase` are no longer exported, the `engine_fns` module
//!   is private, and `Clipper64` and `ClipperD` no longer have a public `base` field.
//!   They mirror the internals of the C++ engine and change with every upstream release.
//!   Use the methods of `Clipper64` and `ClipperD`, which cover adding paths, the
//!   `preserve_collinear` and `reverse_solution` options, the error code and execution.
//!   [`ClipType`](crate::ClipType), [`PathType`](crate::PathType), the Z callbacks,
//!   [`ReuseableDataContainer64`](crate::ReuseableDataContainer64) and
//!   [`path2_contains_path1`](crate::path2_contains_path1) stay public.
//! - **[`ToF64`](crate::ToF64) and [`FromF64`](crate::FromF64) are sealed.** They are
//!   implemented for the built-in coordinate types only (`i64`, `i32`, `f64`, `f32`;
//!   `FromF64` for `i64` and `f64`), so a custom coordinate type can no longer implement
//!   them.
//! - **[`get_bounds_path_convert`](crate::get_bounds_path_convert) and
//!   [`get_bounds_paths_convert`](crate::get_bounds_paths_convert)** take a source type
//!   bound by the sealed [`BoundsSource`](crate::BoundsSource) (was `Copy + Into<T>`):
//!   `i64` bounds from `i64`, `i32` or `f64`, and `f64` bounds from `i64`, `i32`, `f64`
//!   or `f32`. For any other source, convert the path to a supported point type first
//!   and call [`get_bounds_path`](crate::get_bounds_path).
//! - **`Point::negate()` and unary minus** need `T: Copy + Neg<Output = T>` (was
//!   `Num + Copy`), so they no longer exist for unsigned `T`: write `Point::zero() - p`.
//!   `negate_in_place()` keeps z under `using_z`.
//! - **[`DeltaCallback64`](crate::DeltaCallback64) is `Box<dyn FnMut>`** (was
//!   `Box<dyn Fn>`). Closures passed to `set_delta_callback` or `execute_with_callback`
//!   compile unchanged; code that calls a stored callback needs `&mut`.
//! - **`get_segment_intersect_pt` and `get_segment_intersect_pt_d` are deprecated.** Call
//!   [`get_line_intersect_pt`](crate::get_line_intersect_pt) and
//!   [`get_line_intersect_pt_d`](crate::get_line_intersect_pt_d).
//! - **New names at the crate root** can clash with a name another glob import brings in:
//!   `round_to_int64`, `multiply_i64`, `compare_products`, `Int128Parts`, `BoundsSource`,
//!   `ReuseableDataContainer64`, `INVALID_RECT64`, `INVALID_RECTD`,
//!   `get_line_intersect_pt` and `get_line_intersect_pt_d`. Import the name you mean by
//!   path.
//! - **New methods and trait implementations on existing types** can take precedence
//!   over a same-named method of a trait of yours: `Rect64::scale_by`,
//!   `Point::negate_in_place`, `Mul<f64>` for `Point`, and `Default` for `ClipperD` and
//!   `ClipperOffset`. Qualify the call (`YourTrait::scale_by(&mut r, 2.0)`).
//!
//! # New in 2.0
//!
//! - `Clipper64` and `ClipperD`: `add_reuseable_data` with
//!   [`ReuseableDataContainer64`](crate::ReuseableDataContainer64) (paths prepared once
//!   and attached to many clippers), `pip_index_threshold` / `set_pip_index_threshold`
//!   (when PolyTree nesting switches to an indexed point-in-polygon test), and
//!   `clear_z_callback` under `using_z`.
//! - `ClipperOffset`: `set_non_negative_input`, `set_clamp_to_range`, and
//!   `clear_z_callback` under `using_z`.
//! - `PolyTreeD::area_of`, `Rect64::scale_by`, `Point * f64`.
//!
//! # Output changes
//!
//! The same call can return a different result than in 1.3. Each change follows C++
//! 3.0.0 unless it says otherwise. On the parity cases of `tests/test_cpp_parity.rs`,
//! most outputs differ from 1.3 in some way, often by one unit in a coordinate.
//!
//! ## Clipping
//!
//! - Output can differ in the order of paths, the start vertex, the vertices and the
//!   PolyTree nesting. Crossings are rounded to the nearest integer (1.3 truncated) and
//!   an integer crossing can snap to a nearby segment end; intersections are sorted
//!   stably; twisted loops and nesting are handled differently.
//! - Two edges that meet at a vertex are joined there only if they are collinear (since
//!   2.0.1, upstream commit `c9ed35b`). Intersecting the triangle (0,0),(1,4),(1,2) with
//!   itself gave nothing in 1.3 and in 2.0.0, and gives the triangle now.
//! - A triangle of the input with two corners within a unit of each other is kept when
//!   it is a region of the result (since 2.0.2). The union of the triangle
//!   (0,0),(1,0),(0,1) alone, or of (0,0),(100,0),(0,1), gave nothing before and gives
//!   the triangle now. C++ gives nothing (see below).
//! - A hole or island is no longer lost because a crossing far from it rounds just beyond
//!   the coordinate range (since 2.0.2; see below).
//! - Polygons that meet at one point are no longer joined into one ring that touches
//!   itself there because a nearly horizontal edge's x, taken far outside the edge's own
//!   y range, left `i64` and wrapped (since 2.0.3; see below).
//! - `Clipper64::execute_tree`, `ClipperD::execute` and `ClipperD::execute_tree` leave the
//!   caller's outputs untouched when the sweep fails (1.3 cleared them first).
//! - `clear()` on `Clipper64` and `ClipperD` frees the vertex storage and no longer
//!   resets the success flag. An execution ends by releasing its working arenas (1.3
//!   kept their capacity), so repeated executions allocate again.
//! - [`poly_tree_to_paths64`](crate::poly_tree_to_paths64) and the `PathsD` version keep
//!   empty polygons below the root. `PolyTreeD::clear` keeps the tree's scale and root
//!   polygon; use `PolyTreeD::new()` for a fresh tree.
//!
//! ## Offsetting
//!
//! - Outer paths come out positively wound whatever the orientation of the input,
//!   unless `reverse_solution` is set. 1.3 followed the input's orientation.
//! - Holes, islands and separate outer rings are told apart by containment and by the
//!   orientation of their group. A hole that no outer path encloses, in a group of mixed
//!   winding, is discarded. Example: a positive 300x300 outer and a centred negative
//!   100x100 inner, added as separate groups and offset by +10 with miter joins, gave an
//!   area of 88,000 in 1.3 (or nothing with the inner added first) and now give 96,000 in
//!   both orders.
//! - An empty group in front of a clockwise polygon no longer empties the solution.
//! - [`inflate_paths_64`](crate::inflate_paths_64) and
//!   [`inflate_paths_d`](crate::inflate_paths_d) with a delta of 0 run the offsetter like
//!   any other delta (1.3 returned a copy of the input).
//! - With |delta| below 0.5, open paths give nothing (1.3 copied them and unioned them as
//!   polygons); closed paths are still copied and unioned.
//! - Out-of-range requests (a huge or NaN delta, too many arc steps, miters or
//!   coordinates beyond the coordinate range) fail with error code 64 and empty output.
//!   `set_clamp_to_range(true)` clamps instead; a NaN delta still fails.
//! - A delta callback sees the normals of the path being offset. Under `using_z`, a point
//!   made where a join crosses gets its z from the z callback.
//! - `ClipperOffset::execute` writes into the caller's paths as it goes, so after a
//!   callback panic that the caller catches they can hold partial output.
//!
//! ## Rectangle clipping
//!
//! - `RectClip64`, [`rect_clip_64`](crate::rect_clip_64) and the `PathD` versions **can
//!   return a polygon of a single vertex**, as C++ does. For the rectangle (0,0,8,8) and
//!   the path (7,3),(9,4),(7,-2),(16,14), 1.3 returned two triangles and 2.0 returns the
//!   one point (8,4). Code that reads `path[2]` of every result must check the length.
//! - Line clipping still returns pieces of at least two points; its crossings are
//!   rounded like all others.
//!
//! ## Simplifying, Minkowski and helpers
//!
//! - [`simplify_path`](crate::simplify_path): where a squared distance is NaN (`PathD`
//!   coordinates whose differences overflow or underflow when squared) the scan stops, as
//!   in C++. Integer paths can change at coordinates above 2^53, where differences are
//!   now taken before the conversion to `f64`.
//! - [`minkowski_sum_d`](crate::minkowski_sum_d) and
//!   [`minkowski_diff_d`](crate::minkowski_diff_d) scale by 10^decimal_places computed
//!   with the platform's `pow`, as C++ does (1.3 multiplied repeatedly). The two agree
//!   for decimal places from -8 through 8; outside that range a coordinate can differ by
//!   one unit in the last place.
//! - Areas and the other helpers compute in the source precision: a unit square
//!   translated to (1e9, 1e9) has area +1 or -1 by orientation (1.3 gave 0).
//! - [`scale_rect`](crate::scale_rect) from integers to integers truncates (1.3 rounded).
//!   [`transform_path`](crate::transform_path) from integers to integers is exact above
//!   2^53.
//! - Negating a floating-point point is a true negation: -(+0.0) is -0.0.
//! - [`get_line_intersect_pt`](crate::get_line_intersect_pt) rounds interior crossings
//!   (the old function truncated) and can snap an integer crossing to a nearby segment
//!   end.
//! - [`nearbyint_f64`](crate::nearbyint_f64) returns infinities unchanged (1.3 gave NaN).
//! - Ellipses: a tiny radius with automatic steps gives one point (1.3 gave none); a NaN
//!   radius gives an empty path.
//! - The test-file loader in `utils::file_io` reads lines that are not UTF-8, ends a path
//!   at a number outside `i64`, and reads `SOL_AREA` and `SOL_COUNT` at fixed offsets as
//!   C++ does.
//!
//! ## Where 2.0 differs from C++ by choice
//!
//! - Clipping keeps an input triangle that has two corners within a unit of each other.
//!   C++ takes every ring of three points with two such corners for a possible leftover
//!   of rounding and drops it unless there is room inside it for a point 0.7 from each
//!   side, which loses real triangles of any length and their area
//!   ([PolyClipping/Clipper2#27](https://github.com/PolyClipping/Clipper2/issues/27)).
//!   The crate also keeps such a ring when the input has that region exactly: closed
//!   input edges cover each of its sides, no input edge and no other output ring crosses
//!   it, and the clip type and fill rule fill it or leave it empty as the ring says.
//!   Every other small triangle is judged as in C++, and so is every one when an input
//!   coordinate is beyond the permitted range. This changes 411 of the 14,911 parity
//!   cases; `tests/data/cpp_parity/ahead_of_cpp.pinned` lists them with the crate's
//!   output.
//! - A run of edges from a local minimum that is in line with another edge's top stays on
//!   its own side of that edge. Where the other edge is under half a unit from the local
//!   minimum, its rounded x is the local minimum's, and C++ takes the run's turn there
//!   (which is none) to mean the run lies to its right. It then crosses the run over that
//!   edge and flattens the spike between them, so the union of a simple polygon with itself
//!   loses area ([PolyClipping/Clipper2#28](https://github.com/PolyClipping/Clipper2/issues/28)).
//!   The crate decides that case by which side of the other edge the local minimum truly
//!   lies on, when that keeps the other edge outside both bounds of the local minimum, so
//!   the edges meet only at its top. Other ties are ordered as in C++. No parity case
//!   changes. Scored against each case computed at 65,536 times the scale, the change is
//!   not better everywhere: in 1.2 million random cases on each of the grids 11, 21 and
//!   101, it made 35 results closer to the true result and 15 further away (area 38
//!   closer, 9 further). The worse ones are slivers under a unit wide that other edges
//!   cross, where rounding to the grid loses area whichever side the run is on.
//! - A twisted loop is judged against the output rings near it only. In C++ a crossing
//!   anywhere that rounds just beyond the coordinate range (`MAX_COORD + 1`) makes every
//!   such loop fail, so a real hole far from that crossing disappears
//!   ([PolyClipping/Clipper2#24](https://github.com/PolyClipping/Clipper2/issues/24)).
//!   The crate skips a ring whose bounding box is clear of the loop before checking its
//!   range. No parity case changes.
//! - [`round_to_int64`](crate::round_to_int64) saturates values outside the `i64` range
//!   and takes NaN to 0 on every target. C++ has no defined result there, and its
//!   binaries differ by platform. With coordinates inside the supported range such a
//!   value arises only in `TopX` (the next item).
//! - An edge's x at a scan line far outside its own y range saturates when it leaves
//!   `i64` (`TopX`): the rounded offset first, then its sum with the x of the edge's
//!   bottom. C++ has no defined result for either, and a sum that wraps has the opposite
//!   sign. `DoHorizontal` asks for such an x of a near-horizontal edge and with a wrapped
//!   one stops at the wrong edge, with coordinates far inside the range: a union returns
//!   two polygons that meet at one point as one ring that touches itself there. A
//!   saturated x stays beyond the coordinate range on its own side, which is all that
//!   `DoHorizontal` needs of it. No parity case changes.
//! - The crate needs the default floating-point environment (round to nearest, ties to
//!   even, exceptions disabled). C++ honours the current rounding mode.
//! - One execution may use at most `u32::MAX` slots in each engine arena and panics with
//!   "Clipper arena full" beyond that. It takes over 100 GiB of output points to reach.
//!   C++ has no such limit on 64-bit targets.
//! - Nothing calls itself to a depth the input decides. In C++, PolyTree nesting
//!   (`RecursiveCheckOwners`, `CheckSplitOwner`), the PolyTree walks (`PolyTreeToPaths64`,
//!   `PolyPath::Area`, `CheckPolytreeFullyContainsChildren`) and `RamerDouglasPeucker`
//!   recurse once per nested ring, per level of the tree or per point, and a deep enough
//!   input overflows the stack. The crate keeps that work in heap memory, does it in the
//!   same order and returns the same output.
//! - Triangulation stays ([`triangulate_64`](crate::triangulate_64),
//!   [`triangulate_d`](crate::triangulate_d)). Upstream removed it in 3.0.0; the crate
//!   keeps its port of the module's last upstream revision.
//! - The C export header and the `CLIPPER2_HI_PRECISION` build are not provided.

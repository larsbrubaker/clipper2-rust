# clipper2-rust 3.0.0 — migration notes

## What 3.0.0 ports

clipper2-rust 3.0.0 is a port of Clipper2 C++ 3.0.0 (PolyClipping/Clipper2 commit `733d8da`: tag
`Clipper2_3.0.0` plus one commit). The previous crate release, 1.3.0, followed C++ 1.5.4. All 74 library
commits between them are ported, were already equivalent in Rust, or do not apply (C++ build fixes, the C
export header, and the removal of triangulation, which the crate keeps). Among them:

- intersection points are rounded instead of truncated and clamped to the part of the edge inside the
  scanbeam; an integer crossing of two segments at least 8 units long snaps to the end of either segment that
  the floating-point test places within half a unit of the other segment's line and within one unit in x and
  in y of the rounded crossing (the nearest such end); intersect nodes are sorted stably;
- 128-bit products and comparisons (`multiply_i64`, `compare_products`, `products_are_equal`) and per-target
  `round_to_int64`;
- offsetting: per-path state, outer paths positively wound (unless `reverse_solution`), stray holes dropped,
  group orientation from containment, the NonNegativeInput option (`set_non_negative_input`) and the
  ClampToRange option (`set_clamp_to_range`), and range errors (`RANGE_ERROR_I`) for deltas, arc steps, miters
  and input outside the coordinate range;
- PolyTree nesting: StripeIndex point-in-polygon acceleration for owners with many edges
  (`Clipper64`/`ClipperD::set_pip_index_threshold`), nesting a ring where the sweep closed it, keeping twisted
  loops that are real holes, keeping thin lobes and the corner where two output rings join;
- `ReuseableDataContainer64` and `add_reuseable_data`;
- `get_line_intersect_pt` / `get_line_intersect_pt_d` (renamed from `get_segment_intersect_pt*`);
- the sweep-line performance work of 3.0.0 (sorted scanbeam windows, ending-edge visits, resumed left-bound
  insertion, reserved output paths).

Every C++ 3.0.0 test is ported with its expected values and tolerances, except the C export-header tests, the
`CLIPPER2_HI_PRECISION` test, and the parts of three tests that need other floating-point rounding modes,
floating-point exception flags or int32 coordinates. TestRandomPaths replays the inputs of the C++ test
binary: the Rust test ports libc++'s `std::default_random_engine` (minstd_rand) and
`std::uniform_int_distribution<int>`, and pins a fingerprint of all 750 iterations' inputs taken from the C++
generators built with Apple clang and libc++ (other standard libraries generate other inputs).

On a parity corpus of 5,717 cases (217 cases from the seven upstream fixture files, plus seeded random,
large-coordinate and ClipperD cases of clipping, PolyTree and offsetting) every output path equals the C++
3.0.0 output exactly, with and without `using_z`, on arm64 and x86-64.

## Migrating from 1.3

### Source breaks

One migration each:

- `get_bounds_path_convert` / `get_bounds_paths_convert`: the source bound `Copy + Into<T>` is now
  `BoundsSource<T>` (sealed; `i64` from `i64`/`i32`/`f64`, `f64` from `i64`/`i32`/`f64`/`f32`). For any other
  or custom source, convert the path to a supported point type first and call `get_bounds_path`
  (`get_bounds_paths` for several paths); for example, a former `Rect<u32>` from `Path<u16>`: collect a
  `Path<u32>` and call `get_bounds_path`. Generic callers that promised `T2: Into<T>` must require
  `BoundsSource<T>` instead.
- `Point::negate()` and unary minus: the bound is `Copy + Neg<Output = T>` (was `Num + Copy`). Generic
  callers add `T: Neg<Output = T>`. For unsigned `T` write `Point::zero() - p`. To keep z, use
  `negate_in_place()`.
- `DeltaCallback64` is `Box<dyn FnMut>` (was `Box<dyn Fn>`): code that invokes one needs
  `&mut DeltaCallback64` and a `mut` binding. Ordinary closures still pass to `set_delta_callback` /
  `execute_with_callback` unchanged.
- Engine internals (`engine::Active`, `OutPt`, `OutRec`, `ClipperBase`'s arenas and the `engine_fns`
  helpers) changed the most; code that uses only `Clipper64`, `ClipperD`, `ClipperOffset` and the free
  functions needs none of the following items up to and including the struct sizes.
- Ten public engine fields became accessors:
  - `OutPt::next`, `prev`, `outrec` (`usize`) and `horz` (`Option<usize>`): `next()`, `prev()`, `outrec()`,
    `horz()` and `set_next()`, `set_prev()`, `set_outrec()`, `set_horz()`; `swap_links()` exchanges next and
    prev. `next()` and `prev()` return `NONE` for an unlinked point, as the fields held after `OutPt::new`.
    `OutPt::pt` stays a public field.
  - `Active::prev_in_ael`: `prev_in_ael()` and `set_prev_in_ael()` (`Option<usize>`).
  - `OutRec::owner`, `front_edge`, `back_edge`, `pts` and `recursive_split`: `owner()`, `front_edge()`,
    `back_edge()`, `pts()`, `recursive_split()` and `set_owner()`, `set_front_edge()`, ... (`Option<usize>`).
    `OutRec::polypath`, `splits`, `idx`, `bounds`, `path` and `is_open` stay public fields.
  - These setters, `OutPt::new` and `ClipperBase::set_sides` panic, in release builds too, on an index that is
    not below `u32::MAX` (`NONE` included) and then leave the value(s) unchanged; `set_sides` also panics when
    `outrec_idx` is outside `outrec_list`.
- `Active::next_at_top()` and `set_next_at_top()` are new (the C++ NextAtTop link; 1.3 had no such field).
- `Active::next_in_ael` moved to `ClipperBase::ael_next`, of the new public type `AelNext`, which holds one
  link slot for each element of `active_arena`: read edge `e`'s right neighbour with `base.ael_next.get(e)` and
  link it with `base.ael_next.set(e, Some(next))`. Create edges with `ClipperBase::new_active()`, which adds
  the slot (and reuses retired slots); code that pushes onto `active_arena` itself must call
  `base.ael_next.push()` once for each `Active` it pushes, as `get` and `set` panic on an edge without a slot.
- `Active::next_in_sel`, `prev_in_sel` and `jump` are removed, with no replacement (the links of the
  horizontal stack and of the intersection sort). `ClipperBase::sel`, the stack of horizontal edges, is a
  `Vec<usize>` (it was an `Option<usize>` heading a list linked through `next_in_sel`): its top is
  `base.sel.last().copied()`, and `push_horz` and `pop_horz` work as before.
- `engine_fns::get_maxima_pair(&edges[i], &edges)` is now
  `get_maxima_pair(i, &base.active_arena, &base.ael_next)`, and
  `engine_fns::edges_adjacent_in_ael(&inode, &edges)` is now
  `edges_adjacent_in_ael(&inode, &base.active_arena, &base.ael_next)`.
- `engine_fns::extract_from_sel` and `engine_fns::insert1_before2_in_sel`, also re-exported at the crate root,
  are removed, with no replacement (sweep internals).
- `engine_fns::point_count` returns `usize` (was `i32`): change the receiving type or convert with
  `i32::try_from`.
- `Active`, `OutPt` and `OutRec` have private fields, so struct literals (including struct-update syntax) and
  exhaustive patterns no longer compile outside the crate: build them with `ClipperBase::new_active()` (or
  `Active::new()` / `Active::default()`), `OutPt::new(pt, outrec_idx)` and `OutRec::new(idx)`, and end
  patterns with `..`. `Active` is now `#[repr(C, align(64))]` with another field order; do not rely on its
  layout.
- `JoinWith` is `#[repr(u8)]` (was `#[repr(C)]`): 1 byte instead of 4. Code that relied on its size or C
  layout (FFI, transmute) must change.
- `Debug` output of `Active`, `OutPt` and `OutRec` prints the links above as raw `u32` values, `4294967295`
  for `None` and `NONE` (it printed `None` / `Some(i)`, and `NONE` as `usize::MAX`).
- Sizes on 64-bit targets, measured at 1.3.0 and now (plain / `using_z`): `Active` 184 / 200 → 128 / 128,
  `OutPt` 56 / 64 → 32 / 40, `OutRec` 192 / 192 → 144 / 144, `JoinWith` 4 → 1. On wasm32 the current sizes
  are `Active` 128 and `OutRec` 104 in both feature modes.
- `get_segment_intersect_pt` / `get_segment_intersect_pt_d` are deprecated (a build with `deny(deprecated)`
  fails): call `get_line_intersect_pt` / `get_line_intersect_pt_d`.
- `ToF64` and `FromF64` gained provided methods (`integer_value`, `sub_to_f64`, `add_to_f64`,
  `add_saturating`, `mul_to_f64`; `from_int64`): existing impls compile; a same-named method from another
  trait may now need a qualified call. Custom integer types override `integer_value` / `from_int64` (and the
  arithmetic ones) to be treated as integers.
- New inherent methods can take precedence over a same-named method of a downstream trait, without an
  ambiguity error (they do when the trait method takes `self` the same way, here `&mut self`): where an
  extension trait of yours gave `Rect64` a `scale_by(&mut self, f64) -> Rect64`, `r.scale_by(2.0)` now calls
  the new `Rect64::scale_by`, which returns `()` (a type error if the result is used, a silent change of which
  code runs if it is not). Call yours as `YourTrait::scale_by(&mut r, 2.0)`. The new inherent methods are:
  `Rect64::scale_by` (`Rect<i64>` only; `RectD` has none); `Point::negate_in_place`; `Clipper64`, `ClipperD`
  and `ClipperBase::add_reuseable_data`; `Clipper64` and `ClipperD::pip_index_threshold`,
  `set_pip_index_threshold` and (`using_z`) `clear_z_callback`; `ClipperOffset::clamp_to_range`,
  `set_clamp_to_range`, `non_negative_input`, `set_non_negative_input` and (`using_z`) `clear_z_callback`;
  `PolyTreeD::area_of`; and the engine accessors above (`Active::next_at_top`, `prev_in_ael` and their
  setters; `OutPt::next`, `prev`, `outrec`, `horz`, their setters and `swap_links`; `OutRec::owner`,
  `front_edge`, `back_edge`, `pts`, `recursive_split` and their setters). The same rule applies to the
  existing `Point::negate` where its bound newly holds: for a coordinate type with `Copy` and `Neg` but not
  `Num` (1.3 accepted such a `Point` built with a struct literal), `point.negate()` now calls the inherent
  method, which returns a `Point`, instead of a `negate` of your trait; call yours as
  `YourTrait::negate(point)`.
- New implementations of std traits for 1.3 types: `Default` for `ClipperD` and `ClipperOffset`; `Mul<f64>`
  for `Point<T>` where `T: Copy + ToF64 + FromF64` (`Point64` and `PointD` among them); and `Neg` for
  `Point<T>`, now for every `T: Copy + Neg<Output = T>` (was `Num + Copy`). Where a trait of yours has a
  same-named item for such a type, a call that resolved to it in 1.3 can now fail or resolve differently:
  `Type::default()` for `ClipperD` or `ClipperOffset` is ambiguous (error E0034) whenever your trait is in
  scope (`Default` is in the prelude); where `std::ops::Mul` or `Neg` is imported, `point.mul(s)` or
  `point.neg()` is ambiguous if your method takes `self` by value, and calls the std method if yours takes
  `&self` (a type error if the result is used, a silent change of which code runs if it is not). Qualify the
  call: `<ClipperD as YourTrait>::default()`, `YourTrait::mul(point, s)` (with `&point` for a `&self`
  method). The other new trait implementations are on new types, or of the new sealed `BoundsSource`, which
  has no methods.
- New names at the crate root (`rdp`, `round_to_int64`, `multiply_i64`, `compare_products`, `Int128Parts`,
  `AelNext`, `BoundsSource`, `ReuseableDataContainer64`, `INVALID_RECT64`, `INVALID_RECTD`,
  `get_line_intersect_pt(_d)`) can make a name ambiguous where another glob import provides it too: import
  that name by path.
- Not a source break: `ClipperOffset` lost its private solution member.

The high-level API (`Clipper64`, `ClipperD`, `ClipperOffset`, the free functions, rect clipping, Minkowski,
triangulation) keeps its signatures apart from the items above.

### Behaviour changes

Same source, different result; all follow C++ 3.0.0 unless stated:

- Clipping output can differ from 1.3 in path order, start vertex, vertices and PolyTree nesting (stable sort
  of intersections, rounding and snapping of crossings, twisted-loop handling, the nesting fixes above).
  Coordinates are subtracted as integers before they become f64 (`get_line_intersect_pt` and the cross and
  dot products then multiply the differences in f64); `is_collinear` and `cross_product_sign` multiply as
  integers (128-bit). Do not compare against stored 1.3 output.
- Offsetting: outer paths come out positively wound whatever the input orientation (unless
  `reverse_solution`).
- Offsetting: an empty group in front of a clockwise polygon no longer empties the solution. For an empty path
  added first and then a clockwise 100x100 square (miter, +10), 1.3 returned no paths; now one positive
  120x120 square.
- Offsetting now uses containment and group orientation to tell holes, islands and independent outer rings
  apart. A hole that no outer encloses (a stray hole), in a group with mixed winding, is discarded, also for
  |delta| < 0.5. For example, a 300x300 positive outer and a centered 100x100 negative inner added as separate
  groups gave a miter +10 area of 88,000 in 1.3 (or empty output with the inner added first); both orders now
  give 96,000. Callers that relied on the old result should check their grouping and containment.
- `inflate_paths_64`/`_d` with delta == 0 no longer return a copy of the input; they run the offsetter like
  any delta.
- `ClipperOffset` with |delta| < 0.5: open paths give nothing (they were copied and unioned as polygons);
  closed paths are still copied and unioned, with the winding and stray-hole rules above.
- Offsetting out of range (huge or NaN delta, too many arc steps, miters or coordinates beyond the coordinate
  range) fails with `RANGE_ERROR_I` (`error_code() == 64`) and empty output; `set_clamp_to_range(true)` clamps
  instead (a NaN delta still fails).
- Delta callbacks see the normals of the current path (two single-point paths beside a square saw normals of
  length 0 and 4, now 1 and 1). Under `using_z`, a point made where a join crosses gets its z from the z
  callback (the crossing-join fixture's point (2,2) changed from z = 5687 to z = 2397).
- `ClipperOffset::execute` writes into the caller's `Paths64`: after a caught callback panic it can hold
  partial output.
- `Clipper64::execute_tree`, `ClipperD::execute` and `ClipperD::execute_tree` leave the caller's outputs
  untouched when the sweep fails (they used to clear them first).
- `ClipperBase` / `Clipper64` / `ClipperD` `clear()` frees the vertex storage and no longer resets the success
  flag. `Clipper64::execute`, `Clipper64::execute_tree`, `ClipperD::execute` and `ClipperD::execute_tree` end
  by releasing the active, output-point and output-record arenas (in 1.3 they kept their capacity). The raw
  `ClipperBase::execute_internal` keeps them: its caller must call `clean_up()` before the base executes again,
  or the earlier output records are built into the new result.
- `RectClip64` (`RectClip64::execute`, `rect_clip_64`, `rect_clip_path_64` and the PathD versions) can return
  a polygon of one vertex, as C++ 3.0.0 does (clipper.rectclip.cpp `GetPath` rejects only a ring that is
  degenerate before its collinear points are removed): for the rect (0,0,8,8) and the path
  (7,3),(9,4),(7,-2),(16,14), in integer coordinates, or as PathD with precision 0, 1.3 returned two
  triangles, [(8,1),(7,0),(8,0)] and [(8,4),(7,3),(8,3)], and 3.0.0 returns [[(8,4)]]. The PathD versions take
  the precision as an argument (C++ defaults it to 2): at precision 2 the same input still gives two
  triangles, [(8,1),(7.67,0),(8,0)] and [(8,4.22),(7,3),(8,3.5)] (1.3 had 7.66 for 7.67). Code that assumes
  every returned polygon has at least three vertices must check. Under `using_z` the point keeps its z when it
  is an original vertex, and has z 0 when it is a crossing with the rectangle, as (8,4) is, like every
  crossing. Line clipping (`RectClipLines64`, `rect_clip_lines_64`) still returns pieces of at least two
  points; its crossings are rounded like all others (this path gives [(7,3),(8,4)] and [(8,1),(8,0)]; 1.3
  gave [(7,3),(8,3)] and [(8,1),(7,0)]).
- Engine helpers: `get_clean_path` keeps the diagonal middle vertex of a ring like (0,0),(1,1),(2,2),(2,0) (it
  returned three points); adding an empty batch of open subjects sets `has_open_paths`.
- `poly_tree_to_paths64`/`_d` keep empty non-root polygons.
- `PolyTreeD::clear` keeps the tree's scale and root polygon (it reset them to 1.0 and empty); use
  `PolyTreeD::new()` for a fresh root.
- Ellipse: with automatic step selection (steps <= 2) a tiny radius gives one point (it gave none); a NaN
  radius gives an empty path; `ellipse_point64` and `ellipse_rect64` also give an empty path where a point
  falls outside the coordinate range (the PointD ellipses do not check the range).
- `simplify_path` / `simplify_paths`: where a squared distance is NaN (PathD coordinates whose differences
  underflow or overflow when squared), the vertex scan stops as in C++ (it went on past it). For the open path
  (0,0),(s,0),(s,s),(0,s) with s = 1e-200 and epsilon 0, 1.3 returned all four points; now [(0,0),(0,s)]. The
  NaN scan change affects floating-point paths. Integer simplification can also change at large coordinates
  because differences are now taken before conversion to f64: the open Path64 (B,B),(B+1,B),(B+1,B+1),(B,B+1)
  with B = 2^53 and epsilon 0 gave the two endpoints in 1.3 and now keeps all four, as C++ does.
- `minkowski_sum_d` / `minkowski_diff_d` scale by 10^decimal_places computed as C++ `pow(10, n)` with the
  platform's pow (1.3 used repeated multiplication). Which n differ depends on that pow: measured on Apple
  libm, one ULP for 18 of the n in -50..50 and none in -22..32; on glibc also at n = +23. A triangle
  (0,0),(5e22,0),(0,5e22) along the open path (0,0),(2e23,0) at decimal_places -23 gives no paths (1.3: one
  five-vertex path; same on Apple libm, glibc and the Windows UCRT); on glibc a triangle
  (0,0),(5e-24,0),(0,5e-24) along (0,0),(2e-23,0) at decimal_places 23 now gives one five-vertex path (1.3:
  none). Coordinates rescaled at such n can differ by one ULP. `SvgWriter`'s precision also takes any `i32`
  and now scales the same way. The clipping, inflation, rectangle-clipping and trimming functions use
  precisions from -8 through 8 and triangulation clamps to 0 through 8; the old and new powers agree
  throughout those ranges on Apple libm and glibc.
- Area and other helpers compute in the source precision: a unit square translated to (1e9, 1e9) has area +1
  or -1 by orientation (it was 0), and f32 subtraction rounds in f32.
- `scale_rect` integer → integer truncates (it rounded). `transform_path` integer → integer is exact above
  2^53.
- Floating unary minus / `negate()` is a true negation: -(+0.0) is -0.0.
- `get_line_intersect_pt` (formerly `get_segment_intersect_pt`): interior crossings are rounded, not
  truncated, and integer crossings may snap to a nearby segment end (the conditions are under
  [What 3.0.0 ports](#what-300-ports)).
- `round_to_int64` converts NaN and out-of-range values as the Clang-built C++ binary of the target does:
  `INT64_MIN` on x86-64, i686 and wasm32 without nontrapping-fptoint; saturating (NaN → 0) on arm64 and on
  wasm32 with nontrapping-fptoint. On other targets C++ is undefined and Rust saturates (on riscv64, for
  example, C++ gave `INT64_MAX` for NaN and Rust gives 0). On Rust 1.77 and 1.78, a wasm32 build that enables
  nontrapping-fptoint explicitly must also pass `--cfg target_feature="nontrapping-fptoint"` (see the crate
  documentation). `get_line_intersect_pt` and the integral `get_closest_point_on_segment` round through
  `round_to_int64` too. `<i64 as FromF64>::from_f64` (`scale_path`, `scale_rect`, `transform_path`,
  `translate_point`, `Point * f64`) saturates on every target (NaN → 0).
- The crate requires the default floating-point environment (round-to-nearest, ties-to-even, exceptions
  disabled); C++ `RoundToInt64` honours the current rounding mode, Rust cannot.
- `nearbyint_f64` returns infinities unchanged (it gave NaN).
- `Rect` intersects / union pick operands as `std::min` / `std::max` do (NaN and signed-zero ties).
- `utils::file_io` test loader: reads non-UTF-8 lines; a number outside `i64` ends the path instead of
  overflowing; `SOL_AREA` / `SOL_COUNT` are read at fixed byte offsets as in C++ (a space after the colon, and
  a malformed value resets to 0).
- One engine execution may use at most `u32::MAX` slots per arena (output points, output records, active
  edges, pending horizontal segments) and panics with "Clipper arena full" beyond; C++ has no such limit on
  64-bit targets. It takes over 100 GiB of output points to reach.
- `CLIPPER2_VERSION` is "3.0.0" (was "1.5.4").

### Changed test expectations

Relative to 1.3; each new value is the C++ output at the commit that changed it.

Expectations present in 1.3.0 (`b4c1457`) that changed:

- `tests/data/Polygons.txt`: 19 stored expectations, as upstream changed them (the file is byte-identical to
  C++ 3.0.0's); the harness is now as strict as C++ (no allowance of up to 10 failures).
- Polygon case 37 (difference, even-odd; `src/engine_tests.rs` `test_polygon_case_37_difference_evenodd`):
  2 → 3 output paths.
- Offset orientation (C++ `64a9ecc`): `test_offsetting_orientation1` (solution positive whatever the subject;
  1.3 asserted the subject's orientation), `test_offsetting_orientation2` (`reverse_solution` gives a negative
  solution), `test_offsets9_issue_733` (clockwise subject now positive, `reverse_solution` negative),
  `offset_tests.rs` `test_offset_orientation_negative` (now the exact positive path).
- TestOffsets13: the area with the extra single point is 138 (was 122): the point becomes its own 4x4 square.
- Shortcut hashes: `test_shortcut_random_polygons` (Union, Intersection and Xor hashes; lengths unchanged; C++
  `733d8da`) and `test_shortcut_offsets_of_rings` at delta -80 (hash; length 181 unchanged; C++ `8b2458b`).

Regression pins added during the sync (not in 1.3.0) and revised as later upstream commits changed the
output. The old values below were taken during the sync, not from 1.3, and do not tell what 1.3 returned for
the same input, except where an entry says so:

- `test_offsets_empty_group_orientation` (= C++ TestOffsetsEmptyGroupOrientation, TestOffsets.cpp:788-798; an
  empty group, then a clockwise 100x100 square, miter +10): 1.3 returned no paths (area 0); during the sync
  -14400; now +14400.
- `build_intersect_list_finds_every_crossing_in_a_pinned_order` (hash; C++ `733d8da`).
- One nesting parity fixture: `test_cpp_parity_clean_path_drops_only_axis_aligned_runs`, where the ring
  35,10 34,10 38,17 45,10 moves from a top-level outer to the second hole of the first outer (C++ `a0871ca`);
  the old tree is still asserted for the same input shifted by 2^45 in x.
- Smaller pins from C++ `733d8da`: `test_cpp_parity_check_split_owner_cyclic_splits` (expected tree), one
  vertex of pip-threshold case 0 in `tests/test_cpp_polytree.rs` (x 3483451 → 3483452), and the input of
  `test_panic_during_building_keeps_emitted_paths` (its z callback now panics at call 9).

## Behaviour kept

- Triangulation (`triangulate_64`, `triangulate_d`, `TriangulateResult`) stays. Upstream removed it in 3.0.0
  (commit `1d16960`); the crate keeps its port as a Rust extension. The port follows
  clipper.triangulation.cpp as of upstream commit `4da1564` (version string 2.0.1), the module's last revision
  before `1d16960`, including the #1055/#1056 fixes of `6a36be1`; the `Clipper2_2.0.1` tag (`21ebba0`)
  predates those fixes. Its tests and `tests/data/Triangulation.txt` are unchanged from 1.3, and pass.
- `ClipperBase::build_path64` stays public and unchanged.
- StripeIndex stays crate-private (public in C++); the C export header (clipper.export.h) and the
  `CLIPPER2_HI_PRECISION` build are not provided.

## Performance against C++ 3.0.0

Machine and method: Apple M4 Max (arm64, macOS), Rust release build (LTO, one codegen unit) and C++ 3.0.0
built with `clang++ -O3 -ffp-contract=off -DNDEBUG`; the same 16 workloads in both languages (the C++ test
data files and generated rings, lines and random polygons), output checksums equal in every run.

Medians in milliseconds of 7 rounds, each the best of 3 runs (the tree after the performance batch, measured
before the last correctness fixes to simplification, decimal scaling and line clipping; see the final-tree
check below):

| Workload | C++ | Rust | Rust/C++ | C++ (Z) | Rust (Z) | Rust/C++ (Z) |
|---|---:|---:|---:|---:|---:|---:|
| subtract_file_paths | 32.252 | 31.756 | 0.98 | 31.982 | 33.293 | 1.04 |
| subtract_file_tree | 32.323 | 32.770 | 1.01 | 34.297 | 35.037 | 1.02 |
| inflate_file_round | 282.494 | 288.850 | 1.02 | 287.368 | 298.378 | 1.04 |
| inflate_file_miter | 149.216 | 154.634 | 1.04 | 150.788 | 159.579 | 1.06 |
| inflate_file_union_tree | 284.720 | 268.659 | 0.94 | 306.411 | 320.658 | 1.05 |
| random1000_intersection | 32.786 | 32.492 | 0.99 | 33.863 | 31.551 | 0.93 |
| random1000_union | 30.975 | 30.020 | 0.97 | 31.611 | 28.916 | 0.91 |
| random3000_xor_evenodd | 1470.779 | 1413.107 | 0.96 | 1524.014 | 1594.078 | 1.05 |
| disjoint_rings_union | 11.447 | 12.093 | 1.06 | 11.629 | 12.625 | 1.09 |
| disjoint_rings_tree | 11.822 | 12.483 | 1.06 | 12.066 | 13.085 | 1.08 |
| rings_offset_round | 87.270 | 94.489 | 1.08 | 89.511 | 95.847 | 1.07 |
| rings_offset_miter_neg | 56.539 | 60.662 | 1.07 | 57.582 | 62.159 | 1.08 |
| open_lines_offset_round | 4686.913 | 1906.618 | 0.41 | 4788.636 | 1936.780 | 0.40 |
| rectclip_rings | 0.165 | 0.149 | 0.90 | 0.182 | 0.160 | 0.88 |
| simplify_rings | 0.569 | 0.466 | 0.82 | 0.598 | 0.513 | 0.86 |
| polygons_txt_all_x20 | 164.457 | 184.919 | 1.12 | 170.792 | 189.533 | 1.11 |

Without `using_z` the median ratio is 1.00 (8 of 16 workloads faster than C++); with `using_z` it is 1.04
(5 of 16 faster). An independent review run on the same machine model reproduced the plain median ratio
within about 2% (1.02 against 1.00).

A second, separate run of the same pre-fix tree (the P3 baseline: the tree a later performance candidate was
measured against, which was then reverted): same machine model and workloads, 7 alternating rounds, each the
best of 5 runs, medians in milliseconds; load averages 2.1-9.7 plain, 2.1-4.7 Z.

| Workload | C++ | Rust | Rust/C++ | C++ (Z) | Rust (Z) | Rust/C++ (Z) |
|---|---:|---:|---:|---:|---:|---:|
| subtract_file_paths | 30.224 | 31.384 | 1.04 | 30.813 | 32.371 | 1.05 |
| subtract_file_tree | 31.290 | 32.724 | 1.05 | 32.097 | 33.810 | 1.05 |
| inflate_file_round | 277.430 | 289.116 | 1.04 | 281.673 | 293.527 | 1.04 |
| inflate_file_miter | 144.777 | 153.214 | 1.06 | 147.454 | 156.017 | 1.06 |
| inflate_file_union_tree | 265.731 | 266.600 | 1.00 | 284.183 | 296.653 | 1.04 |
| random1000_intersection | 32.370 | 32.011 | 0.99 | 33.258 | 31.078 | 0.93 |
| random1000_union | 30.436 | 29.746 | 0.98 | 31.202 | 28.646 | 0.92 |
| random3000_xor_evenodd | 1408.780 | 1384.489 | 0.98 | 1419.800 | 1453.915 | 1.02 |
| disjoint_rings_union | 11.242 | 11.916 | 1.06 | 11.427 | 12.223 | 1.07 |
| disjoint_rings_tree | 11.665 | 12.306 | 1.05 | 11.865 | 12.681 | 1.07 |
| rings_offset_round | 85.576 | 91.812 | 1.07 | 85.007 | 92.670 | 1.09 |
| rings_offset_miter_neg | 55.122 | 59.097 | 1.07 | 56.087 | 59.899 | 1.07 |
| open_lines_offset_round | 4549.382 | 1875.061 | 0.41 | 4594.526 | 1911.034 | 0.42 |
| rectclip_rings | 0.148 | 0.138 | 0.93 | 0.166 | 0.147 | 0.89 |
| simplify_rings | 0.566 | 0.440 | 0.78 | 0.577 | 0.499 | 0.86 |
| polygons_txt_all_x20 | 163.865 | 182.642 | 1.11 | 168.983 | 184.585 | 1.09 |

Median ratio 1.04 without `using_z` (6 of 16 workloads faster than C++) and 1.05 with `using_z` (5 of 16
faster). The two runs give medians of 1.00-1.04 plain and 1.04-1.05 with `using_z`.

A plain run of the final tree (5 alternating rounds, each the best of 5, run to check that the last
correctness fixes cost no time) gave a median Rust/C++ of 1.04 (6 of 16 faster, from 0.42 to 1.12), with no
workload more than 0.7% slower than the pre-fix tree.

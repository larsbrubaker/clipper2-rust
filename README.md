# Clipper2 Rust

A Polygon <a href="https://en.wikipedia.org/wiki/Clipping_(computer_graphics)">Clipping</a> and <a href="https://en.wikipedia.org/wiki/Parallel_curve">Offsetting</a> library — a complete, pure Rust port of the [Clipper2 C++ library](https://github.com/PolyClipping/Clipper2), created by [Angus Johnson](https://www.angusj.com) and now maintained by Seth Hillbrand. Crate 2.0 ports Clipper2 C++ 3.0.0 with the fixes upstream has made since (up to commit [`c9ed35b`](https://github.com/PolyClipping/Clipper2/commit/c9ed35b)).

[![crates.io](https://img.shields.io/crates/v/clipper2-rust.svg)](https://crates.io/crates/clipper2-rust)
[![docs.rs](https://docs.rs/clipper2-rust/badge.svg)](https://docs.rs/clipper2-rust)
[![License](https://img.shields.io/badge/License-Boost_1.0-lightblue.svg)](https://www.boost.org/LICENSE_1_0.txt)
[![Live Demo](https://img.shields.io/badge/Live_Demo-Interactive-blue)](https://larsbrubaker.github.io/clipper2-rust/)

## Support the Project

Clipper2 Rust is open-source and free to use, maintained in spare time as a labor of love. Friends James Smith and Dan Ruskin help out from time to time too.

If you find it useful, here are a few ways to help keep development going:

- **Star the repo:** Costs nothing and helps others find the project.
- **Report issues:** [Open an issue](https://github.com/larsbrubaker/clipper2-rust/issues) for bugs or feature ideas.
- **Contribute:** PRs welcome — open an issue first to discuss larger changes.

> Part of the [rust-apps](https://github.com/larsbrubaker/rust-apps) suite — a collection of Rust graphics and geometry libraries by Lars Brubaker.

## Interactive Demo

**[Try it in your browser — no installation required](https://larsbrubaker.github.io/clipper2-rust/)**

[![Demo Screenshot](docs/demo-screenshot.png)](https://larsbrubaker.github.io/clipper2-rust/)

9 interactive pages running entirely via WebAssembly: boolean operations, fill rules, path offsetting, rectangle clipping, Minkowski operations, path simplification, PolyTree visualization, triangulation, and utilities. On the boolean operations page you drag the shapes; on the offsetting, Minkowski, triangulation and utilities pages, their vertices; on the rectangle clipping page, the clipping rectangle (its body or an edge); on the simplification page you draw a path freehand.

## Status: Complete

This port is **feature-complete** — it ports Clipper2 C++ 3.0.0, and its clipping, PolyTree and offsetting output has been verified against that C++ implementation (in the default floating-point environment described below). It keeps triangulation, which C++ 3.0.0 removed, and has no counterpart of the C++ `CLIPPER2_HI_PRECISION` build or C export header.

- **716 tests** (495 unit + 215 integration + 6 doc tests), all passing, 0 ignored; 748 with the `using_z` feature, 723 with the `geo` feature
- **Every C++ 3.0.0 test ported** with the C++ expected values and tolerances, except what tests things the crate does not have: the C export header, the `CLIPPER2_HI_PRECISION` build, and the parts of three tests that need other floating-point rounding modes, floating-point exception flags or `int32` coordinates (the random-paths test replays the C++ test binary's random inputs from a data file)
- **Identical output, checked by `cargo test`**: `tests/test_cpp_parity.rs` runs 14,911 cases (boolean operations with every clip type and fill rule, open paths, PolyTrees, `ClipperD`, rings nested and split up to 3,000 deep, offsetting with every join and end type, rectangle clipping, simplification and Minkowski sums) and compares every output path with what the C++ library returned, including the order of paths, their start points and their orientation. In 411 of them the crate keeps a small input triangle that C++ loses ([PolyClipping/Clipper2#27](https://github.com/PolyClipping/Clipper2/issues/27)); those are compared with the crate's own output, pinned in `tests/data/cpp_parity/ahead_of_cpp.pinned`. `tests/cpp_parity/regenerate.sh` rebuilds the C++ results from upstream
- **No stack overflow from deep input**: nothing in the crate calls itself to a depth the input decides. PolyTree nesting, the PolyTree walks and Ramer-Douglas-Peucker, which recurse in C++, run on a 128 KiB stack in the tests with rings nested thousands deep and trees 100,000 deep
- **5 examples** demonstrating clipping, offsetting, rectangle clipping, z-callbacks, and benchmarking
- **7 Criterion benchmarks** covering boolean ops, offsetting, rect clipping, and simplification

Crate 2.0 changes output relative to 1.3: for example, offset outer paths are now wound positively unless `reverse_solution` is set, intersection points are rounded rather than truncated, and rectangle clipping can return a polygon of a single point. The engine's working types (`Active`, `OutPt`, `OutRec`, `ClipperBase`) are no longer public. The [`migration`](https://docs.rs/clipper2-rust/latest/clipper2_rust/migration/index.html) module of the documentation lists every change and how to adapt.

### Performance

On 16 workloads timed in both languages (an Apple M4 Max, release builds of the Rust crate and of C++ 3.0.0 with Clang; medians of 7 rounds, each the best of 3 runs; identical output checksums), the Rust/C++ time ratio had a median of 1.00 and ranged from 0.41 (offsetting many open lines) to 1.12 (all of Polygons.txt, 20 times); with `using_z` the median was 1.04.

## Overview

The **Clipper2** library performs **intersection**, **union**, **difference** and **XOR** boolean operations on both simple and complex polygons. It also performs polygon **offsetting/inflating**.

This is a pure Rust port of the original [Clipper2 C++ library](https://github.com/PolyClipping/Clipper2), with the same geometric output where verified (see Status; given the default floating-point environment below), while leveraging Rust's memory safety guarantees. It also keeps triangulation, which C++ 3.0.0 removed, and has no high-precision build. Errors are reported differently: where C++ (built with exceptions, the default) throws `Clipper2Exception`, Rust returns without unwinding; what it returns, and whether it sets an error code, depends on the function. For example, `scale_path` of `[(1,2)]` with `scale_x = 0` sets error code 2 and returns `[(1,2)]`, where C++ sets 2 and throws.

This port was created by [MatterHackers](https://www.matterhackers.com) using [Claude](https://www.anthropic.com/claude) by Anthropic.

## Features

- **Boolean Operations**: Intersection, Union, Difference, XOR on both simple and complex polygons
- **Polygon Offsetting**: Inflate/deflate polygons with Miter, Square, Bevel, and Round join types
- **Rectangle Clipping**: High-performance rectangular clipping
- **Minkowski Sum/Difference**: Geometric Minkowski operations on polygons
- **Path Simplification**: Reduce polygon complexity while preserving shape (Ramer-Douglas-Peucker)
- **Multiple Precision**: Integer (`i64`) and floating-point (`f64`) coordinate support
- **Triangulation**: Constrained triangulation with holes and optional Delaunay edge refinement — a Rust extension: ported from the C++ module as of upstream commit `4da1564` (version 2.0.1, its last revision before removal) and kept, although C++ 3.0.0 removed it, so its results can't be checked against the C++ version the rest of the crate ports
- **PolyTree Structure**: Hierarchical representation of polygon parent/child/hole relationships
- **Face Extraction**: `poly_tree_to_faces64` flattens a `PolyTree64` into `PolyFace64` solid faces, each owning its immediate holes
- **Z Coordinates** (optional `using_z` feature): mirrors the C++ `USINGZ` build — adds a `z` field to points, z-callbacks on `Clipper64`/`ClipperD`/`ClipperOffset`, and z-preservation through clipping and offsetting
- **geo Interop** (optional `geo` feature): converts `geo-types` coordinates, line strings, polygons and multi polygons to Clipper paths, and `PolyTree64`/`PolyTreeD` results back to a `MultiPolygon` with holes assigned. See the `clipper2_rust::geo` module docs
- **SVG Output**: Built-in SVG writer for visualization and debugging
- **100% Safe Rust**: Zero `unsafe` blocks — enforced at compile time with `#![forbid(unsafe_code)]`

### Floating-point environment

The crate requires the default floating-point environment (round-to-nearest, ties-to-even; exceptions disabled) whenever Rust code runs, including on return from native callbacks. Unlike C++ Clipper2, whose rounding honours the current rounding mode, Rust assumes this environment, and running it in another mode is undefined behaviour on hard-float targets. `round_to_int64` (which `get_line_intersect_pt` and integral `get_closest_point_on_segment` also use) saturates values outside the `i64` range and takes NaN to 0 on every target; C++ has no defined result there, and its binaries differ by platform. `FromF64::from_f64` for `i64` (used by `scale_path`, `scale_rect`, `transform_path`, `translate_point` and `Point * f64`) saturates on every target (NaN gives 0).

## Visual Examples

**Clipping**

![clipperB](https://user-images.githubusercontent.com/5280692/178123810-1719a1f5-25c3-4a9e-b419-e575ff056272.svg)

**Inflating (aka Offsetting)**

![rabbit](https://github.com/user-attachments/assets/a0f2f43c-f0a3-45ec-887d-d9ca34256088)
![rabbit_offset](https://github.com/user-attachments/assets/ca05688e-293f-4596-86ab-df529694e778)

## Documentation

Comprehensive documentation for the Clipper2 algorithms and API is available at:

<a href="https://www.angusj.com/clipper2/Docs/Overview.htm"><b>Clipper2 Documentation</b></a>

The Rust API follows the same structure and naming conventions (adapted to Rust idioms) as the original C++ library, so the upstream documentation serves as an excellent reference.

## Installation

This library is available on [crates.io](https://crates.io/crates/clipper2-rust).

## Quick Start

Add this to your `Cargo.toml`:

```toml
[dependencies]
clipper2-rust = "2.0"
```

### Boolean Operations

```rust
use clipper2_rust::core::FillRule;

let subject = vec![clipper2_rust::make_path64(&[100, 100, 300, 100, 300, 300, 100, 300])];
let clip = vec![clipper2_rust::make_path64(&[200, 200, 400, 200, 400, 400, 200, 400])];

let intersection = clipper2_rust::intersect_64(&subject, &clip, FillRule::NonZero);
let union = clipper2_rust::union_64(&subject, &clip, FillRule::NonZero);
let difference = clipper2_rust::difference_64(&subject, &clip, FillRule::NonZero);
let xor = clipper2_rust::xor_64(&subject, &clip, FillRule::NonZero);
```

### Triangulation

```rust
use clipper2_rust::{make_path64, triangulate_64, TriangulateResult};

// Positive-area outer boundary, negative-area hole (Cartesian Y upward).
let paths = vec![
    make_path64(&[0, 0, 100, 0, 100, 100, 0, 100]),
    make_path64(&[20, 20, 20, 80, 80, 80, 80, 20]),
];
let mut triangles = Vec::new();
assert_eq!(
    triangulate_64(&paths, &mut triangles, true),
    TriangulateResult::Success,
);
```

`triangulate_d` accepts floating-point paths with 0–8 decimal places of
precision. Input paths must not self-intersect; resolve intersections with a
boolean union first. The demo's Triangulation page includes both regression
cases from [Clipper2 issue #12](https://github.com/PolyClipping/Clipper2/issues/12).

### Polygon Offsetting

```rust
use clipper2_rust::offset::{JoinType, EndType};

let paths = vec![clipper2_rust::make_path64(&[0, 0, 100, 0, 100, 100, 0, 100])];
let inflated = clipper2_rust::inflate_paths_64(&paths, 10.0, JoinType::Round, EndType::Polygon, 2.0, 0.0);
```

### Rectangle Clipping

```rust
use clipper2_rust::core::Rect64;

let rect = Rect64::new(100, 100, 300, 300);
let paths = vec![clipper2_rust::make_path64(&[50, 50, 350, 50, 350, 350, 50, 350])];
let clipped = clipper2_rust::rect_clip_64(&rect, &paths);
```

## Architecture

### Coordinate Systems

The library supports two coordinate systems:

- **`Path64`/`Paths64`**: Integer coordinates using `i64` — recommended for precision
- **`PathD`/`PathsD`**: Floating-point coordinates using `f64` — convenient for external data

### Key Types

```rust
// Points
pub struct Point<T> {
    pub x: T,
    pub y: T,
    #[cfg(feature = "using_z")]
    pub z: ZType, // i64
}
pub type Point64 = Point<i64>;
pub type PointD = Point<f64>;

// Paths (polygons)
pub type Path64 = Vec<Point64>;
pub type PathD = Vec<PointD>;
pub type Paths64 = Vec<Path64>;
pub type PathsD = Vec<PathD>;

// Rectangles
pub struct Rect<T> { pub left: T, pub top: T, pub right: T, pub bottom: T }
pub type Rect64 = Rect<i64>;
pub type RectD = Rect<f64>;
```

Build points with `Point64::new(x, y)` (or `PointD::new`), which compiles with and without `using_z` (z is 0); a `Point64 { x, y }` literal needs a `z` under that feature.

## Examples

Run the included examples:

```bash
cargo run --example simple_clipping    # Boolean intersection with SVG output
cargo run --example inflate_paths      # Path offsetting demo
cargo run --example rect_clipping      # Rectangle clipping demo
cargo run --example benchmark_cli      # Performance benchmark
cargo run --example using_z --features using_z   # Z-callback demo
```

## Topology verification

CI runs `bash verification/check.sh --install-toolchain` on pushes to
main and on pull requests. The script verifies the pinned Verus archive
by SHA-256 and runs with `--no-cheating`. Cargo needs no proof dependencies.

The [production edge decisions](src/contribution.rs) are checked against
the Boolean membership on either side of a closed edge. The proof covers
all four fill rules, both operands, open-subject clipping, and the next
signed winding given a previous count and two unit directions. It assumes
nonzero closed-edge counts, normalized parity for region counts and a
representable next winding. Selecting neighboring edges in the sweep and
computing their geometry remain outside the proof.

[Polygon tree traversal](src/tree_depth.rs) checks the parent walk used by
both integer and floating-point trees. It returns the first root depth
when representable and rejects dangling links or cycles within the node
count. Holes have positive even depth. The parent callback must reflect
a stable array of links.

## Development

### Prerequisites

- Rust 1.88+ to build and run the tests of this repository (the locked
  dev-dependencies need it: `dhat` pulls in `backtrace` 0.3.77, `addr2line`
  0.27.1 and `gimli` 0.34.0)
- The library itself has a minimum supported Rust version of 1.77 (`rust-version`
  in `Cargo.toml`), which is what crates.io users need

### Building

```bash
cargo build
```

### Testing

```bash
cargo test                          # All tests
cargo test --features using_z       # 724 tests with using_z
cargo test --lib core::tests::     # Specific module
cargo test test_name -- --exact     # Specific test
cargo test --test test_clipper_reuse_allocs   # One allocation check
```

The six allocation checks (`tests/test_*_allocs.rs` and `tests/test_offset_unwind.rs`) measure heap allocations across
all threads, so they run without the test harness: test-name filters and libtest flags don't apply to them, and `cargo test`
runs each as a whole binary. Select one with `cargo test --test <name>`.

### Benchmarking

```bash
cargo bench
```

## Contributing

Contributions are welcome! Please note:

1. All functions must be **complete** — no `todo!()` or stubs
2. Tests required for all new functionality
3. Ported code must match C++ behavior; a fix for a C++ bug is welcome before upstream has it, with a test that shows the bug
4. Run `cargo test` and `cargo clippy` before submitting

## License

This project is licensed under the [Boost Software License 1.0](https://www.boost.org/LICENSE_1_0.txt), the same license as the original Clipper2 C++ library.

## Acknowledgments

- **[Angus Johnson](https://www.angusj.com)** — Author of the original [Clipper2](https://github.com/PolyClipping/Clipper2) library, which Seth Hillbrand now maintains
- **[MatterHackers](https://www.matterhackers.com)** — Developed this Rust port
- **[Claude](https://www.anthropic.com/claude) by Anthropic** — AI assistant used to perform the port

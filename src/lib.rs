#![forbid(unsafe_code)]

//! # clipper2-rust
//!
//! A pure Rust port of the [Clipper2](https://github.com/AngusJohnson/Clipper2) polygon
//! clipping and offsetting library by Angus Johnson.
//!
//! It ports Clipper2 C++ 3.0.0 (upstream commit `733d8da`): on the 5,717 cases of the
//! parity corpus (217 from the seven upstream fixture files, plus seeded random,
//! large-coordinate and `ClipperD` cases of clipping, PolyTree and offsetting) its output
//! equals that version's exactly, with and without `using_z`, on arm64 and x86-64.
//! Triangulation is a Rust extension: C++ 3.0.0 removed it.
//!
//! ## Features
//!
//! - **Boolean operations**: Intersection, Union, Difference, and XOR on polygons
//! - **Polygon offsetting**: Inflate/deflate with Miter, Square, Bevel, and Round joins
//! - **Rectangle clipping**: High-performance rectangular clipping
//! - **Minkowski sum/difference**: Geometric Minkowski operations
//! - **Triangulation**: Constrained Delaunay triangulation with holes (ported from the
//!   C++ module as of upstream commit `4da1564`, version 2.0.1; kept although upstream
//!   removed it in 3.0.0)
//! - **Path simplification**: Ramer-Douglas-Peucker and Clipper2's simplification
//! - **PolyTree**: Hierarchical parent/child/hole polygon representation
//! - **Dual precision**: Integer (`i64`) and floating-point (`f64`) coordinate support
//!
//! ## Quick Start
//!
//! ```rust
//! use clipper2_rust::core::FillRule;
//!
//! let subject = vec![clipper2_rust::make_path64(&[100, 100, 300, 100, 300, 300, 100, 300])];
//! let clip = vec![clipper2_rust::make_path64(&[200, 200, 400, 200, 400, 400, 200, 400])];
//!
//! let result = clipper2_rust::intersect_64(&subject, &clip, FillRule::NonZero);
//! ```
//!
//! ## Floating-Point Environment
//!
//! This crate requires the default floating-point environment (round-to-nearest,
//! ties-to-even; exceptions disabled) on every entry and re-entry into Rust
//! code, including returns from native callbacks, on every target. On
//! hard-float targets, calling into Rust with another mode active (e.g.
//! `FE_DOWNWARD` set by a native host) violates Rust's runtime assumptions and
//! is undefined behaviour per the
//! [Rust Reference](https://doc.rust-lang.org/nightly/reference/behavior-considered-undefined.html#r-undefined.runtime),
//! not merely unspecified rounding. Native hosts must restore `FE_TONEAREST`
//! first, and one that enabled floating-point exceptions must disable them
//! again. This differs from C++ Clipper2, whose `RoundToInt64` honours the
//! current mode.
//!
//! On the measured builds (x86-64, i686, arm64, and wasm32 with and without
//! `nontrapping-fptoint`), [`core::round_to_int64`] converts NaN and out-of-range values
//! as the Clang-built C++ binaries do. Its docs cover other targets, where the C++ result
//! is undefined and Rust saturates by choice: on riscv64, for example, C++ returned
//! `INT64_MAX` for NaN and Rust gives 0.
//!
//! On Rust 1.77 and 1.78, a wasm32 build that enables
//! `nontrapping-fptoint` explicitly must also pass the matching `cfg`:
//! `RUSTFLAGS='-Ctarget-feature=+nontrapping-fptoint --cfg target_feature="nontrapping-fptoint"'`.
//! Rust 1.79 and later need only the `-Ctarget-feature` flag.
//!
//! ## Arena limit
//!
//! The clipping engine links its working nodes by 32-bit index, so one execution
//! may use at most 4,294,967,295 (`u32::MAX`) slots in each of its arenas: output
//! points and output records (every one made during the execution, including those
//! later unlinked), simultaneously active edges, and horizontal segments pending
//! at one scanline. Asking for one more panics with `Clipper arena full`, in every
//! build. `Clipper64`, `ClipperD`, `ClipperOffset` and the free functions that use
//! them execute under a guard that cleans up while unwinding, so a clipper keeps
//! its paths and stays usable; with `panic = "abort"` the process ends. The raw
//! [`engine::ClipperBase::execute_internal`] has no such guard: its caller cleans
//! up before any further execution, and the output points and records of raw
//! executions count together until then. C++ Clipper2 links by pointer and
//! has no such limit on 64-bit targets. Reaching it takes over 100 GiB for output
//! points alone, so 32-bit targets run out of memory first.
//!
//! ## Coordinate Systems
//!
//! - [`Path64`] / [`Paths64`]: Integer coordinates (`i64`) — recommended for precision
//! - [`PathD`] / [`PathsD`]: Floating-point coordinates (`f64`) — convenient for external data

pub mod core;
pub mod engine;
pub mod engine_fns;
pub mod engine_public;
pub mod rectclip;
pub mod triangulation;
pub mod version;

#[cfg(feature = "geo")]
pub mod geo;

pub mod clipper;
pub mod minkowski;
pub mod offset;
mod offset_orientation;
mod stripe_index;
pub mod utils;

pub use clipper::*;
pub use core::*;
pub use engine::*;
pub use engine_fns::*;
pub use engine_public::*;
pub use minkowski::*;
pub use offset::*;
pub use rectclip::*;
pub use triangulation::*;
pub use version::*;

// Include using_z feature tests from separate file
#[cfg(all(test, feature = "using_z"))]
#[path = "using_z_tests.rs"]
mod using_z_tests;

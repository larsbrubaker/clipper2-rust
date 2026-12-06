// The convenience functions allocate no more than driving Clipper64 by hand does:
// they reserve nothing from the raw input size, which on a bounded heap (wasm32)
// ran out of memory on inputs the clipper itself finishes.
//
// Only the allocator sees this, so this file installs dhat's. It runs its one
// check from `main` with no test harness (Cargo.toml), because the
// figures cover every thread, and libtest's own threads allocate while a test runs.

#![forbid(unsafe_code)]

use clipper2_rust::*;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// A square whose first vertex is repeated up to `len` vertices
fn repeated_square(len: usize) -> Paths64 {
    let mut path = vec![Point64::new(0, 0); len - 3];
    path.extend([
        Point64::new(10, 0),
        Point64::new(10, 10),
        Point64::new(0, 10),
    ]);
    vec![path]
}

fn peak(run: impl FnOnce() -> Paths64) -> usize {
    let _profiler = dhat::Profiler::builder().testing().build();
    assert_eq!(run().len(), 1);
    dhat::HeapStats::get().max_bytes
}

fn test_intersect_peaks_no_higher_than_the_clipper() {
    let (subjects, clips) = (repeated_square(15_000), repeated_square(7_500));
    let direct = peak(|| {
        let mut clipper = Clipper64::new();
        clipper.add_subject(&subjects);
        clipper.add_clip(&clips);
        let mut solution = Paths64::new();
        assert!(clipper.execute(
            ClipType::Intersection,
            FillRule::NonZero,
            &mut solution,
            None
        ));
        solution
    });
    let wrapper = peak(|| intersect_64(&subjects, &clips, FillRule::NonZero));
    assert_eq!(wrapper, direct);
}

fn main() {
    test_intersect_peaks_no_higher_than_the_clipper();
}

// A cleared clipper has given its vertices back, as C++ has, so adding paths again
// allocates the vertex array and nothing else.
//
// Only the allocator sees this, so this file installs dhat's and counts blocks. It
// runs its one check from `main` with no test harness (Cargo.toml), because
// the counts cover every thread, and libtest's own threads allocate while
// a test runs.

#![forbid(unsafe_code)]

use clipper2_rust::*;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

const CYCLES: u64 = 100;

fn test_refilling_a_cleared_clipper_allocates_only_the_vertices() {
    let square = vec![make_path64(&[0, 0, 20, 0, 20, 20, 0, 20])];
    let mut clipper = Clipper64::new();
    let mut solution = Paths64::new();
    clipper.add_subject(&square);
    assert!(clipper.execute(ClipType::Union, FillRule::NonZero, &mut solution, None));
    clipper.clear();

    let _profiler = dhat::Profiler::builder().testing().build();
    let mut blocks = 0;
    for _ in 0..CYCLES {
        let before = dhat::HeapStats::get().total_blocks;
        clipper.add_subject(&square);
        blocks += dhat::HeapStats::get().total_blocks - before;
        assert!(clipper.execute(ClipType::Union, FillRule::NonZero, &mut solution, None));
        assert_eq!(solution.len(), 1);
        clipper.clear();
    }
    assert_eq!(blocks, CYCLES);
}

fn main() {
    test_refilling_a_cleared_clipper_allocates_only_the_vertices();
}

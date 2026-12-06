//! How a large engine arena grows: on Apple targets into a second block, which
//! shows as both blocks live at once; elsewhere by `realloc`, which dhat counts
//! as the new size only. Its own binary, run from `main` with no test harness:
//! dhat's allocator counts every thread, and libtest's own threads allocate while
//! a test runs.

use clipper2_rust::engine::Vertex;
use clipper2_rust::*;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

fn test_large_vertex_arena_moves_only_on_apple() {
    // the first capacity at or above the 1 MiB move threshold
    let count = (1usize << 20).div_ceil(std::mem::size_of::<Vertex>());
    let long: Paths64 = vec![(0..count as i64).map(|x| Point64::new(x, x & 1)).collect()];
    let square = vec![make_path64(&[0, 4, 2, 4, 2, 6, 0, 6])];

    let _profiler = dhat::Profiler::builder().testing().build();
    let mut clipper = Clipper64::new();
    clipper.add_subject(&long);
    let old = clipper.base.vertex_arena.capacity() * std::mem::size_of::<Vertex>();
    let before = dhat::HeapStats::get().curr_bytes;
    clipper.add_subject(&square);
    let new = clipper.base.vertex_arena.capacity() * std::mem::size_of::<Vertex>();

    assert_eq!(new, 2 * old);
    let moved = dhat::HeapStats::get().max_bytes >= before + new;
    assert_eq!(moved, cfg!(target_vendor = "apple"));
}

fn main() {
    test_large_vertex_arena_moves_only_on_apple();
}

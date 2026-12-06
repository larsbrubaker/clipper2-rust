// Open groups have no orientation to decide, so finding that out must not
// allocate decisions for them.
//
// Only the allocator sees this, so this file installs dhat's and counts the
// bytes requested. It runs its one check from `main` with no test harness
// (Cargo.toml), because the counts cover every thread, and libtest's
// own threads allocate while a test runs.

#![forbid(unsafe_code)]

use clipper2_rust::*;
use std::mem::size_of;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

const GROUPS: usize = 100_003;

fn test_open_groups_allocate_no_orientation_decisions() {
    let mut offset = ClipperOffset::new_default();
    let path = make_path64(&[0, 0, 20, 20]);
    for _ in 0..GROUPS {
        offset.add_path(&path, JoinType::Miter, EndType::Butt);
    }
    let mut solution = Paths64::new();

    // started here, as profiling the fixture would only slow the test down
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    offset.execute(0.0, &mut solution);
    let after = dhat::HeapStats::get();

    assert!(solution.is_empty());
    // what C++ allocates too: room for a solution path and an outer's index per group, and the
    // list of where each group's paths end, grown by doubling
    let baseline = GROUPS * (size_of::<Path64>() + size_of::<usize>())
        + 2 * GROUPS.next_power_of_two() * size_of::<usize>();
    let requested = after.total_bytes - before.total_bytes;
    assert!(
        requested <= baseline as u64,
        "requested {} bytes, {} more than the baseline",
        requested,
        requested - baseline as u64
    );
}

fn main() {
    test_open_groups_allocate_no_orientation_decisions();
}

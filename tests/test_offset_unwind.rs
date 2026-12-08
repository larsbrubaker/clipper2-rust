// A panic out of a delta callback must not leave the offset object holding the
// paths it had finished.
//
// Retention is only visible to the allocator, so this file installs dhat's and
// compares live heap blocks. It runs its one check from `main` with no test
// harness (Cargo.toml), because the counts cover every thread, and
// libtest's own threads allocate while a test runs.

#![forbid(unsafe_code)]

use clipper2_rust::*;
use std::cell::Cell;
use std::panic::{catch_unwind, set_hook, take_hook, AssertUnwindSafe};
use std::rc::Rc;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Single points offset before the callback panics, one block each
const SQUARES: usize = 1000;

/// Live blocks the interrupted execute may add: the offset's scratch buffers
const SCRATCH_BLOCKS: usize = 16;

fn test_panicking_tree_offset_retains_no_paths() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let mut offset = ClipperOffset::new_default();
    let points: Paths64 = (0..=SQUARES as i64)
        .map(|i| vec![Point64::new(i * 100, 0)])
        .collect();
    offset.add_paths(&points, JoinType::Square, EndType::Polygon);
    drop(points);
    let calls = Rc::new(Cell::new(0));
    let counter = Rc::clone(&calls);
    offset.set_delta_callback(Some(Box::new(move |_, _, _, _| {
        counter.set(counter.get() + 1);
        if counter.get() > SQUARES {
            panic!("delta callback");
        }
        10.0
    })));
    let mut tree = PolyTree64::new();

    // silent, as printing a backtrace (RUST_BACKTRACE) leaves symbol caches live
    let hook = take_hook();
    set_hook(Box::new(|_| {}));
    let before = dhat::HeapStats::get();
    let result = catch_unwind(AssertUnwindSafe(|| offset.execute_tree(1.0, &mut tree)));
    set_hook(hook);
    let payload = result.expect_err("the callback panics");
    assert_eq!(payload.downcast_ref::<&str>(), Some(&"delta callback"));
    drop(payload);
    assert_eq!(calls.get(), SQUARES + 1);
    // read while the offset is alive and uncleared
    let after = dhat::HeapStats::get();

    assert!(after.total_blocks - before.total_blocks >= SQUARES as u64);
    let held = after.curr_blocks.saturating_sub(before.curr_blocks);
    assert!(
        held <= SCRATCH_BLOCKS,
        "the interrupted execute left {} more live blocks",
        held
    );
}

fn main() {
    test_panicking_tree_offset_retains_no_paths();
}

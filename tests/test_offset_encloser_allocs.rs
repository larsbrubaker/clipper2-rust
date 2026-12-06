// Every group wound against another searches for its enclosers. The candidates
// must collect in one buffer kept across those searches, not a fresh one each.
//
// Only the allocator sees this, so this file installs dhat's and counts the
// bytes requested. It runs its one check from `main` with no test harness
// (Cargo.toml), because the counts cover every thread, and libtest's
// own threads allocate while a test runs.

#![forbid(unsafe_code)]

use clipper2_rust::*;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Concentric CCW squares of one group, each enclosing every inner square
const OUTERS: i64 = 513;

/// Small CW squares inside them, one group each
const FEW: i64 = 256;
const MANY: i64 = 512;

/// Bytes each added inner square may request, scaled with the index width. With
/// 64-bit indices its paths, table entries and the scratch of its queries take
/// about 5 KB, and collecting its 513 candidates into a fresh buffer would add at
/// least 16 KB; with 32-bit ones about 4 KB and 8 KB. The bound lies between.
const BYTES_PER_SQUARE: u64 = 2048 * std::mem::size_of::<usize>() as u64;

fn execute_bytes(inner: i64) -> u64 {
    let mut offset = ClipperOffset::new_default();
    let outers: Paths64 = (0..OUTERS)
        .map(|i| {
            let r = 2000 + i;
            make_path64(&[-r, -r, r, -r, r, r, -r, r])
        })
        .collect();
    offset.add_paths(&outers, JoinType::Miter, EndType::Polygon);
    for i in 0..inner {
        let x = 3 * i;
        offset.add_path(
            &make_path64(&[x, 0, x, 2, x + 2, 2, x + 2, 0]),
            JoinType::Miter,
            EndType::Polygon,
        );
    }
    let mut solution = Paths64::new();

    let before = dhat::HeapStats::get();
    offset.execute(0.0, &mut solution);
    let after = dhat::HeapStats::get();

    // the inner groups are holes of the outers, all filled by the largest
    assert_eq!(solution.len(), 1);
    after.total_bytes - before.total_bytes
}

fn test_enclosing_candidates_reuse_one_buffer() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let few = execute_bytes(FEW);
    let many = execute_bytes(MANY);

    let per_square = (many - few) / (MANY - FEW) as u64;
    assert!(
        per_square <= BYTES_PER_SQUARE,
        "each added square requested {} bytes ({} for {}, {} for {})",
        per_square,
        few,
        FEW,
        many,
        MANY
    );
}

fn main() {
    test_enclosing_candidates_reuse_one_buffer();
}

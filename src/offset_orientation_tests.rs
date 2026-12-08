use super::*;
use crate::make_path64;

/// A jagged ring with horizontal, vertical and sloping edges, spikes and
/// crossings, long enough to be indexed
fn jagged_ring() -> Path64 {
    let mut path = Path64::new();
    for i in 0..20 {
        let x = i * 4;
        // a comb along the top, with flat and vertical edges
        path.extend(make_path64(&[
            x,
            0,
            x + 2,
            0,
            x + 2,
            6 + i % 3,
            x + 4,
            i % 5,
        ]));
    }
    path.extend(make_path64(&[84, 40, 40, 20, 60, 50, 20, 24, -4, 40]));
    path
}

#[test]
fn polygon_index_locates_like_point_in_polygon() {
    let path = jagged_ring();
    assert!(path.len() >= MIN_INDEXED_SIZE);
    let index = PolygonIndex::new(&path);
    let mut found = [0; 3];
    for x in -8..=90 {
        for y in -4..=54 {
            let pt = Point64::new(x, y);
            let expected = point_in_polygon(pt, &path);
            assert_eq!(index.locate(pt), expected, "{},{}", x, y);
            found[expected as usize] += 1;
        }
    }
    assert!(found.iter().all(|&n| n > 0), "{:?}", found);
}

#[test]
fn exact_area_keeps_sizes_that_f64_rounds_together() {
    // twice the areas differ by 2^55, at about 2^111
    let big = 1i64 << 55;
    let a = ExactArea::new(&make_path64(&[0, 0, big, 0, big, big, 0, big]));
    let b = ExactArea::new(&make_path64(&[0, 0, big, 0, big, big, 1, big]));
    assert_eq!((a.sign, b.sign), (1, 1));
    assert_eq!(a.twice_magnitude - b.twice_magnitude, big as u128);
    // clipping a corner by (0,2) and (1,0) takes exactly 2 off twice the area, down in the
    // lowest bits
    let c = ExactArea::new(&make_path64(&[1, 0, big, 0, big, big, 0, big, 0, 2]));
    assert_eq!(c.sign, 1);
    assert_eq!(a.twice_magnitude - c.twice_magnitude, 2);
    assert_eq!(
        ExactArea::new(&make_path64(&[0, 0, 0, big, big, big, big, 0])),
        ExactArea {
            sign: -1,
            twice_magnitude: a.twice_magnitude
        }
    );
}

#[test]
fn unindexed_polygon_costs_one_pointer() {
    let locator = PolygonLocator::new(1);
    assert_eq!(
        std::mem::size_of_val(&locator.indexes[0]),
        std::mem::size_of::<usize>()
    );
}

#[test]
fn path_ref_keeps_only_size_and_indices() {
    // as C++'s PathRef: the sign and polygon are read through the indices
    // the C++ record's size on every target, which a u128 field would pad past where
    // Rust aligns it to 16 bytes and indices are 32 bits
    assert_eq!(
        std::mem::size_of::<PathRef>(),
        2 * 8 + 2 * std::mem::size_of::<usize>()
    );
}

#[test]
fn candidate_heap_pops_sizes_in_order_with_every_tie() {
    // the last three differ only in how the high limb orders them
    let sizes = [
        5u128,
        3,
        9,
        3,
        1,
        9,
        5,
        3,
        7,
        1,
        2,
        1 << 64,
        u64::MAX as u128,
        (1 << 64) + 1,
    ];
    let paths: Vec<PathRef> = sizes
        .iter()
        .map(|&size| PathRef {
            size: limbs(size),
            group_idx: 0,
            path_idx: 0,
        })
        .collect();
    for len in 0..=paths.len() {
        let mut heap: Vec<usize> = (0..len).collect();
        make_heap(&mut heap, &paths);
        let popped: Vec<usize> = std::iter::from_fn(|| pop_heap(&mut heap, &paths)).collect();
        let mut expected = sizes[..len].to_vec();
        expected.sort_unstable();
        assert_eq!(
            popped.iter().map(|&i| sizes[i]).collect::<Vec<_>>(),
            expected
        );
        let mut indices = popped;
        indices.sort_unstable();
        assert_eq!(indices, (0..len).collect::<Vec<_>>());
    }
}

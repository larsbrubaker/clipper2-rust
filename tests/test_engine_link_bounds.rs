// The compact 32-bit links of the public low-level engine types: what they
// refuse, in release builds too, and how an unlinked point reads. C++ links by
// pointer, so it has no counterpart.

#![forbid(unsafe_code)]

use clipper2_rust::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn panics(f: impl FnOnce()) -> bool {
    catch_unwind(AssertUnwindSafe(f)).is_err()
}

#[test]
fn test_unlinked_out_pt_reads_as_none() {
    let mut op = OutPt::new(Point64::new(1, 2), 0);
    assert_eq!((op.next(), op.prev(), op.horz()), (NONE, NONE, None));
    op.set_next(7);
    op.set_prev(0);
    op.swap_links();
    assert_eq!((op.next(), op.prev()), (0, 7));
}

#[test]
fn test_out_pt_refuses_unstorable_indices() {
    let max = u32::MAX as usize; // the reserved "unset" value
    let mut op = OutPt::new(Point64::new(1, 2), 0);
    op.set_next(max - 1);
    op.set_prev(max - 1);
    op.set_outrec(max - 1);
    op.set_horz(Some(max - 1));
    assert_eq!(OutPt::new(op.pt, max - 1).outrec(), max - 1);

    #[allow(unused_mut)]
    let mut bad = vec![max, NONE];
    // these would truncate to the indices of real nodes
    #[cfg(target_pointer_width = "64")]
    bad.extend([max + 1, max + 2]);
    for i in bad {
        assert!(panics(|| op.set_next(i)), "set_next({i})");
        assert!(panics(|| op.set_prev(i)), "set_prev({i})");
        assert!(panics(|| op.set_outrec(i)), "set_outrec({i})");
        assert!(panics(|| op.set_horz(Some(i))), "set_horz({i})");
        let new = || {
            OutPt::new(op.pt, i);
        };
        assert!(panics(new), "new({i})");
    }
    assert_eq!(
        (op.next(), op.prev(), op.outrec(), op.horz()),
        (max - 1, max - 1, max - 1, Some(max - 1))
    );
}

#[test]
fn test_ael_next_refuses_what_is_not_a_slot() {
    let mut links = AelNext::default();
    links.push();
    links.push();
    links.set(0, Some(1));
    let max = u32::MAX as usize;
    #[allow(unused_mut)]
    let mut bad = vec![2, max, NONE];
    #[cfg(target_pointer_width = "64")]
    bad.push(max + 1); // would truncate to slot 0
    for i in bad {
        assert!(panics(|| links.set(0, Some(i))), "next {i}");
    }
    assert!(panics(|| links.set(2, None)));
    assert_eq!((links.get(0), links.get(1)), (Some(1), None));
}

/// Round-trips a compact Option<usize> link and checks that an unstorable index
/// panics and keeps the old value
fn check_link<T: Clone>(v: &mut T, get: fn(&T) -> Option<usize>, set: fn(&mut T, Option<usize>)) {
    let max = u32::MAX as usize; // the reserved "unset" value
    assert_eq!(get(v), None);
    for value in [Some(0), Some(123), Some(max - 1), None] {
        set(v, value);
        assert_eq!(get(v), value);
        assert_eq!(get(&v.clone()), value);
    }
    set(v, Some(91));
    #[allow(unused_mut)]
    let mut bad = vec![max, usize::MAX];
    #[cfg(target_pointer_width = "64")]
    bad.push(max + 1); // would truncate to 0
    for i in bad {
        assert!(panics(|| set(v, Some(i))), "{i}");
        assert_eq!(get(v), Some(91), "{i}");
    }
}

#[test]
fn test_active_links_refuse_unstorable_indices() {
    let mut a = Active::default();
    check_link(&mut a, Active::next_at_top, Active::set_next_at_top);
    check_link(&mut a, Active::prev_in_ael, Active::set_prev_in_ael);
}

#[test]
fn test_out_rec_links_refuse_unstorable_indices() {
    let mut o = OutRec::new(0);
    check_link(&mut o, OutRec::owner, OutRec::set_owner);
    check_link(&mut o, OutRec::front_edge, OutRec::set_front_edge);
    check_link(&mut o, OutRec::back_edge, OutRec::set_back_edge);
    check_link(&mut o, OutRec::pts, OutRec::set_pts);
    check_link(&mut o, OutRec::recursive_split, OutRec::set_recursive_split);
}

#[test]
fn test_set_sides_refusal_keeps_both_sides() {
    let mut base = ClipperBase::new();
    let record = base.new_out_rec();
    let first = base.new_active();
    let second = base.new_active();
    base.set_sides(record, first, second);
    for bad in [u32::MAX as usize, usize::MAX] {
        assert!(panics(|| base.set_sides(record, second, bad)));
        assert!(panics(|| base.set_sides(record, bad, first)));
        let r = &base.outrec_list[record];
        assert_eq!((r.front_edge(), r.back_edge()), (Some(first), Some(second)));
    }
    // and an OutRec that doesn't exist
    assert!(panics(|| ClipperBase::new().set_sides(0, 0, 0)));
}

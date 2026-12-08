// Clipper64's state behind its public methods: the flags of its ClipperBase, and
// what a raw execution leaves for the next one. These need the base, which is not
// public.

use super::*;
use crate::clipper::make_path64;
use crate::core::{FillRule, Paths64};
use crate::engine::{ClipType, PathType, ReuseableDataContainer64};

#[test]
fn clear_leaves_the_success_flag() {
    let mut data = ReuseableDataContainer64::new();
    data.add_paths(
        &vec![make_path64(&[0, 0, 100, 0, 100, 100])],
        PathType::Subject,
        false,
    );
    data.add_paths(
        &vec![make_path64(&[-5, 50, 200, 50])],
        PathType::Subject,
        true,
    );

    let mut c = Clipper64::new();
    let state = |c: &Clipper64| (c.base.succeeded, c.base.has_open_paths);
    assert_eq!(state(&c), (true, false));
    c.add_reuseable_data(&data);
    assert_eq!(state(&c), (false, true));
    c.clear();
    assert_eq!(state(&c), (false, false));
    let (mut closed, mut open) = (Paths64::new(), Paths64::new());
    assert!(c.execute(
        ClipType::Union,
        FillRule::NonZero,
        &mut closed,
        Some(&mut open)
    ));
    assert_eq!(state(&c), (true, false));
    assert!(closed.is_empty() && open.is_empty());
}

/// A raw execution leaves its output records behind: without `clean_up` the next
/// execution on that base builds the square a second time
#[test]
fn raw_execution_needs_clean_up_before_the_next_execution() {
    let square = vec![make_path64(&[0, 0, 10, 0, 10, 10, 0, 10])];
    for (clean, squares) in [(true, 1), (false, 2)] {
        let mut clipper = Clipper64::new();
        clipper.add_subject(&square);
        assert!(clipper
            .base
            .execute_internal(ClipType::Union, FillRule::NonZero, false));
        if clean {
            clipper.base.clean_up();
        }
        let mut solution = Paths64::new();
        assert!(clipper.execute(ClipType::Union, FillRule::NonZero, &mut solution, None));
        assert_eq!(solution.len(), squares, "clean_up: {clean}");
    }
}

#[test]
fn reuseable_data_of_open_paths_marks_the_clipper() {
    let mut open_only = ReuseableDataContainer64::new();
    open_only.add_paths(
        &vec![make_path64(&[-50, 60, 200, 60])],
        PathType::Subject,
        true,
    );
    let mut c = Clipper64::new();
    c.add_reuseable_data(&open_only);
    assert!(c.base.has_open_paths);
}

#[test]
fn a_cleared_container_attaches_nothing() {
    let mut data = ReuseableDataContainer64::new();
    data.add_paths(
        &vec![make_path64(&[0, 0, 100, 0, 100, 100])],
        PathType::Subject,
        false,
    );
    data.add_paths(
        &vec![make_path64(&[-5, 50, 200, 50])],
        PathType::Subject,
        true,
    );
    data.clear();
    let mut empty = Clipper64::new();
    empty.add_reuseable_data(&data);
    assert!(!empty.base.has_open_paths);
    assert!(empty.base.minima_list.is_empty());
    assert!(!empty.base.succeeded);
}

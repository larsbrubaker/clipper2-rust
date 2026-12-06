//! Delta callbacks may keep state, as C++'s std::function may. Expected values
//! are the output of C++ Clipper2 3.0.0 (733d8da) with the same callbacks.

use clipper2_rust::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn show(paths: &Paths64) -> String {
    paths
        .iter()
        .map(|p| {
            let pts: String = p.iter().map(|q| format!("({},{})", q.x, q.y)).collect();
            format!("[{pts}]")
        })
        .collect()
}

fn offsetter(path: &[i64], end_type: EndType) -> ClipperOffset {
    let mut co = ClipperOffset::default();
    co.add_path(&make_path64(path), JoinType::Miter, end_type);
    co
}

fn square() -> ClipperOffset {
    offsetter(&[0, 0, 100, 0, 100, 100, 0, 100], EndType::Polygon)
}

/// returns 1, 2, 3, ... counting in a captured variable
fn counting() -> DeltaCallback64 {
    let mut n = 0;
    Box::new(move |_, _, _, _| {
        n += 1;
        f64::from(n)
    })
}

const FIRST: &str = "[(103,103)(-4,104)(-1,-1)(102,-2)]";
const SECOND: &str = "[(107,107)(-8,108)(-5,-5)(106,-6)]";

#[test]
fn a_stateful_delta_callback_keeps_its_state_and_can_be_replaced() {
    let mut co = square();
    let mut out = Paths64::new();
    co.set_delta_callback(Some(counting()));
    co.execute(1.0, &mut out);
    assert_eq!(show(&out), FIRST);
    co.execute(1.0, &mut out);
    assert_eq!(show(&out), SECOND);

    let mut m = 0;
    co.execute_with_callback(
        Box::new(move |_, _, _, _| {
            m += 10;
            f64::from(m)
        }),
        &mut out,
    );
    assert_eq!(show(&out), "[(130,130)(-40,140)(-10,-10)(120,-20)]");
    co.execute(1.0, &mut out);
    assert_eq!(show(&out), "[(170,170)(-80,180)(-50,-50)(160,-60)]");
    co.set_delta_callback(None);
    co.execute(7.0, &mut out);
    assert_eq!(show(&out), "[(107,107)(-7,107)(-7,-7)(107,-7)]");
}

/// the open path's caps call the callback too
#[test]
fn a_stateful_delta_callback_on_an_open_path() {
    let mut co = offsetter(&[0, 0, 100, 0, 100, 100], EndType::Butt);
    let mut out = Paths64::new();
    co.set_delta_callback(Some(counting()));
    co.execute(1.0, &mut out);
    assert_eq!(show(&out), "[(103,100)(97,100)(96,4)(0,1)(0,-1)(102,-2)]");
    co.execute(1.0, &mut out);
    assert_eq!(show(&out), "[(107,100)(93,100)(92,8)(0,5)(0,-5)(106,-6)]");
}

#[test]
fn the_offset_is_reusable_after_a_callback_panics() {
    let mut co = square();
    let mut calls = 0;
    co.set_delta_callback(Some(Box::new(move |_, _, _, _| {
        calls += 1;
        assert!(calls != 3, "third call");
        // restart the count after the panic
        f64::from(if calls < 3 { calls } else { calls - 3 })
    })));
    let mut out = Paths64::new();
    let result = catch_unwind(AssertUnwindSafe(|| co.execute(1.0, &mut out)));
    assert!(result.is_err());

    // the same callback, with the state it had when it panicked
    co.execute(1.0, &mut out);
    assert_eq!(show(&out), FIRST);

    co.set_delta_callback(Some(counting()));
    co.execute(1.0, &mut out);
    assert_eq!(show(&out), FIRST);
    assert_eq!(co.error_code(), 0);
}

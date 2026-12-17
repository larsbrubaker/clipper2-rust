//! Standalone Verus root, sharing production code with the sweep.
#[path = "../src/contribution.rs"]
mod contribution;
use contribution::*;
use vstd::prelude::*;

verus! {
// Relate the stored winding to the actual left and right regions of a
// new subject edge, rather than relying on example polygons alone.
fn crossing(op:ClipType,rule:FillRule,prev:i32,d:i32,dx:i32,other:i32)
    requires rule!=FillRule::EvenOdd, prev!=0, d==1 || d== -1, dx==1 || dx== -1,
        i32::MIN<=right(prev as int,d as int)+dx<=i32::MAX,
{
    let w=advance(prev,d,dx);
    let take=closed(op,rule,PathType::Subject,w,other);
    let ghost left=right(prev as int,d as int);
    let ghost clip=filled(rule,other as int);
    assert(take==(result(op,filled(rule,left),clip)!=result(op,filled(rule,left+dx),clip)));
}

fn parity(op:ClipType,subject:i32,clip:i32)
    requires 0<=subject<=1,0<=clip<=1,
{
    let next=toggle(clip);
    let take=closed(op,FillRule::EvenOdd,PathType::Clip,1,subject);
    assert(take==(result(op,subject==1,clip==1)!=result(op,subject==1,next==1)));
}
}

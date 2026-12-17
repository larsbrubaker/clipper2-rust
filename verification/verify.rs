//! Standalone Verus root, sharing production code with the sweep.
#![feature(proc_macro_hygiene)]
#[path = "../src/contribution.rs"]
mod contribution;
#[path = "../src/tree_depth.rs"]
mod tree_depth;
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

verus! {
// Bind the callback contract to the stable parent array used by both
// polygon trees. In particular the tree root is never a hole.
fn tree_contract(p:&[Option<usize>],i:usize,d:u32)
    requires tree_depth::depth(p@,i,d as nat),
{
    let parent=|k:usize| -> (v:Option<usize>)
        requires k<p.len(),
        ensures v==p@[k as int],
    { p[k] };
    assert(tree_depth::follows(parent,p@));
    let found=tree_depth::level(p.len(),i,parent);
    assert(found==Some(d));
    let hole=tree_depth::hole(d);
    assert(hole==(d!=0 && d%2==0));
}
}

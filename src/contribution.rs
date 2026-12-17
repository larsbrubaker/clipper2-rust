//! Which sweep edges contribute to a Boolean result. Mirrors the
//! IsContributingClosed and IsContributingOpen decisions in Clipper2.
//! Copyright (c) Angus Johnson 2010-2026
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Fill rule determines how polygons with self-intersections are filled
/// Direct port from clipper.core.h line 108
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(C)]
pub enum FillRule {
    /// Even-odd fill rule (also known as Alternate)
    #[default]
    EvenOdd,
    /// Non-zero fill rule (also known as Winding)
    NonZero,
    /// Positive fill rule
    Positive,
    /// Negative fill rule
    Negative,
}

/// Type of clipping operation
/// Direct port from clipper.engine.h line 29
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(C)]
pub enum ClipType {
    #[default]
    NoClip,
    Intersection,
    Union,
    Difference,
    Xor,
}

/// Whether a path is Subject or Clip
/// Direct port from clipper.engine.h line 31
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum PathType {
    Subject,
    Clip,
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn filled(rule:FillRule,n:int)->bool {
    match rule {
        FillRule::EvenOdd => n%2==1,
        FillRule::NonZero => n!=0,
        FillRule::Positive => n>0,
        FillRule::Negative => n<0,
    }
}

pub(crate) open spec fn result(op:ClipType,subject:bool,clip:bool)->bool {
    match op {
        ClipType::NoClip=>false,
        ClipType::Intersection=>subject && clip,
        ClipType::Union=>subject || clip,
        ClipType::Difference=>subject && !clip,
        ClipType::Xor=>subject != clip,
    }
}

pub(crate) open spec fn side(op:ClipType,rule:FillRule,path:PathType,own:int,other:int)->bool {
    let a=filled(rule,own);
    let b=filled(rule,other);
    match path {
        PathType::Subject=>result(op,a,b),
        PathType::Clip=>result(op,b,a),
    }
}

// The sweep stores the side farther from zero for this polygon.
// The opposite side is one winding step nearer zero.
pub(crate) open spec fn nearer(x:int)->int {
    if x<0 {x+1} else {x-1}
}
}

#[inline]
#[cfg_attr(verus_keep_ghost,verus_spec(r =>
    requires rule==FillRule::EvenOdd ==> (n==0 || n==1),
    ensures r==filled(rule,n as int),
))]
fn inside(rule: FillRule, n: i32) -> bool {
    match rule {
        FillRule::Positive => n > 0,
        FillRule::Negative => n < 0,
        _ => n != 0,
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost,verus_spec(r =>
    requires own!=0, rule==FillRule::EvenOdd ==> (other==0 || other==1),
    ensures r==(side(op,rule,path,own as int,other as int) != side(op,rule,path,nearer(own as int),other as int)),
))]
pub(crate) fn closed(op: ClipType, rule: FillRule, path: PathType, own: i32, other: i32) -> bool {
    let boundary = match rule {
        FillRule::EvenOdd => true,
        FillRule::NonZero => own == 1 || own == -1,
        FillRule::Positive => own == 1,
        FillRule::Negative => own == -1,
    };
    if !boundary {
        return false;
    }
    let in_other = inside(rule, other);
    match op {
        ClipType::NoClip => false,
        ClipType::Intersection => in_other,
        ClipType::Union => !in_other,
        ClipType::Difference => match path {
            PathType::Subject => !in_other,
            PathType::Clip => in_other,
        },
        ClipType::Xor => true,
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost,verus_spec(r =>
    requires rule==FillRule::EvenOdd ==> (0<=subject<=1 && 0<=clip<=1),
    ensures r==match op {
        ClipType::Intersection=>filled(rule,clip as int),
        ClipType::Union=>!result(op,filled(rule,subject as int),filled(rule,clip as int)),
        _=>!filled(rule,clip as int),
    },
))]
pub(crate) fn open_path(op: ClipType, rule: FillRule, subject: i32, clip: i32) -> bool {
    let in_clip = inside(rule, clip);
    match op {
        ClipType::Intersection => in_clip,
        ClipType::Union => !inside(rule, subject) && !in_clip,
        _ => !in_clip,
    }
}

#[cfg(verus_keep_ghost)]
verus! {
// The previous edge stores the adjacent winding with greater magnitude.
// Its direction says which of the two counts is on the right.
pub(crate) open spec fn right(w:int,d:int)->int {
    if (w>0)==(d>0) {w} else {nearer(w)}
}
pub(crate) open spec fn magnitude(w:int)->int {if w<0 {-w} else {w}}
pub(crate) open spec fn farther(a:int,b:int)->int {
    if magnitude(a)>magnitude(b) {a} else {b}
}
}

// Next closed edge of this path type, under signed winding rules.
// Direction changes preserve the larger count. A crossing through zero
// starts a fresh run, including when winding switches sign.
#[inline]
#[cfg_attr(verus_keep_ghost,verus_spec(r =>
    requires prev!=0, d==1 || d== -1, dx==1 || dx== -1,
        i32::MIN<=right(prev as int,d as int)+dx<=i32::MAX,
    ensures r!=0, r==farther(right(prev as int,d as int),right(prev as int,d as int)+dx),
        right(r as int,dx as int)==right(prev as int,d as int)+dx,
))]
pub(crate) fn advance(prev: i32, d: i32, dx: i32) -> i32 {
    if (prev > 0) != (d > 0) && (prev == 1 || prev == -1) {
        dx
    } else if d != dx {
        prev
    } else {
        prev + dx
    }
}

// Store parity after each crossing rather than accumulating a count
// that must later be reduced modulo two.
#[inline]
#[cfg_attr(verus_keep_ghost,verus_spec(r =>
    requires n==0 || n==1,
    ensures 0<=r<=1, r==(n as int+1)%2, r==(n as int-1)%2,
))]
pub(crate) fn toggle(n: i32) -> i32 {
    if is_odd(n) {
        0
    } else {
        1
    }
}

/// Low-bit parity also works for negative signed winding numbers.
#[inline]
#[cfg_attr(verus_keep_ghost,verus_spec(r =>
    ensures r==(n as int%2==1),
))]
pub(crate) fn is_odd(n: i32) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {assert((n & 1i32 != 0)==(n as int%2==1)) by(bit_vector);}
    n & 1 != 0
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_windings_at_zero_and_the_integer_limits() {
        assert_eq!(advance(1, -1, -1), -1);
        assert_eq!(advance(-1, 1, 1), 1);
        assert_eq!(advance(i32::MIN, 1, 1), i32::MIN + 1);
        assert_eq!(advance(i32::MAX, -1, -1), i32::MAX - 1);
        assert!(!closed(
            ClipType::Xor,
            FillRule::NonZero,
            PathType::Clip,
            i32::MIN,
            0
        ));
    }

    #[test]
    fn subtracting_a_hole_keeps_its_clip_boundary_only_inside_the_subject() {
        for (rule, own) in [(FillRule::Positive, 1), (FillRule::Negative, -1)] {
            assert!(closed(ClipType::Difference, rule, PathType::Clip, own, own));
            assert!(!closed(
                ClipType::Difference,
                rule,
                PathType::Clip,
                own,
                -own
            ));
            assert!(closed(
                ClipType::Difference,
                rule,
                PathType::Subject,
                own,
                -own
            ));
            assert!(!open_path(ClipType::Union, rule, own, 0));
            assert!(open_path(ClipType::Difference, rule, own, 0));
        }
    }
}

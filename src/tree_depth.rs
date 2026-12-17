//! Parent walks for both polygon tree representations. The node vectors
//! are public, so a client can also supply dangling links or cycles.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
#[verifier::prophetic]
pub(crate) open spec fn follows<F:Fn(usize)->Option<usize>>(f:F,parents:Seq<Option<usize>>)->bool{
    &&& forall|i:usize| i<parents.len() ==> #[trigger] f.requires((i,))
    &&& forall|i:usize,p:Option<usize>| i<parents.len() && #[trigger] f.ensures((i,),p) ==> parents[i as int]==p
}

// The parent at distance k. An invalid ID is absorbing and cannot
// masquerade as a root (a valid node whose parent is None).
pub(crate) open spec fn ancestor(p:Seq<Option<usize>>,i:usize,k:nat)->usize
    decreases k
{
    if k==0 {i} else {
        let j=ancestor(p,i,(k-1) as nat);
        if j<p.len() && p[j as int].is_some() {p[j as int].unwrap()} else {j}
    }
}
pub(crate) open spec fn root(p:Seq<Option<usize>>,i:usize,k:nat)->bool{
    let j=ancestor(p,i,k);
    j<p.len() && p[j as int].is_none()
}
pub(crate) open spec fn depth(p:Seq<Option<usize>>,i:usize,k:nat)->bool{
    k<p.len() && root(p,i,k) && forall|j:nat| j<k ==> !#[trigger] root(p,i,j)
}
proof fn dangling(p:Seq<Option<usize>>,i:usize,k:nat,j:nat)
    requires k<=j,ancestor(p,i,k)>=p.len(),
    ensures ancestor(p,i,j)>=p.len(),
    decreases j-k
{
    if k<j {dangling(p,i,k,(j-1) as nat);}
}
}

#[cfg_attr(verus_keep_ghost,verus_spec(r =>
    requires exists|p:Seq<Option<usize>>| p.len()==n && #[trigger] follows(parent,p),
    ensures forall|p:Seq<Option<usize>>| p.len()==n && #[trigger] follows(parent,p) ==>
        (forall|k:u32| #[trigger] depth(p,start,k as nat)==(r==Some(k))),
))]
pub(crate) fn level<F: Fn(usize) -> Option<usize>>(
    n: usize,
    start: usize,
    parent: F,
) -> Option<u32> {
    let mut i = start;
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant k<=n, k<=u32::MAX,
            exists|p:Seq<Option<usize>>| p.len()==n && #[trigger] follows(parent,p),
            forall|p:Seq<Option<usize>>| p.len()==n && #[trigger] follows(parent,p) ==>
                ancestor(p,start,k as nat)==i && (forall|j:nat| j<k ==> !#[trigger] root(p,start,j)),
        decreases n-k
    ))]
    while k < n {
        if i >= n {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|p:Seq<Option<usize>>| p.len()==n && #[trigger] follows(parent,p)
                    implies (forall|d:u32| !#[trigger] depth(p,start,d as nat)) by {
                    assert forall|d:u32| !#[trigger] depth(p,start,d as nat) by {
                        if d>=k {dangling(p,start,k as nat,d as nat);}
                    }
                }
            }
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let p=choose|p:Seq<Option<usize>>| p.len()==n && #[trigger] follows(parent,p);
            assert(parent.requires((i,)));
        }
        let Some(next) = parent(i) else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|p:Seq<Option<usize>>| p.len()==n && #[trigger] follows(parent,p)
                    implies (forall|d:u32| #[trigger] depth(p,start,d as nat)==(d==k)) by {
                    assert(p[i as int].is_none());
                    assert(root(p,start,k as nat));
                    assert forall|d:u32| #[trigger] depth(p,start,d as nat)==(d==k) by {
                        if d>k && depth(p,start,d as nat) {assert(!root(p,start,k as nat));}
                    }
                }
            }
            return Some(k as u32);
        };
        if k == u32::MAX as usize {
            return None;
        }
        i = next;
        k += 1;
    }
    None
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r==(n>0 && n as int%2==0)))]
pub(crate) fn hole(n: u32) -> bool {
    n > 0 && n % 2 == 0
}

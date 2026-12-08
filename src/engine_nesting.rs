//! PolyTree nesting: bounds, split owners and the sweep's own record of where it
//! closed each ring
//!
//! Port from clipper.engine.cpp; unlike C++, a child module of engine.rs, to keep
//! that file within its length limit.
//!
//! Unlike C++, nothing here calls itself. C++'s CheckSplitOwner calls itself for a
//! split's own splits, and RecursiveCheckOwners calls itself (directly and through
//! CheckSweepOwner) for a ring's owner. Input decides how deep both go: rings that split
//! off rings, or lie inside rings, as many times over as it has rings. A stack overflow
//! can't be caught, so here the work left waiting is kept in [`ClipperBase`]'s
//! `split_searches` and `rings_placing`, and it is done in the same order as C++ does it.

use super::{ClipperBase, OutPt, SweepBand, VertexFlags};
use crate::core::{get_bounds, Path64, Point64, PointInPolygonResult};
use crate::engine_fns::{
    build_path64_from_outpt, get_real_outrec, is_valid_owner, point_in_op_polygon,
};
use crate::engine_public::PolyTree64;
use crate::stripe_index::path2_contains_path1_indexed;

/// A search of one ring's split list by [`ClipperBase::check_split_owner`], left waiting
/// while the list of one of its splits is searched
pub(super) struct SplitSearch {
    /// the ring whose splits these are
    list_of: usize,
    /// the next split of the list to look at
    next: usize,
    searching: ListOf,
}

/// The split whose own list a [`SplitSearch`] waits for
enum ListOf {
    /// a split with no points left, which is not then tested as an owner itself
    Emptied(usize),
    /// a split with points (after `get_real_outrec`)
    Split(usize),
}

/// A ring [`ClipperBase::recursive_check_owners_into`] is placing in the tree, with what
/// C++ keeps in RecursiveCheckOwners' local variables
pub(super) struct Placing {
    outrec_idx: usize,
    step: PlacingStep,
    sweep_owner: Option<usize>,
    sweep_chain: bool,
    chain_end: Option<usize>,
}

/// Where a [`Placing`] stands. A ring's owner must be in the tree before the ring is, so
/// the last two are where it resumes once such a ring has been placed
#[derive(PartialEq)]
enum PlacingStep {
    FindOwner,
    /// the ring's owner is in the tree
    OwnerPlaced,
    /// so is the owner that [`ClipperBase::check_sweep_owner`] gave it
    SweepOwnerPlaced,
}

impl Placing {
    fn new(outrec_idx: usize) -> Self {
        Self {
            outrec_idx,
            step: PlacingStep::FindOwner,
            sweep_owner: None,
            sweep_chain: false,
            chain_end: None,
        }
    }
}

/// What [`ClipperBase::check_sweep_owner`] finds
enum SweepNesting {
    /// nothing the sweep's record can settle
    Unsettled,
    /// the ring nests as the sweep has it
    AsSweep,
    /// it does, inside this ring, which has yet to be placed in the tree
    AsSweepIn(usize),
}

/// A vertex near the boundary can change sides after rounding
/// Direct port from clipper.engine.cpp HasVertexClearlyOn
fn has_vertex_clearly_on(
    op1: usize,
    op2: usize,
    outpt_arena: &[OutPt],
    side: PointInPolygonResult,
) -> bool {
    const K: i64 = 2;
    let mut op = op1;

    loop {
        let p = outpt_arena[op].pt;
        let probes = [(0, 0), (-K, -K), (K, -K), (-K, K), (K, K)];

        if probes.iter().all(|&(dx, dy)| {
            point_in_op_polygon(Point64::new(p.x + dx, p.y + dy), op2, outpt_arena) == side
        }) {
            return true;
        }

        op = outpt_arena[op].next_idx();
        if op == op1 {
            return false;
        }
    }
}

impl ClipperBase {
    /// Check bounds of an outrec
    /// Direct port from clipper.engine.cpp CheckBounds (line 2929)
    pub fn check_bounds(&mut self, outrec_idx: usize) -> bool {
        if self.outrec_list[outrec_idx].pts().is_none() {
            return false;
        }
        if !self.outrec_list[outrec_idx].bounds.is_empty() {
            return true;
        }
        self.clean_collinear(outrec_idx);
        if self.outrec_list[outrec_idx].pts().is_none() {
            return false;
        }

        let op_start = self.outrec_list[outrec_idx].pts().unwrap();
        let path =
            build_path64_from_outpt(op_start, self.reverse_solution, false, &self.outpt_arena);
        match path {
            None => {
                self.outrec_list[outrec_idx].path = Path64::new();
                false
            }
            Some(p) => {
                self.outrec_list[outrec_idx].bounds = get_bounds(&p);
                self.outrec_list[outrec_idx].path = p;
                true
            }
        }
    }

    /// Check if a split outrec in `splits_owner`'s splits should own this outrec
    /// Port from clipper.engine.cpp CheckSplitOwner; unlike C++, which calls itself for
    /// each split's own list, it leaves the list it is in waiting in `split_searches`
    fn check_split_owner(
        &mut self,
        outrec_idx: usize,
        splits_owner: usize,
        skip_owner: Option<usize>,
    ) -> bool {
        let mut waiting = std::mem::take(&mut self.split_searches);
        let found = self.search_splits(outrec_idx, splits_owner, skip_owner, &mut waiting);
        waiting.clear();
        self.split_searches = waiting;
        found
    }

    /// [`Self::check_split_owner`], with the searches left waiting in `waiting`
    fn search_splits(
        &mut self,
        outrec_idx: usize,
        splits_owner: usize,
        skip_owner: Option<usize>,
        waiting: &mut Vec<SplitSearch>,
    ) -> bool {
        let mut list_of = splits_owner;
        let mut next = 0;
        // the split whose own list has just been searched without finding an owner
        let mut searched: Option<ListOf> = None;

        loop {
            let split = match searched.take() {
                Some(ListOf::Split(split)) => split,
                searched_emptied => {
                    let split_idx = match searched_emptied {
                        Some(ListOf::Emptied(split_idx)) => split_idx,
                        _ => {
                            // nb: index the list on every pass, as CheckBounds below can
                            // append to it (#1029)
                            let Some(split_idx) = self.outrec_list[list_of]
                                .splits
                                .as_ref()
                                .and_then(|splits| splits.get(next).copied())
                            else {
                                // no owner in this list: back to the list that led to it
                                let Some(search) = waiting.pop() else {
                                    return false;
                                };
                                list_of = search.list_of;
                                next = search.next;
                                searched = Some(search.searching);
                                continue;
                            };
                            next += 1;

                            if self.outrec_list[split_idx].pts().is_none()
                                && self.outrec_list[split_idx].splits.is_some()
                            {
                                if self.outrec_list[split_idx].recursive_split() == Some(outrec_idx)
                                {
                                    continue;
                                }
                                // emptied OutRecs can reference each other
                                self.outrec_list[split_idx].set_recursive_split(Some(outrec_idx));

                                // an owner found in the split's list ends the search (#942)
                                waiting.push(SplitSearch {
                                    list_of,
                                    next,
                                    searching: ListOf::Emptied(split_idx),
                                });
                                list_of = split_idx;
                                next = 0;
                                continue;
                            }
                            split_idx
                        }
                    };

                    let disposed = self.outrec_list[split_idx].is_disposed;
                    let real_split = get_real_outrec(&self.outrec_list, split_idx);
                    let split = match real_split {
                        // a disposed split leads on to its source's owner, which is no
                        // piece of the source
                        Some(s) if s != outrec_idx && !(disposed && Some(s) == skip_owner) => s,
                        _ => continue,
                    };

                    if self.outrec_list[split].recursive_split() == Some(outrec_idx) {
                        continue;
                    }
                    self.outrec_list[split].set_recursive_split(Some(outrec_idx));

                    if self.outrec_list[split].splits.is_some() {
                        waiting.push(SplitSearch {
                            list_of,
                            next,
                            searching: ListOf::Split(split),
                        });
                        list_of = split;
                        next = 0;
                        continue;
                    }
                    split
                }
            };

            if !self.check_bounds(split) {
                continue;
            }
            let or_bounds = self.outrec_list[outrec_idx].bounds;
            if !self.outrec_list[split].bounds.contains_rect(&or_bounds) {
                continue;
            }

            let or_pts = self.outrec_list[outrec_idx].pts().unwrap();
            if !path2_contains_path1_indexed(
                or_pts,
                &mut self.outrec_list[split],
                &self.outpt_arena,
                self.pip_index_threshold,
            ) {
                continue;
            }

            if !is_valid_owner(&self.outrec_list, outrec_idx, split) {
                let new_owner = self.outrec_list[outrec_idx].owner();
                self.outrec_list[split].set_owner(new_owner);
                self.outrec_list[split].is_sweep_ring = false;
            }

            self.outrec_list[outrec_idx].set_owner(Some(split));
            return true;
        }
    }

    /// Recursively check and set owners for polytree building
    /// Direct port from clipper.engine.cpp RecursiveCheckOwners (line 2967)
    pub fn recursive_check_owners(&mut self, outrec_idx: usize, polytree: &mut PolyTree64) {
        self.recursive_check_owners_into(outrec_idx, &mut |parent, path| {
            polytree.add_child(parent, path.clone())
        });
    }

    /// [`Self::recursive_check_owners`] for either kind of tree
    /// Port from clipper.engine.cpp RecursiveCheckOwners. Unlike C++, which
    /// calls the virtual PolyPath::AddChild, `add_child(parent, path)` adds the
    /// node to the destination tree and returns its index. The ring records
    /// whether that node is a hole, having no tree to ask. And unlike C++, which
    /// calls itself for a ring's owner, it leaves the ring waiting in `rings_placing`
    pub(crate) fn recursive_check_owners_into(
        &mut self,
        outrec_idx: usize,
        add_child: &mut dyn FnMut(usize, &Path64) -> usize,
    ) {
        let mut waiting = std::mem::take(&mut self.rings_placing);
        let mut ring = Placing::new(outrec_idx);

        loop {
            if let Some(owner) = self.place_in_tree(&mut ring, add_child) {
                waiting.push(ring);
                ring = Placing::new(owner);
            } else if let Some(inner) = waiting.pop() {
                ring = inner;
            } else {
                break;
            }
        }

        self.rings_placing = waiting;
    }

    /// Take `ring` as far as RecursiveCheckOwners goes before it calls itself: either
    /// into the tree (`None`), or to a ring that must be placed first, after which
    /// calling this again carries on from there
    fn place_in_tree(
        &mut self,
        ring: &mut Placing,
        add_child: &mut dyn FnMut(usize, &Path64) -> usize,
    ) -> Option<usize> {
        let outrec_idx = ring.outrec_idx;

        if ring.step == PlacingStep::FindOwner {
            if self.outrec_list[outrec_idx].polypath.is_some()
                || self.outrec_list[outrec_idx].bounds.is_empty()
            {
                return None;
            }

            ring.sweep_owner = if self.outrec_list[outrec_idx].is_sweep_ring {
                self.outrec_list[outrec_idx].owner()
            } else {
                None
            };
            while let Some(s) = ring.sweep_owner.filter(|&s| self.outrec_list[s].is_joined) {
                ring.sweep_owner = self.outrec_list[s].owner();
            }

            ring.sweep_chain = self.outrec_list[outrec_idx].is_sweep_ring;
            ring.chain_end = None;

            // a disposed split leads past its source to the source's owner, which the search
            // then skips. Once the ring lies in an owner's bounds but not inside it, they may
            // overlap by under a unit, and from there a disposed split counts as before
            let mut skip_disposed = true;

            // a twist's owner was checked when it was kept, and its corners on the owner's
            // boundary leave containment ambiguous
            while let Some(owner) = self.outrec_list[outrec_idx]
                .owner()
                .filter(|_| !self.outrec_list[outrec_idx].is_twist)
            {
                if self.outrec_list[owner].splits.is_some() {
                    let skip_owner = self.outrec_list[owner]
                        .owner()
                        .filter(|_| skip_disposed)
                        .and_then(|o| get_real_outrec(&self.outrec_list, o));
                    if self.check_split_owner(outrec_idx, owner, skip_owner) {
                        break;
                    }
                }
                if self.outrec_list[owner].pts().is_some() && self.check_bounds(owner) {
                    let or_bounds = self.outrec_list[outrec_idx].bounds;
                    if self.outrec_list[owner].bounds.contains_rect(&or_bounds) {
                        let or_pts = self.outrec_list[outrec_idx].pts().unwrap();
                        if path2_contains_path1_indexed(
                            or_pts,
                            &mut self.outrec_list[owner],
                            &self.outpt_arena,
                            self.pip_index_threshold,
                        ) {
                            ring.chain_end = Some(owner);
                            break;
                        }
                        skip_disposed = false;
                    }
                }
                ring.sweep_chain = ring.sweep_chain && self.is_sweep_sibling(owner, outrec_idx);
                let new_owner = self.outrec_list[owner].owner();
                self.outrec_list[outrec_idx].set_owner(new_owner);
            }

            ring.step = PlacingStep::OwnerPlaced;
            if let Some(owner) = self.outrec_list[outrec_idx].owner() {
                if self.outrec_list[owner].polypath.is_none() {
                    return Some(owner);
                }
            }
        }

        if ring.step == PlacingStep::OwnerPlaced {
            // the chain ends at the root or inside a ring of the other type, as the sweep has
            // it if that ring nests so
            let owner = self.outrec_list[outrec_idx].owner();
            let is_outer = self.outrec_list[outrec_idx].is_sweep_outer;
            let nests_as_sweep = ring.sweep_chain
                && match owner {
                    None => true,
                    Some(owner) => {
                        let end = &self.outrec_list[owner];
                        ring.chain_end == Some(owner)
                            && end.is_sweep_ring
                            && end.is_sweep_outer != is_outer
                            && end.nests_as_sweep
                    }
                };
            self.outrec_list[outrec_idx].nests_as_sweep = nests_as_sweep;

            // past same-type siblings, the ring the climb accepts is the one the sweep puts
            // the ring beside
            if let Some(end) = ring.chain_end.filter(|_| ring.sweep_chain) {
                let end_ring = &self.outrec_list[end];
                if end_ring.is_sweep_ring && end_ring.is_sweep_outer == is_outer {
                    ring.sweep_owner = Some(end);
                }
            }

            if let Some(sweep_owner) = ring.sweep_owner {
                match self.check_sweep_owner(outrec_idx, sweep_owner) {
                    SweepNesting::Unsettled => {}
                    SweepNesting::AsSweep => self.outrec_list[outrec_idx].nests_as_sweep = true,
                    SweepNesting::AsSweepIn(owner) => {
                        ring.step = PlacingStep::SweepOwnerPlaced;
                        return Some(owner);
                    }
                }
            }
        } else {
            // PlacingStep::SweepOwnerPlaced
            self.outrec_list[outrec_idx].nests_as_sweep = true;
        }

        let parent = self.outrec_list[outrec_idx]
            .owner()
            .map(|owner| &self.outrec_list[owner]);
        let parent_pp = parent.and_then(|p| p.polypath);
        let is_hole = parent_pp.is_some() && parent.is_some_and(|p| !p.polypath_is_hole);
        let pp = add_child(parent_pp.unwrap_or(0), &self.outrec_list[outrec_idx].path);
        self.outrec_list[outrec_idx].polypath = Some(pp);
        self.outrec_list[outrec_idx].polypath_is_hole = is_hole;
        None
    }

    /// Beyond 2^44 the sweep's rounding has nested rings where they don't lie.
    /// Only edges in the ring's band can share a scanline with it, so input
    /// elsewhere can't change where the sweep closes it
    /// Direct port from clipper.engine.cpp ClipperBase::IsInputSmall
    fn is_input_small(&mut self, outrec_idx: usize) -> bool {
        const LIMIT: u64 = 1 << 44;

        if self.sweep_bands.is_empty() {
            for lm in &self.minima_list {
                let mut v = lm.vertex;
                let y = self.vertex_arena[v].pt.y;
                let mut band = SweepBand {
                    top: y,
                    bottom: y,
                    is_small: true,
                };

                loop {
                    let pt = self.vertex_arena[v].pt;
                    band.top = band.top.min(pt.y);
                    band.bottom = band.bottom.max(pt.y);
                    band.is_small = band.is_small
                        && pt.x.unsigned_abs() <= LIMIT
                        && pt.y.unsigned_abs() <= LIMIT;
                    v = self.vertex_arena[v].next;
                    if (self.vertex_arena[v].flags & VertexFlags::LOCAL_MIN) != VertexFlags::EMPTY {
                        break;
                    }
                }

                // the edge into the next minimum spans up to it
                band.bottom = band.bottom.max(self.vertex_arena[v].pt.y);
                self.sweep_bands.push(band);
            }

            self.sweep_bands.sort_unstable_by_key(|band| band.top);
            let mut n = 0;

            for i in 0..self.sweep_bands.len() {
                let band = self.sweep_bands[i];
                if n > 0 && band.top <= self.sweep_bands[n - 1].bottom {
                    let prev = &mut self.sweep_bands[n - 1];
                    prev.bottom = prev.bottom.max(band.bottom);
                    prev.is_small = prev.is_small && band.is_small;
                } else {
                    self.sweep_bands[n] = band;
                    n += 1;
                }
            }

            self.sweep_bands.truncate(n);
        }

        let top = self.outrec_list[outrec_idx].bounds.top;
        let after = self.sweep_bands.partition_point(|band| band.top <= top);
        after > 0 && self.sweep_bands[after - 1].is_small
    }

    /// An unplaced sibling keeps its sweep owner, and one placed as the sweep has
    /// it holds the parent the sweep gives it, so a sibling of the ring's sweep
    /// type adds no nesting level, and nor does a ring joined into its owner
    /// Direct port from clipper.engine.cpp IsSweepSibling
    fn is_sweep_sibling(&self, owner: usize, outrec_idx: usize) -> bool {
        let ring = &self.outrec_list[owner];
        (ring.is_sweep_ring
            && ring.is_sweep_outer == self.outrec_list[outrec_idx].is_sweep_outer
            && (ring.polypath.is_none() || ring.nests_as_sweep))
            || ring.is_joined
    }

    /// At a ring's close the region right of the previous hot edge is the ring's
    /// exterior, which settles containment exactly where vertex tests can't, as
    /// when the rings overlap by under a unit (#15)
    /// Port from clipper.engine.cpp ClipperBase::CheckSweepOwner. Unlike C++, it
    /// leaves the owner alone if either ring has no points, which C++ assumes they
    /// have. And where C++ calls RecursiveCheckOwners for the owner it gives the
    /// ring and then sets the ring's `nests_as_sweep`, it leaves both to its caller
    fn check_sweep_owner(&mut self, outrec_idx: usize, sweep_owner: usize) -> SweepNesting {
        if !self.outrec_list[sweep_owner].is_sweep_ring {
            return SweepNesting::Unsettled;
        }

        // an owner the sweep left unowned goes to the root unchanged, so it nests as the sweep
        // has it before it's placed
        let at_root = self.outrec_list[sweep_owner].polypath.is_none()
            && self.outrec_list[sweep_owner].owner().is_none()
            && self.check_bounds(sweep_owner);

        let ring = &self.outrec_list[sweep_owner];
        if !at_root && (ring.polypath.is_none() || !ring.nests_as_sweep) {
            return SweepNesting::Unsettled;
        }

        let inside = ring.is_sweep_outer != self.outrec_list[outrec_idx].is_sweep_outer;
        let expected = if inside {
            Some(sweep_owner)
        } else {
            ring.owner()
        };

        if self.outrec_list[outrec_idx].owner() != expected {
            if (!inside && self.outrec_list[outrec_idx].owner() != Some(sweep_owner))
                || !self.is_input_small(outrec_idx)
            {
                return SweepNesting::Unsettled;
            }
            let (Some(op1), Some(op2)) = (
                self.outrec_list[outrec_idx].pts(),
                self.outrec_list[sweep_owner].pts(),
            ) else {
                return SweepNesting::Unsettled;
            };
            let side = if inside {
                PointInPolygonResult::IsOutside
            } else {
                PointInPolygonResult::IsInside
            };
            if has_vertex_clearly_on(op1, op2, &self.outpt_arena, side) {
                return SweepNesting::Unsettled;
            }

            self.outrec_list[outrec_idx].set_owner(expected);

            if let Some(expected) = expected {
                if self.outrec_list[expected].polypath.is_none() {
                    return SweepNesting::AsSweepIn(expected);
                }
            }
        }

        SweepNesting::AsSweep
    }
}

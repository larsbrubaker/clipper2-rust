//! PolyTree nesting: bounds, split owners and the sweep's own record of where it
//! closed each ring
//!
//! Port from clipper.engine.cpp; unlike C++, a child module of engine.rs, to keep
//! that file within its length limit.

use super::{ClipperBase, OutPt, SweepBand, VertexFlags};
use crate::core::{get_bounds, Path64, Point64, PointInPolygonResult};
use crate::engine_fns::{
    build_path64_from_outpt, get_real_outrec, is_valid_owner, point_in_op_polygon,
};
use crate::engine_public::PolyTree64;
use crate::stripe_index::path2_contains_path1_indexed;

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
    /// Direct port from clipper.engine.cpp CheckSplitOwner (line 2941)
    fn check_split_owner(
        &mut self,
        outrec_idx: usize,
        splits_owner: usize,
        skip_owner: Option<usize>,
    ) -> bool {
        // nb: index the list on every pass, as CheckBounds below can append to it (#1029)
        let mut idx = 0;
        while let Some(split_idx) = self.outrec_list[splits_owner]
            .splits
            .as_ref()
            .and_then(|splits| splits.get(idx).copied())
        {
            idx += 1;
            if self.outrec_list[split_idx].pts().is_none()
                && self.outrec_list[split_idx].splits.is_some()
            {
                if self.outrec_list[split_idx].recursive_split() == Some(outrec_idx) {
                    continue;
                }
                // emptied OutRecs can reference each other
                self.outrec_list[split_idx].set_recursive_split(Some(outrec_idx));

                if self.check_split_owner(outrec_idx, split_idx, skip_owner) {
                    return true; // #942
                }
            }
            let disposed = self.outrec_list[split_idx].is_disposed;
            let real_split = get_real_outrec(&self.outrec_list, split_idx);
            let split = match real_split {
                // a disposed split leads on to its source's owner, which is no piece of the
                // source
                Some(s) if s != outrec_idx && !(disposed && Some(s) == skip_owner) => s,
                _ => continue,
            };

            if self.outrec_list[split].recursive_split() == Some(outrec_idx) {
                continue;
            }
            self.outrec_list[split].set_recursive_split(Some(outrec_idx));

            if self.outrec_list[split].splits.is_some()
                && self.check_split_owner(outrec_idx, split, skip_owner)
            {
                return true;
            }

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
        false
    }

    /// Recursively check and set owners for polytree building
    /// Direct port from clipper.engine.cpp RecursiveCheckOwners (line 2967)
    pub fn recursive_check_owners(&mut self, outrec_idx: usize, polytree: &mut PolyTree64) {
        self.recursive_check_owners_into(outrec_idx, &mut |parent, path| {
            polytree.add_child(parent, path.clone())
        });
    }

    /// [`Self::recursive_check_owners`] for either kind of tree
    /// Port from clipper.engine.cpp RecursiveCheckOwners; unlike C++, which
    /// calls the virtual PolyPath::AddChild, `add_child(parent, path)` adds the
    /// node to the destination tree and returns its index. The ring records
    /// whether that node is a hole, having no tree to ask
    pub(crate) fn recursive_check_owners_into(
        &mut self,
        outrec_idx: usize,
        add_child: &mut dyn FnMut(usize, &Path64) -> usize,
    ) {
        if self.outrec_list[outrec_idx].polypath.is_some()
            || self.outrec_list[outrec_idx].bounds.is_empty()
        {
            return;
        }

        let mut sweep_owner = if self.outrec_list[outrec_idx].is_sweep_ring {
            self.outrec_list[outrec_idx].owner()
        } else {
            None
        };
        while let Some(s) = sweep_owner.filter(|&s| self.outrec_list[s].is_joined) {
            sweep_owner = self.outrec_list[s].owner();
        }

        let mut sweep_chain = self.outrec_list[outrec_idx].is_sweep_ring;
        let mut chain_end = None;

        // a disposed split leads past its source to the source's owner, which the search then
        // skips. Once the ring lies in an owner's bounds but not inside it, they may overlap by
        // under a unit, and from there a disposed split counts as before
        let mut skip_disposed = true;

        // a twist's owner was checked when it was kept, and its corners on the owner's boundary
        // leave containment ambiguous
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
                        chain_end = Some(owner);
                        break;
                    }
                    skip_disposed = false;
                }
            }
            sweep_chain = sweep_chain && self.is_sweep_sibling(owner, outrec_idx);
            let new_owner = self.outrec_list[owner].owner();
            self.outrec_list[outrec_idx].set_owner(new_owner);
        }

        if let Some(owner) = self.outrec_list[outrec_idx].owner() {
            if self.outrec_list[owner].polypath.is_none() {
                self.recursive_check_owners_into(owner, add_child);
            }
        }

        // the chain ends at the root or inside a ring of the other type, as the sweep has it if
        // that ring nests so
        let owner = self.outrec_list[outrec_idx].owner();
        let is_outer = self.outrec_list[outrec_idx].is_sweep_outer;
        let nests_as_sweep = sweep_chain
            && match owner {
                None => true,
                Some(owner) => {
                    let end = &self.outrec_list[owner];
                    chain_end == Some(owner)
                        && end.is_sweep_ring
                        && end.is_sweep_outer != is_outer
                        && end.nests_as_sweep
                }
            };
        self.outrec_list[outrec_idx].nests_as_sweep = nests_as_sweep;

        // past same-type siblings, the ring the climb accepts is the one the sweep puts the ring
        // beside
        if let Some(end) = chain_end.filter(|_| sweep_chain) {
            let ring = &self.outrec_list[end];
            if ring.is_sweep_ring && ring.is_sweep_outer == is_outer {
                sweep_owner = Some(end);
            }
        }

        if let Some(sweep_owner) = sweep_owner {
            self.check_sweep_owner(outrec_idx, sweep_owner, add_child);
        }

        let parent = self.outrec_list[outrec_idx]
            .owner()
            .map(|owner| &self.outrec_list[owner]);
        let parent_pp = parent.and_then(|p| p.polypath);
        let is_hole = parent_pp.is_some() && parent.is_some_and(|p| !p.polypath_is_hole);
        let pp = add_child(parent_pp.unwrap_or(0), &self.outrec_list[outrec_idx].path);
        self.outrec_list[outrec_idx].polypath = Some(pp);
        self.outrec_list[outrec_idx].polypath_is_hole = is_hole;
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
    /// Port from clipper.engine.cpp ClipperBase::CheckSweepOwner; unlike C++,
    /// `add_child` stands in for the PolyPath, and it leaves the owner alone if
    /// either ring has no points, which C++ assumes they have
    fn check_sweep_owner(
        &mut self,
        outrec_idx: usize,
        sweep_owner: usize,
        add_child: &mut dyn FnMut(usize, &Path64) -> usize,
    ) {
        if !self.outrec_list[sweep_owner].is_sweep_ring {
            return;
        }

        // an owner the sweep left unowned goes to the root unchanged, so it nests as the sweep
        // has it before it's placed
        let at_root = self.outrec_list[sweep_owner].polypath.is_none()
            && self.outrec_list[sweep_owner].owner().is_none()
            && self.check_bounds(sweep_owner);

        let ring = &self.outrec_list[sweep_owner];
        if !at_root && (ring.polypath.is_none() || !ring.nests_as_sweep) {
            return;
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
                return;
            }
            let (Some(op1), Some(op2)) = (
                self.outrec_list[outrec_idx].pts(),
                self.outrec_list[sweep_owner].pts(),
            ) else {
                return;
            };
            let side = if inside {
                PointInPolygonResult::IsOutside
            } else {
                PointInPolygonResult::IsInside
            };
            if has_vertex_clearly_on(op1, op2, &self.outpt_arena, side) {
                return;
            }

            self.outrec_list[outrec_idx].set_owner(expected);

            if let Some(expected) = expected {
                if self.outrec_list[expected].polypath.is_none() {
                    self.recursive_check_owners_into(expected, add_child);
                }
            }
        }

        self.outrec_list[outrec_idx].nests_as_sweep = true;
    }
}

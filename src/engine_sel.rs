//! The edges' order at the top of a scanbeam: projects them there and merge sorts
//! the out of order windows to find the intersections
//!
//! Port from clipper.engine.cpp; unlike C++, a child module of engine.rs, to keep
//! that file within its length limit.

use super::{AelNext, ClipperBase};
use crate::core::round_to_int64;

/// AEL positions [lo, hi), starting at edge `first`, whose curr_x order is broken.
/// Edges outside every window are already in place.
/// Direct port from clipper.engine.h ClipperBase::SelWindow
#[derive(Debug, Clone, Copy)]
pub(super) struct SelWindow {
    lo: usize,
    hi: usize,
    max_x: i64,
    first: usize, // index into active arena
}

impl ClipperBase {
    /// e, at AEL position i, is left of max_x, the largest curr_x before it. Grows
    /// or starts the window that ends at e so that it holds every earlier edge
    /// further right, merging the windows it reaches.
    /// Direct port from clipper.engine.cpp AddToSelWindow
    fn add_to_sel_window(&mut self, e_idx: usize, i: usize, max_x: i64) {
        let x = self.active_arena[e_idx].curr_x;
        let mut lo = i;
        let mut first = e_idx;

        loop {
            let base = self.sel_windows.last().map_or(0, |w| w.hi);
            while lo > base {
                // an edge at position lo > 0 has a predecessor
                let prev = self.active_arena[first].prev_in_ael().unwrap();
                if self.active_arena[prev].curr_x <= x {
                    break;
                }
                first = prev;
                lo -= 1;
            }

            match self.sel_windows.last() {
                Some(w) if lo <= base && w.max_x > x => {
                    lo = w.lo;
                    first = w.first;
                    self.sel_windows.pop();
                }
                _ => break,
            }
        }

        self.sel_windows.push(SelWindow {
            lo,
            hi: i + 1,
            max_x,
            first,
        });
    }

    /// Sets each curr_x for top_y and returns true when the edges are still sorted
    /// by it (ie no intersections)
    /// Port from clipper.engine.cpp AdjustCurrXAndFindSelWindows; unlike C++, it
    /// walks ClipperBase::ael_next
    fn adjust_curr_x_and_find_sel_windows(&mut self, top_y: i64) -> bool {
        self.sel_windows.clear();
        self.top_edges = None;
        let mut top_tail: Option<usize> = None;
        let mut max_x = i64::MIN;
        let mut i = 0;
        // END is past every slot, so the lookup in the links ends the walk
        let mut e_idx = self.actives.unwrap_or(AelNext::END as usize);
        let mut arena = &mut self.active_arena[..];
        let mut links = self.ael_next.as_slice();

        while let Some(&next) = links.get(e_idx) {
            // it is safe to ignore 'joined' edges here because
            // if necessary they will be split in IntersectEdges()
            let e = &mut arena[e_idx];
            // Every edge spans the scanbeam, so this matches top_x() with one test.
            // A vertical edge has dx == +/-0.0 and gets bot.x from the formula.
            debug_assert!(e.top.y <= top_y && top_y < e.bot.y);
            let ends = top_y == e.top.y;
            let x = if ends {
                e.top.x
            } else {
                e.bot.x + round_to_int64(e.dx * (top_y - e.bot.y) as f64)
            };
            e.curr_x = x;
            if ends {
                e.set_next_at_top(None);
                match top_tail {
                    Some(tail) => arena[tail].set_next_at_top(Some(e_idx)),
                    None => self.top_edges = Some(e_idx),
                }
                top_tail = Some(e_idx);
            }

            if x < max_x {
                self.add_to_sel_window(e_idx, i, max_x);
                arena = &mut self.active_arena[..];
                links = self.ael_next.as_slice();
            } else {
                max_x = x;
            }
            i += 1;
            e_idx = next as usize;
        }

        self.sel_windows.is_empty()
    }

    /// Merges the sorted ranges [lo, mid) and [mid, hi) of sel_order in place. An
    /// edge taken from the right range intersects every edge it passes, nearest
    /// first.
    /// Direct port from clipper.engine.cpp MergeSelRange
    fn merge_sel_range(&mut self, mut lo: usize, mut mid: usize, hi: usize, top_y: i64) {
        let x = |base: &Self, i: usize| base.active_arena[base.sel_order[i]].curr_x;
        if x(self, mid - 1) <= x(self, mid) {
            return;
        }

        while lo < mid && mid < hi {
            let right = self.sel_order[mid];
            if self.active_arena[right].curr_x < x(self, lo) {
                for i in (lo + 1..=mid).rev() {
                    let left = self.sel_order[i - 1];
                    self.add_new_intersect_node(left, right, top_y);
                    self.sel_order[i] = left;
                }
                self.sel_order[lo] = right;
                mid += 1;
            }
            lo += 1;
        }
    }

    /// Build the intersection list
    /// Direct port from clipper.engine.cpp BuildIntersectList
    pub(super) fn build_intersect_list(&mut self, top_y: i64) -> bool {
        match self.actives {
            Some(e) if self.ael_next.get(e).is_some() => {}
            _ => return false,
        }

        // Calculate edge positions at the top of the current scanbeam, and from this
        // we will determine the intersections required to reach these new positions.
        // If the edges are still in order there are no intersections, so the sort
        // can be skipped.
        if self.adjust_curr_x_and_find_sel_windows(top_y) {
            self.curr_x_at_top = true;
            return false;
        }

        // A stable bottom-up merge sort by curr_x finds the intersections, and only
        // edges inside a window ever move. Merge blocks stay aligned to the AEL head
        // and windows are visited left to right, which keeps the full sort's node
        // order for intersections at the same point. sel_order is indexed by AEL
        // position, though only the window slots are used.
        let end = self.sel_windows.last().map_or(0, |w| w.hi);
        if self.sel_order.len() < end {
            self.sel_order.resize(end, super::NONE);
        }

        for w in &self.sel_windows {
            let mut e = Some(w.first);
            for slot in &mut self.sel_order[w.lo..w.hi] {
                // a window covers consecutive AEL edges
                let e_idx = e.unwrap();
                *slot = e_idx;
                e = self.ael_next.get(e_idx);
            }
        }

        let mut half = 1;
        while !self.sel_windows.is_empty() {
            let block = half << 1;
            let mut kept = 0;

            for k in 0..self.sel_windows.len() {
                let w = self.sel_windows[k];
                let mut mid = w.lo / block * block + half;
                if mid <= w.lo {
                    mid += block;
                }
                while mid < w.hi {
                    self.merge_sel_range(w.lo.max(mid - half), mid, w.hi.min(mid + half), top_y);
                    mid += block;
                }
                if w.lo / block != (w.hi - 1) / block {
                    self.sel_windows[kept] = w;
                    kept += 1;
                }
            }

            self.sel_windows.truncate(kept);
            half <<= 1;
        }

        !self.intersect_nodes.is_empty()
    }
}

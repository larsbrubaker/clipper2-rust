//! Y-stripe point-in-polygon accelerator for PolyTree nesting
//!
//! Port from clipper.engine.h StripeIndex and clipper.engine.cpp. It buckets a
//! ring's edges into horizontal Y stripes so a query only scans the stripe that
//! spans pt.y (~O(sqrt n) rather than O(n)). After KiCad's POLY_YSTRIPES_INDEX.

#[cfg(test)]
use crate::core::Path64;
use crate::core::{cross_product_sign, Point64, PointInPolygonResult};
use crate::engine::{OutPt, OutRec};
use crate::engine_fns::{get_clean_path, path2_contains_path1, path2_contains_path1_outpt};

#[derive(Debug, Clone, Copy)]
struct StripeEdge {
    a: Point64,
    b: Point64,
}

/// Port from clipper.engine.h StripeIndex; unlike C++, the stripe count is
/// `stripes.len()` and edge indices are u32.
#[derive(Debug, Clone, Default)]
pub(crate) struct StripeIndex {
    edges: Vec<StripeEdge>,
    /// edge indices per stripe, empty when `edges` is
    stripes: Vec<Vec<u32>>,
    y_min: i64,
    stripe_height: i64,
}

impl StripeIndex {
    /// Port from clipper.engine.cpp StripeIndex::BuildFromPath; unlike C++, built
    /// only for tests, its only callers
    #[cfg(test)]
    pub(crate) fn build_from_path(&mut self, path: &Path64) {
        let mut edges = Vec::new();
        if path.len() >= 3 {
            edges.reserve(path.len());
            let mut a = path[path.len() - 1];
            for &b in path {
                if a != b {
                    edges.push(StripeEdge { a, b });
                }
                a = b;
            }
        }
        self.build(edges);
    }

    /// Direct port from clipper.engine.cpp StripeIndex::BuildFromRing
    pub(crate) fn build_from_ring(&mut self, op: usize, outpt_arena: &[OutPt]) {
        let mut edges = Vec::new();
        if outpt_arena[op].next_idx() != op
            && outpt_arena[op].prev_idx() != outpt_arena[op].next_idx()
        {
            let mut cur = op;
            loop {
                let nxt = outpt_arena[cur].next_idx();
                let (a, b) = (outpt_arena[cur].pt, outpt_arena[nxt].pt);
                if a != b {
                    edges.push(StripeEdge { a, b });
                }
                cur = nxt;
                if cur == op {
                    break;
                }
            }
        }
        self.build(edges);
    }

    /// Direct port from clipper.engine.h StripeIndex::EdgeCount
    #[cfg(test)]
    pub(crate) fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// True for a ring that was declined (or never built): callers must then use
    /// the brute-force test
    /// Direct port from clipper.engine.h StripeIndex::Empty
    pub(crate) fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    /// Port from clipper.engine.cpp StripeIndex::YToStripe; unlike C++, where it
    /// overflows, a y further than i64::MAX from y_min saturates
    fn y_to_stripe(&self, y: i64) -> usize {
        let s = y.saturating_sub(self.y_min) / self.stripe_height;
        s.clamp(0, self.stripes.len() as i64 - 1) as usize
    }

    /// Port from clipper.engine.cpp StripeIndex::Build; unlike C++, the stripe
    /// height is computed in i128, as C++ overflows on rings taller than i64::MAX
    fn build(&mut self, edges: Vec<StripeEdge>) {
        *self = Self::default();
        let Some(first) = edges.first() else {
            return;
        };
        if !edge_ids_fit(edges.len()) {
            return;
        }

        let (mut y_min, mut y_max) = (first.a.y, first.a.y);
        for e in &edges {
            y_min = y_min.min(e.a.y.min(e.b.y));
            y_max = y_max.max(e.a.y.max(e.b.y));
        }

        // Brute force calls every point outside a zero-height ring, even one on
        // the ring, so decline it rather than answer IsOn.
        if y_max == y_min {
            return;
        }

        let count = ((edges.len() as f64).sqrt() as usize).clamp(1, 65536);
        // in i128, as the height of a ring can exceed i64::MAX
        let height = (y_max as i128 - y_min as i128 + count as i128 - 1) / count as i128;
        self.y_min = y_min;
        self.stripe_height = i64::try_from(height).unwrap_or(i64::MAX);
        self.stripes = vec![Vec::new(); count];

        // Decline rings whose edges each span many stripes (tall "comb" edges);
        // indexing loses to brute force there.
        let span = |index: &Self, e: &StripeEdge| {
            index.y_to_stripe(e.a.y.min(e.b.y))..=index.y_to_stripe(e.a.y.max(e.b.y))
        };
        if exceeds_ref_budget(edges.iter().map(|e| span(self, e).count()), edges.len()) {
            *self = Self::default();
            return;
        }

        for (i, e) in edges.iter().enumerate() {
            for s in span(self, e) {
                self.stripes[s].push(i as u32);
            }
        }
        self.edges = edges;
    }

    /// Direct port from clipper.engine.cpp StripeIndex::PointInPolygon
    pub(crate) fn point_in_polygon(&self, pt: Point64) -> PointInPolygonResult {
        if self.edges.is_empty() {
            return PointInPolygonResult::IsOutside;
        }

        let mut inside = false;
        for &idx in &self.stripes[self.y_to_stripe(pt.y)] {
            let e = &self.edges[idx as usize];

            // Skip edges that cannot meet the rightward ray.
            if (e.a.y < pt.y && e.b.y < pt.y)
                || (e.a.y > pt.y && e.b.y > pt.y)
                || (e.a.x < pt.x && e.b.x < pt.x)
            {
                continue;
            }

            let cross = cross_product_sign(e.a, e.b, pt);

            // The skip above already bounds pt.y and the upper x, so on-segment
            // needs only the lower x.
            if cross == 0 && pt.x >= e.a.x.min(e.b.x) {
                return PointInPolygonResult::IsOn;
            }

            // Half-open crossing so horizontal edges never affect parity (IsOn only).
            if (e.a.y > pt.y) != (e.b.y > pt.y)
                && (if e.b.y > pt.y { cross > 0 } else { cross < 0 })
            {
                inside = !inside;
            }
        }

        if inside {
            PointInPolygonResult::IsInside
        } else {
            PointInPolygonResult::IsOutside
        }
    }
}

/// Whether every edge number of a non-empty ring fits a stripe's u32 entry.
/// C++ stores signed 32-bit edge IDs. Above INT32_MAX a narrowed ID can lead to
/// an out-of-bounds read during a query. Rust stores unsigned 32-bit IDs and
/// declines indexing when the last ID exceeds u32::MAX.
fn edge_ids_fit(edge_count: usize) -> bool {
    u32::try_from(edge_count - 1).is_ok()
}

/// Whether a ring's edges reference more stripes than 8 per edge. Summed in u64,
/// as C++ uses int64_t: the references of a ring can exceed a 32-bit usize.
/// Port from clipper.engine.cpp StripeIndex::Build
fn exceeds_ref_budget(spans: impl Iterator<Item = usize>, edge_count: usize) -> bool {
    spans.map(|n| n as u64).sum::<u64>() > edge_count as u64 * 8
}

/// [`path2_contains_path1_outpt`] using a StripeIndex cached on the owner. Small
/// owners, declined rings and the ambiguous case use the brute-force tests, so
/// the results match.
/// Port from clipper.engine.cpp Path2ContainsPath1Indexed; unlike C++, which
/// assumes the owner has points, returns false when it has none
pub(crate) fn path2_contains_path1_indexed(
    op1: usize,
    owner: &mut OutRec,
    outpt_arena: &[OutPt],
    index_threshold: usize,
) -> bool {
    let Some(owner_pts) = owner.pts() else {
        return false;
    };
    if owner.path.len() <= index_threshold {
        return path2_contains_path1_outpt(op1, owner_pts, outpt_arena);
    }

    // only valid once the owner's pts are stable, ie after CheckBounds
    let index = owner.pip_index.get_or_insert_with(|| {
        let mut index = Box::<StripeIndex>::default();
        index.build_from_ring(owner_pts, outpt_arena);
        index
    });
    if index.is_empty() {
        return path2_contains_path1_outpt(op1, owner_pts, outpt_arena);
    }

    let mut pip = PointInPolygonResult::IsOn;
    let mut op = op1;
    loop {
        match index.point_in_polygon(outpt_arena[op].pt) {
            PointInPolygonResult::IsOutside => {
                if pip == PointInPolygonResult::IsOutside {
                    return false;
                }
                pip = PointInPolygonResult::IsOutside;
            }
            PointInPolygonResult::IsInside => {
                if pip == PointInPolygonResult::IsInside {
                    return true;
                }
                pip = PointInPolygonResult::IsInside;
            }
            PointInPolygonResult::IsOn => {}
        }
        op = outpt_arena[op].next_idx();
        if op == op1 {
            break;
        }
    }

    // ambiguous, defer to the exact cleaned-path test (#973)
    path2_contains_path1(
        &get_clean_path(op1, outpt_arena),
        &get_clean_path(owner_pts, outpt_arena),
    )
}

#[cfg(test)]
#[path = "stripe_index_tests.rs"]
mod tests;

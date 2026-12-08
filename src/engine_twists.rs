//! Judging twisted loops: whether a small loop split off an output ring, wound
//! against it, is a region the input really has
//!
//! Port from clipper.engine.cpp; unlike C++, a child module of engine.rs, to keep
//! that file within its length limit.
//!
//! Every orientation test here may subtract in i64 (cross_product_sign_narrow).
//! Its points are input vertices, output points or loop corners that have passed
//! is_in_range (directly, or through add_edge_winding returning true), those
//! points doubled, or q. q is in half units and lies within the bounds of the
//! doubled corners: it is twice the corners' mean, and rounding to f64 and then to
//! an integer can't cross those integer bounds, which are exact as offsets from ip
//! (below 2^42, as the corners are local). So every coordinate is within
//! 2 * MAX_COORD of zero, and every difference within 4 * MAX_COORD = 2^63 - 4.

use super::{ClipType, ClipperBase, PathType, VertexFlags};
use crate::core::{
    constants, cross_product_sign_narrow, distance_sqr, get_closest_point_on_segment,
    perpendic_dist_from_line_sqrd, Point64, PointD,
};
use crate::engine_fns::{is_valid_closed_path, is_very_small_triangle, pts_really_close};
use crate::FillRule;

/// Direct port from clipper.engine.cpp IsInRange
fn is_in_range(pt: Point64) -> bool {
    pt.x <= constants::MAX_COORD
        && pt.x >= constants::MIN_COORD
        && pt.y <= constants::MAX_COORD
        && pt.y >= constants::MIN_COORD
}

/// pt in half units
/// Direct port from clipper.engine.cpp AddEdgeWinding, which writes it inline
fn doubled(pt: Point64) -> Point64 {
    Point64::new(2 * pt.x, 2 * pt.y)
}

/// Adds the winding of edge a->b around q, whose coordinates are in half units.
/// Returns false when q is on the edge, or when an end is out of range and the
/// doubled coordinates could overflow.
/// Direct port from clipper.engine.cpp AddEdgeWinding
fn add_edge_winding(a: Point64, b: Point64, q: Point64, wind: &mut i32) -> bool {
    if !is_in_range(a) || !is_in_range(b) {
        return false;
    }

    let (a2, b2) = (doubled(a), doubled(b));

    if (a2.y <= q.y) == (b2.y <= q.y) {
        return !(a2.y == q.y && (a2.x == q.x || (b2.y == q.y && (a2.x < q.x) != (b2.x < q.x))));
    }

    let side = cross_product_sign_narrow(a2, b2, q);

    if side == 0 {
        return false;
    }

    if (b2.y > a2.y) == (side > 0) {
        *wind += side;
    }

    true
}

/// Direct port from clipper.engine.cpp IsFilledWinding
fn is_filled_winding(wind: i32, fillrule: FillRule) -> bool {
    match fillrule {
        FillRule::EvenOdd => wind & 1 != 0,
        FillRule::NonZero => wind != 0,
        FillRule::Positive => wind > 0,
        FillRule::Negative => wind < 0,
    }
}

/// Whether segment a-b meets the interior of triangle t or runs along part of one
/// of its sides, by exact separating axes
/// Direct port from clipper.engine.cpp SegmentEntersTriangle
fn segment_enters_triangle(t: &[Point64; 3], a: Point64, b: Point64) -> bool {
    if a == b {
        return false;
    }

    let orient = cross_product_sign_narrow(t[0], t[1], t[2]);
    let mut along_side = false;
    let (mut below, mut above) = (0, 0);

    for i in 0..3 {
        let side_a = cross_product_sign_narrow(t[i], t[(i + 1) % 3], a);
        let side_b = cross_product_sign_narrow(t[i], t[(i + 1) % 3], b);

        if side_a == 0 && side_b == 0 {
            along_side = true;
        } else if side_a != orient && side_b != orient {
            return false;
        }

        let side = cross_product_sign_narrow(a, b, t[i]);
        below += i32::from(side < 0);
        above += i32::from(side > 0);
    }

    along_side || (below != 0 && above != 0)
}

impl ClipperBase {
    /// Rounding a neck narrower than a unit can twist it into an X, leaving a
    /// triangular loop beyond it with the opposite sign. The loop is a real
    /// region when, at a point q inside it and inside the rest of the ring, the
    /// input's answer is the one the loop claims, and no point of the loop farther
    /// than NEAR_DIST from the input can differ from q. The answer changes only
    /// across input edges and the ring's winding only across its own edges, so
    /// each such edge entering the loop may leave beyond it, as seen from q, only
    /// a piece within NEAR_DIST of one input edge. No other ring may enter the
    /// loop. A path or ring wholly inside the loop and beyond NEAR_DIST of its
    /// sides is left out, its winding at q too, since the loop claims only the
    /// region around it. A PolyTree may already have nested such a ring under the
    /// rest of the ring instead of under the loop, so there it still counts.
    ///
    /// clean_collinear also asks about a very small triangle that is no twist,
    /// which claims its region alone. That one passes `waits_for`, and a pending
    /// twist winding around q is written there instead of ending the search, so
    /// that it can be judged again after that twist, even if a later ring says no.
    ///
    /// Port from clipper.engine.cpp ClipperBase::IsTwistARegion; unlike C++, it
    /// reads polypath_is_hole instead of asking the PolyPath, and returns false
    /// for a twist without points, which C++ assumes it has
    pub(super) fn is_twist_a_region(
        &self,
        twist: usize,
        mut waits_for: Option<&mut Option<usize>>,
    ) -> bool {
        // a point nearer than this to an input edge may lie on either side of the rounded
        // output's boundary
        const NEAR_DIST: f64 = 0.7;
        // relative to ip, doubles below this give distances to within a thousandth of a unit
        const LOCAL_LIMIT: i64 = 1 << 40;

        let ring = &self.outrec_list[twist];
        let outrec = ring.owner().filter(|_| ring.is_twist);
        let Some(twist_pts) = self.outrec_list[twist].pts() else {
            return false;
        };
        let op1 = &self.outpt_arena[twist_pts];
        let op2 = &self.outpt_arena[op1.next_idx()];
        let ip = op1.pt;
        let corners = [ip, op2.pt, self.outpt_arena[op2.next_idx()].pt];

        let is_local =
            |pt: Point64| (pt.x - ip.x).abs() < LOCAL_LIMIT && (pt.y - ip.y).abs() < LOCAL_LIMIT;
        let is_near = |pt: Point64, s0: Point64, s1: Point64| {
            let local = |p: Point64| PointD::new((p.x - ip.x) as f64, (p.y - ip.y) as f64);
            let p = local(pt);
            distance_sqr(p, get_closest_point_on_segment(p, local(s0), local(s1)))
                < NEAR_DIST * NEAR_DIST
        };

        if !corners.iter().all(|&c| is_in_range(c))
            || !is_local(corners[1])
            || !is_local(corners[2])
        {
            return false;
        }

        // a small triangle is a region only when it has room for a point NEAR_DIST from each of
        // its sides
        if is_very_small_triangle(twist_pts, &self.outpt_arena) {
            // from the close pair, whose differences are at most 1, the doubled area is exact
            let k = if pts_really_close(corners[0], corners[1]) {
                0
            } else if pts_really_close(corners[1], corners[2]) {
                1
            } else {
                2
            };
            let (a, b, c) = (corners[k], corners[(k + 1) % 3], corners[(k + 2) % 3]);
            let twice_area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            let perimeter =
                distance_sqr(a, b).sqrt() + distance_sqr(b, c).sqrt() + distance_sqr(c, a).sqrt();

            if (twice_area.unsigned_abs() as f64) < NEAR_DIST * perimeter {
                return false;
            }
        }

        // q is the loop's centroid, rounded to half units
        let centroid = |a: i64, b: i64| (2.0 * (a + b) as f64 / 3.0).round() as i64;
        let q = Point64::new(
            2 * ip.x + centroid(corners[1].x - ip.x, corners[2].x - ip.x),
            2 * ip.y + centroid(corners[1].y - ip.y, corners[2].y - ip.y),
        );
        let orient = cross_product_sign_narrow(corners[0], corners[1], corners[2]);
        let mut loop_wind = 0;

        for i in 0..3 {
            if !add_edge_winding(corners[i], corners[(i + 1) % 3], q, &mut loop_wind) {
                return false;
            }
        }

        let is_strictly_inside = |pt: Point64| {
            (0..3)
                .all(|i| cross_product_sign_narrow(corners[i], corners[(i + 1) % 3], pt) == orient)
        };
        // the part of the loop beyond u-v from q is its corners there and a chord that u-v spans
        // when neither end is inside the loop, so it's all near s0-s1 when they are
        let cut_is_near = |u: Point64, v: Point64, s0: Point64, s1: Point64| {
            let q_side = cross_product_sign_narrow(doubled(u), doubled(v), q);
            !is_strictly_inside(u)
                && !is_strictly_inside(v)
                && is_near(u, s0, s1)
                && is_near(v, s0, s1)
                && corners
                    .iter()
                    .all(|&c| cross_product_sign_narrow(u, v, c) * q_side > 0 || is_near(c, s0, s1))
        };
        // edges outside these bounds can't come within NEAR_DIST of the loop
        let left = corners[0].x.min(corners[1].x).min(corners[2].x) - 1;
        let right = corners[0].x.max(corners[1].x).max(corners[2].x) + 1;
        let top = corners[0].y.min(corners[1].y).min(corners[2].y) - 1;
        let bottom = corners[0].y.max(corners[1].y).max(corners[2].y) + 1;
        // a path or ring only partly this deep still vetoes the loop at its edge with exactly
        // one deep end
        let is_deep = |pt: Point64| {
            pt.x > left
                && pt.x < right
                && pt.y > top
                && pt.y < bottom
                && is_strictly_inside(pt)
                && (0..3).all(|i| {
                    perpendic_dist_from_line_sqrd(pt, corners[i], corners[(i + 1) % 3])
                        >= NEAR_DIST * NEAR_DIST
                })
        };
        let mut near_edges: Vec<(Point64, Point64)> = Vec::new();
        let mut wind = [0, 0];

        for lm in &self.minima_list {
            if lm.is_open {
                continue;
            }

            let w = &mut wind[usize::from(lm.polytype == PathType::Clip)];
            let mut v = lm.vertex;

            // each closed path's edges run from one local minimum to the next
            loop {
                let next = self.vertex_arena[v].next;
                let u0 = self.vertex_arena[v].pt;
                let u1 = self.vertex_arena[next].pt;

                let deep = is_deep(u0) && is_deep(u1);

                if !deep && !add_edge_winding(u0, u1, q, w) {
                    return false;
                }

                if !deep
                    && u0.x.max(u1.x) >= left
                    && u0.x.min(u1.x) <= right
                    && u0.y.max(u1.y) >= top
                    && u0.y.min(u1.y) <= bottom
                {
                    let local = is_local(u0) && is_local(u1);

                    if segment_enters_triangle(&corners, u0, u1)
                        && (!local || !cut_is_near(u0, u1, u0, u1))
                    {
                        return false;
                    }

                    if local {
                        near_edges.push((u0, u1));
                    }
                }

                v = next;
                if (self.vertex_arena[v].flags & VertexFlags::LOCAL_MIN) != VertexFlags::EMPTY {
                    break;
                }
            }
        }

        let (mut rest_wind, mut other_wind) = (0, 0);

        for (ring_idx, ring) in self.outrec_list.iter().enumerate() {
            if ring_idx == twist
                || ring.is_open
                || !is_valid_closed_path(ring.pts(), &self.outpt_arena)
            {
                continue;
            }
            let Some(start) = ring.pts() else { continue };
            let pt = self.outpt_arena[start].pt;
            let (mut ring_left, mut ring_right, mut ring_top, mut ring_bottom) =
                (pt.x, pt.x, pt.y, pt.y);
            let mut op2 = self.outpt_arena[start].next_idx();

            while op2 != start {
                let pt = self.outpt_arena[op2].pt;
                ring_left = ring_left.min(pt.x);
                ring_right = ring_right.max(pt.x);
                ring_top = ring_top.min(pt.y);
                ring_bottom = ring_bottom.max(pt.y);
                op2 = self.outpt_arena[op2].next_idx();
            }

            // a ring clear of the loop's bounds can't wind around q or enter the loop, so it's
            // skipped before its range is checked, which a crossing far away may have rounded
            // beyond (PolyClipping/Clipper2#24)
            if ring_right < left || ring_left > right || ring_bottom < top || ring_top > bottom {
                continue;
            }

            let is_rest = outrec == Some(ring_idx);
            let mut op = start;
            let mut twist_wind = 0;

            loop {
                let next = self.outpt_arena[op].next_idx();
                let u = self.outpt_arena[op].pt;
                let v = self.outpt_arena[next].pt;
                let ring_wind = if is_rest {
                    &mut rest_wind
                } else if ring.is_pending {
                    &mut twist_wind
                } else {
                    &mut other_wind
                };

                let deep = !is_rest && !self.using_polytree && is_deep(u) && is_deep(v);

                if !deep && !add_edge_winding(u, v, q, ring_wind) {
                    return false;
                }

                if !deep
                    && segment_enters_triangle(&corners, u, v)
                    && (!is_rest
                        || !is_local(u)
                        || !is_local(v)
                        || !near_edges.iter().any(|&(s0, s1)| cut_is_near(u, v, s0, s1)))
                {
                    return false;
                }

                op = next;
                if op == start {
                    break;
                }
            }

            // a twist not yet judged may still go, so a small triangle waits for it
            if twist_wind != 0 {
                let Some(waits_for) = waits_for.as_deref_mut() else {
                    return false;
                };
                *waits_for = Some(ring_idx);
            }
        }

        if waits_for.is_some_and(|w| w.is_some()) {
            return false;
        }

        // inside an outer ring the loop claims a hole with nothing else there, and inside a hole
        // ring an island. In a PolyTree the loop becomes a child of the ring, so the ring must be
        // at the depth its winding claims.
        if let Some(outrec) = outrec {
            let ring = &self.outrec_list[outrec];
            if loop_wind == 0
                || rest_wind != -loop_wind
                || other_wind != i32::from(rest_wind <= 0)
                || (self.using_polytree
                    && (ring.polypath.is_none() || ring.polypath_is_hole != (rest_wind < 0)))
            {
                return false;
            }
        } else {
            // a lone small triangle claims an island where nothing else is filled, or a hole in
            // one outer ring
            if loop_wind == 0 || other_wind != i32::from(loop_wind <= 0) {
                return false;
            }
            rest_wind = -loop_wind;
        }

        let subj = is_filled_winding(wind[0], self.fillrule);
        let clip = is_filled_winding(wind[1], self.fillrule);
        let filled = match self.cliptype {
            ClipType::Intersection => subj && clip,
            ClipType::Union => subj || clip,
            ClipType::Difference => subj && !clip,
            ClipType::Xor => subj != clip,
            ClipType::NoClip => return false,
        };
        filled == (rest_wind < 0)
    }
}

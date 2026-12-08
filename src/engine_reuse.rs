//! Vertex preparation, and prepared vertex data that clippers can attach; also the
//! growth policy of the vertex, OutPt and OutRec arenas (`make_room`)
//!
//! Port from clipper.engine.cpp AddLocMin, AddPaths_, ReuseableDataContainer64
//! and ClipperBase::AddReuseableData.
//!
//! C++ attaches in O(minima): its local minima point into the container's
//! vertices. Here a clipper addresses vertices by index into its own
//! `vertex_arena`, so attaching copies them, O(vertices). Sharing them would put
//! a second vertex store behind every vertex access of the sweep.

use super::{ClipperBase, LocalMinima, PathType, Vertex, VertexFlags, NONE};
use crate::core::{Path64, Paths64};

/// Room for `additional` more elements in an arena that grows with the input or
/// the output, at the capacity `Vec` would choose itself. Nothing is reserved
/// ahead of demand.
#[inline]
pub(super) fn make_room<T>(arena: &mut Vec<T>, additional: usize) {
    if arena.capacity() - arena.len() < additional {
        grow(arena, additional);
    }
}

/// On Apple targets a large arena moves into a new block rather than being
/// reallocated: growing by `realloc`, macOS malloc keeps the outgrown blocks
/// cached, hundreds of MB over repeated executions. If the allocator refuses the
/// second block, and on other targets, `realloc` grows it, which can extend a
/// block without holding two of them (bounded allocators, wasm32, Linux)
#[cold]
#[inline(never)]
fn grow<T>(arena: &mut Vec<T>, additional: usize) {
    let bytes = arena.capacity() * std::mem::size_of::<T>();
    if cfg!(target_vendor = "apple") && bytes >= MOVE_BYTES {
        let capacity = fresh_capacity(arena, additional);
        move_or_reserve(arena, additional, capacity);
    } else {
        arena.reserve(additional);
    }
}

/// The capacity of the fresh block: double the arena, or the demand if larger
fn fresh_capacity<T>(arena: &Vec<T>, additional: usize) -> usize {
    let needed = arena.len().saturating_add(additional);
    needed.max(2 * arena.capacity())
}

/// Move `arena` into a fresh block of `capacity`, or let `Vec` grow it when the
/// allocator refuses that block
fn move_or_reserve<T>(arena: &mut Vec<T>, additional: usize, capacity: usize) {
    let mut moved = Vec::new();
    if moved.try_reserve_exact(capacity).is_ok() {
        moved.append(arena);
        *arena = moved;
    } else {
        arena.reserve(additional);
    }
}

/// Smaller arenas keep `Vec`'s own growth: moving every arena slowed a one-square
/// execution by a fifth
const MOVE_BYTES: usize = 1 << 20;

/// Add a local minimum, once per vertex
/// Direct port from clipper.engine.cpp AddLocMin
pub(super) fn add_loc_min(
    vertices: &mut [Vertex],
    minima: &mut Vec<LocalMinima>,
    vert_idx: usize,
    polytype: PathType,
    is_open: bool,
) {
    if (VertexFlags::LOCAL_MIN & vertices[vert_idx].flags) != VertexFlags::EMPTY {
        return;
    }
    vertices[vert_idx].flags |= VertexFlags::LOCAL_MIN;
    minima.push(LocalMinima::new(vert_idx, polytype, is_open));
}

/// Build each path's circular vertex list and assign its local minima
/// Port from clipper.engine.cpp AddPaths_; unlike C++, the local minima are found
/// by walking each ring in index order rather than through its links
pub(super) fn add_paths_(
    paths: &[Path64],
    polytype: PathType,
    is_open: bool,
    vertices: &mut Vec<Vertex>,
    minima: &mut Vec<LocalMinima>,
) {
    let total_vertex_count: usize = paths.iter().map(|path| path.len()).sum();
    if total_vertex_count == 0 {
        return;
    }

    make_room(vertices, total_vertex_count);
    for path in paths {
        // for each path create a circular double linked list of vertices
        if path.is_empty() {
            continue;
        }
        let v0 = vertices.len();
        let mut prev_v = NONE;
        let mut cnt = 0;
        for &pt in path {
            if prev_v != NONE {
                if vertices[prev_v].pt == pt {
                    continue; // ie skips duplicates
                }
                vertices[prev_v].next = vertices.len();
            }
            let mut vertex = Vertex::new(pt);
            vertex.prev = prev_v;
            prev_v = vertices.len();
            vertices.push(vertex);
            cnt += 1;
        }
        if vertices[prev_v].prev == NONE {
            // a single vertex: C++ reuses its slot for the next path
            vertices.truncate(v0);
            continue;
        }
        if !is_open && vertices[prev_v].pt == vertices[v0].pt {
            prev_v = vertices[prev_v].prev;
        }
        vertices[prev_v].next = v0;
        vertices[v0].prev = prev_v;
        if cnt < 2 || (cnt == 2 && !is_open) {
            continue;
        }

        // now find and assign local minima. The ring is vertices[v0..=last], linked
        // in index order, so it is walked by index: following next would make each
        // step wait for the load of the one before
        let last = prev_v;
        let mut going_up;
        if is_open {
            let v0_y = vertices[v0].pt.y;
            let off_v0_y = vertices[v0 + 1..=last].iter().find(|v| v.pt.y != v0_y);
            going_up = off_v0_y.map_or(v0_y, |v| v.pt.y) <= v0_y;
            if going_up {
                vertices[v0].flags = VertexFlags::OPEN_START;
                add_loc_min(vertices, minima, v0, polytype, true);
            } else {
                vertices[v0].flags = VertexFlags::OPEN_START | VertexFlags::LOCAL_MAX;
            }
        } else {
            // closed path
            let v0_y = vertices[v0].pt.y;
            let Some(v) = vertices[v0 + 1..=last].iter().rfind(|v| v.pt.y != v0_y) else {
                continue; // only open paths can be completely flat
            };
            going_up = v.pt.y > v0_y;
        }

        let going_up0 = going_up;
        let mut prev_y = vertices[v0].pt.y;
        for curr_v in v0 + 1..=last {
            let prev_v = curr_v - 1;
            let curr_y = vertices[curr_v].pt.y;
            if curr_y > prev_y && going_up {
                vertices[prev_v].flags |= VertexFlags::LOCAL_MAX;
                going_up = false;
            } else if curr_y < prev_y && !going_up {
                going_up = true;
                add_loc_min(vertices, minima, prev_v, polytype, is_open);
            }
            prev_y = curr_y;
        }

        let prev_v = last;
        if is_open {
            vertices[prev_v].flags |= VertexFlags::OPEN_END;
            if going_up {
                vertices[prev_v].flags |= VertexFlags::LOCAL_MAX;
            } else {
                add_loc_min(vertices, minima, prev_v, polytype, is_open);
            }
        } else if going_up != going_up0 {
            if going_up0 {
                add_loc_min(vertices, minima, prev_v, polytype, false);
            } else {
                vertices[prev_v].flags |= VertexFlags::LOCAL_MAX;
            }
        }
    } // end processing current path
}

/// Paths prepared once and attached to any number of clippers with
/// [`Clipper64::add_reuseable_data`](crate::Clipper64::add_reuseable_data) or
/// [`ClipperD::add_reuseable_data`](crate::ClipperD::add_reuseable_data). Attaching
/// gives the same results as adding the paths.
/// Port from clipper.engine.h ReuseableDataContainer64. As in C++, paths may be
/// added after a clipper has attached the container, which keeps the minima it
/// attached. Unlike C++, a clipper copies what it attaches, so the container may
/// also be cleared or dropped afterwards (C++ would then read freed vertices), and
/// attaching it twice equals adding its paths twice. Upstream C++ 3.0.0 shares the
/// vertices on a repeated attach, and its sweep can then fail an assertion or, with
/// asserts off, never finish, as for the closed paths of
/// [PolyClipping/Clipper2#25](https://github.com/PolyClipping/Clipper2/issues/25)
/// (a fix in a fork is not upstream).
#[derive(Debug, Default)]
pub struct ReuseableDataContainer64 {
    vertices: Vec<Vertex>,
    minima: Vec<LocalMinima>,
}

impl ReuseableDataContainer64 {
    /// Port from clipper.engine.h ReuseableDataContainer64()
    pub fn new() -> Self {
        Self::default()
    }

    /// Direct port from clipper.engine.cpp ReuseableDataContainer64::Clear
    pub fn clear(&mut self) {
        self.minima.clear();
        self.vertices = Vec::new(); // C++ deletes the vertex arrays
    }

    /// Direct port from clipper.engine.cpp ReuseableDataContainer64::AddPaths
    pub fn add_paths(&mut self, paths: &Paths64, polytype: PathType, is_open: bool) {
        add_paths_(
            paths,
            polytype,
            is_open,
            &mut self.vertices,
            &mut self.minima,
        );
    }
}

impl ClipperBase {
    /// Add the paths prepared in `data`, keeping those already added
    /// Port from clipper.engine.cpp ClipperBase::AddReuseableData; unlike C++, which
    /// is O(minima), it copies the vertices, O(vertices), unless `data` has no local
    /// minima (see [`ReuseableDataContainer64`])
    pub fn add_reuseable_data(&mut self, data: &ReuseableDataContainer64) {
        self.succeeded = false;
        self.minima_list_sorted = false;
        if data.minima.is_empty() {
            return; // nothing refers to the vertices
        }

        make_room(&mut self.vertex_arena, data.vertices.len());
        let offset = self.vertex_arena.len();
        // a closed path's dropped closing duplicate stays behind with no next
        let moved = |i: usize| if i == NONE { NONE } else { i + offset };
        self.vertex_arena
            .extend(data.vertices.iter().map(|v| Vertex {
                pt: v.pt,
                next: moved(v.next),
                prev: moved(v.prev),
                flags: v.flags,
            }));
        self.minima_list.reserve(data.minima.len());
        for lm in &data.minima {
            self.has_open_paths |= lm.is_open;
            self.minima_list.push(LocalMinima::new(
                lm.vertex + offset,
                lm.polytype,
                lm.is_open,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{FillRule, Point64};
    use crate::engine::ClipType;
    use crate::engine_public::Clipper64;

    fn path(c: &[i64]) -> Paths64 {
        vec![c.chunks(2).map(|p| Point64::new(p[0], p[1])).collect()]
    }

    #[test]
    fn the_fresh_block_doubles_the_arena_or_fits_the_demand() {
        let arena = vec![1u64, 2, 3, 4];
        assert_eq!(fresh_capacity(&arena, 1), 8);
        assert_eq!(fresh_capacity(&arena, 9), 13);
    }

    #[test]
    fn a_grown_arena_moves_into_the_fresh_block() {
        let mut arena = vec![1u64, 2, 3, 4];
        let old_ptr = arena.as_ptr();
        // a capacity `Vec` would never pick for one more element
        move_or_reserve(&mut arena, 1, 100);
        assert_eq!(arena.capacity(), 100);
        // the old block is still live while the fresh one is allocated
        assert_ne!(arena.as_ptr(), old_ptr);
        assert_eq!(arena, [1, 2, 3, 4]);
    }

    /// The fresh reservation itself must be fallible: an infallible one (e.g.
    /// `Vec::with_capacity`) panics on this capacity instead of falling back
    #[test]
    fn a_refused_fresh_block_leaves_vec_to_grow_the_arena() {
        let mut arena = vec![1u64, 2, 3, 4];
        move_or_reserve(&mut arena, 9, usize::MAX);
        assert!(arena.capacity() >= 13);
        assert_eq!(arena, [1, 2, 3, 4]);
    }

    /// C++ deletes the vertex arrays in both Clear methods
    #[test]
    fn clear_releases_the_vertices() {
        let square = path(&[0, 0, 100, 0, 100, 100, 0, 100]);
        let mut data = ReuseableDataContainer64::new();
        data.add_paths(&square, PathType::Subject, false);
        assert!(data.vertices.capacity() > 0);
        data.clear();
        assert_eq!(data.vertices.capacity(), 0);

        let mut c = ClipperBase::new();
        c.add_paths(&square, PathType::Subject, false);
        c.clear();
        assert_eq!(c.vertex_arena.capacity(), 0);
    }

    /// C++ touches no vertices when the container has no local minima
    #[test]
    fn attaching_a_container_without_minima_copies_nothing() {
        // a flat closed path has vertices but no minima
        let mut data = ReuseableDataContainer64::new();
        data.add_paths(&path(&[0, 0, 1, 0, 2, 0]), PathType::Subject, false);
        assert!(!data.vertices.is_empty() && data.minima.is_empty());

        for had_open in [false, true] {
            let mut c = Clipper64::new();
            if had_open {
                c.add_open_subject(&path(&[0, 0, 5, 5]));
            }
            let (mut closed, mut open) = (Paths64::new(), Paths64::new());
            assert!(c.execute(
                ClipType::Union,
                FillRule::NonZero,
                &mut closed,
                Some(&mut open)
            ));
            let vertices = c.base.vertex_arena.len();
            c.base.add_reuseable_data(&data);
            assert_eq!(c.base.vertex_arena.len(), vertices);
            assert!(!c.base.succeeded);
            assert!(!c.base.minima_list_sorted);
            assert_eq!(c.base.has_open_paths, had_open);
        }
    }
}

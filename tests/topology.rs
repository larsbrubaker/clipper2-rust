//! Parent traversal for polygon nesting, including user-built trees.
use clipper2_rust::{PolyTree64, PolyTreeD};

#[test]
#[should_panic(expected = "parent must already exist")]
fn cannot_make_a_node_its_own_parent() {
    let mut tree = PolyTree64::new();
    tree.add_child(1, Vec::new());
}

#[test]
fn deep_parent_chains_alternate_outline_and_hole() {
    let mut integer = PolyTree64::new();
    let mut scaled = PolyTreeD::new();
    assert!(!integer.is_hole(0) && !scaled.is_hole(0));
    for i in 0..10_000 {
        assert_eq!(integer.add_child(i, Vec::new()), i + 1);
        assert_eq!(scaled.add_child(i, Vec::new()), i + 1);
    }
    for i in [1, 2, 3, 9999, 10_000] {
        assert_eq!(integer.level(i), i as u32);
        assert_eq!(scaled.level(i), i as u32);
        assert_eq!(integer.is_hole(i), i % 2 == 0);
        assert_eq!(scaled.is_hole(i), i % 2 == 0);
    }
}

#[test]
#[should_panic(expected = "invalid polygon parent chain")]
fn reject_cycle_in_a_manually_modified_tree() {
    let mut t = PolyTree64::new();
    t.nodes.push(clipper2_rust::PolyPath64::with_parent(2));
    t.nodes.push(clipper2_rust::PolyPath64::with_parent(1));
    t.level(1);
}

#[test]
#[should_panic(expected = "invalid polygon parent chain")]
fn reject_dangling_parent_in_scaled_tree() {
    let mut t = PolyTreeD::new();
    t.nodes
        .push(clipper2_rust::PolyPathD::with_parent(usize::MAX, 1.0));
    t.level(1);
}

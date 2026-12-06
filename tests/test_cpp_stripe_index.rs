//! Port from TestStripeIndex.cpp: PolyTrees must not depend on whether nesting
//! uses the stripe index (the StripeIndex tests are in src/stripe_index_tests.rs)

use clipper2_rust::*;

/// Many-edged ring so the index spans several stripes
fn circle(r: i64, n: usize) -> Path64 {
    (0..n)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
            Point64::new(
                (r as f64 * a.cos()).round() as i64,
                (r as f64 * a.sin()).round() as i64,
            )
        })
        .collect()
}

/// Depth-first PolyTree signature (level, hole flag, polygon per node)
fn serialize(tree: &PolyTree64, idx: usize, out: &mut String) {
    for &c in tree.nodes[idx].children() {
        let hole = if tree.is_hole(c) { 'H' } else { 'S' };
        let pts: Vec<_> = tree.nodes[c].polygon().iter().map(|p| (p.x, p.y)).collect();
        out.push_str(&format!("{}{}{:?};", tree.level(c), hole, pts));
        serialize(tree, c, out);
    }
}

fn tree_of(
    subj: &Paths64,
    clip: &Paths64,
    ct: ClipType,
    fr: FillRule,
    threshold: usize,
) -> (PolyTree64, String) {
    let mut clipper = Clipper64::new();
    clipper.set_pip_index_threshold(threshold);
    clipper.add_subject(subj);
    clipper.add_clip(clip);
    let mut tree = PolyTree64::new();
    let mut open = Paths64::new();
    assert!(clipper.execute_tree(ct, fr, &mut tree, &mut open));
    let mut sig = String::new();
    serialize(&tree, 0, &mut sig);
    (tree, sig)
}

/// Rust only: an owner whose tall teeth make the index decline it still gets its
/// hole
#[test]
fn comb_owner_declining_the_index_keeps_its_hole() {
    let n = 200;
    let mut comb: Path64 = (0..n - 2)
        .map(|i| Point64::new(i * 1000, if i % 2 == 0 { 1 } else { 2_000_000 }))
        .collect();
    comb.push(Point64::new((n - 3) * 1000, 0));
    comb.push(Point64::new(0, 0));
    let inside_a_tooth = [(990, 100), (1010, 100), (1000, 1000)];
    let subject = vec![
        comb,
        inside_a_tooth
            .iter()
            .map(|&(x, y)| Point64::new(x, y))
            .collect(),
    ];
    let none = Paths64::new();
    let tree = |threshold| {
        tree_of(
            &subject,
            &none,
            ClipType::Union,
            FillRule::EvenOdd,
            threshold,
        )
    };
    let (indexed, sig) = tree(64);
    let top = indexed.nodes[0].children();
    assert_eq!(top.len(), 1);
    assert!(indexed.nodes[top[0]].polygon().len() > 64);
    assert_eq!(indexed.nodes[top[0]].children().len(), 1);
    assert_eq!(sig, tree(usize::MAX).1);
}

/// Concentric circles nest as alternating solids and holes, exercising the
/// owner determination the index accelerates
#[test]
fn nested_poly_tree_identical_with_and_without_index() {
    let subject = vec![
        circle(10000, 220),
        circle(7500, 200),
        circle(5000, 180),
        circle(2500, 160),
    ];
    let none = Paths64::new();
    let (_, brute) = tree_of(
        &subject,
        &none,
        ClipType::Union,
        FillRule::EvenOdd,
        usize::MAX,
    );
    let (_, indexed) = tree_of(&subject, &none, ClipType::Union, FillRule::EvenOdd, 1);
    assert!(brute.contains('H'), "the tree must really nest");
    assert_eq!(indexed, brute);
}

#[test]
fn pip_index_threshold_setting() {
    let mut c = Clipper64::new();
    assert_eq!(c.pip_index_threshold(), 64);
    c.set_pip_index_threshold(7);
    c.clear();
    assert_eq!(c.pip_index_threshold(), 7);
    let mut d = ClipperD::new(2);
    assert_eq!(d.pip_index_threshold(), 64);
    d.set_pip_index_threshold(usize::MAX);
    assert_eq!(d.pip_index_threshold(), usize::MAX);
}

/// Real-world stress cases, where one parent owns more than 1000 children. As in
/// C++, only in the non-Z build (nesting is independent of z) to keep the suite fast;
/// unlike C++, a missing data file fails rather than skips
#[cfg(not(feature = "using_z"))]
mod real_world {
    use super::*;
    use clipper2_rust::utils::file_io::{load_test_num, ClipTestData};

    fn load(name: &str) -> ClipTestData {
        let file = format!("{}/tests/data/{}", env!("CARGO_MANIFEST_DIR"), name);
        load_test_num(&file, 1).unwrap_or_else(|| panic!("cannot load {file}"))
    }

    /// (most children under one node, holes)
    fn stats(tree: &PolyTree64, idx: usize) -> (usize, usize) {
        let children = tree.nodes[idx].children();
        children
            .iter()
            .fold((children.len(), 0), |(max, holes), &c| {
                let (m, h) = stats(tree, c);
                (max.max(m), holes + h + usize::from(tree.is_hole(c)))
            })
    }

    #[test]
    fn subtract_tree_identical_with_and_without_index() {
        let t = load("clipper_subtract.txt");
        let (tree, brute) = tree_of(&t.subj, &t.clip, t.clip_type, t.fill_rule, usize::MAX);
        let (max_children, holes) = stats(&tree, 0);
        assert!(max_children > 1000, "{max_children}");
        assert!(holes > 0);
        let (_, indexed) = tree_of(&t.subj, &t.clip, t.clip_type, t.fill_rule, 1);
        assert!(!brute.is_empty());
        assert!(indexed == brute, "the indexed tree differs");
    }

    /// The file is an offset case; union its subjects to exercise nesting
    #[test]
    fn inflate_union_tree_identical_with_and_without_index() {
        let t = load("clipper_inflate.txt");
        let none = Paths64::new();
        let (tree, brute) = tree_of(
            &t.subj,
            &none,
            ClipType::Union,
            FillRule::NonZero,
            usize::MAX,
        );
        let (max_children, holes) = stats(&tree, 0);
        assert!(max_children > 500, "{max_children}");
        assert!(holes > 0);
        // the production default threshold; the subtract case covers threshold 1
        let (_, indexed) = tree_of(&t.subj, &none, ClipType::Union, FillRule::NonZero, 64);
        assert!(!brute.is_empty());
        assert!(indexed == brute, "the indexed tree differs");
    }
}

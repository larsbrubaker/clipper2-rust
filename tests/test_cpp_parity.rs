// Output parity with upstream C++ Clipper2, case by case.
//
// `tests/data/cpp_parity/<name>.txt` holds cases and `<name>.expected` holds, for
// each case, the FNV-1a hash of the canonical text of what the C++ library returned
// (upstream commit c9ed35b, Clang, arm64). This test runs every case through the crate,
// builds the same canonical text and compares the hashes, so any change in an output
// path, in the order of paths, in a start point or in an orientation fails here.
//
// Categories (the first letter of the case id and of the file name):
//   a  Clipper64 booleans: every clip type and fill rule, closed and open subjects;
//      a 0..20 grid, medium coordinates, and coordinates near 2^50..2^55
//   b  open paths that run along their local minimum and double back
//   z  fuzzed open paths that reach the same branch of IntersectEdges
//   c  PolyTree64, ClipperD and PolyTreeD, precision 2..4
//   d  InflatePaths, 64 and D: every join and end type, both delta signs
//   e  RectClip, RectClipLines, SimplifyPaths, MinkowskiSum, MinkowskiDiff
//   f  rings split off one another where they touch along a horizontal, nested or
//      chained up to 3,000 deep, as PolyTree64, PolyTreeD and paths
//
// The canonical text is: the paths in the order returned, closed (C) and open (O)
// apart, points as decimal i64 or as the hex bit pattern of each f64; a PolyTree as a
// pre-order walk of depth, hole flag and polygon. Nothing is sorted or normalised.
// `tests/cpp_parity/driver.cpp` writes the same text from C++; the two must stay in step.
//
// `tests/cpp_parity/regenerate.sh` rebuilds the cases and the expected hashes from the
// C++ library. Run it when the port moves to a new upstream commit.
//
// `tests/data/cpp_parity/ahead_of_cpp.pinned` lists the cases where the crate differs from
// C++ on purpose, because it fixes a C++ bug (see "Where 2.0 differs from C++ by choice" in
// src/migration.rs), each with the hash of what the crate returns. Such a case must give
// that hash, and C++ must still give another: once C++ agrees, the line has to go. To
// rebuild the list after a fix, run
//   CLIPPER2_AHEAD_OF_CPP_OUT=<an empty directory> cargo test --test test_cpp_parity
// which writes every case that differs from C++ there, one file per category, and
// concatenate those files under the header of the list.

use clipper2_rust::*;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;

fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn put_path64(o: &mut String, tag: &str, p: &Path64) {
    o.push_str(tag);
    for pt in p {
        let _ = write!(o, " {},{}", pt.x, pt.y);
    }
    o.push('\n');
}

fn put_path_d(o: &mut String, tag: &str, p: &PathD) {
    o.push_str(tag);
    for pt in p {
        let _ = write!(o, " {:016x},{:016x}", pt.x.to_bits(), pt.y.to_bits());
    }
    o.push('\n');
}

fn put_paths64(o: &mut String, tag: &str, ps: &Paths64) {
    for p in ps {
        put_path64(o, tag, p);
    }
}

fn put_paths_d(o: &mut String, tag: &str, ps: &PathsD) {
    for p in ps {
        put_path_d(o, tag, p);
    }
}

/// Pre-order walk with an explicit stack, so the test adds no recursion of its own
fn put_tree64(o: &mut String, t: &PolyTree64) {
    let mut st: Vec<(usize, u32)> = t.root().children().iter().rev().map(|&c| (c, 1)).collect();
    while let Some((n, d)) = st.pop() {
        let tag = format!("N{} {}", d, if t.is_hole(n) { 1 } else { 0 });
        put_path64(o, &tag, t.nodes[n].polygon());
        st.extend(t.nodes[n].children().iter().rev().map(|&c| (c, d + 1)));
    }
}

fn put_tree_d(o: &mut String, t: &PolyTreeD) {
    let mut st: Vec<(usize, u32)> = t.root().children().iter().rev().map(|&c| (c, 1)).collect();
    while let Some((n, d)) = st.pop() {
        let tag = format!("N{} {}", d, if t.is_hole(n) { 1 } else { 0 });
        put_path_d(o, &tag, t.nodes[n].polygon());
        st.extend(t.nodes[n].children().iter().rev().map(|&c| (c, d + 1)));
    }
}

#[derive(Default)]
struct Case {
    id: String,
    kind: String,
    args: Vec<String>,
    paths: Vec<(char, Vec<String>)>,
}

impl Case {
    fn sel64(&self, t: char) -> Paths64 {
        self.paths
            .iter()
            .filter(|(tag, _)| *tag == t)
            .map(|(_, v)| {
                v.chunks_exact(2)
                    .map(|c| Point64::new(c[0].parse().unwrap(), c[1].parse().unwrap()))
                    .collect()
            })
            .collect()
    }
    fn sel_d(&self, t: char) -> PathsD {
        self.paths
            .iter()
            .filter(|(tag, _)| *tag == t)
            .map(|(_, v)| {
                v.chunks_exact(2)
                    .map(|c| PointD::new(c[0].parse().unwrap(), c[1].parse().unwrap()))
                    .collect()
            })
            .collect()
    }
    fn ai(&self, i: usize) -> i32 {
        self.args[i].parse().unwrap()
    }
    fn al(&self, i: usize) -> i64 {
        self.args[i].parse().unwrap()
    }
    fn ad(&self, i: usize) -> f64 {
        self.args[i].parse().unwrap()
    }
}

fn ct(v: i32) -> ClipType {
    match v {
        1 => ClipType::Intersection,
        2 => ClipType::Union,
        3 => ClipType::Difference,
        4 => ClipType::Xor,
        _ => ClipType::NoClip,
    }
}
fn fr(v: i32) -> FillRule {
    match v {
        0 => FillRule::EvenOdd,
        1 => FillRule::NonZero,
        2 => FillRule::Positive,
        _ => FillRule::Negative,
    }
}
fn jt(v: i32) -> JoinType {
    match v {
        0 => JoinType::Square,
        1 => JoinType::Bevel,
        2 => JoinType::Round,
        _ => JoinType::Miter,
    }
}
fn et(v: i32) -> EndType {
    match v {
        0 => EndType::Polygon,
        1 => EndType::Joined,
        2 => EndType::Butt,
        3 => EndType::Square,
        _ => EndType::Round,
    }
}

fn run(c: &Case) -> String {
    let mut o = String::new();
    match c.kind.as_str() {
        "B64" | "T64" => {
            let mut cl = Clipper64::new();
            cl.add_subject(&c.sel64('S'));
            cl.add_open_subject(&c.sel64('O'));
            cl.add_clip(&c.sel64('C'));
            let mut open = Paths64::new();
            if c.kind == "B64" {
                let mut closed = Paths64::new();
                let ok = cl.execute(ct(c.ai(0)), fr(c.ai(1)), &mut closed, Some(&mut open));
                o.push_str(if ok { "R1\n" } else { "R0\n" });
                put_paths64(&mut o, "C", &closed);
            } else {
                let mut tree = PolyTree64::new();
                let ok = cl.execute_tree(ct(c.ai(0)), fr(c.ai(1)), &mut tree, &mut open);
                o.push_str(if ok { "R1\n" } else { "R0\n" });
                put_tree64(&mut o, &tree);
            }
            put_paths64(&mut o, "O", &open);
        }
        "BD" | "TD" => {
            let mut cl = ClipperD::new(c.ai(2));
            cl.add_subject(&c.sel_d('S'));
            cl.add_open_subject(&c.sel_d('O'));
            cl.add_clip(&c.sel_d('C'));
            let mut open = PathsD::new();
            if c.kind == "BD" {
                let mut closed = PathsD::new();
                let ok = cl.execute(ct(c.ai(0)), fr(c.ai(1)), &mut closed, Some(&mut open));
                o.push_str(if ok { "R1\n" } else { "R0\n" });
                put_paths_d(&mut o, "C", &closed);
            } else {
                let mut tree = PolyTreeD::new();
                let ok = cl.execute_tree(ct(c.ai(0)), fr(c.ai(1)), &mut tree, &mut open);
                o.push_str(if ok { "R1\n" } else { "R0\n" });
                put_tree_d(&mut o, &tree);
            }
            put_paths_d(&mut o, "O", &open);
        }
        "OFF" => {
            let r = inflate_paths_64(
                &c.sel64('S'),
                c.ad(2),
                jt(c.ai(0)),
                et(c.ai(1)),
                c.ad(3),
                c.ad(4),
            );
            put_paths64(&mut o, "P", &r);
        }
        "OFFD" => {
            let r = inflate_paths_d(
                &c.sel_d('S'),
                c.ad(2),
                jt(c.ai(0)),
                et(c.ai(1)),
                c.ad(3),
                c.ai(4),
                c.ad(5),
            );
            put_paths_d(&mut o, "P", &r);
        }
        "RC" | "RCL" => {
            let r = Rect64::new(c.al(0), c.al(1), c.al(2), c.al(3));
            let res = if c.kind == "RC" {
                rect_clip_64(&r, &c.sel64('P'))
            } else {
                rect_clip_lines_64(&r, &c.sel64('P'))
            };
            put_paths64(&mut o, "P", &res);
        }
        "SIMP" => {
            let r = simplify_paths::<i64>(&c.sel64('P'), c.ad(0), c.ai(1) != 0);
            put_paths64(&mut o, "P", &r);
        }
        "MINK" => {
            let a = c.sel64('A');
            let b = c.sel64('B');
            let closed = c.ai(1) != 0;
            let r = if c.ai(0) != 0 {
                minkowski_sum(&a[0], &b[0], closed)
            } else {
                minkowski_diff(&a[0], &b[0], closed)
            };
            put_paths64(&mut o, "P", &r);
        }
        _ => o.push_str("UNKNOWN_KIND\n"),
    }
    o
}

/// The G lines of a case stand for its closed subjects (see gen_cases.py)
fn expand_repeats(c: &mut Case) {
    let (repeats, mut paths): (Vec<_>, Vec<_>) = std::mem::take(&mut c.paths)
        .into_iter()
        .partition(|(tag, _)| *tag == 'G');
    let rects: Vec<Vec<i64>> = repeats
        .iter()
        .map(|(_, v)| v.iter().map(|n| n.parse().unwrap()).collect())
        .collect();
    for k in 0..rects.first().map_or(0, |r| r[0]) {
        for r in &rects {
            let (x0, x1) = (r[1] + k * r[5], r[2] + k * r[6]);
            let (y0, y1) = (r[3] + k * r[7], r[4] + k * r[8]);
            let rect = [x0, y0, x1, y0, x1, y1, x0, y1];
            paths.push(('S', rect.iter().map(i64::to_string).collect()));
        }
    }
    c.paths = paths;
}

fn parse_cases(text: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut c = Case::default();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            let v: Vec<&str> = rest.split_whitespace().collect();
            c = Case {
                id: v[0].to_string(),
                kind: v[1].to_string(),
                args: v[2..].iter().map(|s| s.to_string()).collect(),
                paths: Vec::new(),
            };
        } else if line == "E" {
            expand_repeats(&mut c);
            cases.push(std::mem::take(&mut c));
        } else {
            let mut it = line.split_whitespace();
            let tag = it.next().unwrap().chars().next().unwrap();
            c.paths.push((tag, it.map(String::from).collect()));
        }
    }
    cases
}

/// The cases where the crate differs from C++ on purpose, with the crate's hash
fn ahead_of_cpp() -> HashMap<String, String> {
    let file =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/cpp_parity/ahead_of_cpp.pinned");
    std::fs::read_to_string(file)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(' '))
        .map(|(id, hash)| (id.to_string(), hash.trim().to_string()))
        .collect()
}

/// Run every case of the category and compare with the C++ hashes, or with the crate's own
/// for the cases listed as ahead of C++
fn check_category(category: char) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/cpp_parity");
    let ahead = ahead_of_cpp();
    let (mut ahead_seen, mut cpp_agrees, mut off_cpp) = (0, Vec::new(), String::new());
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|e| e == "txt")
                && p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with(category)
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no case files for category {category}");

    let (mut count, mut differing) = (0, Vec::new());
    for file in files {
        let expected: HashMap<String, String> =
            std::fs::read_to_string(file.with_extension("expected"))
                .unwrap()
                .lines()
                .filter_map(|l| l.split_once(' '))
                .map(|(id, hash)| (id.to_string(), hash.trim().to_string()))
                .collect();
        let cases = parse_cases(&std::fs::read_to_string(&file).unwrap());
        assert_eq!(cases.len(), expected.len(), "{}", file.display());
        for case in &cases {
            count += 1;
            let text = run(case);
            let hash = format!("{:016x}", fnv1a(&text));
            if expected.get(&case.id) != Some(&hash) {
                writeln!(off_cpp, "{} {hash}", case.id).unwrap();
            }
            let pinned = ahead.get(&case.id);
            if pinned.is_some() {
                ahead_seen += 1;
                if expected.get(&case.id) == pinned {
                    cpp_agrees.push(case.id.clone());
                }
            }
            if pinned.or(expected.get(&case.id)) != Some(&hash) {
                if differing.is_empty() {
                    eprintln!("first differing case {}, the crate gives:\n{text}", case.id);
                }
                differing.push(case.id.clone());
            }
        }
    }
    if let Some(out) = std::env::var_os("CLIPPER2_AHEAD_OF_CPP_OUT") {
        std::fs::write(
            PathBuf::from(out).join(format!("{category}.pinned")),
            off_cpp,
        )
        .unwrap();
    }
    assert!(
        differing.is_empty(),
        "{} of {count} cases differ from C++, or from the crate's pinned output: {:?}",
        differing.len(),
        &differing[..differing.len().min(20)]
    );
    assert!(
        cpp_agrees.is_empty(),
        "C++ now gives the crate's output for {:?}: remove them from ahead_of_cpp.pinned",
        &cpp_agrees[..cpp_agrees.len().min(20)]
    );
    assert_eq!(
        ahead_seen,
        ahead.keys().filter(|id| id.starts_with(category)).count(),
        "ahead_of_cpp.pinned lists a case of category {category} that no case file has"
    );
}

#[test]
fn clipper64_booleans_match_cpp() {
    check_category('a');
}

#[test]
fn open_paths_along_a_local_minimum_match_cpp() {
    check_category('b');
}

#[test]
fn fuzzed_open_paths_match_cpp() {
    check_category('z');
}

#[test]
fn polytrees_and_clipper_d_match_cpp() {
    check_category('c');
}

#[test]
fn inflate_paths_match_cpp() {
    check_category('d');
}

#[test]
fn rectclip_simplify_and_minkowski_match_cpp() {
    check_category('e');
}

/// The deepest cases nest and chain 1,200 to 3,000 rings. A call per ring, as C++ makes,
/// takes several times this stack; the crate takes none per ring
#[test]
fn deep_nesting_matches_cpp_on_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(|| check_category('f'))
        .unwrap()
        .join()
        .unwrap();
}

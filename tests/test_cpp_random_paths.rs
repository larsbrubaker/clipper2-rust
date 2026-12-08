// Copyright 2025 - Clipper2 Rust port
// Ported from C++ tests: TestRandomPaths.cpp
//
// Tests that Paths64-based solutions match PolyTree-based solutions
// for randomly generated paths with deterministic seeding.

use clipper2_rust::core::*;
use clipper2_rust::engine::ClipType;
use clipper2_rust::engine_public::*;

/// One iteration of the C++ test: the paths it generated and the clip type and fill rule
/// it drew
#[derive(Default)]
struct Case {
    subject: Paths64,
    subject_open: Paths64,
    clip: Paths64,
    clip_type: i64,
    fill_rule: i64,
}

/// The inputs of the C++ test binary, from tests/data/random_paths.txt.
///
/// C++ generates them with std::default_random_engine and
/// std::uniform_int_distribution, whose streams depend on the standard library, and
/// draws a first point's coordinates in an order that depends on the compiler. The
/// file holds what Apple clang with libc++ gives, written by
/// tests/cpp_parity/random_paths_inputs.cpp, which also describes the format.
fn load_cases() -> Vec<Case> {
    let path = format!("{}/tests/data/random_paths.txt", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let mut cases: Vec<Case> = Vec::new();
    for (line_idx, line) in text.lines().enumerate() {
        let mut fields = line.split(' ');
        let kind = fields.next().unwrap();
        let mut number = || -> i64 {
            let field = fields.next();
            field
                .and_then(|f| f.parse().ok())
                .unwrap_or_else(|| panic!("{path}:{}: expected a number", line_idx + 1))
        };
        if kind == "case" {
            cases.push(Case {
                clip_type: number(),
                fill_rule: number(),
                ..Case::default()
            });
            continue;
        }
        let point_count = number() as usize;
        let mut points = Path64::with_capacity(point_count);
        if point_count > 0 {
            points.push(Point64::new(number(), number()));
        }
        let deltas = fields.next().unwrap_or("").as_bytes();
        assert_eq!(
            deltas.len(),
            2 * point_count.saturating_sub(1),
            "{path}:{}",
            line_idx + 1
        );
        let delta = |digit: u8| i64::from((digit as char).to_digit(11).unwrap()) - 5;
        for pair in deltas.chunks(2) {
            let prev = *points.last().unwrap();
            points.push(Point64::new(
                prev.x + delta(pair[0]),
                prev.y + delta(pair[1]),
            ));
        }
        let case = cases.last_mut().unwrap();
        match kind {
            "s" => case.subject.push(points),
            "o" => case.subject_open.push(points),
            "c" => case.clip.push(points),
            _ => panic!("{path}:{}: unknown line kind {kind:?}", line_idx + 1),
        }
    }
    cases
}

/// FNV-1a 64 over the little-endian bytes of each value as i64, as the
/// C++ driver that took the pinned fingerprint
struct Fingerprint(u64);

impl Fingerprint {
    fn mix(&mut self, v: i64) {
        for b in v.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }

    /// path count, then per path its length and every x, y
    fn mix_paths(&mut self, paths: &Paths64) {
        self.mix(paths.len() as i64);
        for path in paths {
            self.mix(path.len() as i64);
            for pt in path {
                self.mix(pt.x);
                self.mix(pt.y);
            }
        }
    }
}

#[test]
fn test_random_paths() {
    let cases = load_cases();
    let mut fingerprint = Fingerprint(0xcbf29ce484222325);

    // C++ runs 750 unless DEBUG is defined, which its CMake build never does
    assert_eq!(cases.len(), 750);
    for (i, case) in cases.iter().enumerate() {
        let Case {
            subject,
            subject_open,
            clip,
            clip_type: ct_val,
            fill_rule: fr_val,
        } = case;
        let (ct_val, fr_val) = (*ct_val, *fr_val);
        fingerprint.mix_paths(subject);
        fingerprint.mix_paths(subject_open);
        fingerprint.mix_paths(clip);
        fingerprint.mix(ct_val);
        fingerprint.mix(fr_val);
        if i == 0 {
            // the C++ driver's first iteration: one 1-point subject, no open
            // paths, one clip, Intersection, EvenOdd
            assert_eq!((subject.len(), subject[0].len()), (1, 1));
            assert_eq!((subject_open.len(), clip.len()), (0, 1));
            assert_eq!((ct_val, fr_val), (1, 0));
        }
        let ct = match ct_val {
            0 => ClipType::NoClip,
            1 => ClipType::Intersection,
            2 => ClipType::Union,
            3 => ClipType::Difference,
            4 => ClipType::Xor,
            _ => ClipType::NoClip,
        };
        let fr = match fr_val {
            0 => FillRule::EvenOdd,
            1 => FillRule::NonZero,
            2 => FillRule::Positive,
            3 => FillRule::Negative,
            _ => FillRule::EvenOdd,
        };

        // Paths-based solution
        let mut solution = Paths64::new();
        let mut solution_open = Paths64::new();
        {
            let mut c = Clipper64::new();
            c.add_subject(subject);
            c.add_open_subject(subject_open);
            c.add_clip(clip);
            c.execute(ct, fr, &mut solution, Some(&mut solution_open));
        }
        let area_p = area_paths(&solution) as i64;

        // PolyTree-based solution
        let mut solution_polytree = PolyTree64::new();
        let mut solution_polytree_open = Paths64::new();
        {
            let mut c = Clipper64::new();
            c.add_subject(subject);
            c.add_open_subject(subject_open);
            c.add_clip(clip);
            c.execute_tree(ct, fr, &mut solution_polytree, &mut solution_polytree_open);
        }
        let solution_polytree_paths = clipper2_rust::poly_tree_to_paths64(&solution_polytree);
        let area_pt = area_paths(&solution_polytree_paths) as i64;

        assert_eq!(
            area_p, area_pt,
            "Area mismatch at iteration {} (ct={:?}, fr={:?})",
            i, ct, fr
        );
    }
    // the inputs of all 750 iterations equal those of the C++ test binary, as
    // tests/cpp_parity/random_paths_inputs.cpp, built by Apple clang 21 with libc++,
    // fingerprinted them
    assert_eq!(fingerprint.0, 0xe467fe560de88502);
}

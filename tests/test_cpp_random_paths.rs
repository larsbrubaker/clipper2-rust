// Copyright 2025 - Clipper2 Rust port
// Ported from C++ tests: TestRandomPaths.cpp
//
// Tests that Paths64-based solutions match PolyTree-based solutions
// for randomly generated paths with deterministic seeding.

use clipper2_rust::core::*;
use clipper2_rust::engine::ClipType;
use clipper2_rust::engine_public::*;

/// The input stream of the reference C++ test binary, which Apple clang builds
/// against libc++: std::default_random_engine is minstd_rand there, and
/// std::uniform_int_distribution<int> draws its bits through libc++'s
/// __independent_bits_engine and rejects values beyond the range. Other
/// standard libraries give other streams. test_random_paths pins its fingerprint.
///
/// Third-party code notice: `bits` and `next_int` are translated to Rust
/// (modified) from libc++'s `__random/uniform_int_distribution.h` (the
/// `__independent_bits_engine` constructor and `__eval(true_type)`, and
/// `uniform_int_distribution::operator()`), as shipped with Apple clang 21
/// (Xcode SDK). That file is "Part of the LLVM Project, under the Apache License
/// v2.0 with LLVM Exceptions", and these two methods keep its license:
/// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
/// The license text is tests/LICENSE-LLVM.txt, next to this file (its Apache-2.0
/// with LLVM Exceptions part applies). The rest of this file is under the crate's
/// license (BSL-1.0). `new` and `next_u32` are not translated from libc++: they
/// are the standard's minstd_rand
/// (linear_congruential_engine with multiplier 48271, increment 0, modulus
/// 2^31 - 1, and its seeding rule).
struct Rng {
    state: u32,
}

impl Rng {
    /// minstd_rand's modulus; its outputs are 1..=M-1
    const M: u32 = 2_147_483_647;
    /// libc++ _Rp: the number of engine outputs
    const RP: u32 = Self::M - 1;
    /// libc++ __m: floor(log2(_Rp))
    const LOG2_RP: u32 = 30;

    fn new(seed: u32) -> Self {
        let state = seed % Self::M;
        Self {
            state: if state == 0 { 1 } else { state },
        }
    }

    /// minstd_rand: x = 48271 * x mod (2^31 - 1)
    fn next_u32(&mut self) -> u32 {
        self.state = (u64::from(self.state) * 48271 % u64::from(Self::M)) as u32;
        self.state
    }

    /// libc++ __independent_bits_engine<minstd_rand, uint32_t>(rng, w)()
    fn bits(&mut self, w: u32) -> u32 {
        let mut n = w / Self::LOG2_RP + u32::from(w % Self::LOG2_RP != 0);
        let mut w0 = w / n;
        let shifted = |w0: u32| if w0 < 32 { (Self::RP >> w0) << w0 } else { 0 };
        let mut y0 = shifted(w0);
        if Self::RP - y0 > y0 / n {
            n += 1;
            w0 = w / n;
            y0 = shifted(w0);
        }
        let n0 = n - w % n;
        let y1 = if w0 < 31 {
            (Self::RP >> (w0 + 1)) << (w0 + 1)
        } else {
            0
        };
        let mask0 = if w0 > 0 { u32::MAX >> (32 - w0) } else { 0 };
        let mask1 = if w0 < 31 {
            u32::MAX >> (32 - (w0 + 1))
        } else {
            u32::MAX
        };
        let mut sp: u32 = 0;
        for k in 0..n {
            let (y, width, mask) = if k < n0 {
                (y0, w0, mask0)
            } else {
                (y1, w0 + 1, mask1)
            };
            let u = loop {
                let u = self.next_u32() - 1;
                if u < y {
                    break u;
                }
            };
            sp = if width < 32 { sp << width } else { 0 };
            sp = sp.wrapping_add(u & mask);
        }
        sp
    }

    /// C++ GenerateRandomInt: libc++ std::uniform_int_distribution<int>(min, max)
    fn next_int(&mut self, min: i32, max: i32) -> i32 {
        if min == max {
            return min;
        }
        let rp = (max as u32).wrapping_sub(min as u32).wrapping_add(1);
        if rp == 1 {
            return min;
        }
        if rp == 0 {
            return self.bits(32) as i32;
        }
        let mut w = 32 - rp.leading_zeros() - 1;
        if rp & (u32::MAX >> (32 - w)) != 0 {
            w += 1;
        }
        loop {
            let u = self.bits(w);
            if u < rp {
                return u.wrapping_add(min as u32) as i32;
            }
        }
    }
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

/// C++ GenerateRandomPaths. Its first point's two coordinates are drawn x then
/// y, as Clang evaluates emplace_back's arguments (GCC draws them in reverse)
fn generate_random_paths(rng: &mut Rng, min_path_count: i32, max_complexity: i32) -> Paths64 {
    let path_count = rng.next_int(min_path_count, max_complexity);
    let mut result = Vec::with_capacity(path_count.max(0) as usize);
    for _ in 0..path_count {
        let path_length = rng.next_int(0, max_complexity.max(0));
        let mut path = Vec::with_capacity(path_length.max(0) as usize);
        for _ in 0..path_length {
            if path.is_empty() {
                let x = rng.next_int(-max_complexity, max_complexity * 2);
                let y = rng.next_int(-max_complexity, max_complexity * 2);
                path.push(Point64::new(x as i64, y as i64));
            } else {
                let prev = *path.last().unwrap();
                let dx = rng.next_int(-5, 5);
                let dy = rng.next_int(-5, 5);
                path.push(Point64::new(prev.x + dx as i64, prev.y + dy as i64));
            }
        }
        result.push(path);
    }
    result
}

#[test]
fn test_random_paths() {
    let mut rng = Rng::new(42);
    let mut fingerprint = Fingerprint(0xcbf29ce484222325);

    // C++ runs 750 unless DEBUG is defined, which its CMake build never does
    for i in 0..750 {
        let max_complexity = (i / 10).max(1);
        let subject = generate_random_paths(&mut rng, 1, max_complexity);
        let subject_open = generate_random_paths(&mut rng, 0, max_complexity);
        let clip = generate_random_paths(&mut rng, 0, max_complexity);
        let ct_val = rng.next_int(0, 4);
        let fr_val = rng.next_int(0, 3);
        fingerprint.mix_paths(&subject);
        fingerprint.mix_paths(&subject_open);
        fingerprint.mix_paths(&clip);
        fingerprint.mix(ct_val.into());
        fingerprint.mix(fr_val.into());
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
            c.add_subject(&subject);
            c.add_open_subject(&subject_open);
            c.add_clip(&clip);
            c.execute(ct, fr, &mut solution, Some(&mut solution_open));
        }
        let area_p = area_paths(&solution) as i64;

        // PolyTree-based solution
        let mut solution_polytree = PolyTree64::new();
        let mut solution_polytree_open = Paths64::new();
        {
            let mut c = Clipper64::new();
            c.add_subject(&subject);
            c.add_open_subject(&subject_open);
            c.add_clip(&clip);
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
    // a driver running the C++ generators, built by Apple clang 21 with libc++,
    // fingerprinted them
    assert_eq!(fingerprint.0, 0xe467fe560de88502);
    // and the engine is where C++ left it
    assert_eq!(rng.next_u32(), 512108465);
}

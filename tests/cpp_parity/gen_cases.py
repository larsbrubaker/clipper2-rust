#!/usr/bin/env python3
"""Deterministic case generator for the Clipper2 C++ vs Rust differential test.

Writes text case files read by both sides (driver.cpp and tests/test_cpp_parity.rs).

Case format (one block per case):
    #<id> <KIND> <args...>
    <TAG> <x0> <y0> <x1> <y1> ...     (zero or more path lines)
    E
Tags: S closed subject, O open subject, C clip, P generic path,
      A minkowski pattern, B minkowski path.
Kinds / args:
    B64  ct fr                         Clipper64 Execute(closed, open)
    T64  ct fr                         Clipper64 Execute(PolyTree64, open)
    BD   ct fr prec                    ClipperD Execute(closed, open)
    TD   ct fr prec                    ClipperD Execute(PolyTreeD, open)
    OFF  jt et delta miter arctol      InflatePaths (Paths64)
    OFFD jt et delta miter prec arctol InflatePaths (PathsD)
    RC   l t r b                       RectClip (Paths64 wrapper)
    RCL  l t r b                       RectClipLines (Paths64 wrapper)
    SIMP eps closed                    SimplifyPaths<int64_t>
    MINK issum closed                  MinkowskiSum / MinkowskiDiff (Path64)
ct: 1 Intersection 2 Union 3 Difference 4 Xor; fr: 0 EvenOdd 1 NonZero 2 Positive 3 Negative
jt: 0 Square 1 Bevel 2 Round 3 Miter; et: 0 Polygon 1 Joined 2 Butt 3 Square 4 Round
Decimal values are written as exact short decimal strings so both
correctly-rounded parsers (strtod / f64::from_str) produce the same double.

Usage: gen_cases.py main <outdir>     categories a..e, <=1000 cases per file
       gen_cases.py probes <outdir>   category f deep-recursion probes
       gen_cases.py bfuzz <outdir> <seed> <n>  open-path LocMin branch fuzz (b2)
       gen_cases.py probes_split <outdir>   category f brick-wall (outrec split) probes
"""
import math
import os
import random
import sys

BATCH = 1000
CTS = [1, 2, 3, 4]
FRS = [0, 1, 2, 3]


def dec(v, places):
    """Exact decimal string of integer v scaled by 10^-places."""
    if places == 0:
        return str(v)
    s = "-" if v < 0 else ""
    v = abs(v)
    q, r = divmod(v, 10 ** places)
    return f"{s}{q}.{r:0{places}d}"


def rand_path(rng, n, lo, hi):
    return [(rng.randint(lo, hi), rng.randint(lo, hi)) for _ in range(n)]


def poly_shape(rng, lo, hi):
    """Structured closed shapes: rectangle or rounded regular polygon."""
    cx, cy = rng.randint(lo, hi), rng.randint(lo, hi)
    r = max(1, (hi - lo) // rng.randint(3, 8))
    if rng.random() < 0.4:
        w, h = rng.randint(1, r), rng.randint(1, r)
        pts = [(cx - w, cy - h), (cx + w, cy - h), (cx + w, cy + h), (cx - w, cy + h)]
    else:
        n = rng.randint(3, 16)
        ph = rng.random() * 6.283
        pts = [(cx + int(round(r * math.cos(ph + 6.283185307 * i / n))),
                cy + int(round(r * math.sin(ph + 6.283185307 * i / n)))) for i in range(n)]
    if rng.random() < 0.5:
        pts.reverse()
    return pts


def gen_paths(rng, mode, npaths_max, nverts_max, structured=0.3):
    if mode == "grid":
        lo, hi = 0, 20
    elif mode == "medium":
        lo, hi = -100000, 100000
    else:  # large
        k = rng.randint(50, 55)
        lo, hi = -(2 ** k), 2 ** k
    out = []
    for _ in range(rng.randint(1, npaths_max)):
        if rng.random() < structured:
            out.append(poly_shape(rng, lo, hi))
        else:
            out.append(rand_path(rng, rng.randint(3, nverts_max), lo, hi))
    return out


def fmt_path(tag, pts, places=0):
    return tag + " " + " ".join(f"{dec(x, places)} {dec(y, places)}" for x, y in pts)


class Writer:
    def __init__(self, outdir, cat):
        self.outdir, self.cat = outdir, cat
        self.n = 0
        self.buf = []
        self.file_idx = 0

    def case(self, kind, args, lines):
        cid = f"{self.cat}{self.n:05d}"
        self.n += 1
        self.buf.append(f"#{cid} {kind} {' '.join(str(a) for a in args)}".rstrip())
        self.buf.extend(lines)
        self.buf.append("E")
        if self.n % BATCH == 0:
            self.flush()

    def flush(self):
        if not self.buf:
            return
        path = os.path.join(self.outdir, f"{self.cat}_{self.file_idx:02d}.txt")
        with open(path, "w") as f:
            f.write("\n".join(self.buf) + "\n")
        self.buf = []
        self.file_idx += 1


def mode_for(i, n_grid, n_med):
    return "grid" if i < n_grid else ("medium" if i < n_grid + n_med else "large")


def cat_a(outdir, rng):
    """Clipper64 booleans, all ct x fr, closed + optional open subjects."""
    w = Writer(outdir, "a")
    n_grid, n_med, n_large = 160, 60, 40
    for i in range(n_grid + n_med + n_large):
        mode = mode_for(i, n_grid, n_med)
        big = (i % 20 == 7)
        pm, vm = (10, 60) if big else (4, 14 if mode == "grid" else 30)
        subj = gen_paths(rng, mode, pm, vm)
        clip = gen_paths(rng, mode, pm, vm)
        opn = gen_paths(rng, mode, 3, 10, structured=0) if rng.random() < 0.5 else []
        lines = [fmt_path("S", p) for p in subj] + [fmt_path("O", p) for p in opn] + \
                [fmt_path("C", p) for p in clip]
        for ct in CTS:
            for fr in FRS:
                w.case("B64", [ct, fr], lines)
    w.flush()
    return w.n


def cat_b(outdir, rng):
    """Open paths running horizontally from a local minimum and doubling back,
    crossed by closed edges exactly at points on that horizontal.
    Shapes are built with y0 as the smallest y, then mirrored (y -> 20 - y):
    Clipper's sweep treats the LARGEST y as 'bottom', so after mirroring the
    horizontal run sits at the open path's local minimum."""
    w = Writer(outdir, "b")
    flip = lambda paths: [[(x, 20 - y) for x, y in p] for p in paths]
    for i in range(170):
        y0 = rng.randint(4, 12)
        xs = sorted(rng.sample(range(2, 19), 4))
        xa = rng.choice(xs)
        # open path: maybe descend to (xa, y0), run horizontally, double back, maybe ascend
        pts = []
        start_at_min = rng.random() < 0.3
        if not start_at_min:
            pts.append((xa + rng.randint(-3, 3), y0 + rng.randint(1, 6)))
        pts.append((xa, y0))
        cur = xa
        for _ in range(rng.randint(1, 3)):
            nxt = rng.choice([x for x in xs if x != cur] or [cur + 1])
            pts.append((nxt, y0))
            cur = nxt
        if rng.random() < 0.8:
            pts.append((cur + rng.randint(-3, 3), y0 + rng.randint(1, 6)))
        if rng.random() < 0.3:
            pts.reverse()
        opn = [pts]
        if rng.random() < 0.3:  # a second open path touching the same horizontal
            xb = rng.choice(xs)
            opn.append([(xb, y0 + rng.randint(-4, 4)), (xb, y0), (rng.choice(xs), y0)])
        # closed shapes with vertices / edges through points on y0
        closed = []
        for _ in range(rng.randint(1, 3)):
            xp = rng.choice(xs + [xa])
            k = rng.randint(1, 4)
            t = rng.randint(0, 3)
            if t == 0:   # diamond with a vertex on the horizontal
                closed.append([(xp, y0), (xp + k, y0 + k), (xp, y0 + 2 * k), (xp - k, y0 + k)])
            elif t == 1:  # diagonal edges crossing exactly at (xp, y0)
                closed.append([(xp - k, y0 - k), (xp + k, y0 + k), (xp - k, y0 + k), (xp + k, y0 - k)])
            elif t == 2:  # vertical edge through (xp, y0)
                closed.append([(xp, y0 - k), (xp + k + 1, y0 - k), (xp + k + 1, y0 + k), (xp, y0 + k)])
            else:  # triangle whose bottom vertex sits on the horizontal
                closed.append([(xp, y0), (xp + k, y0 + 2 * k), (xp - k, y0 + k)])
            if rng.random() < 0.5:
                closed[-1].reverse()
        if rng.random() < 0.5:  # closed horizontal edge passing under the run
            xl, xr = min(xs) - rng.randint(0, 2), max(xs) + rng.randint(0, 2)
            closed.append([(xl, y0), (xr, y0), (xr, y0 - rng.randint(1, 4)), (xl, y0 - rng.randint(1, 4))])
        opn, closed = flip(opn), flip(closed)
        as_clip = rng.random() < 0.7
        lines = [fmt_path("O", p) for p in opn]
        if as_clip:
            lines += [fmt_path("C", p) for p in closed]
        else:
            lines += [fmt_path("S", p) for p in closed] + \
                     [fmt_path("C", rand_path(rng, 4, 0, 20))]
        kind = "B64" if i < 150 else "T64"
        for ct in CTS:
            for fr in FRS:
                w.case(kind, [ct, fr], lines)
    w.flush()
    return w.n


def cat_c(outdir, rng):
    """PolyTree64; ClipperD and PolyTreeD with precision 2..4."""
    w = Writer(outdir, "c")
    for i in range(60):
        mode = mode_for(i, 40, 15)
        subj = gen_paths(rng, mode, 5, 14 if mode == "grid" else 25, structured=0.5)
        clip = gen_paths(rng, mode, 4, 14 if mode == "grid" else 25, structured=0.5)
        opn = gen_paths(rng, mode, 2, 8, structured=0) if rng.random() < 0.3 else []
        lines = [fmt_path("S", p) for p in subj] + [fmt_path("O", p) for p in opn] + \
                [fmt_path("C", p) for p in clip]
        for ct in CTS:
            for fr in FRS:
                w.case("T64", [ct, fr], lines)
    for kind in ("BD", "TD"):
        for i in range(40):
            mode = "grid" if i < 20 else "medium"
            places = rng.randint(0, 4)
            mul = 10 ** rng.randint(0, 3) if mode == "grid" else 1
            subj = [[(x * mul, y * mul) for x, y in p] for p in gen_paths(rng, mode, 4, 14, 0.5)]
            clip = [[(x * mul, y * mul) for x, y in p] for p in gen_paths(rng, mode, 4, 14, 0.5)]
            opn = [[(x * mul, y * mul) for x, y in p] for p in gen_paths(rng, mode, 2, 6, 0)] \
                if rng.random() < 0.3 else []
            lines = [fmt_path("S", p, places) for p in subj] + \
                    [fmt_path("O", p, places) for p in opn] + \
                    [fmt_path("C", p, places) for p in clip]
            for ct in CTS:
                for fr in FRS:
                    w.case(kind, [ct, fr, rng.randint(2, 4)], lines)
    w.flush()
    return w.n


DELTAS = ["1", "-1", "2.5", "-2.5", "5", "-5", "0.4", "-0.4", "10", "-10", "37.25", "-37.25",
          "0", "1000", "-1000"]
MITERS = ["2", "2", "1", "1.5", "3", "10"]
ARCTOLS = ["0", "0", "0.25", "1", "5"]


def offset_input(rng, i):
    t = i % 6
    if t == 0:
        return [[(x * 10, y * 10) for x, y in p] for p in gen_paths(rng, "grid", 3, 10)]
    if t == 1:
        return gen_paths(rng, "medium", 3, 15, structured=0.6)
    if t == 2:  # degenerate: single points, 2-point, duplicates
        out = [[(rng.randint(0, 100), rng.randint(0, 100))]]
        a = (rng.randint(0, 100), rng.randint(0, 100))
        out.append([a, (rng.randint(0, 100), rng.randint(0, 100))])
        out.append([a, a, (a[0] + 50, a[1]), (a[0] + 50, a[1]), (a[0] + 50, a[1] + 50)])
        return out
    if t == 3:
        return [poly_shape(rng, 0, 1000) for _ in range(rng.randint(1, 3))]
    if t == 4:
        return [rand_path(rng, rng.randint(2, 8), 0, 200) for _ in range(rng.randint(1, 3))]
    return gen_paths(rng, "grid", 4, 12)


def cat_d(outdir, rng):
    w = Writer(outdir, "d")
    for i in range(80):
        paths = offset_input(rng, i)
        lines = [fmt_path("S", p) for p in paths]
        for jt in range(4):
            for et in range(5):
                w.case("OFF", [jt, et, rng.choice(DELTAS), rng.choice(MITERS),
                               rng.choice(ARCTOLS)], lines)
    for i in range(20):
        places = rng.randint(0, 3)
        paths = offset_input(rng, i)
        lines = [fmt_path("S", p, places) for p in paths]
        for jt in range(4):
            for et in range(5):
                w.case("OFFD", [jt, et, rng.choice(DELTAS), rng.choice(MITERS),
                                rng.randint(2, 4), rng.choice(ARCTOLS)], lines)
    w.flush()
    return w.n


def cat_e(outdir, rng):
    w = Writer(outdir, "e")
    for kind in ("RC", "RCL"):
        for i in range(500):
            mode = "grid" if i % 2 == 0 else "medium"
            paths = gen_paths(rng, mode, 4, 20, structured=0.4)
            lo, hi = (0, 20) if mode == "grid" else (-100000, 100000)
            l, r = sorted([rng.randint(lo, hi), rng.randint(lo, hi)])
            t, b = sorted([rng.randint(lo, hi), rng.randint(lo, hi)])
            if i % 37 == 5:
                r = l  # empty rect
            w.case(kind, [l, t, r, b], [fmt_path("P", p) for p in paths])
    for i in range(400):
        mode = "grid" if i % 2 == 0 else "medium"
        paths = gen_paths(rng, mode, 4, 30, structured=0.5)
        eps = rng.choice(["0.5", "1", "2", "5", "10.5", "100", "2500"])
        w.case("SIMP", [eps, rng.randint(0, 1)], [fmt_path("P", p) for p in paths])
    for i in range(400):
        lo, hi = (0, 20) if i % 2 == 0 else (-1000, 1000)
        pat = poly_shape(rng, -5, 5) if rng.random() < 0.6 else rand_path(rng, rng.randint(3, 6), -5, 5)
        path = rand_path(rng, rng.randint(2, 20), lo, hi)
        w.case("MINK", [rng.randint(0, 1), rng.randint(0, 1)],
               [fmt_path("A", pat), fmt_path("B", path)])
    w.flush()
    return w.n


# ---------------------------------------------------------------- probes (f)

def rings(n):
    """n concentric squares (alternating orientation irrelevant for EvenOdd)."""
    return [[(-k, -k), (k, -k), (k, k), (-k, k)] for k in range(1, n + 1)]


def touching_rings(n):
    """Nested diamonds; diamond k touches diamond k+1 at one vertex, alternating
    right / left (centres alternate 0, -1), so every annulus is pinched."""
    out = []
    for k in range(1, n + 1):
        c = 0 if k % 2 == 1 else -1
        out.append([(c + k, 0), (c, k), (c - k, 0), (c, -k)])
    return out


def diamond_chain(n):
    """One closed path tracing n diamonds that touch at corners (figure-8 chain)."""
    top = [(0, 0)]
    for i in range(n):
        top += [(4 * i + 2, 2), (4 * i + 4, 0)]
    bot = []
    for i in range(n - 1, -1, -1):
        bot += [(4 * i + 2, -2), (4 * i, 0)]
    return [top + bot[:-1]]


def brick_wall(rows, cols):
    """Rows of 10x4 bricks with 1-unit gaps, alternate rows offset by 5; rows touch
    exactly along horizontals, so the union is one polygon with ~rows*cols holes
    created through horizontal joins / outrec splits."""
    out = []
    for r in range(rows):
        off = 5 * (r % 2)
        for c in range(cols):
            x = off + 11 * c
            out.append([(x, 4 * r), (x + 10, 4 * r), (x + 10, 4 * r + 4), (x, 4 * r + 4)])
    return out


def wall_square(n):
    k = max(2, int(round(math.sqrt(n))))
    return brick_wall(k, k)


def wall_tall(n):
    return brick_wall(n, 3)


def probes(outdir, split_families=False):
    sizes = [100, 300, 1000, 2000, 5000, 10000, 20000]
    fams = {"rings": rings, "touch": touching_rings, "chain": diamond_chain}
    if split_families:
        fams = {"wallsq": wall_square, "walltall": wall_tall}
    for fname, fn in fams.items():
        for n in sizes:
            w = Writer(outdir, f"f{fname}{n}_")
            paths = fn(n)
            lines = [fmt_path("S", p) for p in paths]
            w.case("T64", [2, 0], lines)      # union EvenOdd -> PolyTree
            w.case("B64", [2, 0], lines)      # union EvenOdd -> paths
            w.case("T64", [2, 1], lines)      # union NonZero -> PolyTree
            w.flush()


def main():
    mode, outdir = sys.argv[1], sys.argv[2]
    os.makedirs(outdir, exist_ok=True)
    if mode == "main":
        counts = {}
        for cat, fn, seed in (("a", cat_a, 1001), ("b", cat_b, 2002), ("c", cat_c, 3003),
                              ("d", cat_d, 4004), ("e", cat_e, 5005)):
            counts[cat] = fn(outdir, random.Random(seed))
        print(" ".join(f"{k}={v}" for k, v in counts.items()), "total", sum(counts.values()))
    elif mode == "bfuzz":
        bfuzz(outdir, int(sys.argv[3]), int(sys.argv[4]))
    elif mode == "probes_split":
        probes(outdir, split_families=True)
    else:
        probes(outdir)



# ------------------------------------------------- open-path branch fuzz (b2)

def bfuzz(outdir, seed, n):
    """Small-grid fuzz for the open-path LocMin branch (engine.rs ~2325 vs
    clipper.engine.cpp ~2393). Open path: arm down to a horizontal run at the
    sweep-bottom y (largest y), run back and forth through the local-min x,
    arm up. Closed edges pass through points on the run."""
    rng = random.Random(seed)
    w = Writer(outdir, f"z{seed}_")
    for _ in range(n // 16):
        y0 = rng.randint(5, 10)
        xs = rng.sample(range(0, 11), rng.randint(2, 4))
        run = [rng.choice(xs)]
        for _ in range(rng.randint(2, 5)):
            run.append(rng.choice([x for x in xs if x != run[-1]]))
        pts = []
        if rng.random() < 0.8:
            pts.append((run[0] + rng.randint(-3, 3), y0 - rng.randint(1, 5)))
        pts += [(x, y0) for x in run]
        if rng.random() < 0.8:
            pts.append((run[-1] + rng.randint(-3, 3), y0 - rng.randint(1, 5)))
        opn = [pts]
        closed = []
        for _ in range(rng.randint(1, 3)):
            t = rng.randint(0, 4)
            xp = rng.choice(xs)
            k = rng.randint(1, 4)
            if t == 0:
                closed.append([(xp, y0 - k), (xp + k, y0 - k), (xp + k, y0 + k), (xp, y0 + k)])
            elif t == 1:
                closed.append([(xp - k, y0 - k), (xp + k, y0 + k), (xp + k, y0 - k)])
            elif t == 2:
                closed.append([(xp, y0), (xp + k, y0 - k), (xp + 2 * k, y0), (xp + k, y0 + k)])
            elif t == 3:
                closed.append([(min(xs) - k, y0), (max(xs) + k, y0), (max(xs) + k, y0 + k), (min(xs) - k, y0 + k)])
            else:
                closed.append(rand_path(rng, rng.randint(3, 5), 0, 12))
            if rng.random() < 0.5:
                closed[-1].reverse()
        tag = "C" if rng.random() < 0.7 else "S"
        lines = [fmt_path("O", p) for p in opn] + [fmt_path(tag, p) for p in closed]
        if tag == "S":
            lines.append(fmt_path("C", rand_path(rng, 3, 0, 12)))
        kind = rng.choice(["B64", "T64"])
        for ct in CTS:
            for fr in FRS:
                w.case(kind, [ct, fr], lines)
    w.flush()



if __name__ == "__main__":
    main()

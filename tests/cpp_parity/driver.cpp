// Parity-test driver for upstream C++ Clipper2: writes the expected hashes that
// tests/test_cpp_parity.rs compares the crate against (see regenerate.sh).
// Reads a case file (see gen_cases.py), prints per case "<id> <fnv1a64 hex>",
// or with --full <id> prints the canonical output text of that single case.
// Usage: driver <casefile> [--skip id,id,...] [--full id]
// The canonical text format must stay identical to tests/test_cpp_parity.rs.
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <set>
#include <sstream>
#include <string>
#include <vector>

#include "clipper2/clipper.h"

using namespace Clipper2Lib;

static uint64_t fnv1a(const std::string& s) {
  uint64_t h = 0xcbf29ce484222325ULL;
  for (unsigned char c : s) { h ^= c; h *= 0x100000001b3ULL; }
  return h;
}

static uint64_t bits(double d) { uint64_t u; std::memcpy(&u, &d, 8); return u; }

static void put_path(std::string& o, const char* tag, const Path64& p) {
  o += tag;
  char b[64];
  for (const auto& pt : p) {
    std::snprintf(b, sizeof b, " %" PRId64 ",%" PRId64, pt.x, pt.y);
    o += b;
  }
  o += '\n';
}

static void put_path(std::string& o, const char* tag, const PathD& p) {
  o += tag;
  char b[64];
  for (const auto& pt : p) {
    std::snprintf(b, sizeof b, " %016" PRIx64 ",%016" PRIx64, bits(pt.x), bits(pt.y));
    o += b;
  }
  o += '\n';
}

template <typename P>
static void put_paths(std::string& o, const char* tag, const P& ps) {
  for (const auto& p : ps) put_path(o, tag, p);
}

// Pre-order walk with an explicit stack so the harness adds no recursion.
template <typename Node>
static void put_tree(std::string& o, const Node& root) {
  std::vector<std::pair<const Node*, unsigned>> st;
  for (size_t i = root.Count(); i-- > 0;) st.push_back({root.Child(i), 1});
  char b[32];
  while (!st.empty()) {
    auto [n, d] = st.back();
    st.pop_back();
    std::snprintf(b, sizeof b, "N%u %d", d, n->IsHole() ? 1 : 0);
    put_path(o, b, n->Polygon());
    for (size_t i = n->Count(); i-- > 0;) st.push_back({n->Child(i), d + 1});
  }
}

struct Case {
  std::string id, kind;
  std::vector<std::string> args;
  std::vector<std::pair<char, std::vector<std::string>>> paths;
};

// The G lines of a case stand for its closed subjects (see gen_cases.py)
static void expand_repeats(Case& c) {
  std::vector<std::vector<int64_t>> rects;
  std::vector<std::pair<char, std::vector<std::string>>> rest;
  for (auto& [tag, v] : c.paths) {
    if (tag != 'G') { rest.push_back({tag, v}); continue; }
    std::vector<int64_t> r;
    for (auto& t : v) r.push_back(std::strtoll(t.c_str(), nullptr, 10));
    rects.push_back(r);
  }
  if (rects.empty()) return;
  for (int64_t k = 0; k < rects[0][0]; ++k)
    for (auto& r : rects) {
      const int64_t x0 = r[1] + k * r[5], x1 = r[2] + k * r[6];
      const int64_t y0 = r[3] + k * r[7], y1 = r[4] + k * r[8];
      std::vector<std::string> v;
      for (int64_t n : {x0, y0, x1, y0, x1, y1, x0, y1}) v.push_back(std::to_string(n));
      rest.push_back({'S', v});
    }
  c.paths = std::move(rest);
}

static Path64 to64(const std::vector<std::string>& v) {
  Path64 p;
  for (size_t i = 0; i + 1 < v.size(); i += 2)
    p.push_back(Point64(std::strtoll(v[i].c_str(), nullptr, 10),
                        std::strtoll(v[i + 1].c_str(), nullptr, 10)));
  return p;
}
static PathD toD(const std::vector<std::string>& v) {
  PathD p;
  for (size_t i = 0; i + 1 < v.size(); i += 2)
    p.push_back(PointD(std::strtod(v[i].c_str(), nullptr), std::strtod(v[i + 1].c_str(), nullptr)));
  return p;
}
static Paths64 sel64(const Case& c, char t) {
  Paths64 r;
  for (auto& [tag, v] : c.paths) if (tag == t) r.push_back(to64(v));
  return r;
}
static PathsD selD(const Case& c, char t) {
  PathsD r;
  for (auto& [tag, v] : c.paths) if (tag == t) r.push_back(toD(v));
  return r;
}
static int ai(const Case& c, size_t i) { return std::atoi(c.args[i].c_str()); }
static double ad(const Case& c, size_t i) { return std::strtod(c.args[i].c_str(), nullptr); }
static int64_t al(const Case& c, size_t i) { return std::strtoll(c.args[i].c_str(), nullptr, 10); }

static ClipType CT(int v) { return static_cast<ClipType>(v); }
static FillRule FR(int v) { return static_cast<FillRule>(v); }
static JoinType JT(int v) { return static_cast<JoinType>(v); }
static EndType ET(int v) { return static_cast<EndType>(v); }

static std::string run(const Case& c) {
  std::string o;
  const std::string& k = c.kind;
  if (k == "B64" || k == "T64") {
    Clipper64 cl;
    cl.AddSubject(sel64(c, 'S'));
    cl.AddOpenSubject(sel64(c, 'O'));
    cl.AddClip(sel64(c, 'C'));
    Paths64 open;
    bool ok;
    if (k == "B64") {
      Paths64 closed;
      ok = cl.Execute(CT(ai(c, 0)), FR(ai(c, 1)), closed, open);
      o += ok ? "R1\n" : "R0\n";
      put_paths(o, "C", closed);
    } else {
      PolyTree64 tree;
      ok = cl.Execute(CT(ai(c, 0)), FR(ai(c, 1)), tree, open);
      o += ok ? "R1\n" : "R0\n";
      put_tree(o, tree);
    }
    put_paths(o, "O", open);
  } else if (k == "BD" || k == "TD") {
    ClipperD cl(ai(c, 2));
    cl.AddSubject(selD(c, 'S'));
    cl.AddOpenSubject(selD(c, 'O'));
    cl.AddClip(selD(c, 'C'));
    PathsD open;
    bool ok;
    if (k == "BD") {
      PathsD closed;
      ok = cl.Execute(CT(ai(c, 0)), FR(ai(c, 1)), closed, open);
      o += ok ? "R1\n" : "R0\n";
      put_paths(o, "C", closed);
    } else {
      PolyTreeD tree;
      ok = cl.Execute(CT(ai(c, 0)), FR(ai(c, 1)), tree, open);
      o += ok ? "R1\n" : "R0\n";
      put_tree(o, tree);
    }
    put_paths(o, "O", open);
  } else if (k == "OFF") {
    put_paths(o, "P", InflatePaths(sel64(c, 'S'), ad(c, 2), JT(ai(c, 0)), ET(ai(c, 1)),
                                   ad(c, 3), ad(c, 4)));
  } else if (k == "OFFD") {
    put_paths(o, "P", InflatePaths(selD(c, 'S'), ad(c, 2), JT(ai(c, 0)), ET(ai(c, 1)),
                                   ad(c, 3), ai(c, 4), ad(c, 5)));
  } else if (k == "RC" || k == "RCL") {
    Rect64 r(al(c, 0), al(c, 1), al(c, 2), al(c, 3));
    if (k == "RC") put_paths(o, "P", RectClip(r, sel64(c, 'P')));
    else put_paths(o, "P", RectClipLines(r, sel64(c, 'P')));
  } else if (k == "SIMP") {
    put_paths(o, "P", SimplifyPaths<int64_t>(sel64(c, 'P'), ad(c, 0), ai(c, 1) != 0));
  } else if (k == "MINK") {
    Paths64 a = sel64(c, 'A'), b = sel64(c, 'B');
    bool closed = ai(c, 1) != 0;
    if (ai(c, 0)) put_paths(o, "P", MinkowskiSum(a[0], b[0], closed));
    else put_paths(o, "P", MinkowskiDiff(a[0], b[0], closed));
  } else {
    o = "UNKNOWN_KIND\n";
  }
  return o;
}

static std::vector<std::string> split_ws(const std::string& s) {
  std::istringstream is(s);
  std::vector<std::string> v;
  std::string t;
  while (is >> t) v.push_back(t);
  return v;
}

int main(int argc, char** argv) {
  if (argc < 2) { std::fprintf(stderr, "usage: driver casefile [--skip ids] [--full id]\n"); return 2; }
  std::set<std::string> skip;
  std::string full;
  for (int i = 2; i + 1 < argc; i += 2) {
    if (!std::strcmp(argv[i], "--skip")) {
      std::stringstream ss(argv[i + 1]);
      std::string t;
      while (std::getline(ss, t, ',')) if (!t.empty()) skip.insert(t);
    } else if (!std::strcmp(argv[i], "--full")) full = argv[i + 1];
  }
  std::ifstream in(argv[1]);
  std::string line;
  Case c;
  while (std::getline(in, line)) {
    if (line.empty()) continue;
    if (line[0] == '#') {
      auto v = split_ws(line.substr(1));
      c = Case();
      c.id = v[0];
      c.kind = v[1];
      c.args.assign(v.begin() + 2, v.end());
    } else if (line == "E") {
      if (skip.count(c.id)) continue;
      expand_repeats(c);
      if (!full.empty()) {
        if (c.id != full) continue;
        std::string o;
        try { o = run(c); } catch (const std::exception& e) { o = std::string("EXC ") + e.what() + "\n"; }
        std::fputs(o.c_str(), stdout);
        return 0;
      }
      std::string o;
      try { o = run(c); } catch (const std::exception& e) { o = std::string("EXC ") + e.what() + "\n"; }
      std::printf("%s %016" PRIx64 "\n", c.id.c_str(), fnv1a(o));
      std::fflush(stdout);
    } else {
      auto v = split_ws(line);
      char tag = v[0][0];
      v.erase(v.begin());
      c.paths.push_back({tag, std::move(v)});
    }
  }
  return 0;
}

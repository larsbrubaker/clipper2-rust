// Writes tests/data/random_paths.txt: the inputs of upstream's TestRandomPaths.cpp, which
// tests/test_cpp_random_paths.rs replays.
//
//   LIB=target/cpp_parity/Clipper2/CPP/Clipper2Lib     (cloned by regenerate.sh)
//   clang++ -std=c++17 -O2 -I$LIB/include tests/cpp_parity/random_paths_inputs.cpp \
//     -o target/cpp_parity/random_paths_inputs
//   target/cpp_parity/random_paths_inputs > tests/data/random_paths.txt
//
// The inputs depend on the C++ standard library and the compiler, not on Clipper2:
// std::default_random_engine and std::uniform_int_distribution differ between standard
// libraries, and the order in which emplace_back's two arguments are drawn differs between
// compilers. The data file holds what Apple clang with libc++ gives. The Rust test pins the
// fingerprint this program prints on stderr, so a file from another toolchain fails it.
//
// GenerateRandomInt and GenerateRandomPaths are copied from upstream's
// CPP/Tests/TestRandomPaths.cpp, as is the loop in main.
//
// File format, one line each, in the order drawn:
//   case <clip type> <fill rule>      starts a case; its paths follow
//   s|o|c <n> [<x> <y> [<deltas>]]    a subject, open subject or clip path of n points:
//                                     the first point, then two characters per further
//                                     point, its dx and dy from the point before, each
//                                     as the digit (delta + 5) in base 11 (0-9, a)
#include "clipper2/clipper.h"
#include <cinttypes>
#include <cstdio>
#include <random>

int GenerateRandomInt(std::default_random_engine& rng, int min_value, int max_value)
{
  if (min_value == max_value)
    return min_value;
  std::uniform_int_distribution<int> distribution(min_value, max_value);
  return distribution(rng);
}

Clipper2Lib::Paths64 GenerateRandomPaths(std::default_random_engine& rng, int min_path_count, int max_complexity)
{
  std::uniform_int_distribution<int> first_point_coordinate_distribution(-max_complexity, max_complexity * 2);
  std::uniform_int_distribution<int> difference_to_previous_point_distribution(-5, 5);
  const int path_count = GenerateRandomInt(rng, min_path_count, max_complexity);
  Clipper2Lib::Paths64 result(path_count);
  for (int path = 0; path < path_count; ++path)
  {
    const int min_point_count = 0;
    const int path_length = GenerateRandomInt(rng, min_point_count, std::max(min_point_count, max_complexity));
    auto& result_path = result[path];
    result_path.reserve(path_length);
    for (int point = 0; point < path_length; ++point) {
      if (result_path.empty()) {
        result_path.emplace_back(
          first_point_coordinate_distribution(rng),
          first_point_coordinate_distribution(rng)
        );
      }
      else {
        const auto& previous_point = result_path.back();
        result_path.emplace_back(
          previous_point.x + difference_to_previous_point_distribution(rng),
          previous_point.y + difference_to_previous_point_distribution(rng)
        );
      }
    }
  }
  return result;
}

// FNV-1a 64 over the little-endian bytes of each value as int64
static uint64_t fingerprint = 0xcbf29ce484222325;

static void Mix(int64_t value)
{
  for (int i = 0; i < 8; ++i)
  {
    fingerprint = (fingerprint ^ (static_cast<uint64_t>(value) >> (8 * i) & 0xff)) * 0x100000001b3;
  }
}

static void Write(char kind, const Clipper2Lib::Paths64& paths)
{
  Mix(static_cast<int64_t>(paths.size()));
  for (const auto& path : paths)
  {
    Mix(static_cast<int64_t>(path.size()));
    for (const auto& pt : path) { Mix(pt.x); Mix(pt.y); }

    std::printf("%c %zu", kind, path.size());
    if (!path.empty()) std::printf(" %" PRId64 " %" PRId64, path[0].x, path[0].y);
    if (path.size() > 1) std::printf(" ");
    for (size_t i = 1; i < path.size(); ++i)
    {
      const char* digits = "0123456789a";
      std::printf("%c%c", digits[path[i].x - path[i - 1].x + 5], digits[path[i].y - path[i - 1].y + 5]);
    }
    std::printf("\n");
  }
}

int main()
{
  std::default_random_engine rng(42);
  for (int i = 0; i < 750; ++i)
  {
    const auto max_complexity = std::max(1, i / 10);
    const auto subject      = GenerateRandomPaths(rng, 1, max_complexity);
    const auto subject_open = GenerateRandomPaths(rng, 0, max_complexity);
    const auto clip         = GenerateRandomPaths(rng, 0, max_complexity);
    const int ct = GenerateRandomInt(rng, 0, 4);
    const int fr = GenerateRandomInt(rng, 0, 3);
    std::printf("case %d %d\n", ct, fr);
    Write('s', subject);
    Write('o', subject_open);
    Write('c', clip);
    Mix(ct);
    Mix(fr);
  }
  std::fprintf(stderr, "fingerprint: 0x%016" PRIx64 "\n", fingerprint);
  return 0;
}

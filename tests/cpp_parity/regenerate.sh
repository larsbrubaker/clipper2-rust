#!/bin/bash
# Rebuild the C++ parity data that tests/test_cpp_parity.rs checks the crate against:
# the case files and, for each case, the hash of what upstream C++ Clipper2 returns.
#
#   tests/cpp_parity/regenerate.sh
#
# Run it when the port moves to a new upstream commit: set UPSTREAM_COMMIT below, run
# this, then `cargo test --test test_cpp_parity`. A hash that changes means the C++
# output changed, and the Rust port must follow it.
#
# Needs git, clang++ and python3. The upstream clone and the built driver go under
# target/cpp_parity; only tests/data/cpp_parity changes in the repository.
#
# Categories a to e are generated from fixed seeds by gen_cases.py. Category z
# (z_*.txt) is kept as data: it holds the fuzz cases, out of 32,000 generated with
# `gen_cases.py bfuzz`, that reach one branch of IntersectEdges, picked out with an
# instrumented build. Only its expected hashes are rewritten here.
#
# Each driver run is limited to 100 MB of output and 120 s of CPU time.
set -euo pipefail

UPSTREAM_REPO=https://github.com/PolyClipping/Clipper2.git
UPSTREAM_COMMIT=733d8da402f35316af7182f7cbf8104a9537b0ef

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$ROOT/target/cpp_parity
DATA=$ROOT/tests/data/cpp_parity
LIB=$WORK/Clipper2/CPP/Clipper2Lib

mkdir -p "$WORK" "$DATA"
if [ ! -d "$WORK/Clipper2/.git" ]; then
  git clone -q "$UPSTREAM_REPO" "$WORK/Clipper2"
fi
git -C "$WORK/Clipper2" fetch -q origin
git -C "$WORK/Clipper2" checkout -q "$UPSTREAM_COMMIT"

clang++ -std=c++17 -O2 -w -I"$LIB/include" "$ROOT/tests/cpp_parity/driver.cpp" \
  "$LIB/src/clipper.engine.cpp" "$LIB/src/clipper.offset.cpp" \
  "$LIB/src/clipper.rectclip.cpp" -o "$WORK/driver"

rm -f "$DATA"/[a-e]_*.txt "$DATA"/*.expected
python3 -I "$ROOT/tests/cpp_parity/gen_cases.py" main "$DATA"

for cases in "$DATA"/*.txt; do
  (ulimit -f 204800; ulimit -t 120; "$WORK/driver" "$cases" > "${cases%.txt}.expected")
done
echo "cases: $(cat "$DATA"/*.expected | wc -l | tr -d ' ')"

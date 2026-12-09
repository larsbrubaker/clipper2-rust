# Claude Code Guidelines

## Philosophy

**Quality through iterations** - Start with correct implementations, then improve. Code that doesn't matter can be quick and dirty. But code that matters *really* matters—treat it with respect and improve it meticulously. In a porting project, every function matters.

**Circumstances alter cases** - Use judgment. There are no rigid rules—context determines the right approach. However, this project has strong defaults because porting demands precision.

**No stubs, no shortcuts** - Every function must be complete and production-ready. No `todo!()`, no `unimplemented!()`, no `panic!("not implemented")`, no partial implementations. If dependencies aren't ready, stop and implement them first.

## External Contributions

**Accept, then normalize.** Contributors can and should influence the library, and we work with them warmly — but the maintainers take complete responsibility for everything that lands. When a PR's substance is right, merge it (crediting the contributor), then immediately rework it on main to match this library's naming, comments, testing, and C++ fidelity standards. Never preserve deviating code out of deference to the contributor; protecting the library always outranks preserving a contribution's exact form. Don't hold PRs open for small must-fixes we can make ourselves in follow-up commits.

## Test-First Bug Fixing (Critical Practice)

**This is the single most important practice for agent performance and reliability.**

When a bug is reported, always follow this workflow:

1. **Write a reproducing test first** - Create a test that fails, demonstrating the bug
2. **Fix the bug** - Make the minimal change needed to address the issue
3. **Verify via passing test** - The previously failing test should now pass

**Do not skip the reproducing test.** Even if the fix seems obvious, the test validates your understanding and prevents regressions.

## Testing

- Tests MUST test actual production code, not copies - Never duplicate production logic in tests. Import and call the real code. Tests that verify copied code prove nothing about the actual system.
- Tests must verify **exact behavioral match** with the C++ implementation; a test for a bug the crate fixes ahead of C++ pins the fixed behavior and says so
- When test failures occur, use the fix-test-failures agent (`.claude/agents/fix-test-failures.md`) — it treats all failures as real bugs and resolves them through instrumentation and root cause analysis, never by weakening tests

## Documentation

- Documentation lives in the code: the header comment of the file or module it describes,
  and doc comments on the items, where whoever works on that code reads it. Facts and
  reasons go there; history and "as of" status are left to git.
- Markdown lives only in `README.md` and `CLAUDE.md` at the root, `HOW_WE_PORTED_CLIPPER2.md`
  (a public story about the port, kept by choice), license and notice files, and `.claude/` and
  `.cursor/` (agent instructions). The gate `tests/markdown_placement.rs` fails on any other `.md`
  file, untracked ones included; never add a Markdown doc.
- An idea for later, written down when Lars asks for it, lives in `docs/later/<idea>.md`: it is
  not scheduled work and needs no plan entry; delete it when it is built or dropped.

## C++ to Rust Porting Rules

This project is a port of the Clipper2 C++ library to Rust. These rules ensure fidelity:

### Exact Behavioral Matching
- Rust implementation must match C++ behavior exactly, except where C++ has a bug (see below)
- Same algorithms, same mathematical precision
- Same edge case handling, same error conditions
- Same performance characteristics (or better)
- No "close enough" implementations

### Bug Fixes Go Ahead of C++
Matching C++ is the default, not the limit. The goal is the best library we can make, so a C++ bug (a wrong result, a crash, a hang, undefined behavior) is fixed here without waiting for upstream:

- Fix it test-first, with a test that fails on the C++ behavior.
- Keep the difference as small as the fix. What the fix does not touch still matches C++ exactly, and `tests/test_cpp_parity.rs` still passes.
- List the difference under "differs from C++ by choice" in `src/migration.rs`, with the upstream issue.
- Report it upstream as an issue that carries the fix (upstream takes issues, not pull requests). They may take it or not.
- When upstream fixes the same bug its own way, port its fix if the result is as good or better.

Never hold or turn down a verified fix because upstream does not have it yet.

### Dependency-Ordered Implementation
Before implementing any function:
1. Read the corresponding C++ source to identify all functions called by the target function
2. Verify all dependencies are already implemented and tested in the Rust codebase
3. If any dependency is incomplete, implement dependencies first

### Forbidden Patterns
- `todo!()` or `unimplemented!()` macros
- `panic!()` for missing functionality
- Stub functions or placeholder implementations
- Implementing without dependencies ready
- Marking functions complete prematurely
- "Close enough" or "good enough for now" implementations

## Shell

This project uses **PowerShell** on Windows. Heredocs (`<<'EOF'`) don't work — use PowerShell string variables with backtick-n (`` `n ``) for newlines instead.

## C++ Reference

The original C++ source code is available at [github.com/PolyClipping/Clipper2](https://github.com/PolyClipping/Clipper2) for reference. Test data files ported from the C++ test suite are in `tests/data/`.

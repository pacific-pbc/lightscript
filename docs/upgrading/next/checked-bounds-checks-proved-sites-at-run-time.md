---
kind: new
fix: none
pr: 40177
---

# `--checked-bounds` checks again at run time each index, sum and divisor the checker proved

From the memory-safety hardening decision: release builds stay
proof-only, and this diagnostic build checks the proofs.

1. What's new. `lsc build --checked-bounds`, `lsc run --checked-bounds`
   and `lsc test --checked-bounds` make a diagnostic build. Where the
   checker proved an index in bounds, a `+`, `-` or `*` within its type,
   or a `/` or `%` divisor not 0, a release build holds no check; this
   build checks each of those sites at run time, from what the program
   holds and not from the checker's facts. A check that fails writes one
   line, `lsc: checked bounds: <file>:<line>:<col>: <check>: ...`, and
   stops the program with SIGKILL.
2. What they see. Release builds stay proof-only, with the same output
   as before; dev and test builds take the checks by default on x86_64
   Linux, arm64 Linux and arm64 macOS
   (docs/upgrading/next/checked-bounds-on-by-default-in-dev-and-test-builds.md). A program
   built with it runs as its plain build does unless the checker proved
   something false. On our test programs it took about 3% to 5% more
   run time and about 0.5% more compile time, and lsc's own build of
   itself about 5% more compile time. On x86_64 a check adds no frame
   slot, so even a 300,000-deep recursion runs about as fast as its
   plain build; on arm64 a checked frame still grows (that recursion's
   32 bytes become 48).
3. Who it hits. No one: a stop under `--checked-bounds` is always a
   compiler (prover) bug, never the program's. CI runs tests/programs,
   the scheduled programs and lsc's own build with it.
4. What to do. Nothing. If a build with `--checked-bounds` stops, file
   the line it writes as an lsc bug. `--target node`, `js` and `wasm32`
   refuse the flag, since their builds have no such checks.

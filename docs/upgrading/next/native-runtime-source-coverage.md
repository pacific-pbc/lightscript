---
kind: break
fix: none
pr: 40790
---

# Execution coverage requires matching selected runtime sources

Native x86_64-linux `lsc test --coverage` now instruments target-compatible source functions in the runtime units selected by each test executable. The coverage source root must contain the matching `runtime/...` source files as well as matching loaded library sources. Copy the runtime sources from the same compiler source snapshot; do not substitute a different release's files. Runtime unit source comparison uses the compiler's final-newline normalization.

An incomplete snapshot now fails the coverage build with `coverage logical source requires matching runtime/... inside LSC_COVERAGE_ROOT`; changed source fails with `coverage logical source differs from compiled text: runtime/...`. Supply the matching snapshot and rerun. A failed run removes stale final LCOV output rather than reporting success without its runtime denominator.

Runtime records are reported separately from root/library records. The runtime denominator includes uncalled source functions in selected whole target-compatible units, not all runtime units, assembly instructions or compiler-generated helpers. Ordinary tests without coverage are unchanged; other targets remain unsupported by execution coverage.

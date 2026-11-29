---
kind: new
pr: 20034
fix: none
---

# Completed compiles have a local terminal-only summary

1. What changed. A normally completed checker/compiler source-group request,
   including compiled-program cache reuse, appends one version-1 JSON row to
   `compiles.jsonl` beside the diagnostics file. Nested requests share an opaque
   root; emitted diagnostics carry the corresponding request IDs. The row
   carries compiler identity, request/cache kind, compiler result and the count
   of error rows successfully appended to diagnostics. It adds no argv, source,
   paths or caller labels. A program or test failure is not a compile failure.
2. What they see. The sibling log and, when rotated, its `.1` and lock file.
   The existing diagnostics permissions and rotation limit apply. A root can
   group several child requests without a dispatcher row. Module-cache hits
   remain distinct from compiled-program cache hits.
3. Who it hits. Users and agents running the containing compiler release with
   diagnostics enabled. A script reading diagnostic JSON should tolerate the
   two additive identity fields, which are null for noncompile diagnostics
   such as usage errors. Count null-ID rows separately, outside compile rates.
   Local logs are best effort: kills, opt-outs,
   write failure and missing/rotated files leave incomplete exposure.
4. What to do. Nothing. `LSC_DIAGNOSTICS_LOG=off` disables both logs and request
   IDs. An override naming `compiles.jsonl` itself suppresses the ledger to avoid
   mixing schemas. See [the diagnostics log](../../a2-diagnostics-log.md) for
   fields and the limits on error-rate comparisons.

The new local terminal ledger is on by default wherever diagnostics are on.

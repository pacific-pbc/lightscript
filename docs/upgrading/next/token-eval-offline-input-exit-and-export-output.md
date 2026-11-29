---
kind: behaviour
fix: none
pr: 12291
---

# Token-eval separates incomplete replay inputs from model nonpasses

1. What changed. Offline replay exits 3 for bad inputs: unreadable manifest or
   receipt files, manifest decode/schema/validation failures, compiler/corpus pin
   mismatches, malformed/schema-invalid receipt lines, unknown IDs, duplicates,
   request-hash mismatches or missing planned receipts. Preflight failures print
   actionable stderr and write no new report; receipt-content failures preserve
   the full planned denominator and raw input in a completed report. Complete valid inputs
   with ordinary model, HTTP/transport, judge or infrastructure nonpasses still
   exit 1 with a completed report; genuine output/runtime IO failures can also
   exit 1 without a newly completed report. Use a fresh output folder per replay.
   All passing and transport-certain rows exit 0. Every planned row and
   its explicit status remain in the report. CLI usage errors remain exit 2.
2. What to do. Update replay automation to distinguish exit 3 from an answered
   model/judge nonpass. Integrity failures take precedence over other nonpasses.
   Read [the offline guide](../../token-eval-offline.md) for the complete contract.
3. Export output. Remove `--out` from export commands: `--export` names the sole
   artifact. Explicit `--out` with `--export` is now a usage error rather than
   creating an unused directory. Export without it no longer creates an unused
   temporary directory; live, reference and replay output handling is unchanged.
   Mode-conflict errors now include mode-specific usage and flag guidance.

## Behaviour change

Token-eval replay now distinguishes bad manifest/pin/file or invalid/incomplete
receipt inputs (exit 3) from complete model/judge nonpasses (exit 1). Preflight
input failures print actionable stderr without writing a new report; output IO
failures still exit 1 separately and need not produce a completed report. Export rejects `--out` and no
longer creates an unused temporary output directory (points 1 to 3 above).

Not loud: ☑️ the token-eval owner accepted this CLI runtime correction; source compilation
cannot detect callers' interpretation of process exit codes or an unused output
folder. `tools/token-eval/offline.test.lsc` covers each receipt-integrity class,
complete nonpasses, missing rows, export output rejection and mode-specific help.

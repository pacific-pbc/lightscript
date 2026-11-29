---
kind: new
fix: none
pr: 12277
---

# Token-eval can export and replay frozen first-pass trials

1. What changed. Optional `--export` writes a deterministic prompt/request
   manifest. `--replay` with `--receipts` grades an external receipt JSONL
   without calling a provider or retrying. Existing modes are unchanged.
2. What to do. See [the offline guide](../../token-eval-offline.md) for the
   receipt contract, request digest, pin labels, nullable native accounting,
   transport uncertainty and frozen denominator. Replay emits
   `offline-report.json`, not the Claude repair report schema.
3. Scope. First-pass only, not provider-neutral repair parity. Candidate zero's
   non-thought text is scored. The external supported consumer's 60-second
   timeout is not Claude's 900-second timeout. No private-data clearance,
   ranking or savings is implied.

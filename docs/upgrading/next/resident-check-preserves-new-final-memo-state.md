---
kind: behaviour
fix: none
pr: 41493
---
# Resident checking preserves the final rechecked run's memo state

1. When served incremental checking rechecks the final function run, it
   keeps that run's newly computed memo maps instead of restoring the
   previous build's maps. Rechecking only a middle run still preserves
   the unchanged final run's maps. This repairs stale internal check state;
   a resulting wrong normal executable was not demonstrated.
2. With declaration keys disabled or no check store, resident checking now
   falls back to the ordinary check loop. These configurations accumulate
   memo maps that resident deltas do not track, so accepting the resident
   splice there was not sound. The fallback's performance cost is
   unmeasured. The existing `LSC_CHECK_RESIDENT=off` kill switch still
   selects ordinary checking; no source migration or new flag is needed.

## Behaviour change

Served incremental builds keep the current final run's memo state, and
unsupported accumulated-memo configurations use ordinary checking rather
than a resident splice.

Not loud: ☑️ This is internal incremental-cache state, not an invalid source
construct. A compile error would reject otherwise valid source instead of
repairing its check state. Resident regression and verifier/parity tests
exercise the repair; no source rewrite can fix the compiler's old memo
provenance.

---
kind: behaviour
fix: none
pr: 12344
---

# Node output retries detect sparse array-prototype indices

1. A Node host that defines an array index on `Array.prototype` at 8 or
   above now uses the scrubber's blocking drain when output stalls, as
   indices 0 through 7 already did. Non-enumerable indices count too.
   Ordinary non-index property names do not change the retry route.
2. No LightScript source change is needed. A host should avoid defining
   array-prototype indices if it needs the scrubber's retry timer to keep
   signal listeners live while output is stalled. In the blocking drain,
   those listeners pause; a terminating signal can end the program without
   releasing queued bytes or a held partial line, as with the existing
   low-index fallback.

## Behaviour change

Node output stalled under an array-prototype index above 7 now waits in
its blocking drain instead of arming the retry timer. This can change
concurrent output ordering and signal behaviour during that wait.

Not loud: ☑️ the host can add JavaScript prototype
properties after compilation, so no compile error can identify these
programs. `on_node_a_high_array_index_selects_the_blocking_drain` checks
the changed ordering and catches the old eight-index probe mutant;
`on_node_the_timer_probe_checks_all_array_indices_without_reading_them`
checks sparse/non-enumerable indices and ordinary non-index names.

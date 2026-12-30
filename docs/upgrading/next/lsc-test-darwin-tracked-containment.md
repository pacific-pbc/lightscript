---
kind: behaviour
fix: none
pr: 41609
---

# Top-level macOS tests clean up tracked descendant trees

1. Native macOS `lsc test` now starts each test with `contain: .tracked`
   when neither dormant containment slot in the runner is occupied. It
   kills the tracked tree before its process group on exit, timeout and
   stop, so ordinary leaked `setsid()` grandchildren and double-forked
   same-user orphans end with the test instead of leaking into later tests.
   This remains best-effort tracking, not an isolation boundary.
2. If an outer runner or third-party handler already occupies either
   live slot, each test uses process-group cleanup instead, keeping the
   remaining slot for tests. One visible note names the occupied mask at
   suite start on stderr, never per test or on stdout. Null/dead names
   do not consume a slot.
3. `LSC_TEST_CONTAIN=off` immediately restores group-only cleanup and
   suppresses the fallback note. Otherwise a depth-zero test receives the
   runtime-owned `__LSC_CONTAIN` environment token, which LightScript
   forwards even through `env: []` or `inherit: false`. Exact-environment
   tests and whole-environment caches can use the switch or exclude that
   name. An outer tracked runner can still provide its own token.
4. Linux's existing cgroup behavior and kill switch are unchanged.
   [The process reference](../../reference.md#processes) gives the macOS
   limits, including daemon delegation, hidden environments, and two
   active nesting levels.

## Behaviour change

Top-level macOS `lsc test` now cleans tracked test descendants outside
its process group; tests relying on a child outliving them must stop
relying on it or opt out with `LSC_TEST_CONTAIN=off`. Nested runners
visibly preserve a containment slot for their tests.

Not loud: ☑️ descendant lifetime and inherited macOS slot occupancy are
runtime facts no compile error can predict. The reviewed depth-aware
cleanup design accepts this behavior change with the immediate
`LSC_TEST_CONTAIN=off` kill switch.

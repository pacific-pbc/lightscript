---
kind: break
fix: none
pr: 40482
---

# lsc/web's `ReadFailure.started` is a bool, never null: every head is read by lsc/web itself

1. What changed. `web.ReadFailure.started` was `bool | null`: null when
   `next` read the request through lsc/http (no `request_timeout_ms`, or
   no `clock`, and no `head_gate`), which could not tell whether any of
   the request had arrived. `next` now reads every head itself
   (`nextHead`, docs/upgrading/next/lsc-web-reads-a-request-in-two-phases.md),
   so it always knows: `started` is `bool`, true once a byte of the
   request had arrived.
2. What they see. A `ReadFailed` builder on such a connection that read
   `started` gets true or false where it got null: one that answered
   `started == true` with a 408 now answers a request that stalled in its
   head with it. Code that builds a `ReadFailure(started: null)`, as a
   test of a builder may, no longer compiles ("expected `bool`, found
   `null`"), and nor does code that tests `started == null` (the type
   has no `null`; `lsc fix` writes `false` in its place).
3. Who it hits. A `web.ReadFailed` that reads `failure.started`, or a
   test that builds a `ReadFailure`. A builder that answers the same
   whatever the failure, or reads only `timed_out`, compiles and answers
   as before.
4. What to do. Drop a `started == null` case (`lsc fix` makes it
   `false`), and build a `ReadFailure` with true or false: a read with no
   deadline is now true or false like any other.

## Behaviour change

`web.ReadFailure.started` is always true or false: on a connection with
no `request_timeout_ms` (or no `clock`) and no `head_gate`, where it was
null, a read that fails is now `started: true` when bytes of the request
had arrived, and `false` when none had.

Not loud: ☑️ a `ReadFailed` builder reads the value at run time; no
compile error can tell a builder that treated null as "not started" from
one that treated it as "began".

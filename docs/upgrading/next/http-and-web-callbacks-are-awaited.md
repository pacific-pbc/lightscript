---
kind: break
fix: none
pr: 41518
---

# HTTP and web callback contracts declare their waits

1. What changed. `http.BodyProgress.onProgress`, `web.Middleware.before`
   and `after` now declare `waits`. Their callers await the callbacks;
   each callback finishes before the caller continues, without spawning
   a task. Middleware keeps before-order and reverse after-order.
   Existing waiting operations, including `http.Body.close`, are now
   explicitly awaited inside affected library bodies too.
2. Other public effects. `web.App.begin`, `admit`, `proceed`, `finish`,
   `answer` and `after` now declare `waits`. Their calls need a wait even
   when an application's concrete middleware is synchronous.
   Because the library bodies now explicitly await `http.Conn` operations,
   callers of `http.Body.close`, `http.EventReader.close`,
   `http.responseWriter`, `http.ResponseWriter.{write,finish,abort}`,
   `web.Connection.stream` and `web.ReplyStream.{write,finish,abort}` must
   also bind or await those calls even when `LSC_WAITS_DECLARED_ONLY=off`.
3. What to do. Check affected entry points and callers after upgrading.
   Change a value binding `result = call(...)` to `result <= call(...)`,
   and a discarded call to `await call(...)`. Keep mutation markers:
   `result <= now app.begin(...)`; `now` alone does not await a call.
   Preserve value and error handling of returned or nested calls using
   an expression await. Follow the waiting-call chain through helpers;
   do not remove callbacks, drop errors or detach tasks to silence it.
4. Declared-only checking remains opt-in. `LSC_WAITS_DECLARED_ONLY`
   still defaults to `off`, which does not disable the existing
   wait-binding check or make these signature changes source-compatible.
   In `on` or `verify`, annotate affected enclosing functions and
   implementations with `waits`; pure implementations can still satisfy
   waiting interfaces. `lsc fix --waits` adds declarations, not a
   complete body-binding migration. Recheck actual programs in use.
   Immutable compiler pins encounter this deliberate break on upgrade;
   this entry prescribes manual source review, not a default-ON cutover.

Loud: existing waiting-call diagnostics and their method/transitive
forms are covered by `tests/errors/s9-plain-call-waits.lsc`.

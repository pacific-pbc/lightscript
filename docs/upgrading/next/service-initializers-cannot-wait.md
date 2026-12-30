---
kind: break
fix: none
pr: 41523
---

# Service field initializers cannot wait

1. What changed. Native checking now rejects a waiting service field
   initializer, matching the existing JS constructor restriction. Service
   constructors have no `waits` signature and run in their caller. The
   restriction applies with `LSC_WAITS_DECLARED_ONLY=off`, `on`, and
   `verify`. Service methods may still wait; defining a waiting method does
   not make construction wait.
2. What they see. For example, `let seeded: int = Pure().get().await`
   inside `service WaitingInit` fails with a diagnostic naming `WaitingInit.seeded` and saying it
   `cannot wait in a service initializer`, at the waiting expression. Calls of declared waiting functions are also
   rejected, including an over-declared function whose implementation is
   currently pure.
3. What to write. Keep the initial state pure. Do waiting work in a
   `waits` function, then pass its result to a service method that updates
   the state. There is no automatic fix because choosing the service's
   initialization protocol changes its API.
4. Who it hits. A source audit of literal service declarations under
   `lib/`, `compiler/`, `tools/`, and `tests/` found no explicit waiting
   field initializers outside intentionally embedded checker fixtures.

Loud: `tests/errors/service-waiting-initializer.lsc`.

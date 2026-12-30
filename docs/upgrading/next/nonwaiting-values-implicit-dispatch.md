---
kind: break
fix: none
pr: 41539
---

# Computed constants and defaults reject implicit waiting dispatch

1. What changed. A typed computed constant, function parameter default, or
   struct field default now rejects waiting custom equality (`==`, `!=`,
   pipe comparison arms, `List.contains`, and `List.indexOf`) and other
   implicit waiting dispatch. This follows helper calls, generic
   specializations, and interface and family dispatch, in all three
   `LSC_WAITS_DECLARED_ONLY` modes (`off`, `verify`, and `on`). These hidden
   value functions cannot declare `waits`; their exemption from ordinary
   function annotation checks no longer hides the wait. Direct awaits such as
   a service method await or a channel send await are rejected too, even when
   no user function declares `waits`.
2. What to do. Keep the value non-waiting, or compute it in a `waits`
   function and pass it explicitly instead of using a default or computed
   constant. Pure custom equality remains accepted. There is no automatic
   rewrite: moving a wait requires choosing where the caller performs it.
3. Diagnostics remain `a constant's value cannot wait` for constants and
   `a default runs in each literal or call that leaves it out, so it cannot
   wait` for defaults. Service initializers retain their existing wait
   restriction and diagnostics.

Loud: `compiler/lsc/nonwaiting_values.test.lsc` checks these errors in every
wait mode, with direct equality, generic helpers, family/pipe equality, and
direct service/channel awaits, and pure controls for constants and both kinds
of default.

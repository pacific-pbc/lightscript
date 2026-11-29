---
kind: behaviour
fix: none
pr: 2395
---

# A service method that stops stops its caller, and the service serves on

From a review follow-up.

1. What changed. A service method that waits for a task that stopped,
   such as a task its caller handed it, stops there, as any waiter of a
   stopped task does (docs/m7-tasks.md, "Cancellation", item 5). Its
   caller is now asked to stop in turn and stops right after the call,
   natively (lsc and lsc2) and on node, and the service serves its next
   request as before. Before, natively, the caller got a zero result:
   one whose union held an error family at tag 0 crashed with SIGSEGV
   at the call's trace place, and any other read as `0`, an empty value
   or an error the method never made. The service's task then stayed
   stopping, so each request after it got a zero result too, and once
   its queue was empty the service ended and later callers waited for
   ever. On node every caller of the service waited for ever.
2. What they see. A caller that was already stopping (its own
   `h.cancel()`, `within`, or a failed sibling in its task block, which
   is how a task it handed the service gets stopped) stops at the same
   point as before, with no crash. A caller that nobody asked to stop
   stops only where the task its method waits for was stopped by
   someone else, as when a program passes a handle to the caller's task
   and then cancels it: the caller gives `CancelledError` to
   `h.cancel()`, and a task that waits for its value stops in turn,
   where before it went on with the zero result.
3. Who it hits. No program found: no `.lsc` file in a downstream project, lib or
   tools has both a service and a `Task<...>` type, which a method needs
   to wait for a task its caller started.
4. What to do. Nothing in code: the old result was a crash, a hang or a
   value that no code made.

## Behaviour change

A service method that waits for a task that stopped stops its caller
too, and the service then serves its next request (next
release). Before, the caller got the method's zero result, which crashed
where the result's union held an error family at tag 0, and the
service gave each later request a zero result and then ended, so a
later caller waited for ever; on node, every caller waited for ever. A
caller that was already stopping stops where it did. One that was not
stops after the call, as a task that waits with `x <= h` for a stopped
task does.

Not loud: ☑️ whether a method's wait finds a stopped task depends on
which task some other code cancels at run time, which no compile error
can see; the old result was a crash, a hang or a value no code made.

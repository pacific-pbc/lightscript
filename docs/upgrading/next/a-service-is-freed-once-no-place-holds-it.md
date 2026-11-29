---
kind: behaviour
fix: none
pr: 6217
---

# A service is freed once no place holds its handle

From the service-handle counting fix.

1. What changed. lsc2 counts a service's handle as it counts a task's.
   When the last place that holds it goes, the service's queue closes,
   its runner answers what is queued and ends, and its state is freed
   with what its fields hold (compiler/lsc2/lower_services.lsc). Before,
   each instance, its runner and its state lived to the program's end,
   about 17 KiB for each service made.
2. What they see. A program that makes services as it runs, such as one
   for each request, no longer grows by about 17 KiB for each. A handle
   that a service's field holds, such as a `Stream`, a `Listener`, a
   `Process`, a `FileLock`, a `FileHandle`, a `Watch`, a `Cleanup` or
   another service, is now released with the service: a stream or a
   listener closes, a listener's unix socket path goes, and a lock is let
   go, as the field's own type does when its last place goes. Before,
   it stayed open to the program's end.
3. Who it hits. A program that drops every handle of a service whose
   fields hold a handle and counts on that handle staying open, such as
   a lock or a listening socket. None is known in this repo: the one
   service that holds `FileLock`s, in the CI tool's temp-folder code, is made
   in `main` and held to the end.
4. What to do. Keep a handle of the service for as long as what its
   fields hold must stay open.

## Behaviour change

A service whose last handle goes is freed, and a handle that its fields
hold is released with it, so a stream or a listener closes and a lock is
let go (next release; point 2 above). Before, the service and its
fields lived to the program's end.

Not loud: ☑️ when a value's last place goes is decided as the program
runs, so no compile error can see it; it is what every other handle
already does, and the fix, reviewed by both model families,
makes services match.

---
kind: behaviour
fix: none
pr: 8153
---

# `lsc run` that misses its cache waits for another run's build of the same program, rather than building it again

1. What changed. Before, runs that missed the run cache on the same key
   at the same time each built the whole program. Now the first takes the
   key's flight, an exclusive flock(2) on `<key>.flight` in the run cache
   (compiler/lsc2/cache.lsc, `cacheFlight`), and builds; the others wait
   for it, then run the program it kept. A builder that dies, or that a
   signal stops (a caller's `timeout`, Ctrl-C), lets one waiter build
   instead, or every waiter where the key's last build under the flight
   failed; a waiter that gets SIGTERM, SIGINT or SIGHUP stops at once,
   as a run in its build does. A build that keeps no
   program, as after a compile error, lets every run that waited for it
   build at once. A wait ends after 10 minutes, and the run builds on its
   own; `LSC_RUN_CACHE_WAIT_S` sets that bound in seconds, 0 for no wait.
   A hit never waits: it is checked before any flight.
2. What they see. The same standard output, and on standard error one
   new line, below, from a run that waits 3 s or more; with far less
   work when runs miss together: ten concurrent cold runs of one large
   tool took 122.5 CPU-s and 4.5 GB, against 724.2 CPU-s and 14.3 GB
   before. A run that waited starts its program when the build it waited
   for ends, so its own time includes part of another run's build. A run
   that has waited 3 s says on standard error
   `lsc run: waiting for another build of the same program (<n> s so far)`,
   and again every 30 s. With `LSC_RUN_CACHE_LOG=1`, a run says
   `lsc run: another run is building this entry; waiting for it` when it
   begins to wait, and
   `lsc run: waited <n> ms for another run's build of the entry` where,
   after the wait, it finds the program the other run kept; else it says
   why it builds. The run cache holds a `<key>.flight` file of at most
   one byte for each key an `lsc run` or `lsc test` missed on; the prune
   removes it as it does the lock file.
3. Who it hits. A caller that runs several `lsc run`s of one program at
   once and times each of them: a waiter can take longer than it alone
   would have: usually about one build, but where its builder dies, its
   wait so far plus a build of its own, and where its builder hangs, the
   bound plus a build. And a caller that reads or compares `lsc run`'s
   standard error, or merges it into the program's output: a run that
   waits 3 s or more adds the waiting line to it, unasked. Nothing else
   is known.
4. What to do. Nothing. `LSC_RUN_CACHE_WAIT_S=0` never waits, and
   `LSC_RUN_CACHE=off` keeps no cache, so no run waits.

## Behaviour change

`lsc run` that misses its cache while another run builds the same program
waits for that build and runs the program it keeps, instead of building
its own (next release; point 1 above). A dead builder, a build that keeps
nothing and a 10-minute wait each let the run build.

Not loud: ☑️ it changes only when a run's build happens, after the
compile, so no compile error can see it; it trades a wait for one build
per key.

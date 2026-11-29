---
kind: behaviour
fix: none
pr: 8446
---

# `lsc test` that misses its cache waits for another build of the same program, rather than building it again

From the run cache's reader-lease design,
"Single flight", which `lsc run` follows already.

1. What changed. Before, an `lsc test` that missed the run cache built
   its test even where another `lsc test` was building the same one at
   that moment, or, for a program test (a file with `main` and no `it`
   blocks, which keys as `lsc run --dev` of the file does), an
   `lsc run --dev` of it. A test file with `it` blocks keys as a test
   build (`--tests`), which `lsc run` does not make. Now
   it takes the key's flight as `lsc run` does
   (compiler/lsc2/tester.lsc, `buildNativeTest`; cache.lsc,
   `cacheFlightFor`): the first builds, and the others wait, then run the
   program it kept, where it kept it for the waiter's own words: a
   program kept with warnings for another spelling of its path only
   is one `lsc test` builds again, where
   `lsc run` checks once for its own warnings instead. The rules are
   `lsc run`'s: a builder that dies or is
   stopped lets one waiter build, a build that keeps nothing lets every
   waiter build at once, a wait ends after `LSC_RUN_CACHE_WAIT_S` seconds
   (600 by default, 0 for none), and a hit never waits. A waiting test
   that gets SIGTERM, SIGINT or SIGHUP stops at once and ends by the
   signal, as a stopped `lsc test` does. A builder whose build child one
   of those signals ends, as Ctrl-C reaches the child too, counts its
   build as stopped, not failed, so one waiter builds in its place.
2. What they see. The same results, with less work when tests or dev runs
   of one file miss together. A test that has waited 3 s says on standard
   error
   `lsc test: waiting for another build of the same program (<n> s so far)`,
   and again every 30 s. With `LSC_RUN_CACHE_LOG=1`, it says
   `lsc test: another run is building this entry; waiting for it` when it
   begins to wait, and `lsc test: waited <n> ms for another run's build of the entry`
   where it then finds the program the other run kept; else it says why
   it builds, as
   `lsc test: the flight: a kept program has warnings for other words only, and lsc test does not check for its own, so this test builds`
   where the kept program's warnings are for another spelling.
3. Who it hits. A caller that times concurrent `lsc test` runs of one
   file: a waiter's time includes part of another's build. And a caller
   that reads `lsc test`'s standard error: a test that waits 3 s or more
   adds the waiting line. Nothing else is known.
4. What to do. Nothing. `LSC_RUN_CACHE_WAIT_S=0` never waits, and
   `LSC_RUN_CACHE=off` keeps no cache, so no test waits.

## Behaviour change

`lsc test` that misses its cache while another `lsc test`, or for a
program test an `lsc run --dev` of the file, builds the same program waits for that build and runs the
program it keeps, instead of building its own (next release; point 1
above). A dead builder, a build that keeps nothing, a program kept with
warnings for another spelling of its path only, and a 10-minute wait
each let the test build.

Not loud: ☑️ it changes only when a test's build happens, after the
compile, so no compile error can see it; the design took this trade for one build per key.

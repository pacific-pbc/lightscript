---
kind: behaviour
fix: none
pr: 39668
---

# A native `lsc build` and a prod `lsc run` lower only the functions the program reaches

1. What changed. A native `lsc build` (bare metal's too) and a prod `lsc
   run` now cut to the functions the program reaches from `main` and the
   other roots, as `lsc test` and `lsc run --dev` already did: bind,
   instantiate, lower, encode and link see only those
   (compiler/lsc/reach.lsc). The check is
   still the full check of every body, and every service is kept. An
   explicit `--reached-only` now means this same build, so it too takes
   the full check and keeps services whole; `lsc test` and `lsc run
   --dev` hand their build child `LSC_REACHED_CHECK=auto
   LSC_REACHED_SERVICES=on` unless you set those, so a test's build is
   what it was. `--target node`, `js`, `dom` and `wasm32` builds are
   unchanged. Under `LSC_REACHED_ONLY=verify` such a build, an explicit
   `--reached-only` one too, still cuts again walking every kept
   function, but does not compare checks or print the verify line, since
   its full check has no reached check to compare (and a prod `lsc run`
   keeps its run cache); `LSC_REACHED_CHECK=auto` makes it compare.
2. What they see. Smaller binaries and lower peak memory where a program
   imports much more than it calls: a tool that imported a large library
   for one helper went from 202.5 MB to 27.0 MB and from a 6.8 to a
   5.3 GiB peak, and a large program from 432 to 330 MB. Every cached plain build
   misses once, and its bytes change once. Two things a whole build
   reported no longer report in a function nothing reaches, because the
   function goes: an error only lowering finds (an lsc2 "has no X yet"
   gap, a closure bind refuses, an unpassed capability, a `--no-traps`
   refusal), and the frame-size and parameter-count warnings of
   unreached functions. A program that failed only on such an error in
   code it never runs now builds. A build that runs `lsc build
   --reached-only` itself, not through `lsc test`, now takes the full
   check and keeps services whole, so its cold build may need more
   memory than before (that tool: 2.8 to 5.3 GiB). `LSC_REACHED_CHECK=full`
   now reports what the full check reports, as a whole build does, where
   before a refused full check sent the build to the reached check: so
   `lsc test` under `LSC_REACHED_CHECK=full` fails at a type error in a
   library body no test reaches, as `lsc check` and `lsc build` do.
3. Who it hits. A library author who relied on a program's build to
   report a lowering error in a function no program calls; a test that
   builds a large tool with `lsc build --reached-only` near `lsc test`'s
   8 GiB limit; a tool that compares a build's bytes with a record made
   by an older lsc (one rebuild, then they match again).
4. What to do. `lsc build --all-functions` lowers every function, for
   one build, and reports what it reported before.
   `LSC_BUILD_REACHED=off`, the default's kill switch, gives back the
   build of before where it is set: every `lsc build` and prod `lsc run`
   lowers every function, and an explicit `--reached-only` takes the
   `auto` check and the services cut again. It leaves `lsc test` and `lsc
   run --dev` cut, as before (`LSC_REACHED_ONLY=off` turns those off too). A test whose own `lsc build --reached-only` child now runs out
   of memory sets `LSC_REACHED_CHECK=auto LSC_REACHED_SERVICES=on` for
   that child, which gives it the earlier form back.

## Behaviour change

A native `lsc build` and a prod `lsc run` lower only the functions the
program reaches (next release), after the full check, which still
reports every type error and warning. An error only lowering finds, and
the frame-size and parameter-count warnings, no longer report in a
function nothing reaches. `lsc build --all-functions`, or
`LSC_BUILD_REACHED=off`, lowers every function and reports them as
before. An explicit `--reached-only` means the same build as a plain
one: the full check and every service kept.

Not loud: ☑️ the change makes builds pass that failed, and drops only code nothing
can call, so there is no failing build for a compile error to stand in;
a root the walk misses fails the build loudly, naming `--all-functions`
and the kill switches.

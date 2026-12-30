---
kind: behaviour
fix: none
pr: 16130
---

# `lsc test` and `lsc run --dev` lower only the functions a build reaches

1. What changed. `lsc test` and `lsc run --dev` pass `--reached-only` to their
   build child. That build binds, lowers
   and encodes only the functions it reaches from `main`
   (compiler/lsc/reach.lsc). A test that imports a module of 200k lines
   now lowers the few functions it calls. A plain `lsc build` now cuts
   too, with the full check (docs/upgrading/next/a-plain-lsc-build-lowers-only-what-it-reaches.md),
   and `lsc build --all-functions` lowers every function. Since
   its first stage it also checks only the library bodies
   it reaches: docs/upgrading/next/lsc-test-and-lsc-run-check-only-the-library-bodies-they-reach.md.
2. What they see. The same output, from a smaller and faster build. On
   a 48-core build host, a 16-line test of the CI tool built at 2.96 GiB and 67 s,
   about 1.6 GiB of it in lower for the CI tool's core library, which it imports and
   barely calls. One thing is not the same: an error that only lowering
   finds, such as an lsc2 "has no X yet" gap, an unpassed capability or
   a `--no-traps` refusal, is reported only in a function the build
   reaches. A test or a run that failed only because of such an error in
   code it never reaches now builds and runs.
3. Who it hits. A test or `lsc run --dev` script whose build failed today only
   on a lowering error in an imported module's unreached code. Such a gap
   still fails `lsc build --all-functions` of any program that imports the module,
   and CI's gap shards build every tool program whole.
4. What to do. Nothing. `LSC_REACHED_ONLY=off` makes `lsc test` and
   `lsc run --dev` lower every function again, for one run. A prod `lsc run`
   builds as `lsc build` does.

## Behaviour change

`lsc test` and `lsc run --dev` no longer report a lowering error (an lsc2 gap, an
unpassed capability, a `--no-traps` refusal) in a function their build
never reaches (next release). Before, they lowered every function and
reported it. `LSC_REACHED_ONLY=off` restores that for a run, and a plain
`lsc build` still reports it.

Not loud: ☑️ the change makes builds pass that failed, so there is no
failing build for a compile error to stand in; the full check stays in
`lsc build`, and the cut has a kill switch.

---
kind: behaviour
fix: none
pr: 8850
---

# lsc/wasm compiles each function at its first call

From the faster start of a real program on the VM.

1. What changed, for an embedder of `lsc/wasm` (lib/wasm,
   [docs/wasm-vm.md](../../wasm-vm.md)):
   1. `instantiate` no longer compiles a module's functions. Each one
      compiles when a call first reaches it, inside `invoke`, `resume`
      or `answer`, and that work costs no fuel (fuel counts the
      instructions run, as when `instantiate` compiled every function).
      A call can compile previously uncompiled functions in any
      instance it reaches, so one call's pause can include compiling
      the code of every module it reaches; fuel slices don't bound it.
      Bound the total reachable uncompiled code to bound that work;
      calling each export once warms only the paths those calls
      execute.
   2. Building the flat list of local types for a function with at most
      256 locals now counts as validation work (one per local), so a
      module close to the validator's work limit that validated before
      can now be refused with "the module is too large to validate".
   3. A store keeps each instance's decoded function bodies (not its
      data segments or custom sections) for the functions not compiled
      yet, so a store whose functions have all run holds both the decoded
      and the compiled code of its functions.
2. Who it hits. Embedders that time `invoke`, `resume` or `answer`, or
   that load modules near the validation work limit. lsc/wasm landed on
   Nov 13.

## Behaviour change

lsc/wasm (next release): functions compile at their first call,
inside `invoke`, `resume` or `answer`, for no fuel, instead of at
`instantiate`; building a small function's flat local-type list counts
as validation work, so a module near that limit can now be refused.

Not loud: ☑️ each is a run-time result of a library call whose type is
unchanged, so no compile error can see it. Repository consumers are
lib/wasm's tests and harnesses, including tests/golden_wasm.rs through
lib/wasm/harness/run (as for docs/upgrading/next/lsc-wasm-fuel-charged-per-straight-line-run.md).

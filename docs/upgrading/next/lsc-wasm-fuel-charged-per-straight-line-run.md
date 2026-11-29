---
kind: behaviour
fix: none
pr: 8322
---

# lsc/wasm charges fuel per straight-line run

From the interpreter's register-form rewrite.

1. What changed, for an embedder of `lsc/wasm` (lib/wasm,
   [docs/wasm-vm.md](../../wasm-vm.md)):
   1. Fuel is now charged per straight-line run, so suspension points
      change, a call can return or trap with fuel debt, and a run's
      unexecuted suffix remains charged if execution traps or is
      cancelled.
   2. For example, a function returning `i32.const 7` takes two
      instructions. With one fuel, `invoke` used to stop as `OutOfFuel`;
      now it returns `[7]` with `fuel_debt` 1.
   3. A bulk operation that overspends the call's fuel ends the call; a
      zero balance can finish the already-paid remainder of its run, as
      can a `resume` or `answer` that continues a run a host call
      stopped. A call starting with zero fuel after debt may continue
      instructions in an already charged run, but cannot overspend a new
      run or bulk-operation charge. Nested-frame setup and branch/return
      value moves remain charged without deferral and may create debt.
      The first-operation overspend exception requires positive fuel
      after debt; a run permits no intervening charge, and a bulk
      operation permits at most one unit spent.
   4. An embedder that charges a total across calls charges each one
      `given - fuel_left` plus what `Store.fuel_debt` grew by, as
      lib/wasm/harness/run's `--fuel` does.
2. Who it hits. This affects embedders that observe fuel use,
   suspension or debt, including traps and cancellation with large
   budgets. lsc/wasm landed on Nov 13.

## Behaviour change

lsc/wasm (next release): fuel is now charged per straight-line
run, so suspension points change, a call can return or trap with fuel
debt, and a run's unexecuted suffix remains charged if execution traps
or is cancelled.

Not loud: ☑️ each is a run-time result of a library call whose type is
unchanged, so no compile error can see it. Repository consumers are
lib/wasm’s tests and harnesses, including tests/golden_wasm.rs through
lib/wasm/harness/run (its reviews, Nov 15 and 16).

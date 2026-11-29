---
kind: behaviour
fix: none
pr: 8052
---

# lsc/wasm holds the validator, the first call and host answers to tighter rules

The follow-ups of the review of the lsc/wasm
library.

1. What changed, for an embedder of `lsc/wasm` (lib/wasm,
   [docs/wasm-vm.md](../../wasm-vm.md)):
   1. `validate` refuses a function whose operand stack would pass
      4,000,000 types, "the module is too large to validate", checked
      before each push, so a block's or call's whole result list is
      refused before it goes on.
   2. `invoke` charges the whole first frame (its args, locals and
      operand room), one fuel per 16 slots, where it charged only the
      locals, so a call with small fuel can stop as `OutOfFuel` before
      its first instruction; and each call inside it charges its
      callee's operand room with its locals. A callee with 400 operand
      slots and no locals adds 25 setup fuel per call; the call
      instruction itself still costs one fuel.
   3. `answerTrap` refuses, with "no host call to answer", when no host
      call waits, and leaves the store as it is; it used to end any call
      in flight. `cancel` also frees the stack and keeps `fuel_debt`.
   4. `parseScript` refuses an indexed `(ref.func N)` result ("indexed
      ref.func results are not supported"); it read it as any funcref.
2. Who it hits. Only programs that embed lsc/wasm, which landed on Nov 13.
   Repository consumers are lib/wasm's tests and harnesses,
   including tests/golden_wasm.rs through lib/wasm/harness/run; the new
   charges count against that runner's fuel budgets.

## Behaviour change

lsc/wasm (next release): `validate` refuses an operand stack past
4,000,000 types; `invoke` charges the first frame's whole size in fuel,
so a call with little fuel can stop before its first instruction; a call
inside charges its callee's operand room too;
`answerTrap` refuses when no host call waits, instead of ending the call
in flight; `cancel` frees the stack; `parseScript` refuses an indexed
`(ref.func N)` result.

Not loud: ☑️ each is a run-time result of a library call whose type is
unchanged, so no compile error can see it (from review, Nov 14).
lsc/wasm landed on Nov 13. Repository consumers are lib/wasm's tests and
harnesses, including tests/golden_wasm.rs through lib/wasm/harness/run;
the new charges count against that runner's fuel budgets.

---
kind: break
fix: none
pr: 40096
---

# Whole-program checks no longer retry with inference disabled

The checker reports a whole-program failure from its ordinary check,
without checking the entire program again with expected-type inference
disabled. Expected-type inference in the ordinary check and the independent
inference-disabled receiver and tuple probes remain unchanged.

This can reject a program if its first whole-program check fails but the
old inference-disabled retry succeeded. No naturally successful example
has been established; this is a potential acceptance change, not a claim
that such a program cannot exist. An affected program now gets the first
whole-program diagnostic. Address that diagnostic. If an input needs a
wider type, bind it at the intended type first (for example,
`message: Msg = Send(n: 0)`, then pass `message`), or use a helper with a
concrete parameter type, as appropriate to the reported error. Ordinary
generic function calls do not take explicit type arguments. There is no
automatic migration: the repair depends on the diagnostic and the
program's intent.

The regression `a_whole_program_error_keeps_expected_type_inference` in
tests/compiler_lsc_check_cache.rs pins first-error selection and successful
expected-type inference after repair, with and without imports. It does
not demonstrate a previously successful retry becoming a rejection.

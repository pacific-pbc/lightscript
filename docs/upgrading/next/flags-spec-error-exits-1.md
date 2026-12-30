---
kind: behaviour
fix: none
pr: 41503
---

# lsc/flags exits 1, not 2, on a mistake in the program's own declarations

1. What changed. `flags.read`, `flags.refusal` and `--json`'s problem
   give `Exit.code == 1` for a `FlagError` of kind `"spec"`, a mistake in
   the program's own flag declarations (an empty name, a `--json` that
   `.jsonOutput()` can't take, `.passthroughRest()` with no `restArgs`,
   and the rest `parse` checks), where they gave 2. A refusal of the
   user's command line (every other kind, `Parsed.refuse` and
   `Parsed.missingCommand`) still exits 2. The text on standard error, and
   the `--json` problem on standard output, are unchanged.
2. What they see. A program whose declarations are wrong now exits 1, as
   an internal error, as docs/l8-flags.md already said to report one,
   instead of 2, which read as a usage mistake by whoever ran it.
3. Who it hits. A script or test that runs a program with broken flag
   declarations and checks for status 2. A program that is right never
   gives kind `"spec"`.
4. What to do. Expect 1 for a spec error; fix the declarations the
   message names.

## Behaviour change

`flags.read`, `flags.refusal` and the `--json` problem exit 1 for a
`FlagError` of kind `"spec"` where they exited 2; every user refusal
still exits 2.

Not loud: ☑️ no program whose flag declarations are correct sees the
change, since only the program's own declaration mistakes give kind
`"spec"`, and the message on standard error is unchanged
(lib/flags/tests/main.lsc holds the new codes).

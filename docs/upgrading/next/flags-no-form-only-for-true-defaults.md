---
kind: behaviour
fix: none
pr: 21420
---

# lsc/flags refuses `--no-<name>` for a bool that defaults to false, unless it declares `.negatable(true)`

1. What changed. `--no-<name>` used to give false for every `boolFlag`.
   It now does so only for a bool that defaults to true, or one that
   declares `.negatable(true)`. For a bool that defaults to false it is
   refused as an unknown flag: `` `--no-verbose` is not a flag:
   `--verbose` has no `--no-` form: give it or leave it out ``. Leaving
   the flag out already says no; a `--no-<name>` read as no runs the
   default, which for a flag that chooses what a program does is the
   very action the word looked meant to stop (a CLI's `send --no-retry`
   sent; a fleet tool's `--no-status` ran an update). The new
   `flags.modeFlag(name, help)` declares such a flag outright: no `--no-`
   form, and at most one mode per command (kind `"conflict"`).
2. What they see. A command line that passes `--no-<name>` for a bool
   that defaults to false exits 2 with that message, where it ran as if
   the flag were left out. Help shows `--[no-]name` only for a bool that
   takes it.
3. Who it hits. A script, unit or test that passes such a word. A search
   of this repo found one, tools/credit-watch/test_cli.lsc's
   `--no-dry-run`, which now leaves the flag out; and two downstream
   projects' mains, whose lsc pins predate this, were searched too
   (the change's description lists what was found). A tool that wants
   `--no-<name>` for a false default declares `.negatable(true)`.
4. What to do. Drop the word (it equals leaving the flag out), or
   declare `.negatable(true)` on the flag.

## Behaviour change

`lsc/flags` refuses `--no-<name>` for a `boolFlag` that defaults to false,
as an unknown flag; declare `.negatable(true)` to take it, or leave the
flag out, which means the same.

Not loud: the word is in a program's arguments, which no compiler sees;
the refusal names the flag and says what to write. ☑️ the standard-library lead's
call (Nov 24): a surprising `--no-x` should be a loud refusal, not a
silent default run.

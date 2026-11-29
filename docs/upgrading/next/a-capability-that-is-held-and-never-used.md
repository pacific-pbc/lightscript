---
kind: behaviour
fix: lsc fix
pr: 740
---

# A capability that is held and never used is a warning; `lsc fix` removes it

From the await review of Sep 27.

1. What changed. `lsc check` warns of a capability that a function lists
   and never uses, and of one that a call's list passes and the callee
   does not need. `main` is included. Only the root package's functions
   are checked, and not methods, whose list is part of their type for
   `fits`, or `@op` functions, whose list sets the effects the catalog
   publishes. A function uses a capability when an operation in it needs
   it, or when it calls a function that holds it. `print` uses `log`,
   since `lsc fix --prod` makes it `log.out`. `signals` in `main` is
   used by being held: it installs the signal handlers at start.
   docs/m5-capabilities.md, "Unused capabilities", has the rules. lsc2
   gives the same warnings.
2. What they see. A warning on standard error from `lsc check`, `run`,
   `build` and `test`. The exit code does not change:

   ```
   tool/runs.lsc:62:1: warning: `drain` holds `task` and never uses it: write `fn drain[clock](...)`
     help: `lsc fix` removes it
   tests/programs/unused-capabilities.lsc:18:18: warning: `show` does not need `clock`: remove it from the call's capability list
     help: `lsc fix` removes it
   ```

   A test that compares the standard error of `lsc run` sees the new
   lines.
3. Who it hits. In this repo on Nov 5, before any cleanup, 107
   functions in 80 files, and no call's list: 35 in 26 test programs of
   `tests/programs`, 32 in other test fixtures, and 40 in 28 files of
   `tools` and `bench`. 75 hold `task` and start no task. The rest:
   `clock` 8, `fs` 7, `env` 6, `net` 5, `log` 4, and 4 others. lsc2's
   own source has one more, in `compiler/lsc2/run.lsc`. The consumers
   were not scanned. A warning stops no build.
4. What to do. Run `lsc fix` on the program. It removes each unused
   capability, then each that only passed one on, and a list left empty.
   Where a removal leaves a wait on a call that no longer does I/O, the
   wait goes too: `x <= f()` becomes `x = f()`. In a package, it also
   takes a capability out of package.lsc once no function holds it. It
   keeps a capability that the package grants to a dependency. Here,
   `lsc fix` cleaned `tools` and `bench`: 97 functions in 29 files,
   counting those that only passed one on. The test programs and
   fixtures keep theirs, except where a test needs a program with no
   warning (`tests/bounded_waits`, `golden_node`, `fmt`, `m21_builtins`
   and `m21_fix_builtins`). A task asked to stop stops at its next
   wait, so one fewer wait can let it run further, as
   "Behaviour change" below says.

## Behaviour change

A task asked to stop can run a little further once `lsc fix` has
taken an unused capability out (next release; point 4 above). Where
that leaves a wait on a call that does no I/O, the wait goes, as
`await note(x)` becoming `note(x)`, and a task asked to stop stops
at its next wait. Only a program whose output depends on when a
cancelled task stops can tell. Where one does, keep a real wait,
such as a channel receive, at the point it must stop. Likewise, once
`lsc fix` takes an unused `args` or `env` out of `main`, the program
no longer copies the arguments and environment at start: `mem.taken()`
reads lower, and a program that stopped at start for want of memory
under `--memory` runs.

Not loud: ☑️ the program changes only when someone runs `lsc fix`,
which lists each edit in .lightscript/fix.log, and what changes is when
a cancelled task stops and how much memory start takes, which no
compile error can reach: the program `lsc fix` writes is valid code
that does the same work (design point 9, Nov 5).

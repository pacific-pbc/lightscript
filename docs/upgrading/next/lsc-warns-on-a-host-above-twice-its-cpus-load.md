---
kind: behaviour
fix: none
pr: 9068
---

# `lsc build`, `check` and `test` warn on a host above twice its CPUs' load

1. What changed. When one of these commands starts on a Linux host whose
   1-minute load is above twice its online CPUs (else the CPUs lsc may
   use, `env.cpuCount()`), and a nonempty PATH entry holds a file or link
   named `pick-host`, lsc prints one line on standard error, `warning:
   this host is at <load> on <n> online CPUs; run `lsc <command> <paths>`
   on a PR-isolated build host instead, started from a trusted checkout
   of main, never from the candidate checkout` (compiler/lsc2/load_warning.lsc;
   docs/reference.md, "Commands", item 18).
2. What they see. That line, on standard error only, and nothing is
   refused. When writing the warning succeeds, standard output, the
   remaining standard error and the exit status are unchanged.
3. What to do. Nothing; or run the work on a build host as the line
   says, from a trusted checkout of main, never the candidate's own. A
   script that compares lsc's standard error, or runs lsc with standard
   error on a pipe it may close, can set `LSC_LOAD_WARNING=off`. Runs
   under the host picker and CI, and the repo's cargo and Bazel tests,
   are already quiet.

## Behaviour change

`lsc build`, `lsc check` and `lsc test` print one more line on standard
error on a Linux host above twice its online CPUs' load, where
`pick-host` is on PATH (next release). When writing the warning
succeeds, standard output, the remaining standard error and the exit
status are unchanged. A failed warning write follows the normal stdio
rules (runtime/stdio-status.lsc) and can turn success into exit 141 for a
broken pipe or 1 for another write failure, as any line lsc writes to
standard error would. `LSC_LOAD_WARNING=off` turns it off.

Not loud: ☑️ the host's load is known only when the command runs, so no
compile error can see it, and the line is a warning that refuses nothing,
as asked for (Nov 15 2026: "print one warning line (never a refusal)").

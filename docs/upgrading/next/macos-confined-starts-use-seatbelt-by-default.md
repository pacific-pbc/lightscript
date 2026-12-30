---
kind: behaviour
fix: none
pr: 27986
---

# On macOS, a confined start now runs under a Seatbelt profile by default

Rollout step 2 of macOS confinement on Seatbelt: switch row
`lightscript/os-sandbox-macos` is on.

1. What changed. On macOS, `proc.start(..., confine: grants)` and `lsc
   run --os-sandbox` now start the program through `/usr/bin/sandbox-exec`
   with a deny-by-default profile built from its grants, and a report
   stage confirms the profile applied. Before, a confined start on macOS
   was refused, or, with `best_effort`, ran unconfined with a warning.
2. Who sees it. A `best_effort` caller on macOS: its starts are now
   confined rather than unconfined, so a program that reads, writes,
   connects or starts something its grants don't allow now gets a
   permission error where it didn't. A strict caller (no `best_effort`)
   that was refused now starts, confined.
3. Where it still can't apply. Inside another sandbox (every run of our
   Mac CI, an App Store app), or where `sandbox-exec` is missing, a
   confined start is refused naming the cause, or with `best_effort`
   runs unconfined, as before; `proc.sandboxWarnings` says so.
4. What to do. Grant the program what it needs (`proc.grantsOf`,
   `--grant`), or run without `--os-sandbox` / `confine:` to rely on
   the language's checks alone. (Switch row `lightscript/os-sandbox-macos`
   and its `LSC_CONFINE_MACOS=refuse` kill switch were retired on Dec 10,
   2026.)

## Behaviour change

On macOS, `proc.start(..., confine: grants)` and `lsc run --os-sandbox`
start the program under a Seatbelt profile built from its grants
(unconditionally on macOS; switch row `lightscript/os-sandbox-macos`
retired Dec 10, 2026). A `best_effort`
start that ran unconfined is now confined, so its program gets a
`PermissionError` for what its grants don't allow; a strict start that
was refused now starts, confined. Inside another sandbox, or with
`sandbox-exec` missing, a confined start is refused or runs unconfined
under `best_effort`, as before.

Not loud: ☑️ what a program and the programs it starts touch outside
their grants is known only at run time, which no compile error can see;
each refused access is an `IoError` the program reports, as on Linux
(Rollout step 2, Nov 26 2026).

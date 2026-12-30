---
kind: behaviour
fix: none
pr: 21461
---

# A failed `lsc build`, `check`, `run` or `test` runs `lsc fix` on its errors and builds again, outside CI

1. What changed. Where a build fails and the line above its errors says
   `lsc fix` repairs some of them ("`lsc fix main.lsc` repairs this
   error"), `lsc build`, `lsc check`, `lsc run` and `lsc test` now run
   `lsc fix --errors-only` on the same sources, list each edit as `lsc
   fix` does (and log it whole to `.lightscript/fix.log`, no line cut
   short), and build again. The
   command exits as that second build does; `lsc run` and `lsc test` then
   run the program or its tests as usual, with their own exit status. A
   build that passes never runs it.
   `lsc test` never runs it, and
   a build or check that passed only after it edited the source exits 3
   (docs/upgrading/next/a-build-that-passed-only-after-its-fix-exits-3.md).
   1. `--errors-only` makes only the edits an error of the build asks
      for. It leaves a snake_case function's name and a capability held
      and never used, which only warnings name, and an old `Map([...])`
      literal, which is valid code. Like `lsc fix`, it never writes a
      file of a package, a `--dep` or the stdlib.
   2. The first time it fixes in a checkout it says so once, with how
      to turn it off, and marks `.lightscript/fix-note`. Two commands
      fixing at once in one checkout take turns (`.lightscript/fix.lock`).
   3. Inside CI it writes nothing, and the build fails as before, naming
      `lsc fix`: where `CI` is set to anything but `false` or empty
      (`CI=0` counts as CI), or `JENKINS_URL`, `TF_BUILD` or
      `TEAMCITY_VERSION` is set, or on our own runners (`USER` `pr-run` or
      `pr-gate`, `MAC_CI_SANDBOX` or `PICK_HOST` set).
2. What they see. A `lsc build` of a program with one reassigned plain
   binding used to fail with "`lsc fix main.lsc` repairs this error".
   Now it prints that error, then a line that says it runs `lsc fix
   --errors-only main.lsc` and builds again, then each edit, as
   ``main.lsc:3: `x = 2` -> `now x = 2` ``, then the second build's
   result; the source holds the fix.
3. Who it hits.
   1. A person or a script that reads a failed build's source as it was:
      the file may now hold `lsc fix`'s edits. Each is listed on the
      command's standard error.
   2. A CI that sets none of the variables above: it would go green on
      source it repaired, and leave a dirty checkout. Set `LSC_FIX=off`
      in its environment.
   3. An agent whose loop sets `CI`, or that runs in a hosted CI runner,
      gets only the line naming `lsc fix`, as before: set `LSC_FIX=on`
      to have the build fix and build again there too.
4. What to do. `--no-fix` (among a command's own flags; before `lsc
   run`'s source) or `LSC_FIX=off` turns it off; `--no-fix` wins over
   `LSC_FIX=on`. `LSC_FIX` takes `on` or `off`, and any other value is
   an error.

## Behaviour change

A failed `lsc build`, `lsc check`, `lsc run` or `lsc test` whose errors
`lsc fix` repairs runs `lsc fix --errors-only` on its sources outside
CI, lists each edit, and builds again, exiting as that build does; it
failed with the errors before. `--no-fix` or `LSC_FIX=off` turns it off,
and `LSC_FIX=on` turns it on inside CI.

Not loud: ☑️ the source that changes is one that did not build, and
every edit is one its own error asked for and is listed on the command's
output; no program that built before changes, so there is no compiling
code for an error to point at (the language team's call;
tests/fix_on_build.rs holds the new behaviour).

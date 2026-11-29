---
kind: behaviour
fix: none
pr: 24939
---

# `LSC_REACHED_ONLY=off` now wins over `--reached-only`: such a build lowers every function

From a review follow-up of the `--reached-only` change.

1. What changed. `lsc build --reached-only` with `LSC_REACHED_ONLY=off`
   in the environment builds every function, as the switch says, in
   `lsc build` and in lsc2's own entry point. Before this change the flag won
   and only the functions reached from `main` were lowered.
2. What they see. A build given `--reached-only` with
   `LSC_REACHED_ONLY=off` in its environment now lowers functions nothing
   calls. If one of them uses a construct the
   back end does not lower yet, the build fails with that gap where it used
   to pass. It also takes a whole build's time and memory. Since a follow-up change,
   the in-test `lsc build --reached-only` builds under tools/ inherit the
   variable, so `LSC_REACHED_ONLY=off lsc test` builds those programs whole
   too. A whole build of the learnings CLI peaked 7.16 GB against `lsc
   test`'s 8 GiB data limit (a test of the agent tools,
   `buildLearnings`).
3. Who it hits. A build given `--reached-only` while
   `LSC_REACHED_ONLY=off` is in its environment, itself or through a test
   that passes the variable on, such as some of the agent tools' tests
   or a CI config-edit test's `checkConfigChecks`. `lsc
   test` and `lsc run --dev` pass the flag only when the switch is not
   `off`, so their own builds are unchanged. CI's `lsc test lib` and
   `lsc test affected` steps set `LSC_REACHED_ONLY=off` by default
   (CI's job code and its config fields), but they run only lib/ and runtime/tests, where no
   test passes `--reached-only` today, so nothing changes there yet.
4. What to do. Unset `LSC_REACHED_ONLY` to keep the reached-only build,
   or fix or remove the unreached function the gap names.

## Behaviour change

With `LSC_REACHED_ONLY=off`, `lsc build --reached-only` builds every
function, not only those reached from `main`, and so does each
in-test `--reached-only` build that inherits the variable. An
unreached function with a lowering gap fails the build, and the build takes
a whole build's time and memory.

Not loud: ☑️ it shows only where `LSC_REACHED_ONLY=off` is in a build's environment, which no compile error of the program can see.

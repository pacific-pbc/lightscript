---
kind: behaviour
fix: none
pr: 23543
---

# `lsc fmt` keeps a type-argument list whole and breaks what follows it

1. What changed. When a line with a type-argument list (`<...>`) is too
   long, `lsc fmt` now breaks the brackets after it, such as a binding's
   initializer or a call's arguments, before it breaks the type
   arguments:

   ```lsc
   mut docs: List<int> = [
     opener(start)
     opener(first_value)
   ]
   ```

   Before, it wrote `mut docs: List<` / `int,` / `> = [...]`. A
   type-argument list that can't fit on any line still breaks.
2. What they see. `lsc fmt --check` flags files it passed before: each
   type-argument list the old release broke across lines. In this repo,
   519 files changed (the reformat commit).
3. Who it hits. Any repo whose `lsc fmt --check` runs in CI, at its first
   pin bump to a release built from this change.
4. What to do. Reformat in a commit of its own, with the new release:
   `lsc fmt --write <files>`, the files `lsc fmt --check` names.
   1. A release from before the fix (lsc-6676a4e7 is one)
      refuses some of these files with "formatting changed the syntax
      tree, which is a bug in `lsc fmt`": a file where joining the list
      moves a closure with a tuple parameter, `((a, b)) => ...`, or a
      `for` with a tuple part, `for i, (k, v) in xs:`, onto another line
      (a shared bazel/ci.lsc, used by three downstream projects). Nothing is written; the file is unchanged.
   2. For such a file, drop the annotation where the value's type is
      clear without it: `lsc fmt --check` passes that on the older release
      and the newer one, so it can land before the pin moves. Otherwise
      join each list `lsc fmt --check` names by hand, so `mut out: List<` /
      `str,` / `> = [` becomes `mut out: List<str> = [`, in the commit that
      moves the pin, since the older release's `--check` breaks such a list
      again. A release holding the fix writes these files itself.

## Behaviour change

`lsc fmt` keeps a type-argument list on its line and breaks the brackets
after it, so `lsc fmt --check` flags type-argument lists the older release
broke across lines (next release).

Not loud: ☑️ a layout change compiles the same program, so no compile
error can see it; `lsc fmt --check` names each file.

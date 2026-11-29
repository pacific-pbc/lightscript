---
kind: behaviour
fix: none
pr: 3503
---

# A confined program's `fs.write` leaves out lsc's own folder

From the sandbox's security follow-up (the lsc2 OS-sandbox port design, "As built:
step 3", ☑️).

1. What changed. Under `lsc run --unstable-os-sandbox` and
   `proc.start(..., confine: grants)`, the OS rules for `fs.write` no
   longer cover lsc's own folder, `${XDG_CACHE_HOME:-$HOME/.cache}/lsc`,
   under either compiler. So a confined program can't rewrite a program
   that `lsc run` keeps, or a build's grants file, to reach a later run
   with more than its grants, unless that file is its own stdin, stdout
   or stderr. Before such a start, each file in lsc's
   folder that has a second name, a hard link elsewhere, is removed, so
   the program can't write it through that name either. `lsc run` also
   leaves out the folder that holds the lsc binary (the new `proc.Grants`
   field `keep_out_starter`, which `proc.grantsOf` sets to `false`). A
   build that `lsc run` doesn't keep, with `LSC_RUN_CACHE=off`, is now
   made in `lsc/tmp/` rather than in `$TMPDIR`.
2. What they see. Landlock only allows, so to leave a folder out the
   rules allow writes beside every folder on the way to it, but not in
   those folders themselves. A confined program granted `fs.write` can
   no longer make, remove or rename an entry directly in a folder on the
   way to lsc's folder, such as `$HOME` or `~/.cache`, or, under `lsc
   run`, in a folder on the way to the lsc binary's folder, such as
   `~/.local`. A write that used to work there now fails with a
   `PermissionError`. Writing an existing file there, and anything
   beneath the folders' other entries, works as before. lsc keeps a
   cache only under an absolute `HOME` or `XDG_CACHE_HOME`: a relative
   `HOME` now means no cache. `lsc run --unstable-os-sandbox` never
   builds in `$TMPDIR`: where lsc's folder cannot be used, or there is
   no cache home, it is an error and nothing runs.
3. What to do. Write the program's output in a folder of its own, such
   as the project folder or a folder under `$HOME`, not directly in
   `$HOME` or `~/.cache`. Don't keep a hard link to a file in lsc's
   folder: the next confined start removes lsc's name for it, and your
   link keeps a file of its own.

## Behaviour change

A confined program's `fs.write` (`lsc run --unstable-os-sandbox`,
`proc.start(..., confine:)`) leaves out lsc's own folder,
`${XDG_CACHE_HOME:-$HOME/.cache}/lsc`, and, under `lsc run`, the lsc
binary's folder. It can no longer make, remove or rename an entry
directly in a folder on the way to those, such as `$HOME` or
`~/.cache`. A file in lsc's folder with a second name is removed
before the start. It writes everywhere else as before (next release).

Not loud: ☑️ which paths the OS lets a confined program write is
decided by the kernel when the program runs, which no compile error can
reach. The change closes a way out of the sandbox, a kept program
rewritten for a later run (the lsc2 OS-sandbox port design,
"As built: step 3", item 8).

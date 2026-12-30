---
kind: behaviour
fix: none
pr: 25744
---

# A confined `lsc run` that can't write the account's lsc folder builds in `/var/tmp/lsc-<uid>`, which every confined start makes and leaves out

From a read-only home in a downstream project's CI and a review of this
change.

1. What changed. Since the confined build moved to the account's cache, `lsc run --os-sandbox` builds in the
   account's own `<home>/.cache/lsc/tmp/`; where that can't be used, as
   on a read-only home, the run refused. Now it builds in a fresh folder,
   mode 0700, in `/var/tmp/lsc-<uid>`, for the process's real uid, runs
   the program from it and removes it, keeping nothing
   (compiler/lsc/run.lsc, `buildScratchDir` and `confinedScratchIn`).
   The folder's place is fixed, never from `TMPDIR` or another variable,
   and lsc makes it, mode 0700, where it is missing, and checks at each
   use, without following a link at its name, that it is a folder this
   uid owns with mode 0700 exactly; else it refuses, naming the folder
   (and, for another account's, its owner's uid), and builds nowhere else
   (but where it is missing and can't be made, a fresh private folder in
   `TMPDIR`). Every confined start with `fs.write` now makes
   `/var/tmp/lsc-<uid>` first where it is missing, mode 0700, and leaves
   it out of the child's writes where it is this uid's
   (runtime/sandbox.lsc, `confinedScratchReady`), so a confined program
   started by this lsc or a later one can't make it first, nor rewrite
   the program or its grants built there before they start; one started
   by an earlier lsc's runtime can (an accepted risk, a design
   decision), until no confined program started by an lsc runtime from before
   this change runs under the account, or until the build hands the program to
   the run by descriptor (a planned change), whichever comes first. It is in /var/tmp, not /tmp, because the
   folders on the way to a folder left out take no new entries from a
   confined program, and /var/tmp is almost never written directly,
   where /tmp is.
2. What they see. A confined run on a read-only home says "building
   without the cache" and runs, where it refused. Each confined start
   with `fs.write` makes `/var/tmp/lsc-<uid>` where it can. A confined
   program granted `fs.write` can't write in it, and can't make, remove
   or rename an entry directly in /var/tmp; it still writes /var/tmp's
   existing files and beneath its other folders, and /tmp as before.
   Where `/var/tmp/lsc-<uid>` is a link, another account's, or of another
   mode, the start goes on without it, and a confined run that would
   build there refuses, saying why.
3. Who it hits. Confined programs that make files or folders directly
   in /var/tmp; hosts where another account made `/var/tmp/lsc-<uid>`
   for this uid first, whose confined runs on an unwritable account
   cache refuse.
4. What to do. A confined program that needs a lasting temporary folder
   makes it beneath one of its own, not directly in /var/tmp. Where the
   run refuses `/var/tmp/lsc-<uid>`, remove it (its owner or an
   administrator, for another account's), or give the account a
   writable lsc folder.

## Behaviour change

A confined `lsc run --os-sandbox` that can't use the account's own lsc
folder builds once, keeping nothing, in a fresh folder in the fixed
`/var/tmp/lsc-<uid>` (made 0700, checked to be this uid's, mode 0700 and
no link at each use), not in `TMPDIR` (but where `/var/tmp/lsc-<uid>`
can't be made at all: docs/upgrading/next/a-run-cache-that-takes-no-new-folder-builds-once-unkept.md), and refuses, naming the folder
and its owner, where another account holds it (next release).
Every confined start with `fs.write` makes `/var/tmp/lsc-<uid>` where it
is missing and leaves it out of the child's writes where it is this
uid's, so a confined program can't write it, nor make, remove or rename
an entry directly in /var/tmp.

Not loud: ☑️ whether a confined program makes entries directly in
/var/tmp, and who owns `/var/tmp/lsc-<uid>`, are facts of the host and
the program's paths at run time, which no compile error can see; a
refused `/var/tmp/lsc-<uid>` is loud at run time, naming the folder, its
owner and what to do (the maintainers' call, Nov 25 2026).

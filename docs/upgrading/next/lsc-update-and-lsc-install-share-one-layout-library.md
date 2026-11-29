---
kind: behaviour
fix: none
pr: 8724
---

# `lsc update`, `lsc pin upgrade` and lsc-install share one layout library: staging cleanup, `bin/lsc` links, diagnostics and scratch names change

From S1b of the install design, part 2: this change moves `lsc update` and `lsc pin
upgrade` onto install helpers shared with lsc-install. `lsc migrate` uses
the shared line and path helpers; it does not manage the install root.
Where their copies differed, one side's behaviour changes.

1. What changed.
   1. Staging cleanup (compiler/lscinstall/layout.lsc, `cleanStaging`):
      an entry in `<root>/staging/` whose name is not UTF-8 is passed over
      and left there, and the command goes on. Before, `lsc update` read
      it as U+FFFD text, failed to remove that path and failed; lsc-install
      failed to list the folder. An update that used to fail on such a
      leftover now succeeds.
   2. Installer link acceptance (`entryPoint`): lsc-install takes an
      existing `bin/lsc` link that names `../current/lsc` another way,
      such as `../current//lsc` or `../current/./lsc` (`samePath`), as
      `lsc update` did. Before, lsc-install refused any text but
      `../current/lsc`.
   3. Line reading (compiler/lscinstall/util.lsc, `lines`): a last line
      with no `\n` keeps a `\r` at its end, since only `\r\n` ends a line,
      as `lsc update` always read its hash list, key files and pins.
      lsc-install used to drop that `\r`.
   4. Diagnostics. The lock's refusal is `another lsc update or
      lsc-install is running: it holds <root>/lock` for both (it was
      `another lsc update is running` from `lsc update`). A failed smoke
      test says `exit status N`, not `exit status: N`. Where the library
      now does the I/O, the cause is the runtime's message, not the Rust
      lsc's OS text. The umask error keeps its structure (`lsc update
      cannot tell the umask: ...`). A refused `current`, `previous` or
      `bin/lsc` link names its target with each control character shown
      as `?`, where `lsc update` printed it as it is.
   5. Scratch folders: the three the library makes inside its own calls
      are `lsc-umask-`, `lsc-version-` and `lsc-smoke-` followed by a
      random suffix, 0700, under TMPDIR, for both callers. They were
      `lsc-update-umask-`, `lsc-update-version-` and `lsc-update-smoke-`
      under `lsc update`, and `lsc-install-<label>-` under lsc-install.
2. What they see. An install root with a non-UTF-8 leftover in
   `staging/` updates instead of failing, and the leftover stays. A
   lsc-install run over a `bin/lsc -> ../current//lsc` link succeeds. A
   second updater's error, a smoke-test failure, a refused link and an
   I/O failure read as above.
3. Who it hits. A script that matched `another lsc update is running`,
   `exit status: ` or the old OS texts in lsc update's standard error; a
   tool that looked for `lsc-update-*` or `lsc-install-*` folders in
   TMPDIR while an update ran. A search of this repo finds none outside
   the tests this change updates.
4. What to do. Match `another lsc update or lsc-install is running` and
   `exit status N`. Don't depend on scratch folder names: each lives for
   one call and is removed after it.

## Behaviour change

`lsc update` and `lsc pin upgrade` pass over a non-UTF-8 name in
`staging/` instead of failing on it; lsc-install takes a `bin/lsc` link
that names `../current/lsc` another way and keeps a `\r` on a last line
with no `\n`. Both report `another lsc update or lsc-install is running`,
`exit status N` and the runtime's I/O messages, show a refused link's
target with control characters as `?`, and name their internal
scratch folders `lsc-umask-`, `lsc-version-` and `lsc-smoke-` (next
release).

Not loud: ☑️ each is a run-time answer to what is on disk or what a child
process did, which no compile error can see (S1b of the install design, part 2, and its review).

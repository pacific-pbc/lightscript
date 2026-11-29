---
kind: behaviour
fix: none
pr: 13640
---

# `lsc update` runs lsc-install's install, switch and rollback: a clean environment for a new lsc's checks, staging removed at once, fuller switch-back errors

`lsc update` and `lsc pin upgrade` drop their own
copy of the install, the switch and the rollback and run
compiler/lscinstall's, which lsc-install runs (`versionThere`,
`stageBytes`, `moveIn`, `removeStaging`, `switchTo`, `rollbackLocked`,
`pathHint`). Where the copies differed, one side's behaviour changes.

1. What changed.
   1. A new lsc's checks run with a clean environment
      (compiler/lscinstall/checks.lsc, `runLimited`): its `--version` and
      its smoke test (`lsc run smoke.lsc`) get only `PATH`, `HOME` and
      `TMPDIR` from the caller, where set, plus `LSC_RUN_CACHE=off` for
      the smoke test. Before, they got the caller's whole environment,
      `LSC_UPDATE_TOKEN_FILE`, AWS settings and all (a security
      read). This holds for `lsc update`, `--dry-run`, `--auto`, `lsc pin
      upgrade` and lsc-install. `lsc pin upgrade`'s validation still runs
      with the caller's environment and `LSC` set.
   2. An install's download that fails a check, or never arrives whole,
      has its `staging/<random>/` folder removed at once, as lsc-install's
      was; a removal that fails adds `(and <folder> could not be removed:
      ...; the next run removes it)` to the error. Before, `lsc update`
      and `lsc pin upgrade` left it for the next run's cleanup. The
      download is now read in as `staging/<random>/download`, removed, and
      written as `staging/<random>/lsc`, where it used to stay as `lsc`.
   3. When `bin/lsc --version` fails after the switch and switching a
      link back fails too, the error's first line, the one `update.log`
      keeps, names where `current` and `previous` were left, the switch
      back's cause and the check's, with both full texts after it
      (`switchBackError`). Before, `lsc update` gave only the switch
      back's error and dropped the check's.
   4. Diagnostics. A kept `versions/<commit>` folder whose binary is not
      the release's ends `; move it away and run again`, where `lsc
      update` said `; lsc update deletes no version folder, so move it
      away and run the command again`. Where the library now does the
      I/O (making the staging folder, writing the binary, making it
      executable, the rename into `versions/`, reading a rollback's
      manifest), the cause is the runtime's message, not the Rust lsc's
      OS text, as in docs/upgrading/next/lsc-update-and-lsc-install-share-one-layout-library.md.
   5. lsc-install's `--rollback` says `lsc-install --rollback again returns to
      <commit>` and `lsc-install does not roll back to it`, where it said
      `--rollback again returns to` and `no rollback to it`.
2. What they see. A new lsc's checks no longer see the caller's other
   variables; `staging/` is empty after a refused download; a failed
   switch back names both causes; the texts above.
3. Who it hits. A release whose `--version` or `lsc run` needed a
   variable other than `PATH`, `HOME` and `TMPDIR` to pass its checks:
   no current release does (docs/update.md, "The checks before
   activation", item 8). A script that matched the old texts, or looked
   for a refused download in `staging/`. A search of this repo finds
   none outside the tests this change updates.
4. What to do. Nothing, unless a script matched the old texts: match
   `move it away and run again` and `does not roll back to it`.

## Behaviour change

`lsc update`, `lsc pin upgrade` and lsc-install run a new lsc's
`--version` and smoke test with only `PATH`, `HOME` and `TMPDIR` from
their environment; `lsc update` and `lsc pin upgrade` remove a refused
download's staging folder at once and report a failed switch back with
the check's failure too; a kept version folder with the wrong binary ends
`move it away and run again`; lsc-install's `--rollback` names itself
(next release).

Not loud: ☑️ each is a run-time answer to the caller's environment, a
download or a failed switch, which no compile error can see (as the
earlier entry on the shared install layout took the same call).

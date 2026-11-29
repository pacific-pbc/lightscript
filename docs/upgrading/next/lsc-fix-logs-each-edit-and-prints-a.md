---
kind: break
fix: none
pr: 1013
---

# `lsc fix` logs each edit and prints a summary; `--check` exits 3

1. What changed. N38's `lsc fix` printed every edit on standard error.
   Each edit now goes to a log, `.lightscript/fix.log` at the project's
   root, and the terminal shows a summary (the design asks to keep every
   change, in a log file, and echo only some kind of summary). The summary has the lines `lsc fix` printed before N38,
   such as `<file>: would fix` and the import lines, then a line for
   each rule that made an edit, then the count and the log's path. The
   exit status changed too (changing things isn't a failure case):
   1. 0 when nothing is left to fix, whether or not it changed files,
      as before;
   2. 1 when an error or an old form is left, or on a usage error, as
      before;
   3. 3, not 1, when `lsc fix --check` finds a file it would change;
   4. 3 when `lsc fix --exit-changed`, a new flag, changed a file.
2. What they see:

   ```
   lsc fix: added 1 import to 1 file: an import applies only in the file that writes it
   lsc fix: per-file-imports at 1 place: a file gets the imports it uses that another file of its module wrote
   lsc fix: proc-self-pid at 1 place: `proc.pid()` is `proc.selfPid()`
   lsc fix: made 2 edits in 1 file; each edit is in .lightscript/fix.log
   ```

   The log has a line that names the run, then N38's lines: each file,
   then each edit at its line with the text before and after. A run
   that changes nothing prints nothing and leaves the log as it was. The
   log's folder has its own `.gitignore`, which keeps it out of git, and
   is never part of a package: `lsc pkg publish` and the locks' hashes
   leave out each `.lightscript/` folder, and an archive that holds one
   is refused. docs/reference.md, Commands, item 9.5, has the details.
3. Who it hits. A script that runs `lsc fix --check` and tests for exit
   status 1. A test for any status other than 0 still works. Nothing in
   this repository's tools or CI reads the status of `lsc fix`. A
   dependency-bump tool runs `lsc migrate --check`, which this does not
   change. No script in the local checkouts of the downstream projects
   runs `lsc fix`.
4. What to do. Where a script tests `lsc fix --check` for 1, test for
   any status other than 0, or for 3. Read `.lightscript/fix.log` for
   each edit. Pass `--exit-changed` to learn from the status whether
   `lsc fix` changed a file.

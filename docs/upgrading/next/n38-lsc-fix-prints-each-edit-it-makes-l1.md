---
n: 38
kind: new
fix: none
pr: lsc/lane1-fix-reporter
---

# `lsc fix` prints each edit it makes (L1.3)

1. What changed. `lsc fix` wrote each file it changed without a word.
   It now prints, on standard error, a line for each file it changes,
   then each edit at its line with the text before and after, then a
   count. `lsc fix --check` prints the same edits as ones it would make.
2. What they see:

   ```
   app/other.lsc: fixed
   app/other.lsc:1:
     + import creds
     +
   app/other.lsc:7: `proc.pid()` -> `proc.selfPid()`
   lsc fix: added 1 import to 1 file: an import applies only in the file that writes it
   lsc fix: made 2 edits in 1 file
   ```

   The line number is the file's line on disk when `lsc fix` ends: as
   written, or, with `--check`, as it still is. The lines `lsc fix`
   printed before stay as they were, `<file>: would fix` and
   `<file>: would fix (dependency; not written)` among them, so a tool
   that reads them, as a dependency-bump tool does, keeps working. A
   run that changes nothing prints nothing, and the exit status is as
   before. docs/reference.md, Commands, item 9.5, has the details.
3. Who it hits. A script or test that expects `lsc fix` to print
   nothing when it writes a file, or compares all of what `--check`
   prints.
4. What to do. Read the edits: they show what the migration did. A
   test that compares `lsc fix`'s output takes the new lines.

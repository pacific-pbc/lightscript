---
kind: behaviour
fix: none
pr: 37986
---

# `lsc fmt --check` names every place a file differs, up to 20, not only the first

An author fixing a file by hand, or a reader of a CI log, got the first
place that differed and nothing else, so a file with several misformatted
places took one push and one CI run for each.

1. What changed. After the first difference and the fix, `lsc fmt --check`
   writes a line, indented two spaces, for each other place the file
   differs from what `lsc fmt` writes, in the same style, up to 20 places
   in all (compiler/lsc/fmt_tool.lsc, `otherPlaces`). The places are those
   of a shortest line diff, so a join of two lines into one is one place
   and does not name every line after it; a place of several lines says
   `(lines 7-8 become 1 line)` or `(lines 7-9 all change)`; a file that does
   not end in exactly one newline has that as its last place (past the
   diff's bounds, just before the line saying there are more). Past 20
   places the last line says `and N more places; lsc fmt --write <file>
   fixes them all`. A file whose diff goes over 500 lines inserted and
   removed, or 5 million line comparisons, has the first place, a missing
   final newline if there is one, then `and more places past this one;
   lsc fmt --write <file> fixes them all`. The first line, the first
   place's line and its text, and the exit status are unchanged.
2. What they see. Standard error of `lsc fmt --check` for a file with two
   places:

   ```text
   main.lsc: not formatted
     line 3 is `  print(x+1)` where lsc fmt writes `  print(x + 1)`; to format it in place: lsc fmt --write main.lsc
     line 9 is `  y=2` where lsc fmt writes `  y = 2`
   ```

3. Who it hits. A tool that reads the second line of the report as the only
   one under `<file>: not formatted`, or that expects the report to end in
   the fix. In this repo, CI's fmt step, its fmt check, tests/fmt_repo.rs and
   lsc-check read the first line and skip the indented ones after it
   (lsc-check's hint now carries all of them).
4. What to do. Match the `<file>: not formatted` line, and skip the lines
   that start with white space under it, as for the first difference (the
   lines quote the file's own text, so don't read a file name from them).

## Behaviour change

`lsc fmt --check` writes an indented line for each other place a file
differs, up to 20 places in all, after the first difference and the fix
(next release).

Not loud: ☑️ the report is a tool's text on standard error, not a
program's behaviour, so no compile error can carry it; its first line, the
first place's line and the exit status are unchanged, and the new lines are
indented as the first difference's is.

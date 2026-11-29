---
kind: behaviour
fix: none
pr: 8968
---

# `lsc fmt` with no flag checks a folder or several paths

From a sprint of Nov 15: `lsc fmt a.lsc b.lsc` refused ("printing
formatted output takes one file") 43 times in 31 sessions in 48 h on one
agent box, where agents meant to see whether the files parse, or meant
`--write`.

1. What changed. With neither `--check` nor `--write`, `lsc fmt` prints a
   file's formatted text only when one path was given and it is a file.
   A folder, or more than one path, is checked as `--check` checks it,
   even when the paths resolve to one source (a file named twice, a file
   and its folder, or `deps.lsc` beside a source): each file that is not
   formatted is named on standard error, and the last line names the
   command that formats them, `lsc fmt --write <the same paths>`
   (compiler/lsc2/fmt_tool.lsc).
2. What they see. These runs no longer print formatted source. A run
   that refused before, one whose paths resolve to several sources
   (several files, or a folder holding more than one), now checks them. A folder holding one formatted file gives empty standard
   output and exit status 0, where it printed the file; one holding an
   unformatted file gives its name and the `--write` line, exit status 1.
3. What to do. To print a file's formatted text, name exactly that one
   file. To format files in place, use `--write`.

## Behaviour change

`lsc fmt` with no flag checks a folder, or several paths, as `--check`
does, and names the `--write` command where one is not formatted; it
prints formatted source only for a single file path (next release).

Not loud: ☑️ which output the formatter writes is the tool's choice, not
a program's behaviour, so no compile error can carry it; a script that
read a folder's formatted text from standard output now reads nothing,
and the check's exit status says whether the files are formatted.

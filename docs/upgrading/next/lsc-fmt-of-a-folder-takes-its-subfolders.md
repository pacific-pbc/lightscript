---
kind: behaviour
fix: none
pr: 6845
---

# `lsc fmt` of a folder takes its subfolders' `.lsc` files too

From a report: `lsc fmt --check` of a CI tool's folder passed while CI's
fmt test failed on that folder's core/*.lsc.

1. What changed. A folder named to `lsc fmt --check` or `--write` stood
   for its own `.lsc` files only. Now it also stands for every
   subfolder's, all the way down. The walk skips hidden folders, `target`
   and `node_modules`, and doesn't follow a link to a folder. Below the
   folder named, lsc fmt lists, reads and writes through directory
   handles opened one name at a time without following a link, so a
   link swapped in there is refused (compiler/lsc2/fmt_tool.lsc,
   `fmtFolderFiles`, `fmtWalk` and `fmtParent`).
2. What they see. `lsc fmt --check tools/x` now also names an unformatted
   tools/x/core/a.lsc, as the repo's fmt test does, instead of passing.
   `lsc fmt --write tools/x` now also rewrites the subfolders' files. A
   subfolder that can't be listed, or a link `.lsc` file in one, now
   fails the run. With no mode, a folder is now checked, not printed
   (docs/upgrading/next/lsc-fmt-of-several-paths-checks-them.md).
3. What to do. Nothing. To format one folder alone, name its files:
   `lsc fmt --write tools/x/*.lsc`. Don't run `lsc fmt --write` on
   tests/, whose fixtures under tests/fmt/ and in tests/fmt_repo's
   unformatted list are unformatted on purpose.

## Behaviour change

`lsc fmt --check <dir>` and `lsc fmt --write <dir>` take the `.lsc` files
of every subfolder of `<dir>`, not only its own, skipping hidden folders,
`target`, `node_modules` and links to folders (next release).

Not loud: ☑️ which files the formatter takes is the tool's choice, not a
program's behaviour, so no compile error can carry it; `--check` names
each file it newly reaches, and `--write` only reformats.

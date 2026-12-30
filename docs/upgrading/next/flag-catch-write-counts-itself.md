---
kind: new
fix: none
pr: 32507
---

# `lsc fix --write-baseline flag-catch` counts the sites itself

With no `--counts`, `lsc fix --write-baseline flag-catch` (and `--initial`)
checks each folder of `.lsc` files under its paths as a library, with
`LSC_FLAG_CATCH=on`, and a folder of separate programs file by file, then
writes the lines from those counts, as `--counts` writes from given ones.
Every `.lsc` file is checked: a file that names no getter may still hold
a site, as a call of a helper that swallows a getter's error, and a
folder's package.lsc or deps.lsc is no source.
A file none of those checks can count keeps its line, and is named on
standard error with the first error its checks gave. `--check` fails, naming them, where any file could not be counted.
Before, it refused without `--counts`. `--counts <files>` still writes from given counts.

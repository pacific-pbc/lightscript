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
A file that names no getter has no site and is counted 0 without a
check, and a folder's package.lsc or deps.lsc is no source.
A file none of those checks can count keeps its line, and is named on
standard error with the first error its checks gave. `--check` fails, naming them, where any file could not be counted.
Before, it refused without `--counts`. `--counts <files>` still writes from given counts.

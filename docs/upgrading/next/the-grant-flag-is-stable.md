---
kind: break
fix: none
pr: 20451
---

# `--unstable-grant` is now `--grant`

1. What changed. The launch-grant flag of `lsc check`, `build` and `run`
   has its stable name, `--grant <capability>[=<value>]`. It works as
   before: `lsc run --grant fs.read.under=./data --grant log prog.lsc`.
   `lsc --help`, the errors and the docs name `--grant`.
2. The old name is an error on every command, as two words or as
   `--unstable-grant=<grant>`: "`--unstable-grant` is now `--grant`: write
   `--grant`" (AGENTS.md principle 4: no warning phase). After `lsc run`'s
   first source the word is the program's own, as before.
3. What to do. Write `--grant` wherever a script, a unit or a `#!` line
   gives `--unstable-grant`, for example
   `sed -i 's/--unstable-grant/--grant/g' <file>`.

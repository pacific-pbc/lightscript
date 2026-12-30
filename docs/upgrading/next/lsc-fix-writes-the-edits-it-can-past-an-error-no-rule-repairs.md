---
kind: behaviour
fix: none
pr: 25466
---

# `lsc fix` writes the edits it can past an error no rule repairs, and `main -> int | E` gets `int in 0..255`

1. What changed.
   1. In a program with one file of its own, when `lsc fix` stops at an error that no rule repairs and that is in no function body, it now writes the edits it made before that error, then still prints the error and exits 1. A `mut` parameter of a `str` is one such error. Before, it wrote nothing. It writes nothing where one of those edits wrote a byte of the error's line, or where that line no longer reads as the same text at its place in the file as read, nothing for a program of several files of its own, and nothing under `lsc fix --saturate`.
   2. An error in a function body whose help says "`lsc fix` leaves that choice to you" now sets that function aside, and the rest of the program is fixed. An optional capability's error is one. Before, the whole run stopped.
   3. `main`'s plain `int`, with no range of its own, becomes `int in 0..255` where it is a member of `main`'s return type at its top level, as in `-> E | int`, and every other member is one `main` may return; the check's help says `lsc fix` writes it there.
   4. A build's or a check's own fix run (`lsc build` and `lsc check` with the fix on, which run `lsc fix --errors-only`) takes the same path: it writes those edits to the file and still fails with the error.
2. What to do: nothing. Run `lsc fix` again after fixing the error it reports by hand.

## Behaviour change

`lsc fix`, and a build's or check's own fix run, now writes the edits it made before an error that no rule repairs and that is in no function body. It still reports that error and exits 1. Before, it wrote nothing at such an error. It writes nothing where an edit wrote a byte of the error's line, for a program of several files of its own, or under `--saturate`, and where the file has its setuid, setgid or sticky bit, its folder cannot be opened or the log cannot be written it says so on stderr and writes nothing; the last also holds for the edits past an old-syntax error, which it wrote before. A body error whose help says `lsc fix` leaves the choice to you sets its function aside instead of stopping the run. `main`'s plain `int`, with no range of its own, becomes `int in 0..255` where the declaration writes it as a member of the union and every other member is one `main` may return; the check's help promises that edit only there.

Not loud: ☑️ these are edits `lsc fix` writes to the file, not a compile error in the program's own code (the language team).

---
kind: behaviour
fix: none
pr: 7393
---

# `lsc fix --docstrings`: exit 3 for would-change, an error line and exit 1 for each failure, and exact summary counts and wording

From `lsc/review-followups`.

1. What changed. In `lsc fix --docstrings`:
   - Exit codes. It exited 1 both when `--check` found a file it would
     change, or `--exit-changed` changed one, and when a file failed. It
     now exits 3 for "would change" and "changed", as `lsc fix`'s help
     says and its other modes do, and 1 only for an error: a file it
     can't read or write, one that doesn't parse, a file it would
     rewrite that has a setuid, setgid or sticky bit, and one whose
     rewrite it refused. `--check` gives the errors found before any
     write (a parse error, a refused rewrite, a special mode, and the
     state of a file named itself that it can't read), not those of the
     write itself: a readable file in a folder it can't write in makes
     `--check` exit 3 and the write exit 1. An error wins over 3. A file
     that doesn't parse is new to that list when it has no comment block
     to convert: such a file used to pass with exit 0, so a run over a
     tree that holds deliberate error fixtures now exits 1.
   - Error lines. Each error has a line on standard error that names the
     file: `<file>: error: lsc fix --docstrings left this file as it is:
     ...` for a refused rewrite, which was only counted before;
     `<file>:<line>:<col>: error: ...` for a parse error; and, after a
     failed write, the write's error with what reading the file back
     found: unchanged, the rewrite all the same (as after a failure past
     the rename), or uncertain.
   - The summary line. It counts only the files written (with `--check`,
     those it would write) and their blocks, and a file whose failed
     write left the rewrite in place counts as written. Under `--check`
     it says the blocks "would become docstrings", not "became". The
     blocks of a file it doesn't write for a special mode, or whose
     failed write, read back, shows its old text or can't show the
     rewrite, count under a new `unwritten` reason; a `///` block counts
     as `published` wherever it sits, now also between an item's
     annotation and its header or under an older `///` doc; any other
     block whose item already has a doc counts under a new `documented`
     reason, also under a `///` line the parser joins to that doc, after
     the item's annotation or inside its arguments (a block under a
     `///` line that documents no item, as above a statement in a body,
     still counts nowhere); and a block between an item's annotation
     and its header, under a block above the annotation that stays a
     comment for its own reason (so the item has no doc), counts under a
     new `annotated` reason, as does a block inside an annotation's
     arguments (as the parser's annotation ranges place it, wherever the
     annotation starts) with no doc line of the item above it, whose own
     text gives no other reason (a TODO there counts as `todo`).
   - The rewritten text. A block above an annotation whose item header
     shares its line, such as `@op("c.d") fn c():`, now converts. Main
     left it a comment, counted `published`, when the next item or a
     member had a `///` doc. A block inside an annotation's arguments now
     stays a comment: main made it a docstring there, which parsed but
     which `lsc fmt` then refused. And no rewrite is written that `lsc
     fmt` would refuse where it formats the file as it was: such a file
     is left as it is, with an error line, and the run exits 1.
2. What they see. `lsc fix --docstrings --check src` over a tree with
   blocks to convert and no error exits 3, not 1. A refused rewrite
   prints `<file>: error: lsc fix --docstrings left this file as it is:
   <message>` and the run exits 1, not 0.
3. Who it hits. A script or CI step that runs `lsc fix --docstrings
   --check` or `--exit-changed` and tests for exit 1, and a reader of the
   summary line, as the flag day's proof is. The flag is opt-in until the
   docstrings flag day, and no script in this repo runs it.
4. What to do. Test for 3 to mean "would change" and 1 to mean "failed",
   as for `lsc fix --check`.

## Behaviour change

`lsc fix --docstrings --check` that would change a file, and
`--exit-changed` that changed one, exit 3 instead of 1 (next release).
1 now means only an error, which wins over 3; a refused rewrite,
which was only counted and exited 0, and a file that doesn't parse with
no block to convert, which exited 0, now print an error line and exit 1.

Not loud: ☑️ an exit status is read by the script that runs lsc, not by
any program lsc compiles, so no compile error can see it. 3 matches
`lsc fix`'s help and its other modes.

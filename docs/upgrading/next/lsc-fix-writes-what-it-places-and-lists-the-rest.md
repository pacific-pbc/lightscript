---
kind: behaviour
fix: none
pr: 27548
---

# `lsc fix` writes every edit that places, and lists each site it cannot place

1. What changed. When one of `lsc fix`'s repairs meets an error whose edit
   it cannot place in the text (no construct on main does today: the
   next-line `catch` is placed now; this is the net under the next one), it no longer stops for the whole program with "lsc does not support
   syntax that `lsc fix` cannot locate to repair" and writes nothing. It
   sets the function that holds the site aside, as it does for any error
   it does not repair, writes every other edit in the program (every
   module of a program of modules too), and lists each site it reports, one per function it sets aside, after
   the errors, as `file:line:col: not repaired: why`. The run exits 1, as
   for any error left. The error's own `help:` no longer says `lsc fix`
   makes an edit it cannot place; a second `lsc fix` over the output
   places nothing more and lists the same sites. A site outside every
   function body, an unlexable file, and the lookups of held log writes,
   `env.get` calls and counter steps still stand aside for the whole run.
   When a run sets a function aside and its edits would give that function
   an error it did not have, `lsc fix` now stands aside (exit 2), says so in
   one line on standard error naming the error and its place, and writes only the source-level rules'
   edits.
   Whether or not a function was set aside, `lsc fix` also checks the
   program it would write, whole, and no run writes an edit that gives it a
   new kind of error, beyond one for each error the fix repaired and the kinds of the errors it met and left in a function it set aside (each still listed as an error left, exit 1): a lone file's run stands aside (exit 2) with
   `lsc fix: wrote none of its edits: they would give the program a new error (<kind>) at <place>`, and in a program of modules
   or a folder each file that holds such an error is put back as it was
   (a line `lsc fix: <file>: wrote none of its edits: they would give the program a new error (<kind>) at <place>; the other files keep theirs: ...`, naming its own error), the other files keep their edits,
   and the run exits 1.
2. What they see. A sweep that ran `lsc fix` over many programs and found
   most of them unchanged because one site blocked them now finds them
   fixed, and each site left is a line a script can read from standard
   error: `grep ': not repaired: '`.
3. Who it hits. A script that took "nothing was written" from the old
   stand-aside error: it now sees written files and the same exit status
   (1), with the sites listed. A script that read exit 0 and written files
   from a run of modules whose edits gave a file a new error now reads
   exit 1 and the `wrote none of its edits` line, with that file as it was.
4. What to do. Read the `not repaired` lines and make those edits by
   hand; `lsc fix` stays at exit 1 until none is left.

## Behaviour change

`lsc fix` over a program with an error whose edit it cannot place writes
every other edit and lists the site, where it wrote nothing and printed
"lsc does not support syntax that `lsc fix` cannot locate to repair".

Not loud: ☑️ no program that built before changes; a `lsc fix` run that
stood aside at such a site sees the written edits and the list, and a run
whose edits would give a function it set aside a new error now stands aside
(exit 2) instead of writing them; and a run, set aside or not, whose edits
give the program a new error puts the file back (exit 1) or, for a lone
file, stands aside (exit 2) (compiler/lsc2/fix_unplaced.test.lsc holds the new behaviour).

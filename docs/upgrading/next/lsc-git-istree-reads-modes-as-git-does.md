---
kind: behaviour
fix: none
pr: 8537
---

# lsc/git's `TreeEntry.isTree()`, and so `sortEntries`, read a mode as git does

From a review of the change.

1. What changed. `TreeEntry.isTree()` read the mode's text: only `40000`
   and `040000` were trees. Now it reads the mode as git's tree walk
   does (`canon_mode`): the octal digits as a 32-bit number, then its
   file-type bits. So `0040000`, `40001` and any other mode whose bits
   say "directory" are trees too. The new `TreeEntry.typeBits()` and
   `names()` give that reading; `checkConnected` uses it.
2. What they see. The same answer for every mode git writes today
   (`40000`, `100644`, `100755`, `120000`, `160000`). For an odd mode
   that is a directory to git but was not to `isTree()`, `sortEntries`
   now sorts the entry as git does, as if its name ended in `/`. So a
   directory `a` with mode `0040000` now sorts after a file `a.txt`, not
   before it, and `encodeTree` of sorted entries gives git's bytes and
   id for that tree, where it gave other bytes before.
3. Who it hits. Only code that reads or writes trees holding such odd
   modes, which git itself never writes (an old or broken tool can). In
   our repositories lsc/git has no caller outside lib/git yet.
4. What to do. Nothing. Code that compared the mode's text for `40000`
   should call `isTree()` or `names()`.

## Behaviour change

`TreeEntry.isTree()` reads a mode as git does, so `0040000` and `40001`
are trees, and `sortEntries` orders such an entry as git does (next
release). Before, they were files to it, so a tree holding one
sorted, encoded and hashed differently from git's.

Not loud: ☑️ the mode is data read at run time, which no compile error
can see, and the new answer is git's, so a tree that differed from git's
before now matches it (a review, Nov 14).

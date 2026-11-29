---
kind: behaviour
fix: none
pr: 5966
---

# A name that is not UTF-8 fails a listing, not U+FFFD

1. What changed. `fs.list(dir)` gave a name that is not UTF-8 with
   U+FFFD in place of each bad part, so two entries could read as one
   name, or as another entry's: the bytes `bad\xff.txt` and a real
   `bad�.txt` (U+FFFD, valid UTF-8) both listed as `bad�.txt`, and a call
   by that name reached the real one. Now such a name fails the listing
   with an `InvalidDataError` (kind `invalidData`), "a name is not
   UTF-8", whose `path` is the directory. Text that is not UTF-8 is an error, not replaced characters
   (AGENTS.md, example 10); this was the third data-loss
   finding in review, where a check by name took the one file for the
   other. The calls that read `fs.list`'s names follow it:
   1. `fs.listInfo(dir)` fails with the same error. It gave the error
      "the name is not UTF-8" for the lossy name's path when nothing else
      had that name, and the other file's entry, twice, when one did.
   2. `fs.walk(dir)` gives the error in place of that directory's
      entries, and goes on with the rest of the tree. It gave an error
      per such entry, as `fs.listInfo` did, and the other file's entry
      when one had the lossy name.
   3. A `DirHandle`'s `d.list()` fails with the same error, natively
      (node has no `fs.openDir`), with no `path`.
   4. `fs.listRaw(dir)` is unchanged: each name's exact `Bytes`.
2. What they see. A listing of a directory where every name is UTF-8 is
   as before, a valid U+FFFD among them, which now lists as itself
   everywhere: `fs.walk` and `fs.listInfo` took any name that held U+FFFD
   for a lossy one. A directory with a name that is not UTF-8, which only
   Linux and some network file systems allow (macOS's APFS refuses one),
   now gives:

   ```
   InvalidDataError: a name is not UTF-8
     kind: invalidData
     path: /tmp/x
   ```

3. Who it hits. Programs that list folders other programs fill: a sweep
   of /tmp, a tool that walks a user's project or a build tree. Each now
   gets the error where it got a name that no call could open by.
4. What to do. Nothing, where every name is UTF-8. Where one may not be,
   decide what such a name means: list with `fs.listRaw(dir)` and decode
   each name with `b.text()`, which gives a `Utf8Error` for one that is
   not, to skip it or report it; or keep the error, which says the
   directory holds a name the program cannot open by text.

## Behaviour change

`fs.list`, `fs.listInfo` and a `DirHandle`'s `list` fail with an
`InvalidDataError`, "a name is not UTF-8", naming the directory (a
`DirHandle`'s names none), where it holds a name that is not UTF-8, and `fs.walk` gives that error in
place of the directory's entries. Before, each gave the name with
U+FFFD, which could read as another entry's name.

Not loud: ☑️ which names a directory holds is a run-time fact that no
compile error can reach; the change makes the listing follow AGENTS.md
example 10, as `fs.readTextStrict` does for a file's text (Nov 12).

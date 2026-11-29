---
n: 10
kind: break
fix: none
pr: lsc/stdlib-fs-more
---

# Files (S2-01)

1. What changed. `fs.copyFile(from, to, overwrite:)`, `fs.listInfo(dir)`,
   `fs.walk(dir, follow:)`, `fs.info(path, follow:)`,
   `FileInfo.modifiedNs`, and `dir:` for `fs.makeTempDir` and
   `fs.makeTempFile` (`lsc doc files`; docs/m11-files.md, "Copying a
   file" and "Listing with info and walking a tree").
2. What they see. Nothing that compiled stops compiling:
   1. `FileInfo` gains a last field, `modifiedNs`, the modification time
      in nanoseconds, so `print(info)`, `log.debug(info)` and `main`'s
      report of a `FileInfo` end with `modifiedNs: <n>` after
      `rootOwned`. A test that compares that text needs the field. A
      `FileInfo` literal, such as a test's fake, gives `modifiedNs` too:
      the eight-field literal written for RC3 is an error (N22). Such a
      literal now builds on node too, where RC3 refused any `FileInfo`
      literal.
   2. `DirEntry`, what `fs.listInfo` and `fs.walk` give, is a new
      built-in name. A program's own `DirEntry` is an error, and
      `lsc fix` renames it `MyDirEntry` (docs/upgrading/next/builtin-names-reserved.md).
   3. `fs.copy`, `fs.cp`, `fs.stat`, `fs.readdir`, `fs.walkDir` and the
      other names the help knows were and stay unknown operations; their
      help now names `fs.copyFile`, `fs.info(path, follow: true)`,
      `fs.listInfo` and `fs.walk`.
   4. A copy that a program made with `fs.readBytes` and `fs.writeBytes`
      can be `fs.copyFile(from, to)`, which never writes over a file
      unless given `overwrite: true`.
   5. A local named `fs` of the program's own, such as a parameter
      `fs: Tree`, cannot call its methods named `copyFile`, `walk`,
      `info`, `listInfo`, `makeTempDir` or `makeTempFile`: `fs.walk(d)`
      is the `fs` capability's call, as `fs.open(p)` is, and an error on
      such a local (N23).
3. Who it hits. A test that compares the text of a `FileInfo` (point 2.1).
   No consumer declares a `DirEntry`, writes a `FileInfo` literal or
   calls such a method on a local named `fs` (N22, N23).
4. What to do. Add `modifiedNs: <n>` to such a test's expected text.

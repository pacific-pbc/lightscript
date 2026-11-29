---
kind: break
fix: none
pr: 5744
---

# A `FileInfo` gives `uid`, `gid`, `links` and `changedNs`; directory handles

1. What changed. `FileInfo` has four more fields, from the same `stat`
   as the rest: `uid` and `gid` (st_uid and st_gid, `int in
   0..4294967295`), `links` (st_nlink) and `changedNs` (st_ctim in
   nanoseconds since 1970, saturated as `modifiedNs` is). `fs.info`,
   `fs.listInfo` and `fs.walk` fill them, and so do the new `f.info()`,
   `d.info()` and `d.infoAt(name)`, which read a held descriptor
   (docs/file-handle.md, "Held identity"). A `FileInfo` literal, such as
   a test's fake, must give them, as it gives every other field but
   `modifiedMs`.
2. What they see.

   ```
   main.lsc:3:3: error: `FileInfo` needs field `uid`
     help: a `FileInfo` gives the owner and group ids, the count of names and the status change time: give the values your fake stands for, such as `uid: 1000, gid: 1000, links: 1, changedNs: 0`
   ```

3. What to write. Give the four fields in the literal: for a fake, the
   ids the code under test expects, as in `uid: 1000, gid: 1000, links:
   1, changedNs: 0`.
4. Two smaller breaks come with the directory handle:
   1. A call `x.makeDir(a, b)` now takes `mode:` as its second
      argument on any receiver, as `fs.makeDir` does, since a
      `DirHandle`'s `d.makeDir(name, mode: m)` is one: a program's own
      `makeDir` method with a positional second argument is the error
      "`x.makeDir` requires the `mode:` label". Write the label, or
      rename the method.
   2. A call `x.open(name, ...)` on anything but the `fs` capability
      takes the labels `write:`, `create:`, `exclusive:`, `mode:`,
      `owner:` and `group:`, in that order, as a `DirHandle`'s
      `d.open` does: a program's own `open` method that takes other
      labels is the error "unexpected argument label". Rename the
      method or its labels. As for the built-in labels of `read`,
      `write`, `lock` and `sync` already, these labels bind by
      position: a program's own `open` whose parameters take some of
      these names in another order, called with them in this order,
      binds them by position, with no error. Neither this tree nor
      the downstream project we checked has one; rename such a method.
5. `IoError` has one more member, `UncertainError` (kind `uncertain`):
   a waited close that gave EIO or EINTR. A match over `IoError`'s
   members with an `else` arm, as every one in this tree has, takes it
   there.

## Behaviour change

A `FileInfo` from `fs.info`, `fs.listInfo` or `fs.walk` now holds
`uid`, `gid`, `links` and `changedNs` (next release).
Two `FileInfo` values that were `==` before can differ now, as when a
file's ctime moved (a chmod, a rename, a new hard link) while its size
and mtime stayed, and `debugText(info)` shows the four fields too. A
program that compares two infos of the same file to see whether it
changed sees more changes; one that stores an info's `debugText`
writes four more fields. And a program's own `open` method whose
parameters take some of `write`, `create`, `exclusive`, `mode`,
`owner` and `group` in another order than `d.open`'s, called with
those labels in `d.open`'s order, now binds them by position (item
4.2); none is known.

Not loud: ☑️ which infos differ depends on the files at run time, which
no compile error can see; the fields come from the same `stat` as the
rest, and every `FileInfo` literal is already loud. The parser gives a
built-in method's labels by name for any receiver, before types are
known, as it does for `read`, `write`, `lock` and `sync`; keeping the
labels for the typer is a follow-up (Nov 11; a reviewer's first
follow-up).

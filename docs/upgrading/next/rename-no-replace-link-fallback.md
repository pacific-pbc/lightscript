---
kind: behaviour
fix: none
pr: 21254
---

# `fs.rename(noReplace: true)` moves a file on NFS (AWS EFS) by a link and an unlink

1. What changed. Where renameat2 has no RENAME_NOREPLACE (NFS, AWS EFS
   among them, answers EINVAL; a kernel without renameat2, ENOSYS; macOS
   without RENAME_EXCL, ENOTSUP), `fs.rename(from, to, noReplace: true)`
   no longer fails for a file. It links the file at `to`, which refuses
   an existing `to` with `already exists`, then removes `from`
   (docs/m11-files.md, `fs.rename`, item 1.1).
2. What they see. On such a file system the call succeeds for a file or
   a symbolic link, where it failed before: on NFS with `I/O failed`
   (EINVAL had no words of its own), on macOS with `not supported by the
   file system`. On NFS, a directory is now `not supported by the file
   system`, where it was `I/O failed`.
3. Who it hits. A program whose files sit on NFS. Project N's notes store calls
   `fs.rename(noReplace: true)` at 24 places, and on EFS project Q's
   server exited at start. Anywhere renameat2 supports RENAME_NOREPLACE,
   nothing changes.
4. What to do. Nothing in code. Between the link and the unlink both
   names name the file for a moment: a program that watches `from` may
   see it still there just after `to` appears. A program that moves a
   directory with `noReplace: true` on NFS publishes it another way.

## Behaviour change

On a file system with no RENAME_NOREPLACE, such as NFS or AWS EFS,
`fs.rename(from, to, noReplace: true)` now moves a file by a link
and an unlink, where it failed before: on NFS with `I/O failed`, on
macOS with `not supported by the file system`. An
existing `to` is refused with `already exists`, and a directory is
`not supported by the file system`.

Not loud: ☑️ the change is in what a file system answers at run time,
which no compile error can see, and a call that failed now does what it
asked (the language team's ask, Nov 24).

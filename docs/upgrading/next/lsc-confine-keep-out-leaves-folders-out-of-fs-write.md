---
kind: new
fix: none
pr: 8182
---

# `LSC_CONFINE_KEEP_OUT` leaves folders out of a confined child's `fs.write`

For a chat app's shells, which must not write another application's store
(a downstream request, Nov 14).

1. What changed. `proc.start(..., confine: grants)` with `fs_write` now
   also leaves out each absolute folder that the starting program's own
   environment variable `LSC_CONFINE_KEEP_OUT` names. The variable takes
   `:`-separated paths, up to 16 of them, and empty parts are skipped. The
   variable is read in the starting process, at each confined start
   whose grants give `fs_write`, where the kernel has Landlock. Each
   folder is left out the way lsc's own folder is: the child can't write
   in it, except the files behind its own stdin, stdout and stderr
   (docs/reference.md, `proc.start` item 5.6), can't make, remove or
   rename an entry of a folder on the way to it, and can't replace a
   symlink on the way. The rules are the child's,
   so everything it starts stays kept out, whatever its own environment
   says.
2. What they see. Nothing changes unless the variable is set. With it
   set:
   - A value the start refuses fails it, of kind `invalid`, with a
     message naming the variable, and nothing runs. That covers a part
     that is not absolute, a part of 4,096 bytes or more, more than 16
     folders, or routes needing more room than there is.
   - A confined child can no longer make entries directly in the folders
     on the way to a kept-out folder. Writes beside them work as before.
   - Unlike lsc's folder, a file in a kept-out folder that already has a
     second name (a hard link) elsewhere is not removed, because these
     are the program's own data. The child can still write through such
     a link. The kernel refuses it a new one.
   - As with lsc's folder, Landlock doesn't hold everything. A file in
     a kept folder that is the child's own stdin, stdout or stderr stays
     open to it, and to everything it starts, by any path, with the
     access it was opened for; don't give the child such a file as a
     channel it must not write, and use a pipe instead. Before
     Landlock ABI 3 (Linux 6.2), `truncate` by path can empty a file in a
     kept folder. On any kernel, metadata calls (chmod, chown, utimes,
     xattrs) can change its files. A bind mount of it at a writable path
     reaches it.
3. What to do. Set the variable in the environment of the program that
   starts confined children, listing the folders they must not write. A
   program can't set it per call: a later start-packet change may add a
   `proc.Grants` field for that.

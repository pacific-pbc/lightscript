---
kind: new
fix: none
pr: 35662
---

# `args.executableIdentity()` says whether the file at a program's path is still the one running

1. What changed. `args.executableIdentity()`, under `args`, gives a
   `FileInfo | null`: the file the running program was loaded from, as
   the system holds it, not whatever file is at its path now. After
   another file is renamed over the path (an update or an autoroll), or
   on Linux once the file is removed, its `device` and `inode` are still
   the running file's. Compare them with `fs.info(path, follow: true)`'s
   to tell whether the file at the path is still the one running:

   ```
   image = args.executableIdentity()
   st <= fs.info(path, follow: true)
   if image is FileInfo and st is FileInfo:
     same = image.device == st.device and image.inode == st.inode
   ```

   `device` and `inode` name the file, not its bytes. A write into the
   same file leaves both equal: macOS lets `cp new prog` write in place
   over a running `prog`, and Linux normally refuses that write
   (ETXTBSY). The other fields (`size`, `modifiedNs`, `changedNs` and the
   rest) are the file's at the call, not at load. To catch a write in
   place, keep the identity taken at the start and compare its
   `changedNs` and `size` with a later call's, as docs/file-handle.md,
   "Held identity", item 3, compares two `FileInfo`s of one file.

   On Linux it is the stat of /proc/self/exe, which the kernel resolves
   to the running file even once it was renamed over or removed; on macOS
   it is the file behind the memory region of the program's own code, as
   the kernel's process information gives it. It is `null` where the
   system can't say (no /proc, a /proc that is not a procfs, as in a
   chroot or sandbox that put something else there, a failed call, and
   always on node), never a stat of the path. A program started from an
   image (`proc.start(image:)`) on Linux runs from an in-memory file: its
   identity is that file's, which no path names, while its
   `args.executable()` is the path its starter gave, so comparing the
   identity with `fs.info(args.executable())` says "replaced" from the
   first call.

   `args` alone now gives the program file's whole stat (owner, group,
   mode, size and times), with no `fs.read` grant and no narrowing.
2. What they see. A new operation; nothing else changes. `args` now lists
   `args.executableIdentity` in its help.
3. Who it hits. Nobody: it is new. A program that compared
   `args.executable()`'s path with itself could not tell a replaced file
   from the running one.
4. What to do. Nothing; use it where a program must know whether the
   file at its path is the one running.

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
   st = fs.info(path, follow: true)
   if image is FileInfo and st is FileInfo:
     same = image.device == st.device and image.inode == st.inode
   ```

   On Linux it is the stat of /proc/self/exe, which the kernel resolves
   to the running file even once it was renamed over or removed; on macOS
   it is the file behind the memory region of the program's own code, as
   the kernel's process information gives it. It is `null` where the
   system can't say (no /proc, a failed call, and always on node), never
   a stat of the path. A program started from an image
   (`proc.start(image:)`) runs from an in-memory file: its identity is
   that file's, which no path names.
2. What they see. A new operation; nothing else changes. `args` now lists
   `args.executableIdentity` in its help.
3. Who it hits. Nobody: it is new. A program that compared
   `args.executable()`'s path with itself could not tell a replaced file
   from the running one.
4. What to do. Nothing; use it where a program must know whether the
   file at its path is the one running.

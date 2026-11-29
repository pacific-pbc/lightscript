---
kind: behaviour
fix: none
pr: 34489
---

# On Linux, `args.executable()` of a program whose file was replaced or removed is its path, not `null`

1. What changed. On Linux, once another file was renamed over the
   running program's path (an atomic replace, as an update or an
   autoroll does), or its file was removed, the kernel names it
   "<path> (deleted)" in /proc/self/exe. `args.executable()` gave `null`
   then; it now gives `<path>`, without the suffix. A program started
   from an image (`proc.start(image:)`, a memfd) gets the path its
   starter gave, or `null`, as before, and macOS is as it was.
2. What they see. A program that starts itself again by its own path,
   and fell back to a bare name where it got `null`:

   ```
   exit 127
   ```

   now starts the file at that path: the new one, after a rename over it.
   After a remove, the path names no file, and a start of it fails as
   not found rather than taking the fallback.
3. Who it hits. Programs that run `args.executable()` after their file may
   have been replaced: those that start themselves again want the new
   file, and get it. A program that keys a cache or an identity on the
   file at that path, or hashes it as its own, now reads the new file's.
   In this repo, of the 72 files that call it (the test corpus aside): lsc2
   keeps no build cache identity for a replaced file
   (compiler/lsc2/build_cache.lsc, `ownIdentity`) and, as a client, starts
   no server of the new lsc (compiler/lsc2/server.lsc), each by reading
   /proc/self/exe for the suffix itself (compiler/lsc2/home.lsc,
   `ownFileReplaced`), as they did with the `null`; tools that start
   themselves again (a carried or seeded upload, a nested start, the
   benchmark and kill-test jobs) now start the file at their path;
   `lsc update`'s "running:" line shows the path; the rest read their
   path at their start, or are tests that start their own test binary,
   which nothing replaces. The CI tool's hand-over reads `/proc/self/exe` itself
   and does not call `args.executable()`. Other repositories were not
   scanned.
4. What to do. Nothing, to start what is at the path now. To act on the
   running file itself, read `/proc/self/exe` (`fs.readBytes` of that path
   reads the running file), and to tell whether it was replaced, read the
   link with `fs.readLink("/proc/self/exe")` and look for the
   " (deleted)" suffix.

## Behaviour change

On Linux, `args.executable()` of a program whose file was renamed over or
removed while it ran gives its path, where it gave `null` (next release;
point 1 above). Only a program whose file is replaced while it runs can
tell.

Not loud: ☑️ the call and its type are unchanged, and the old result was
`null` at another moment, so no compile error can tell the cases apart.

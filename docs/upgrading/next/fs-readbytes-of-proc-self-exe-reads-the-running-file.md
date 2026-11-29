---
kind: behaviour
fix: none
pr: 4113
---

# On Linux, `fs.readBytes("/proc/self/exe")` reads the file that runs, even once another was renamed over it

1. What changed. On Linux, with `fs.read` and no `fs.under` narrowing,
   `fs.readBytes`, `fs.readTextStrict` and `fs.readTextLossy` of exactly
   the path `/proc/self/exe` open that link as it is, so the kernel
   follows it to the file the program runs. Before, lsc resolved the
   link by its text, as it resolves every link: the read gave whatever
   file then had the program's path, and once another file was renamed
   over it, or it was removed, a `NotFoundError`. Every other path, a
   narrowed `fs.read`, `fs.open`, `fs.copyFile` and macOS are as they
   were.
2. What they see. A program whose file was replaced while it ran now
   reads its own bytes where it got:

   ```
   not found
   ```

   and one that read its path just after a replacement now gets the bytes
   it runs, not the new file's.
3. Who it hits. Programs that read their own file. In this repo:
   lsc2, which reads the lsc files it carries from its own file
   (compiler/lsc2/home.lsc), and CI, which compares its new build
   with `/proc/self/exe` to decide whether to hand over
   (the CI tool's main program); both want the running file. The consumers were
   not scanned.
4. What to do. Nothing, to read the running program. To read the file
   now at the program's path, read that path, `args.executable()`.

## Behaviour change

On Linux, `fs.readBytes("/proc/self/exe")` and the text reads of that
path read the running program's own file, even after another file was
renamed over its path or it was removed, where they read the file then
at the path, or failed as not found (next release; point 1 above). Only a
program that reads its own file while it is being replaced can tell.

Not loud: ☑️ the call and its
types are unchanged, and the old result was the file at another moment
or an error, so no compile error can tell the cases apart.

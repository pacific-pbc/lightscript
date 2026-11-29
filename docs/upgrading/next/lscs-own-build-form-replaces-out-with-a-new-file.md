---
kind: behaviour
fix: none
pr: 5261
---

# lsc's own build form, `lsc <source> -o <out>`, replaces `<out>` with a new file

From the ETXTBSY audit.

1. What changed. `lsc <source>... -o <out>`, the build form without the
   word `build` (lsc2's own usage string lists it, compiler/lsc2/main.lsc),
   wrote the program into
   `<out>` in place, then set its mode. It now writes it as `lsc build`
   does: to a new file `.<name>.lsc-<pid>` beside `<out>`, mode 0755,
   renamed over `<out>` (compiler/lsc2/driver.lsc, `writeProgram`). So:
   1. A build over a running `<out>` works. On Linux it failed before
      with `OtherIoError: I/O failed` (ETXTBSY).
   2. `<out>` is a new file. A hard link to the old `<out>` keeps the old
      program. The old file's owner, ACLs and extended attributes are not
      kept. The folder must be writable, where before a writable `<out>`
      was enough.
   3. A link at `<out>` is followed, and the file it leads to is
      replaced, where before the build refused it. `-o <folder>/` is
      refused before the program is written (with `--main-grants`, the
      grants file is written first).
   4. A failed write says `CompileError: cannot write <out>: <reason>`
      and exits 1, where it printed an `OtherIoError` with a trace
      (`at main (compiler/lsc2/main.lsc:610)`). A link at `<out>`, or in
      any folder on the way to it, whose text isn't valid UTF-8, or holds
      U+FFFD, is a stand-aside, as in
      `lsc build`: a `stands aside` line on standard output, exit 2.
2. What they see. A build over a running program succeeds, and the
   program that runs keeps running:

   ```
   $ ./out &          # still running
   $ lsc main.lsc -o out
   $ ./out            # the new build
   ```

3. Who it hits. A script that uses this form and relies on `<out>`
   keeping its inode, its owner or its hard links, or on a link at
   `<out>` being refused. A search found none: in this repo the form is
   used only by `lsc run` and `lsc test`'s child builds, which write a
   new path in a fresh folder, and by the release tool's stage
   builds; downstream projects don't use it.
4. What to do. Nothing, or use `lsc build <source> -o <out>`, which
   behaves the same way. To keep a hard link or an owner, copy the
   built program onto `<out>` yourself.

## Behaviour change

`lsc <source> -o <out>` (lsc's own build form, without `build`) replaces
`<out>` with a new file renamed over it, as `lsc build` does, where it
wrote the old file in place (point 1 above). It now works over a running
`<out>`, follows a link at `<out>`, and no longer keeps the old file's
inode, owner, ACLs, extended attributes or hard links.

Not loud: ☑️ this is how the command writes its output, not what any
program's text means, so no compile error can catch it; the form is not
in `lsc`'s printed usage (compiler/lsc2/usage.lsc), only in lsc2's own
usage string, and no consumer uses it (a triage call, and a review,
which asked for this entry).

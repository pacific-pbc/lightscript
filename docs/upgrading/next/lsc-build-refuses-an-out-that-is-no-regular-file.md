---
kind: behaviour
fix: none
pr: 25113
---

# `lsc build -o <out>` refuses an `<out>` that is there and is no regular file

From a change's follow-up items 1 and 2.

1. What changed. `lsc build -o <out>` and lsc's own build form,
   `lsc <source> -o <out>`, write the program to a new file beside
   `<out>` and rename it over `<out>` (compiler/lsc/driver.lsc,
   `writeProgram`). Now:
   1. Where `<out>`, after any links, is there and is not a regular file
      (a FIFO, a socket, a device such as `/dev/null`, or a folder named
      without a trailing `/`), the build is refused with
      `cannot write <out>: not a regular file` (or `is a directory`)
      before the program is written, where the rename replaced a FIFO,
      a socket or, as root, a device node.
   2. The new file `.<name>.lsc-<pid>` is created new. Where something
      is already at that name, as a file a build with the same pid left
      when it was killed before its rename, the build takes the next
      name, `.<name>.lsc-<pid>-1` and on, up to 15 more, and leaves what
      was there as it was. Where all 16 names are taken, the build is
      refused with `cannot write <out>: <first name> and the 15 names
      after it are taken; remove those no build is writing`. Before, it truncated and reused a file or a
      hard link there (writing through the hard link), and after a
      failure removed whatever was there, a symbolic link included.
2. What they see. `lsc build main.lsc -o /dev/null`, which as any user
   but root failed when it could not write its new file in `/dev`, now
   fails before it with
   `cannot write /dev/null: not a regular file`.
3. Who it hits. A script that builds onto a FIFO or a device, or as root
   onto `/dev/null` to throw the program away. A search of this repo
   (`git grep -- "-o /dev/null"`) found no build of a program there.
4. What to do. Write the program to a file, then remove it, or use
   `lsc check`, which builds nothing.

## Behaviour change

`lsc build -o <out>` refuses an `<out>` that is there and is no regular
file, where it replaced it, and takes another temporary name where
something already holds the first, where it reused it (points 1.1 and
1.2 above).

Not loud: ☑️ this is how the command writes its output, not what any
program's text means, so no compile error can catch it.

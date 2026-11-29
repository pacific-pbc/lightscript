---
kind: behaviour
fix: none
pr: 28520
---

# fs.chmod and makeDir's mode, before Linux 6.6, never follow a link put at the name

1. What changed. On Linux before 6.6 (no fchmodat2), `fs.chmod`,
   `fs.makeFifo`'s mode, `fs.makeDir`'s and `fs.makeDirs`' mode and
   `fs.makeTempDir`'s folder end,
   for a file or directory that can't be opened (no read bit, or a
   socket), by opening it with `O_PATH | O_NOFOLLOW` and changing the mode
   through `/proc/self/fd/<n>`, never by name. A link put at the
   name after the call's check is refused, `is a symbolic link`, where
   its target's mode used to change.
2. What they see. On such a host with no `/proc`, or one the process
   can't reach, that last step fails with
   `can't change the mode without fchmodat2 or /proc` where it used to
   set the mode by name.
3. Who it hits. A program on Linux before 6.6, in a container or chroot
   with no `/proc`, that sets the mode of a file or directory it can't
   read. Our hosts all run 6.8 with `/proc`.
4. What to do. Mount `/proc`, or give the file a mode its owner can read
   first.

## Behaviour change

On Linux before 6.6, a mode change of a file that can't be opened goes
through an `O_PATH` descriptor and `/proc/self/fd`: with no `/proc` it
fails with `can't change the mode without fchmodat2 or /proc`, and a
link swapped in at the name is refused, not followed.

Not loud: ☑️ it depends on the kernel and on /proc at run time, which no
compile error can see.

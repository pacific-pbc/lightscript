---
kind: behaviour
fix: none
pr: 25203
---

# A confined program granted a folder can write, or read, only beneath it at the OS level too

From the goal-1 security set: a grant with a path reached the OS rules
as the whole capability.

1. What changed. Under `lsc run --os-sandbox`, a `--grant
   fs.under=<dir>`, `fs.read.under=<dir>` or `fs.write.under=<dir>` now
   gives the program Landlock rules beneath `<dir>` only, plus what the
   runtime itself needs (its own file, /dev/null, its /proc/self, the
   scheduler's cgroup files, and with `proc` the system's program and
   library folders and /etc). Before, the path was dropped and the OS
   rules gave the whole of `fs`, rooted at /, so a program granted one
   folder could write any file the user may, outside lsc's own folders,
   wherever the language's checks were bypassed (a bug, an `asm` block,
   a program it starts). The path is resolved once, as the run starts
   (links resolved, made absolute; compiler/lsc2/run.lsc, `osPathNames`).
   `proc.grantsOf` takes the same names with an absolute path, and
   `proc.Grants` has the fields `fs_read_under` and `fs_write_under`
   (runtime/sandbox.lsc, `landlockPrepare`). A plain `fs`, `fs.read` or
   `fs.write` grant keeps today's rules.
2. What they see. A confined program, and every program it starts,
   granted `fs.under=<dir>` gets a `PermissionError` (EACCES) reading or
   writing outside `<dir>`, where before it succeeded; with
   `fs.write.under=<dir>` beside a whole `fs.read`, only its writes
   outside `<dir>` are refused. A granted path that does not exist when
   the run starts gets no rule, so the program cannot make it. A
   `proc.Grants` path with a `.`, `..` or empty part or a symlink on the
   way, or more than 64 of them, fails the start of kind `invalid`;
   nothing runs.
3. Who it hits. Confined runs with an `fs` path grant whose program, or
   a program it starts, touches files outside the granted folder: for
   example a child that writes a temporary file in `$TMPDIR`, or reads a
   configuration file elsewhere. None is known in this repo or its
   consumers.
4. What to do. Grant the program what it touches: a wider path, a
   second grant (`fs.read` whole beside `fs.write.under=<dir>`), or plain
   `fs`. Make a granted folder before the run if the program writes into
   it. In `proc.grantsOf`, pass the path `fs.realPath` gives.

## Behaviour change

Under `lsc run --os-sandbox`, `--grant fs.under=<dir>` (and
`fs.read.under`, `fs.write.under`) holds the program's file access beneath
`<dir>` at the OS level, not only in the language, so it and every
program it starts get a `PermissionError` outside it (next release). A plain `fs` grant keeps today's rules. On
macOS with Seatbelt on, the profile holds such a grant beneath its paths
the same way.

Not loud: ☑️ which files a program and the programs it starts touch
outside a granted folder is known only at run time, which no compile
error can see; each refused access is an `IoError` the program reports
(the process-wait team, Nov 25 2026).

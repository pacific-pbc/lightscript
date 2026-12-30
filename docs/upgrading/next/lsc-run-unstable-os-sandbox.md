---
kind: new
fix: none
pr: 2291
---

# `lsc run --unstable-os-sandbox` holds a program to its grants at the OS too (Linux)

1. What changed. `lsc run --unstable-os-sandbox prog.lsc` starts the
   native program under OS rules for the capabilities its `main` lists,
   the first slice of section 3 of
   the capability-grants design (Oct 1).
   On Linux, lsc applies a Landlock ruleset and a seccomp filter in the
   child before `exec`, and every program the child starts inherits them
   (runtime/sandbox.lsc's module comment lists the rules, and what they
   do not cover):
   1. Without `fs`, the program opens no file but its own, /dev/null (to
      read and write), the files its stdin, stdout and stderr were opened
      on, its own /proc/<pid> and /sys/fs/cgroup (to read), /etc/hosts and
      /etc/resolv.conf with `net`, /etc/passwd with `env`, /proc/meminfo,
      /proc/loadavg, /proc/stat and its cgroup2 mount (to read) with `env`
      or `env.host`, and, with `proc`, the system's program and library
      folders and /etc (to read, and to `exec` beneath the first).
      `fs.read` adds reads anywhere and no write: the program still writes
      /dev/null and the stdio files it was given to write. `fs.write` adds
      folder listings anywhere, but its write rules leave out lsc's own
      folder, the folders the starter's `LSC_CONFINE_KEEP_OUT` names,
      without `proc` /sys/fs/cgroup
      (docs/upgrading/next/lsc-confine-leaves-sys-fs-cgroup-out-of-fs-write.md) and,
      under `lsc run`, the lsc binary's folder
      (docs/upgrading/next/fs-write-under-confine-leaves-out-lscs-own-folder.md, which also
      gives the exception for its own stdin, stdout and stderr, and
      docs/upgrading/next/lsc-confine-keep-out-leaves-folders-out-of-fs-write.md). Creating,
      removing or renaming entries directly in the folders on the way to
      those paths is refused too; the /dev/null and stdio rules above
      still apply, as runtime/sandbox.lsc's module comment explains.
      Without `fs.write`, it cannot change a file's mode, owner, times or
      extended attributes.
   2. Without `proc`, it can `exec` nothing but itself, and from Linux
      6.12 it cannot signal a process outside its rules.
   3. Without `net` or `listen`, `socket` fails. Without `net`, `connect`
      fails, so it reaches no TCP port and no unix socket; with `listen`
      alone it makes only stream sockets. Without `listen`, `listen`
      fails.
   4. Without `env`, it starts with only the variables the runtime reads
      for itself (LSC_CPU_WORKERS, LSC_CPU_WORKERS_LOG, LSC_RUN_SCRIPT and
      TMPDIR).
   5. Always: io_uring and the terminal ioctls TIOCSTI and TIOCLINUX
      fail, a set-user-ID program it starts gains nothing, and the
      launcher's open descriptors above stderr close at `exec`.
   A refused call is an `IoError` the program sees, EACCES, EPERM or
   EXDEV as the case may be, never a kill. On macOS lsc warned and ran
   the program with the language's checks alone; it now confines it
   under Seatbelt by default
   (docs/upgrading/next/macos-confined-starts-use-seatbelt-by-default.md). On a
   Linux kernel without Landlock (before 5.13) or without seccomp, lsc
   warned, and the other of the two still applied; it now refuses
   (docs/upgrading/next/lsc-run-os-sandbox-is-stable-and-refuses.md).
2. What they see. Nothing changes without the flag. With it, a program
   that stays inside its grants runs as before. A child that reaches past
   them fails, as a child `write` program started by a
   `main[proc, fs.read, log]` program does:

   ```
   PermissionError: file I/O failed
     path: out.txt
   ```

   `lsc build --unstable-os-sandbox` is the error "`--unstable-os-sandbox`
   works only with `run`, not `build`", and with `--target`,
   "`--unstable-os-sandbox` confines a native program: drop `--target`
   ...".
3. Who it hits. No one: the flag is new, unstable and off by default.
4. What to do. To run a tool so that it and its children can do no more
   than its `main` lists, put the flag before the first source:
   `lsc run --unstable-os-sandbox tool.lsc -- args`, or
   `#!/usr/bin/env -S lsc run --unstable-os-sandbox` in a script. With
   `proc` but no `fs.read`, a child can start only from /usr, /bin, /sbin
   and /lib*. With `listen` but no `net`, `listen.unix` cannot clear a
   stale socket file at its path. On a kernel before Linux 5.19, a move
   into another folder fails (EXDEV), and lsc warns.

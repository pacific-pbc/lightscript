---
kind: behaviour
fix: none
pr: lsc/coredump-fix
---

# `proc.disableCoreDumps()` also stops a piped core, on Linux

1. What changed. On Linux, `proc.disableCoreDumps()` set only the core
   file size limit to 0. That stops a core file, but a host whose
   `/proc/sys/kernel/core_pattern` pipes cores to a helper, as Ubuntu's
   apport (`|/usr/share/apport/apport ...`) and systemd-coredump do, still
   got the program's whole memory: the kernel ignores a limit of 0 for a
   pipe. Now the call also marks the process not dumpable
   (`prctl(PR_SET_DUMPABLE, 0)`), so the kernel dumps nothing of it, and
   sets the limit, soft and hard, to 1 byte rather than 0, which a child
   inherits and which makes the kernel abort a piped core of the child
   too. Where the hard limit already was 0, it stays 0, which an
   unprivileged process cannot raise: there the program itself is
   covered, but a child on a piped host is not (docs/reference.md,
   "Processes", item 7.2). macOS is
   unchanged: its limit goes to 0, and it has no pipe pattern.
2. What they see. A program that called it is no longer dumpable, so:
   1. `/proc/self/environ` and `/proc/self/auxv` give "permission denied"
      to the program itself, as do its other owner-only files such as
      `mem` and `mountstats`; `fd`, `maps`, `status`, `limits`, `cgroup`
      and `mountinfo`, which the runtime reads, work as before.
   2. Another process of the same user can no longer attach to it (gdb,
      strace or perf with `-p`) or read its /proc/<pid>/environ, maps, fd
      and the like, which now show as root's. Where /proc is mounted
      with `hidepid=invisible` (some build hosts), the program
      disappears from its own user's /proc altogether, so a check of
      `/proc/<pid>` by another process of that user, such as whether a
      lock's holder still runs, sees it as gone. Nothing in this repo
      checks a program that calls this that way.
   3. `/proc/<pid>/limits` shows a core file size of 1 byte, soft and
      hard, where it showed 0. `ulimit -c` in a child still prints 0, since
      it counts in blocks of 512 or 1,024 bytes.
3. Who it hits. Every program in this repo that calls it
   (a forge backup tool's generation transfer and a release bot's
   signer credential; a fleet boot tool's execute-one and a fleet
   backup tool, which now live in another repository, call it too),
   each before it holds a key. None reads
   /proc/self/environ or auxv, or attaches to itself; the forge backup tool's
   lock reads another holder's `/proc/<pid>/stat`, whose state and start
   time stay readable.
4. What to do. Nothing, unless a program read `/proc/self/environ` after
   the call: read the environment with the `env` capability instead. A
   test that read 0 from a core limit in /proc reads 1 now. A child that
   lowers its own core limit to 0, as `ulimit -c 0` does, can be dumped
   through a pipe pattern again: leave a child's limit as it inherited it.

## Behaviour change

On Linux, `proc.disableCoreDumps()` now also marks the process not
dumpable and sets the core file size limit to 1 byte, not 0, so a
`core_pattern` that pipes to apport or systemd-coredump no longer gets the
program's memory (it did, though the call's docs promised no core could
hold a secret). The program can no longer read its own
`/proc/self/environ` or `/proc/self/auxv`, and other processes of its
user can no longer trace it or read its private /proc files.

Not loud: ☑️ the change is in what one existing call does at run time, a
security fix of what its docs already promised; no compile error can tell
a program that relies on reading /proc/self/environ, or on being traced,
after the call (lsc-coredump-fix, Nov 13).

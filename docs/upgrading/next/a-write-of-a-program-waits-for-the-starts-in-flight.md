---
kind: behaviour
fix: none
pr: 41054
---

# A program the process just wrote is never "Text file busy" for a child's exec: a start's child closes what it does not keep before its exec, and a write of a program waits for the starts in flight

1. What changed.
   1. On Linux, a process start's child now closes every descriptor
      above 2 that it does not keep (the descriptors the start places:
      file actions, `secret_fd:`, `pipes:`, `image:`'s memfd) with
      close_range(2) just before its execve, instead of leaving them to
      the exec's close-on-exec pass.
   2. On Linux, a write that leaves a program behind waits, after
      closing the file and before returning, until every process start
      whose clone began before then has closed those descriptors and
      executed, or has failed and been reaped: `fs.writeText`,
      `fs.writeBytes` and `fs.appendText` with an executable `mode:` or
      over a file whose own mode is executable, `fs.writeAtomic` with an
      executable `mode:`, `fs.copyFile` of an executable file,
      `fs.clone` of one, `fs.chmod` of a regular file to an executable mode, and the close
      of a write handle (`fs.open(..., write: true)`, a directory
      handle's `open`) on an executable file, also when another handle's
      lock on the file holds that close back: the wait then runs when the
      descriptor finally closes, as the file's last lock goes. A start
      never waits on a write.
   3. Before, a child cloned while the program had the file open for
      writing held a copy of that descriptor until its exec's own
      close-on-exec pass, which the kernel runs after it has already let
      the starting thread go, and Linux refuses to execute a file any
      process holds open for writing. A child's exec of the new program
      (a shell's `exec "$bin"`, a hook runner, `make`) then failed with
      ETXTBSY (exit 126). `proc.start`'s own exec already retried; a
      child's could not be retried. Go's `syscall.ForkLock` does not
      prevent this (Go's issue 22315 is the same race, still open there).
2. What they see. A program that writes a script and runs it while other
   tasks start processes no longer sees "Text file busy". Such a write
   returns a few tens of microseconds later when starts are in flight;
   with none it returns at once.
3. Who it hits. Timing, and two lines on stderr where the wait cannot
   help (items 3.2 and 3.3): no answer changes.
   1. Each `fs.writeText`, `fs.writeBytes` and `fs.appendText` without
      an executable `mode:`, and each close of a write handle, makes one
      more system call on Linux (an fstat, to see whether the file is a
      program); measured in the pull request's description.
   2. The wait is bounded: after about one second of waiting (a start
      whose child is stopped, traced or blocked on a hung mount before
      its exec) the write returns anyway, and only that stuck child can
      still make an exec of the program fail with ETXTBSY. The first such
      write in a process says so on stderr, once: "lsc: a write of a
      program stopped waiting after 1 s for a start whose child may hold
      it open (ETXTBSY)".
   3. On a kernel without close_range (Linux before 5.9) or where a
      seccomp policy refuses it, the child leaves its descriptors to the
      exec as before, and a short window remains in which a child's exec
      of a just-written program can still meet ETXTBSY. The first such
      start in a process says so on stderr, once: "lsc: a start's child
      could not close_range what it does not keep; it holds those files
      until its exec (ETXTBSY)".
   4. A start on Linux now waits while its child closes the
      descriptors it inherited (item 1.1); before, the exec closed them
      after letting the starting thread go. Each close runs the file's
      flush, so a file this process holds open for writing on NFS is
      written back, and each FUSE file costs a FLUSH request, before the
      start returns; a hung NFS or FUSE server can hold the start itself.
      With local files the cost is measured in the pull request's
      description.
   5. A start whose child is killed before it closes the descriptors it
      does not keep (a SIGKILL from another process, the OOM killer,
      during its steps before the exec) returns only once that child has
      ended and its descriptors are closed, instead of as soon as it let
      go of the program's memory; the child is left for the usual reaping
      (`wait()`, `proc.output`).
   6. On macOS nothing changes.
4. What to do.
   1. Workarounds for the program's own writes can go: writing a program
      through a child (`/bin/cat > file`) or retrying a child's exec on
      exit 126, after `fs.writeText`, `fs.writeBytes`, `fs.appendText`,
      `fs.writeAtomic`, `fs.copyFile`, `fs.clone`, `fs.chmod` or a write
      handle's
      close.
   2. Keep a retry where another process writes the program, or where
      the program itself still holds it open for writing through a handle
      while a child execs it: Linux refuses that exec whatever the
      runtime does.

## Behaviour change

On Linux a start's child closes the descriptors it does not keep before
its exec, and a write that leaves a file executable, `fs.chmod` to an
executable mode and a write handle's close on an executable file wait for
the process starts already in flight (next release), so a child's exec of
that file is not refused with ETXTBSY. A file held open through a handle
while a child execs it is still ETXTBSY, by Linux's rule.

Not loud: ☑️ only timing changes, and two lines on stderr where the wait cannot help (items 3.2 and 3.3, each at most once a process), which no compile error can see.

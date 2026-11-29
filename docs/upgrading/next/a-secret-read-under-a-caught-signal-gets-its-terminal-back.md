---
kind: behaviour
fix: none
pr: 8329
---

# A secret read under a signal the cleanup thread catches gets its terminal back, and its ^C no longer returns "interrupted"

The stdio-routes part of scrub-on-write, with scrub-on-write switched off.

1. What changed. A hosted program without the signals capability starts
   the cleanup catcher when it registers cleanups, or when it is
   scheduled with scrub-on-write enabled; inherited ignored signals
   remain ignored, and a terminal child temporarily overrides SIGINT.
   With the switch off, that is a program that registers a cleanup
   (`fs.removeOnExit`, `p.stopOnExit()`). In such a program (items 3
   and 4 hold in any native program):
   1. A SIGHUP, SIGINT or SIGTERM that the cleanup thread catches while
      `stdio.readSecret` has the terminal's echo and canonical input off
      now puts the terminal's settings back before the cleanups run and
      the signal ends the program. Before, the program ended with echo
      off, and the shell needed `stty sane` or `reset`. A read that
      observes the ending mark under the terminal lock never applies quiet
      settings and waits for termination; one that applied them before
      the mark has them taken off by that restore, since the cleanup
      thread always waits for the lock.
   2. When a typed ^C sends SIGINT to the cleanup catcher, readSecret
      waits for termination instead of returning interrupted; an ignored
      SIGINT still leaves the program running. Before, it returned an
      `IoError` "interrupted", and the program could write it, or act on
      it, before the signal ended it. Beside a `terminal:` child, whose
      life sets SIGINT to ignore, or where SIGINT was inherited ignored,
      nothing ends the program, and the read still returns "interrupted",
      as before.
   3. A secret read whose program is in a background process group when
      a SIGHUP, SIGINT, SIGQUIT or SIGTERM at its default action, or a
      fatal stop, puts the terminal's settings back is no longer stopped
      there by SIGTTOU: the settings go back and the program ends. Before,
      it stopped until a SIGCONT. This holds in any native program, not
      only one that registers a cleanup; on macOS x86_64, only the read's own
      signal handler is covered, and a fatal stop's restore is as before.
   4. A secret read whose terminal settings can't be put back at its end,
      by an error other than EINTR (such as EIO from a terminal that has
      hung up), now fails with `OtherIoError("I/O failed")` instead of its
      usual result (its line, "end of input", "interrupted", or a too-long
      or not-UTF-8 error): the line is wiped, no newline is written, and a
      ^C or ^\ that ended it sends no SIGINT or SIGQUIT. Its slot is
      freed, so later `stdio.readSecret` calls and `proc.exec` work, but
      the settings it could not put back are kept: the next secret read
      restores those, not the terminal's current ones; `proc.exec` tries
      the restore again before the new program starts, and goes ahead if
      that fails too; and a fatal stop or one of the read's signals tries
      the restore again. Before, the read went on as if the settings were
      back, and `proc.exec` gave the new program the quiet terminal. This
      holds in any native program. These restoration-failure guarantees
      apply to native targets. Node currently does not report restoration
      failure.
2. What to do. Nothing in code. A program with a cleanup that handled
   "interrupted" from `readSecret` no longer runs that code at a ^C:
   when SIGINT reaches the cleanup catcher, readSecret waits for
   termination instead of returning interrupted; an ignored or captured
   SIGINT can still leave the program running. To keep running after a
   ^C, hold `signals`, whose capture takes the signal as an event, as
   before.

## Behaviour change

In a program that registers a cleanup and does not hold `signals`
(next release; scrub-on-write's unit 3c, switched off): when the cleanup
catcher handles SIGHUP, SIGINT or SIGTERM during readSecret, it restores
the saved terminal settings before running cleanups and terminating;
inherited ignored signals remain ignored. Before, the program ended with
the read's settings still on the terminal. When a typed ^C sends SIGINT
to the cleanup catcher, readSecret waits for termination instead of
returning interrupted; an ignored SIGINT still leaves the program
running. Such a program ends by the signal (130 in a shell) once its
cleanups have run, and no longer gets `IoError` "interrupted" to write
first. Beside a `terminal:` child,
whose life ignores SIGINT, the read still returns "interrupted". A
program that wants to run on after a ^C holds `signals`, as before. A
secret read whose program is in a background process group when a
SIGHUP, SIGINT, SIGQUIT or SIGTERM at its default action, or a fatal
stop, puts the terminal's settings back is no longer stopped there by
SIGTTOU: the settings go back and the program ends. Before, it stopped
until a SIGCONT. On macOS x86_64 a fatal stop's restore is as before;
the read's own signal handler is covered there too. In any native
program (Node currently does not report restoration failure), a
secret read whose terminal settings can't be put back at its end, by an
error other than EINTR (such as EIO from a terminal that has hung up),
now fails with `OtherIoError("I/O failed")` instead of its usual result
(its line, "end of input", "interrupted", or a too-long or not-UTF-8
error): the line is wiped, no newline is written, and no SIGINT or
SIGQUIT is sent for a ^C or ^\ that ended it; its slot is freed, so
later reads and `proc.exec` work, and the next secret read restores the
kept settings, not the terminal's current ones, as does `proc.exec`
before the new program starts (going ahead if that fails too). Before,
the read went on as if the settings were back.

Not loud: ☑️ what changes is the terminal's state after a signal ends
the program and whether a read returns before that end, which depend on
a signal from the terminal or another process at run time, which no
program's source names; the calls and their types are as before
(Nov 15). The same holds for a
restore that fails: whether the terminal's TCSETS fails depends on the
terminal at run time (a hang-up), not on the source, and the read's
result type already holds `IoError`, so no compile error or `lsc fix`
migration can mark the places it shows (Nov 16).

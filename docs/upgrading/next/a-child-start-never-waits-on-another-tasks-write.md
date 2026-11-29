---
kind: behaviour
fix: none
pr: 14059
---

# Natively, a child's start no longer waits for another task's `log.out` or print to standard output or standard error

From a red in a downstream project's host drain test, whose host could
not start its watchdog's kill child while another task's write blocked.

1. What changed. Since scrub-on-write came on (Nov 19), a native
   `proc.start` released the held partial lines of standard output and
   standard error first. To do that it waited for each descriptor's print
   mutex, as long as another task's write held it. A `log.out` or print
   holds that mutex while it writes, so one blocked on a full pipe nobody
   reads held it for good, and a `proc.start` in any other task waited
   with it. Now the start takes each mutex with one try. A descriptor
   whose mutex is free is released as before. One whose mutex another
   task holds is left to that task, as with scrub-on-write off
   (runtime/stdio-status.lsc, `releaseForStart`). A Stream write that
   waits for room leaves the mutex free between its attempts, so a start
   can still wait to pay what the scrub owes for that write; that case
   is a follow-up of this change.
2. What they see. A `proc.start` returns while another task's `log.out`
   or print to standard output or standard error is blocked, as it did
   before Nov 19. A partial line held on a descriptor whose mutex another
   task held at the start goes out with that task's next line end, a
   later release or the exit, so it may follow the child's own output on
   that descriptor.
3. What to do. Nothing. A program that needs its partial line ahead of
   a child's output, while other tasks write the same descriptor, ends
   the line before it starts the child: a finished line is never held.

## Behaviour change

Natively, a `proc.start` no longer waits for another task's `log.out` or
print to standard output or standard error (next release).
Since scrub-on-write came on, a start waited for each
descriptor's print mutex so it could release that descriptor's held
partial line first, and a print blocked on a full pipe nobody reads held
the start with it. Now a descriptor whose mutex another task holds at
the start is left to that task, and its held partial line may follow the
child's output. A descriptor whose mutex is free is released as before.

Not loud: ☑️ whether another task holds a descriptor's mutex at the
moment of a start depends on timing at run time, which no compile error
can see, and nothing a program computes changes but the order of a held
partial line against a child's output on that descriptor (the maintainers' call, Nov 20).

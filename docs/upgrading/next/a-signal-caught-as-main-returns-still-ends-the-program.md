---
kind: behaviour
fix: none
pr: 15840
---

# A SIGHUP, SIGINT or SIGTERM caught as main returns still ends the program by it, not with main's status

From a language-team flake check (Nov 21 2026), for the language team lead.

1. What changed. A program whose cleanup thread catches SIGHUP, SIGINT
   and SIGTERM catches them when it registers a cleanup
   (`fs.removeOnExit`, `p.stopOnExit()`), and with scrub-on-write once
   the thread starts. In such a program, a signal that came just before
   main's exit could lose to that exit. main's exit and the cleanup
   thread both claim the list of cleanups. When main claimed it first,
   the program ended with main's status, usually 0, and the signal's end
   was lost. Now main's exit leaves the list to the cleanup thread when a
   caught signal is on its way to it, and the signal ends the program.
   "On its way" means the handler has run for it, or, on Linux, it is
   pending in the kernel at that thread's handler. A program with
   SIGINT at its default action has always ended by a SIGINT that came
   before it ended.
2. What they see. A ^C, or a `kill -INT`, that lands as such a program
   returns: before, it sometimes exited 0; now it ends by SIGINT, and the
   shell shows 130. The same holds for SIGHUP (129) and SIGTERM (143).
   A signal seen only as pending is waited for until 5 s have passed on
   the monotonic clock: one sent to main's thread alone (tgkill), which
   the cleanup thread can never take, delays the end by those 5 s, and the
   program then runs its cleanups and ends with main's status, as before.
   Known limits, where it can still end with main's status:
   1. On Linux, a signal the kernel has handed to the cleanup thread whose
      handler has not yet run its first store, a few instructions.
   2. On macOS, a signal still pending on the cleanup thread, which main
      can't see there.
3. Who it hits. A caller that reads the status of a program it stopped. A
   `for f in ...; do prog "$f"; done` loop in bash now stops at a ^C that
   lands as one program ends, where before the child's 0 kept the loop
   going. `set -e` scripts and `make` see 130 too.
4. What to do. Nothing in code. A test that sends a program SIGINT and
   expects status 0 from a run that had already finished its work now
   gets 130. Expect the signal's status, or send the signal only once the
   program has ended.

## Behaviour change

A SIGHUP, SIGINT or SIGTERM that the cleanup thread caught just before
main's exit now ends the program by that signal (status 130 for ^C), not
with main's status. Before, main's exit could claim the cleanup list
first and end the program 0, so a shell loop or a `set -e` script went on
past a ^C. The window that remains is the moment between the kernel
handing the signal to the cleanup thread and its handler's first store,
and on macOS any time the signal is still pending on that thread.

Not loud: ☑️ whether a signal lands before main's exit is a matter of
timing at run time, which no compile error can see, and a program that
caught the signal had already been asked to end (the flake check, Nov 21
2026, the language team lead's call).

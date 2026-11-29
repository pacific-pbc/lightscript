---
kind: behaviour
fix: none
pr: 24632
---

# Natively, `proc.start` tries an exec that met ETXTBSY again, for about half a second

From test_secretrunpin's flakes on CI (Nov 24 and 25 2026): a shim it
had just written failed to start with "text file busy (ETXTBSY)".

1. What changed. Linux refuses to execute a file that any process holds
   open for writing (ETXTBSY). A file a program has just written and
   closed can still be held that way for a moment: a child that another
   task's start cloned while the file was open keeps a copy of the
   descriptor until its own execve closes it. A native start whose exec
   met ETXTBSY failed at once. Now it tries again, up to 12 times, 1, 2,
   4 ... 64 ms apart, about 0.45 s in all (runtime/processes.lsc,
   `busyTries`), and `tied:` starts do the same.
2. What they see. A start of a file just written succeeds where it
   sometimes failed with ETXTBSY. A start of a file that stays open for
   writing (another process is writing it) still fails with the same
   error, about 0.45 s later than before, and its task waits that long;
   a `within` deadline does not cut the pause short. On node a start
   still tries once. macOS executes a file open for writing, so nothing
   changes there.
3. What to do. Nothing. A program with its own ETXTBSY retry around a
   start keeps working; its retries now come on top of the runtime's, so
   each of its tries can take up to about 0.45 s, and it can drop its
   own loop once it builds with this release (a host picker's tests, a
   camera runner and tests/compiler_lsc2_build_cache.rs's `output_of`
   have such loops).

## Behaviour change

Natively, `proc.start` tries an exec that met ETXTBSY again, for about
half a second (next release). A start of a file a program has
just written no longer fails when another task's child briefly holds it
open for writing; a file that stays open for writing still fails with
ETXTBSY, about 0.45 s later. tests/proc_start_busy.rs holds it.

Not loud: ☑️ whether an exec meets ETXTBSY depends on which process holds
the file open for writing at that moment, which no compile error can see;
the same call succeeds where it sometimes failed (the process-wait team, on
the language team's ask for the fix, Nov 25 2026).

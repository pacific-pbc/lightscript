---
kind: break
fix: none
pr: 30807
---

# Method names of a process, listener, lock, channel and task are built in for a default: `tryWait`, `killGroup`, `killTree`, `waitTree`, `stopOnExit`, `resizePty`, `groupSize`, `port`, `readText`, `writeText`, `trySend`, `tryReceive`, `cancel`

1. What changed. A call by a name that some built-in type has as a method
   never fills a program method's default (L1). That
   check read the methods of the types with a menu and the built-in-first
   ones, so it missed these methods of the types that have no menu: a
   process's `tryWait`, `killGroup`, `killTree`, `waitTree`, `stopOnExit`,
   `resizePty` and `groupSize`, a listener's `port`, a file lock's
   `readText` and `writeText`, a channel's `trySend` and `tryReceive`, and
   a task's or a cleanup's `cancel`. It reads the methods of those types
   now, so the names count as built in too.
2. What they see.

   ```
   main.lsc:23:10: error: `.cancel` leaves out `reason`, whose default this call cannot get: a built-in method is named `cancel` too; write `reason:`
   ```

3. What to write. A program's own method of one of these names, called
   with a parameter that has a default left out: write the left-out
   argument with its label, call it in a receiver block, or rename the
   method.
4. No call that compiles today does anything different: each one above is
   now a compile error, as the same call of `remove` or `list` already
   was.

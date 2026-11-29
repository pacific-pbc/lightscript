---
kind: behaviour
fix: none
pr: 9967
---

# lsc's diagnostics log never rotates an empty log, so `LSC_DIAGNOSTICS_LOG_MAX_BYTES=0` keeps `.1`

From a review of the diagnostics log change.

1. What changed. lsc2 rotates its diagnostics log
   (docs/a2-diagnostics-log.md) only when the log is not empty: an empty
   log accepts the next write even when LSC_DIAGNOSTICS_LOG_MAX_BYTES=0;
   rotation requires a nonempty log. Before, a limit of 0 renamed an
   empty log over `<path>.1` before the write, so the archive was lost.
   lsc2 also now rotates under the lock of `<path>.lock`, a file it makes
   beside the log with mode 0644 reduced by the process umask.
2. What they see. With `LSC_DIAGNOSTICS_LOG_MAX_BYTES=0`, an empty log
   and a `.1` holding `arch`, the first command's record goes to the log
   and `.1` still holds `arch`; the second command's record rotates the
   first's to `.1`. A file `<path>.lock` sits beside the log.
3. Who it hits. Only a test or a user that sets the limit to 0 and counts
   on an empty log being rotated: a search of this repo finds none (the
   variable is for tests, docs/a2-diagnostics-log.md, "Rotation"). A
   script that lists the log's folder sees the lock file.
4. What to do. Nothing.

## Behaviour change

lsc2's diagnostics log no longer rotates an empty log: an empty log
accepts the next write even when LSC_DIAGNOSTICS_LOG_MAX_BYTES=0, and
rotation requires a nonempty log (next release). A limit of 0
renamed an empty log over `<path>.1` before, losing it. Rotation now
takes the lock of `<path>.lock`, created beside the log with mode 0644
reduced by the process umask.

Not loud: ☑️ it changes what a local review log holds at a test-only
limit, at run time, which no compile error can see, and the log never
changes a command's output or status.

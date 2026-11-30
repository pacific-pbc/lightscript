---
kind: behaviour
fix: none
pr: 36339
---

# A plain log call's line that `log.into` can't send fails the run, with a note

1. What changed. Under `log.into(out, err)`, a line from a plain log
   call (`log.info(x)`, `log.warn(x)`, `log.error(x)` or a plain
   `log.debug(x)`) that its channel can't take, because the channel is
   full or closed, is lost as before. The program still goes on. After
   `main`, an otherwise-zero exit status is now 1, with one note on
   standard error that counts the lost lines by cause. A status `main`
   gives, and a failed write of standard output or standard error, win
   as before. A waited write (`_ <= log.out(x)` and the rest) still gets
   its `IoError` and records nothing. Native and node agree.
2. What they see:

   ```
   log.into: 3 log lines lost: channel full; 1 log line lost: channel closed
   ```

3. Who it hits. A program or test that captures more plain log lines
   than its channel holds, or writes to a closed capture channel. The
   plain calls are new in the last few releases, and a search of this
   repo finds no such capture.
4. What to do. Give the capture room for every line it should hold, as
   `testing.logCapture(capacity: n)`, or drain it while the callee runs.

## Behaviour change

Under `log.into`, a plain log call's line that a full or closed channel
can't take now makes an otherwise-zero exit status 1, with a note on
standard error counting the lines lost by cause, where the line was
dropped with no record before.

Not loud: ☑️ whether a channel has room is a run-time fact that no
compile error can see; the note at the end names the cause and the
count.

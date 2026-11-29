---
kind: behaviour
fix: none
pr: 9918
---

# A `tied:` start whose tie thread can't be made names `tied:` and the cause, not a bare "I/O failed"

From the security read of the `proc.start(tied:)` change, finding 1.

1. What changed. On Linux, the first `proc.start(..., tied: true)` makes
   the program's tie thread. When the thread can't be made (as at the
   thread or memory limit), the start's `IoError` had the message "I/O
   failed", naming neither `tied:` nor the cause. Its message is now
   `proc.start "<path>": tied: this program could not start its tie
   thread, for example at its thread or memory limit`. The tie thread
   no longer has pipes (follow-up (a) of that fix). A first tied
   start that failed only because its tie pipes could not be opened can
   now succeed at the same descriptor limit as an untied start.

   The start keeps its error number's kind, as before, and still starts
   nothing.
2. What they see. A program at its thread limit whose tied start failed
   printed `I/O failed`; it now prints the message above. One with too
   few free descriptors for the four pipe ends the tie thread used to
   need, whose first tied start failed with `I/O failed` where an untied
   start succeeded, now starts the child.
3. Who it hits. This affects programs that inspect tied-start error
   messages or run first tied starts near their open-file limit. A
   search of this repo finds none; `tied:` itself is new in the same
   release (docs/upgrading/next/proc-start-tied.md).
4. What to do. Test the error's kind, or `e is IoError`, not its text.

## Behaviour change

A `tied:` start on Linux whose tie thread can't be made fails with a
message naming `tied:` and the thread, not the bare "I/O failed". A
first tied start that failed only because its tie pipes could not be
opened can now succeed at the same descriptor limit as an otherwise
equivalent untied start (next release). The error's kind is unchanged, and a failed start starts
nothing, as before.

Not loud: ☑️ the changed error text and descriptor requirement depend on
run-time resource limits, which a compile error cannot determine (a reviewer
asked for this entry).

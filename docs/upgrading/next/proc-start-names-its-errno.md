---
kind: behaviour
fix: none
pr: 22828
---

# `proc.start` and `proc.exec` name the error number when no fixable cause applies

1. What changed. A `proc.start` or `proc.exec` that failed for a cause the
   program can't fix gave `"I/O failed"`. It now names the path and the
   error, as the fixable causes already did: `proc.start "<path>": text file
   busy (ETXTBSY)`. The words come from a short table (ETXTBSY, ENOEXEC,
   E2BIG, ENOMEM, EMFILE, ENFILE, EPERM, EISDIR, EIO), and any other number
   reads `": errno <n>`. Native and node give the same text, except under
   node's permission model where node cannot stat the file or `cwd:`, which
   stays "I/O failed"; `proc.exec`, native only, names itself: `proc.exec
   "<path>": ...`.
2. What they see. Where it said:

   ```
   I/O failed
   ```

   it now says, for a script still open for writing:

   ```
   proc.start "/tmp/run.sh": text file busy (ETXTBSY)
   ```

3. Who it hits. A program that compares the `message` of a failed
   `proc.start` or `proc.exec` with `"I/O failed"`. The kind (`OtherIoError`,
   or the kind the number had)
   is unchanged.
4. What to do. Match on the error's kind, not its message.

## Behaviour change

A `proc.start` or `proc.exec` that fails for a cause the program can't fix
now names the path and the error number, as `proc.start "<path>": text file busy
(ETXTBSY)`, where it said `I/O failed`. The error's
kind is unchanged.

Not loud: ☑️ the message is text a program reads at run time, which no
compile error can see, and the kind a program should match on is unchanged
(the maintainers' ask, Nov 24).

---
kind: behaviour
fix: none
pr: 22989
---

# A bare "I/O failed" now names its error number, and seven take a kind

1. What changed. Where an `fs` call failed with an error number the
   runtime gave no kind, its message was a bare `"I/O failed"` and its
   kind `OtherIoError`. It now names the number, words first: `"I/O
   failed: no space left on device (ENOSPC)"`, from a table of about 40
   in Linux's and macOS's numbers, or `"I/O failed: errno <n>"` for any
   other. Native and node give the same text. The words are the ones
   `ioMessageKinds` already uses, so seven of these errors take the kind
   that text has everywhere else:
   - EINVAL: `InvalidError`
   - EPIPE and ECONNRESET: `ClosedError`
   - ELOOP: `IsLinkError`
   - ETIMEDOUT: `TimedOutError`
   - ECONNREFUSED: `RefusedError`
   - EADDRINUSE: `AddressInUseError`

   The rest stay `OtherIoError`. `fs.removeTree` and file and directory
   handles name theirs the same way, and so does a real EIO, "I/O failed:
   input/output error (EIO)". A refusal of the runtime's own with no error
   number, such as a write that wrote nothing, stays a bare `"I/O failed"`.
   Sockets, streams, `log` and `random` calls, process calls (a signal, a
   tree's kill or wait, a read of a child's `stdin` or a write of its
   `stdout`, EBADF) and the note a failed write of standard output leaves
   at exit name theirs too, as "I/O
   failed: no space left on device (ENOSPC)" (docs/reference.md,
   "Built-in errors").
2. What they see. Where a folder renamed into itself said:

   ```
   I/O failed
   ```

   as an `OtherIoError`, it now says, as an `InvalidError`:

   ```
   I/O failed: invalid argument (EINVAL)
   ```

3. Who it hits.
   - A program that compares such an error's `message` with `"I/O
     failed"`.
   - A program that tests for `OtherIoError` where one of the seven
     errnos above now gives its own member.
4. What to do. Match on the member the error now has, such as
   `InvalidError`, or on `IoError` for any failure. Don't match on the
   message.

## Behaviour change

A file call that failed with an error number the runtime gave no kind now
says which, as "I/O failed: invalid argument (EINVAL)", where it said a
bare "I/O failed" (a follow-up, stage 2). For EINVAL, EPIPE,
ECONNRESET, ELOOP, ETIMEDOUT, ECONNREFUSED and EADDRINUSE, the error's
member is now the one that text has elsewhere, not `OtherIoError`
(the language team lead's call, Nov 24).

Not loud: ☑️ the message is text a program reads at run time, which no
compile error can see. The seven member changes are to more specific
members of the same `IoError` family, so `is IoError` still holds.
Neither form has been in a release: both merged after the last one.

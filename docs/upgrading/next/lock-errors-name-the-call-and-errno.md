---
kind: behaviour
fix: none
pr: 19416
---

# A lock that fails with an errno no kind names says the call, the path and the errno

From a CI mirror lock that failed with a bare "I/O failed" on our CI host.

1. What changed. `fs.lock` and `fs.tryLock`, run natively, used to say only
   "I/O failed" when the lock file's open, a folder's open on the walk to it
   (with no `fs.under` narrowing), its fstat or its flock failed with an
   errno that no `IoError` member names, such as EMFILE. Now they say
   "I/O failed: <call> <path>: <errno's words>", as "I/O failed: open
   /srv/x/lock: too many open files (EMFILE)", where the call is `open`,
   `fstat` or `flock`, the path is the lock file's checked path, and the
   words are those a socket's failure uses for the errno, or "errno <n>"
   where there are none.
2. What stays the same. The member is still `OtherIoError`, and every other
   lock error keeps its text.
3. What to do. Nothing, unless code compares such an error's message to
   "I/O failed" exactly: match on the member (`is OtherIoError`) or on
   `message.startsWith("I/O failed")` instead.

## Behaviour change

`fs.lock` and `fs.tryLock`, run natively, say which call failed, on which
path, and the errno's words when a lock file's open, a folder's open on
the walk to it, its fstat or its flock fails with an errno no `IoError`
member names, as "I/O failed: open /srv/x/lock: too many open files
(EMFILE)", in place of a bare "I/O failed". The member is still
`OtherIoError`.

Not loud: ☑️ only an error's message text changes, which no compile error
can see; code that matches on the member is unaffected, and only code that
compares such a message to "I/O failed" exactly reads it differently
(the language team's ask, Nov 23 2026).

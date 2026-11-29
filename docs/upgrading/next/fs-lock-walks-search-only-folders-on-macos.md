---
kind: behaviour
fix: none
pr: 8629
---

# On macOS, `fs.lock` and `fs.tryLock` walk folders they may only search

1. What changed. To open a lock file, the runtime walks its folder from
   `/`, one folder at a time (docs/file-lock.md). On macOS it opened each
   folder to read, so a folder above the lock file that the program may
   search but not list refused the lock with `permission denied`: one of
   mode 0111, or one a sandbox lets the program stat but not read, as
   a Mac CI host's run profile did with every folder above a run's own
   but `/` until interim grants. It now opens each with
   `O_SEARCH`, as Linux's walk (`O_PATH`) and `fs.open`'s walk on both
   already did, so such a lock is taken.
2. Who it hits. A macOS program that took a lock under such a folder got
   `permission denied` and now gets the lock. Through a capability with a
   narrowing, such as `fs.under(dir)`, that error was a `SandboxError`;
   through one with none, a `PermissionError`. One refusal changes its
   member: when the lock file's own folder may be listed but not searched
   (mode 0600, say), the refusal now comes from the walk's open of that
   folder, not the lock file's own open, so through a narrowing it is a
   `SandboxError` where it was a `PermissionError`. Its message is still
   `permission denied`, and through a capability with no narrowing it is
   still a `PermissionError`. A folder higher up that may not be searched
   gives the same error as before.
3. What to do. Nothing, unless a macOS program locks through a narrowing
   and handles a `PermissionError` apart from a `SandboxError`: there,
   handle both.

## Behaviour change

On macOS, `fs.lock` and `fs.tryLock` take a lock under a folder that may
be searched but not listed, where they gave `permission denied`. Through a
capability with a narrowing, a lock whose own folder may be listed but not
searched is refused with a `SandboxError` where it was a
`PermissionError`; the message, `permission denied`, is the same.

Not loud: ☑️ whether a folder may be listed or searched is a run-time fact
no compile error can reach; the change turns one refusal into the lock the
call asked for, and moves one other refusal, under a narrowing, from
`PermissionError` to `SandboxError` with the same message
(the Mac build lead, Nov 15; the member change from a reviewer's
finding, accepted by the CI speed lead, Nov 19).

---
kind: behaviour
fix: none
pr: 11923
---

# Paths under a directory a sandbox refuses to state now resolve

From a change for programs run as children of a larger application.

1. What changed. Native builds resolve a path name by name, stating each
   one. A macOS sandbox profile that gives a directory no read rule, as
   our Mac CI's profile does /dev, refuses that state (EPERM) while it
   still lets the directory be searched and the names under it be
   opened. Every path under such a directory was "permission denied",
   the allowed ones too (`/dev/null`, `/dev/fd/0`). Now a refused name
   that one open shows is a plain directory, with no link anywhere on
   its path, is walked through; any other refused name keeps its error.
   Linux behaves the same where a seccomp filter or a security module
   refuses the state. Nothing changes where the state succeeds, so
   outside such a sandbox nothing changes.
2. What they see, under that Mac CI profile:

   ```
   fs.readBytes("/dev/null")
     before: IoError "permission denied"
     now:    0 bytes
   fs.info("/dev/fd/0"), standard input a pipe
     before: IoError "permission denied"
     now:    the pipe's FileInfo
   fs.info("/dev")
     before and now: IoError "permission denied" (the profile refuses it)
   ```
3. Who it hits. Programs run under that Mac CI profile, or another
   sandbox profile that refuses a directory's status, that read allowed
   paths under it: that Mac CI's own test runs, which found it.
4. What to do. Nothing: the allowed paths now read as the profile allows.

## Behaviour change

Native builds now resolve a path under a directory whose status a sandbox
refuses (EPERM), as our Mac CI's profile does /dev, when that directory is a
plain directory with no link on its path; such paths, `/dev/null` and
`/dev/fd/0` included, were "permission denied" (next release;
this entry's item 1).

Not loud: ☑️ the change is in the result of a call that compiles and runs
unchanged, decided by a sandbox at run time, which no compile error can
see; the old answer refused what the sandbox allows (devpath, Nov 18,
a bugfix).

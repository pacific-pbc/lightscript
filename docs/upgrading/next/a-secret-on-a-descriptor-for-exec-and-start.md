---
kind: new
fix: none
pr: 11925
---

# A secret on a descriptor for `proc.exec` and `proc.start`

1. What changed. `proc.exec` and `proc.start` take `secret: key,
   secret_fd: 9`: the new program gets the Bytes `key` on its
   descriptor 9 (any of 3 to 9), the read end of a pipe that holds them
   whole, then end of file, so a key reaches a program such as `sh
   run.sh` that reads `<&9` without being in its arguments, its
   environment or a file (docs/reference.md, "Processes", items 1.12 and
   11). Before, no LightScript program could hand a child or an exec'd
   program a descriptor above 2. `key` is Bytes, as `keychain.get`
   gives it; a `Secret<Bytes>` goes in as `secret: key.reveal()`,
   written in the call, so a search for `reveal` finds it.
2. What they see. Every other descriptor above 2 still closes at the
   start or the exec. The two labels go together; a literal `secret_fd:` outside 3..9 is a compile error, and
   more than 4096 bytes, or a descriptor known only at run time outside
   3..9, an `InvalidError` that starts nothing and never shows the
   bytes. `proc.exec` also refuses, with an `InvalidError`, a
   `secret_fd:` this program holds open itself, rather than close it
   (a start under way in another task may hold it for a moment; try
   again). The runtime's own long-lived descriptors (its readiness set,
   wake, signal and cleanup pipes, saved copies of 0 to 2, /dev/null)
   now move to 10 or above when duplication succeeds. If it fails,
   for example when no free number there is below the descriptor limit,
   they stay above 2 and can still occupy 3 to 9. A program's own files
   and sockets can take the low numbers this frees (`proc.files` shows
   the changed numbers).
   `--target node` refuses `proc.start` with `secret:`, as it
   refuses `proc.exec` itself.
3. Who it hits. The labels are new. Existing programs that inspect
   descriptor numbers can see different ones, as described below.
   A misnamed label such as
   `pass_fds:` now says to write `secret:`, and `proc.start`'s list of
   labels in its errors names the two.
4. What to do. Nothing. A program that wrote a key to a temporary file,
   or passed it in the environment, for a child to read can pass it as
   `secret:` instead.

## Behaviour change

The runtime moves its own long-lived descriptors to 10 or above when it
can, leaving lower numbers available to a program's files and sockets.
Existing programs that inspect `proc.files` or assume those numbers can
see different numbers without changing their source. Use the returned
handles rather than assuming a descriptor number; no migration rewrites
these assumptions.

Not loud: ☑️ descriptor allocation depends on the operating system and
which descriptors are open at run time, so no compile error can identify
an assumption about their numbers. Moving runtime descriptors keeps an
exec's secret destination available after stdio or an await.

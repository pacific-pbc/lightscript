---
kind: new
fix: none
pr: 5085
---

# `proc.sessionOf(pid)` reads a process's session

1. What is new (`lsc doc processes`): `proc.sessionOf(pid)` is the id of
   the session that process `pid` belongs to, by getsid(2), as
   `int | IoError`. A pid that no process has gives
   `NotFoundError("not found")`. It does not wait, signals nothing, and
   is allowed under a `proc.only` narrowing, as `proc.alive` is. It is
   native only: `--target node` refuses it at compile time, since node
   has no getsid. macOS's ps prints every session as 0, so this is how a
   program there finds the processes left in a session it started with
   `session: true`.
2. What they see. Nothing that compiled changes: `proc.sessionOf` was
   "unknown capability operation". A local or parameter named `proc`
   still hides the capability, so its own method of that name is still
   the one called.
3. Who it hits. No one.

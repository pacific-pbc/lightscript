---
kind: break
fix: lsc fix
pr: 10183
---

# `n <= p.groupSize()` counts the members of a child's process group that have not ended

1. What is new (docs/reference.md, "Handles"):
   `n <= p.groupSize()` on a `Process` started with `group: true` or
   `session: true` gives how many processes of the group it leads have
   not ended, as `int | IoError`. Zombies are not counted, the exited
   leader's included, so it is 0 once the group is empty. It is
   best-effort: a member that forks and exits while it scans can be
   missed, so a 0 means "no member seen", not proof. A stop can send
   TERM, wait while `p.groupSize()` is above 0 up to its grace, and then
   send `p.killGroup(force: true)` whatever the count. The leader stays a zombie while `p` is held, so the
   group's id names that group alone. It needs no capability. A child
   started without `group:`, `session:` or `pty:`, or with `detach: true` (its
   new session is a group, but not one the program holds), gives
   `UnsupportedError`; so does a `/proc` mounted with `hidepid=` (other than `0` or `off`, unless the mode is `1`, `2`, `noaccess` or `invisible` and the program, under the full identity gid_map (`0 0 4294967295`) or none at all (a kernel without user namespaces), holds the mount's `gid=` group, 0 when none is named, as its filesystem group or a supplementary one), one
   of another PID namespace, or a `/proc` whose mount on top can't be
   told from mountinfo, never a short count. On `--target node`
   it is a compile error.
2. Who it hits. A program with its own function `groupSize` that takes
   a `Process`, in scope (its own or imported), called as
   `p.groupSize()`: `groupSize` is now a built-in method, which wins, so
   a method call that reached your own `groupSize` function is now a
   compile error naming both (docs/reference.md, "Methods and your own
   functions"). Write the plain call `groupSize(p)` to keep calling
   yours; `lsc fix` writes it so (rule `own-group-size`), and the
   error says so. No earlier lsc had the method, so every such call
   written until now reached your function, and the rewrite is no
   guess. The repository and our downstream projects have no such function. Every
   other program is unchanged: `groupSize` was an unknown method of a
   `Process`.

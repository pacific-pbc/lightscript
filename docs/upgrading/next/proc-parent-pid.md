---
kind: new
fix: none
pr: 7716
---

# `proc.parentPid()` reads this program's parent's pid

1. What is new (`lsc doc processes`, item 10): `proc.parentPid()` is the
   process id of this program's parent, by getppid(2) natively and
   `process.ppid` on node, as an `int`. It reads the parent when called,
   so once the parent has ended it is the process the program was given
   to (init or a subreaper), never the old pid; on Linux, 0 means the
   parent is outside this process's pid namespace. It needs `proc`, does
   not wait and cannot fail, and is allowed under a `proc.only`
   narrowing, as `proc.selfPid()` is. It replaces reading
   `/proc/self/stat` or running `ps -o ppid=`.
2. What they see. Nothing that compiled changes: `proc.parentPid` was
   "unknown capability operation". A local or parameter named `proc`
   still hides the capability, so its own method of that name is still
   the one called.
3. Who it hits. No one.

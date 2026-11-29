---
kind: break
fix: lsc fix
pr: 7409
---

# `mem.resident()` gives this process's resident and peak resident bytes, as the new built-in `ResidentMemory`

1. What is new (`lsc doc capabilities`, "Memory budgets", item 9):
   `r <= mem.resident()` gives a `ResidentMemory | IoError` whose
   `bytes` is the process's resident set and `peakBytes` the most it has
   held, never below `bytes`: /proc/self/status's `VmRSS` and `VmHWM` on
   Linux, Mach's `task_info` on macOS, and `process.memoryUsage().rss`
   and `resourceUsage().maxRSS` on node. It needs `mem`, waits, and under
   `mem.split(n)` reports the whole process. Unlike `mem.taken()`, it
   counts everything the process holds in RAM, so it replaces reading
   /proc/self/status or running `ps -o rss=` for a process's own memory.
2. What breaks: `ResidentMemory` is now a built-in name. A program with
   a top-level type or function of its own named `ResidentMemory` gets a
   compile error; `lsc fix` renames it, with its uses.
3. Who it hits: programs with their own `ResidentMemory`; none in this
   repository.

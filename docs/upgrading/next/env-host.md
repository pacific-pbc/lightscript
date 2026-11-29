---
kind: break
fix: lsc fix
pr: 8099
---

# `env.host`: the host's memory, load, boot time and cgroup limits, as the new built-ins `HostMemory`, `LoadAverages` and `HostLimits`

1. What is new (`lsc doc capabilities`, "Host facts", item 8): the leaf
   `env.host` of `env`, which whole `env` holds, reads the host and none
   of the environment's entries. `env.memory()` gives a `HostMemory |
   IoError` (total, available, swap total and used in bytes, and macOS's
   memory pressure), `env.load()` a `LoadAverages | IoError` (the 1, 5 and
   15-minute load averages), `env.bootMs()` an `int | IoError` (the boot
   time in ms since 1970) and `env.limits()` a `HostLimits | IoError`
   (this process's cgroup v2 `memory.max`, `memory.current`, `cpu.max`
   and `pids.max`, each null where unknown, never for "unlimited", which
   is `int.max`). Each waits and is native only; on node it is a compile
   error. They replace parsing `sysctl`, `top`, /proc/meminfo or
   /proc/loadavg in a script. `env.hostname()` and `env.cpuCount()` now
   need `env.host`, which `env` holds, so code that lists `env` compiles
   unchanged; `--grant env.host` and `proc.grantsOf(["env.host"],
   ...)` grant the leaf alone.
2. What breaks: `HostMemory`, `LoadAverages` and `HostLimits` are now
   built-in names. A program with a top-level type or function of its own
   by one of those names gets a compile error; `lsc fix` renames it, with
   its uses. A missing-capability error for `env.hostname()` or
   `env.cpuCount()` now says it needs `env.host`.
3. Who it hits: programs with their own `HostMemory`, `LoadAverages` or
   `HostLimits`; none in this repository.

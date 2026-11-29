---
kind: break
fix: lsc fix
pr: 7310
---

# `proc.list()`, `proc.info(pid)` and `proc.children(pid)` read the process table, under the new `proc.read` leaf

1. What is new (`lsc doc processes`, item 9): `all <= proc.list()`
   gives every process as a `List<ProcInfo>`, `p <= proc.info(pid)`
   one, and `kids <= proc.children(pid)` a process's children, each
   `| IoError`. A `ProcInfo` holds `pid`, `parent`, `group`, `session`,
   `uid`, `user`, `name`, `state`, `startNs`, `cpuNs`, `residentBytes`
   and, on Linux, `cgroup`; a field the OS does not give is `null`. No
   argv, working folder or environment. They need the new leaf
   `proc.read`, which `proc` holds, so code that lists `proc` compiles
   as before; `proc.read.user(name)` narrows it to one user's
   processes, and `--grant proc.read` and
   `proc.read.user=NAME` narrow `main`. `proc.only(path)` holds no
   `proc.read`. Native only: `--target node` refuses them at compile
   time. They replace parsing `ps`, `pgrep` and `top`.
2. What breaks: `ProcInfo` is now a built-in name. A program with a
   top-level type or function of its own named `ProcInfo` gets a compile
   error; `lsc fix` renames it, with its uses. A local `proc` still hides
   the capability, so a local's own `list`, `info` or `children` method
   is still the one called.
3. Who it hits: programs with their own `ProcInfo`; none in this
   repository.

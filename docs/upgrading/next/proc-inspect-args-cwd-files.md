---
kind: break
fix: lsc fix
pr: 8366
---

# `proc.args(pid)`, `proc.cwd(pid)` and `proc.files(pid)` read another process's arguments, folder and open files, under the new `proc.inspect` leaf

1. What is new (`lsc doc processes`, item 12): `argv <= proc.args(pid)`
   gives a process's arguments as a `List<String>`, `dir <=
   proc.cwd(pid)` its working folder, and `open <= proc.files(pid)` its
   open file descriptors as a `List<ProcFile>`, each `| IoError`. A
   `ProcFile` holds `fd`, `kind` ("path", "socket", "pipe" or "other")
   and `path` (`String | null`). They need the new leaf `proc.inspect`,
   which `proc` holds, so code that lists `proc` compiles as before;
   `proc.read` does not hold it, since arguments can hold secrets.
   `proc.inspect.user(name)` narrows it to one user's processes, and
   `--grant proc.inspect` and `proc.inspect.user=NAME` narrow
   `main`. `proc.only(path)` holds no `proc.inspect`. Native only:
   `--target node` refuses them at compile time. They replace parsing
   `ps -ww -o args` and `lsof`.
2. What breaks: `ProcFile` is now a built-in name. A program with a
   top-level type or function of its own named `ProcFile` gets a compile
   error; `lsc fix` renames it, with its uses. A local `proc` still hides
   the capability, so a local's own `args`, `cwd` or `files` method is
   still the one called.
3. Who it hits: programs with their own `ProcFile`; none in this
   repository.

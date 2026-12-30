---
kind: behaviour
fix: none
pr: 5633
---

# `lsc run` names each program's process after its source

The request: an easy way for processes to show up as something more
specific than `lsc` by default in Activity Monitor, when using lsc to
run stuff.

1. What changed. `lsc run` keeps each program it builds as
   `~/.cache/lsc/run/<key>/<name>`, not `~/.cache/lsc/run/<key>`, beside
   its meta file, `<key>.<name>.meta`. An OS names a process after its executable's
   file, so `ps`, `top` and Activity Monitor now show `review` for
   `lsc run review.lsc`, where they showed the key's first digits.
   The name is the first source's last part without `.lsc`; for
   `main.lsc`, its folder's name, so `tools/tool/main.lsc` runs as
   `tool`. Each character outside A-Z, a-z, 0-9, `.`, `_` and `-`
   becomes `_`, and it keeps 32 characters (macOS shows 32, Linux's
   `/proc/<pid>/comm` 15). The key, and so when a run is a hit, is as
   before (docs/script-mode.md, "The build cache", item 4).
2. What they see. The program's own path, as `args.executable()` and
   `/proc/self/exe` give it and as `ps -o args` shows it, ends in
   `/<key>/<name>`. Two programs whose sources key the same, as two copies
   of one `main.lsc` in folders of different names, share one kept
   program, which runs under the name the first run gave it. `lsc test`
   keeps its test programs the same way, so a test's process has the test
   file's name, and a program test still shares its entry with `lsc run
   --dev`. A run that keeps no copy of its program runs it as
   `named/<name>` in its build folder, not as `program` there:
   with
   `LSC_RUN_CACHE=off`, a temporary folder; where the cache can't keep
   the build, the cache's `.build-<pid>-<time>` folder. `lsc test` with
   the cache off still runs each test as `program`. `lsc run --target
   node` runs node with
   `--import=data:text/javascript,process.title="<name>"` before the
   module, so on Linux its process shows the name, where it showed
   `node` (comm `node-MainThread`); on macOS, whether Activity Monitor
   shows it is not yet checked. The program sees that word in
   `process.execArgv` and the name in `process.title`. On Linux, node
   writes the name over the process's command line, so
   `/proc/<pid>/cmdline` and `ps -o args` show the name alone, without
   node's path, the module's path or the program's arguments (where they
   showed `node <module> <args>`). `args.list()` and node's `process.argv`
   still hold the arguments. The first run
   of each program after the upgrade is a miss, as after any upgrade of
   lsc, whose own identity is in the key.
3. Who it hits. A tool that finds an `lsc run` program in a process list
   by a pattern that ends at the key, such as `/lsc/run/[0-9a-f]+$`. The
   repo's tools match `/lsc/run/` and the words after the path's end
   (CI's Mac admission check), and still do.
4. What to do. Match `/lsc/run/<key>/` or the program's name instead.

## Behaviour change

`lsc run`'s program runs from `~/.cache/lsc/run/<key>/<name>`, named
after its first source, where it ran from `~/.cache/lsc/run/<key>` (next
release; point 1 above), so its process, `args.executable()` and
`/proc/self/comm` show that name. A run that keeps no copy runs it as
`named/<name>` in its build folder, and `--target node` sets node's
`process.title` to the name, which on Linux also replaces the command line
that `/proc/<pid>/cmdline` and `ps -o args` show (point 2).

Not loud: ☑️ the change is in the path the run starts the program from,
which no compile error can see; reviewed Nov 11, with this PR.

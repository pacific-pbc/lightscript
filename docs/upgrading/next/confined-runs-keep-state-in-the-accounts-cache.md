---
kind: behaviour
fix: none
pr: 24736
---

# A confined `lsc run` keeps its builds in the account's own lsc folder, which its confined starts leave out

From the goal-1 security set: a confined run could write another
confined run's kept programs.

1. What changed. `lsc run --os-sandbox` keeps its builds, kept programs,
   meta files and `main-grants` files in the account's own lsc folder,
   `<home>/.cache/lsc`, with `<home>` the home /etc/passwd gives the
   process's uid, whatever `XDG_CACHE_HOME` or `HOME` say
   (compiler/lsc2/cache.lsc, `accountCacheHomeDir`). Before, it kept
   them where the environment named, an absolute `XDG_CACHE_HOME`, else
   `HOME/.cache`, and each confined start left only that folder out of
   the child's writes. So a confined run with one `XDG_CACHE_HOME` could
   write the kept programs of a confined run with another, which then
   ran them with its own grants. Now every confined start leaves the
   account's lsc folder out too, where /etc/passwd names a home, beside
   the one its environment names (runtime/sandbox.lsc,
   `accountCacheFolder`). And a confined run takes nothing from a cache
   its environment names: it no longer runs a program `lsc build` kept
   there for the same sources, and its build and check children keep
   their check, lowering and link caches in the account's folder too
   (`XDG_CACHE_HOME=<home>/.cache` in their environment;
   compiler/lsc2/run.lsc, `childCacheHome`). Without the flag, and
   under cargo (`CARGO_PKG_NAME=lsc`, lsc's own tests), `lsc run` keeps
   its cache where the environment names, as before.
2. What they see. Two cases change. Where `HOME` is not the account's
   home, or `XDG_CACHE_HOME` names another folder, a confined program
   granted `fs.write` may no longer make, remove or rename an entry
   directly in the account's home, in its `.cache`, or in a folder on
   the way to them, and may not write in `<home>/.cache/lsc`; before, it
   could, where those were not on the way to the folder its environment
   named. It still writes existing files in those folders, and anything
   beneath their other entries. And a confined `lsc run` under such an
   environment builds again the first time, in the account's folder,
   rather than reuse what an earlier run kept in the env-named one. Where
   /etc/passwd has no line for the process's uid with an absolute home,
   as for an account only a name service (NSS) knows or some containers,
   and root's /etc/lsc/account-cache names no folder for it (Q1c),
   `lsc run --os-sandbox` is refused with a message that says why, and a
   `proc.start(confine:)` with `keep_out_starter` fails with an
   `OtherIoError` naming /etc/passwd; nothing runs.
3. Who it hits. Confined runs with a `HOME` or `XDG_CACHE_HOME` that is
   not the account's default, whose programs make entries in the
   account's home or `.cache`; and accounts with no /etc/passwd line.
   None is known in this repo or its consumers: lsc's own tests run
   under cargo and keep the env-named folder.
4. What to do. Write a confined program's output beneath a folder of
   its own rather than directly in the account's home or `.cache`. For
   an account /etc/passwd lacks, add a passwd line for it, or a line
   `<uid> <folder>` to the root-owned /etc/lsc/account-cache (the file,
   every folder on the way to it and to `<folder>` root's alone,
   `<folder>` the account's, 0700; lsc keeps `<folder>/lsc`), or run
   without `--os-sandbox` (a `proc.start` without `keep_out_starter`).

## Behaviour change

A confined `lsc run --os-sandbox` keeps its builds and kept programs in
the account's own `<home>/.cache/lsc`, from /etc/passwd, whatever
`XDG_CACHE_HOME` or `HOME` say, and every confined start leaves that
folder out of the child's writes, where /etc/passwd names a home, beside
the env-named one (next release). Where `HOME`
is not the account's home or `XDG_CACHE_HOME` names another folder, a
confined program may no longer make entries in the account's home, its
`.cache` or the route to them, nor write in `<home>/.cache/lsc`. An
account with no /etc/passwd line, and no line in root's
/etc/lsc/account-cache, is refused under the flag, saying why.

Not loud: ☑️ which folder is the account's home, and whether a confined
program writes there, depends on /etc/passwd and the program's paths at
run time, which no compile error can see; the start's refusal of an
account with no line is loud at run time, with what to do
(Nov 25 2026).

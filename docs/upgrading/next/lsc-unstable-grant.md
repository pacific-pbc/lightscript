---
kind: new
fix: none
pr: 4513
---

# `--grant` gives a program's `main` less than it lists

1. What changed. `lsc check`, `build` and `run` take
   `--grant <capability>[=<value>]`, once per capability, before
   the first source (the launch-grants design,
   ☑️). `main` then gets only what the grants give, as if a caller had
   passed them in brackets: `lsc run --grant fs.read.under=./data
   --grant log prog.lsc` runs `prog.lsc`'s
   `main[fs.read, log]` as `main[fs.read.under("./data"), log]()`, so a
   read outside ./data is a `SandboxError`, through every call, task and
   closure. A grant is a capability whole (`log`, `fs.read`, `net`) or
   one of the narrowings `fs.under=`, `fs.read.under=`,
   `fs.write.under=`, `proc.only=`, `net.onlyPath=` and `listen.onlyPath=`
   with a path, and `net.only=<host>:<port>` (`net.only=[::1]:8080` for an
   IPv6 address). The grants are compiled into the program: a binary from
   `lsc build` keeps them, and `lsc run`'s cache keys them.
2. What they see. Nothing changes without the flag. With it, each
   capability `main` lists must be granted once, of the same kind, never
   wider, or the build is a compile error that says what to grant:

   ```
   prog.lsc:1:1: error: `main` lists `log`, which no `--grant` grants: with grants, `main` gets only what they give
     help: to give it, add `--grant log` before the first source; or, where `main` can run without it, list `log?`
   ```

   A grant `main` does not list, one wider than `main`'s capability, one
   narrower in kind (`fs.read.under=` for `main`'s `fs`), one given twice
   and a malformed one are errors too. `lsc test`, `--lib`, `--tests` and
   every `--target` but a native one refuse the flag. A capability `main`
   lists as optional (`fs?`) may be left
   out: it is then absent, and `--grant none` turns grants on
   with nothing granted.
3. Who it hits. No one: the flag is new and off by default.
4. What to do. To run a program with less than its `main` lists, grant
   each capability, narrowing the ones to hold: `lsc run --grant
   fs.read.under=./data --grant net.only=api.example.com:443
   --grant log prog.lsc`, or in a script's line,
   `#!/usr/bin/env -S lsc run --grant fs.read.under=./data ...`.
   For `run`, a grant after the source is the program's own argument, as
   `--dev` is there, so the program gets no grant from it: put every
   grant before the source. A `proc` grant limits which program
   starts, not what that program does; `--unstable-os-sandbox` holds the
   children at the OS. lsc2 compiles the grants itself, and takes them
   for its native cross targets (`--target arm64-linux`) too.

---
kind: new
fix: none
pr: 7442
---

# `env.with(["NAME=value", ...])` gives code under test an `env` with entries changed

1. What is new (`lsc doc capabilities`, "Host facts"): in a call's
   capability list, `f[env.with(["HOME=/tmp/x", f'TMPDIR=${dir}'])]()`
   passes `f` an `env` whose `env.get`, `env.getRaw`, `env.list()`,
   `env.homeDir()`, `env.configDir()` and `env.tempDir()` see the
   program's snapshot with those entries set, and whose children started
   with `inherit:` get them too, never the real values. A `with` of a
   `with` sees both, the inner one winning. It is not a narrowing and
   gives no new authority; the environment stays a snapshot with no
   setter. The entries are written out in the call, so each name is
   checked when the program compiles: an entry with no `=`, an empty
   name, a NUL in the written text, a name set twice, or a list that is
   not written out is a compile error; a computed value with a NUL reads
   back whole, and a child that would inherit it fails to start with an
   `IoError`. It removes no variable. Native only: `--target node`
   refuses it at compile time.
2. What they see. Nothing that compiled changes: `env.with(...)` in a
   capability list was "unknown capability `env.with`". `--grant
   env.with=...` is refused as no launch grant.
3. Who it hits. No one.

---
kind: new
fix: none
pr: 5883
---

# `proc.start(..., contain: true)`, `now p.killTree(force:)` and `p.waitTree(timeout_ms:)` kill and settle everything a child starts

1. What is new (`lsc doc processes`; the process containment design):
   `proc.start(path, args: [...], contain: true)` starts the child in a
   cgroup v2 of its own under this program's, on Linux. Everything the
   child ever starts stays in it, by any route: a nested `group:` or
   `session:`, `setsid`, a double fork, or a crash of a middle process.
   `now p.killTree(force: true)!` SIGKILLs all of it at once
   (`cgroup.kill`), and `now p.killTree()!` sends SIGTERM to each member
   by pidfd; neither waits. `r <= p.waitTree(timeout_ms: t)` gives `null`
   once nothing in it runs, or `TimedOutError` past `t` milliseconds.
   Each gives `null | IoError`, and `killTree`'s error cannot be dropped:
   it writes a file, unlike `kill`. On a child started without
   `contain: true` both give `UnsupportedError`. `contain:` needs only
   `proc`. Where the system can't hold the tree (no cgroup v2, a cgroup
   this user can't write, Linux before 5.14, or macOS) the start gives
   `UnsupportedError`, naming the cause and the fix, and starts nothing.
   On `--target node`, `contain:` (but the literal `false`), `killTree`
   and `waitTree` are compile errors.
2. What they see. Nothing that compiled changes: `contain:` was an
   unexpected label, and `killTree` and `waitTree` were unknown methods
   of a `Process`. A program's own method named `killTree` or `waitTree`
   now takes only `force:` or `timeout_ms:` as its label, as one named
   `kill` or `wait` does; a call with another label is a parse error
   that names it.
3. Who it hits. No one: the repository and our downstream projects have no method of
   either name.

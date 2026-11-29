---
kind: new
fix: none
pr: 5984
---

# `proc.output(..., contain: true)` kills and settles everything a child starts

1. What is new (`lsc doc processes`):
   `proc.output(path, args: [...], timeout_ms: t, contain: true)` starts
   the child as `proc.start(..., contain: true)` does, in a cgroup v2 of
   its own on Linux. A timeout, too much output or a failed read kills
   the whole tree (`killTree(force: true)`), a `setsid` grandchild that
   holds the pipes included, and however the call ends, but by a stop of
   its task, it kills what the child left running and returns once
   nothing in the tree runs. A tree still running 5 s after that kill
   makes the call fail with a `TimedOutError` that says so. Where the
   system can't hold the tree, the call gives `proc.start`'s
   `UnsupportedError` and starts nothing; on `--target node`, `contain:`
   other than the literal `false` is a compile error at the call. A
   stopped task kills the call's tree with the stop, but the call does
   not wait for it to settle: a stopped task runs none of its own code.
2. What they see. Nothing that compiled changes here: `contain:` was an
   unexpected label of `proc.output`. What changed for P1's
   `proc.start(..., contain: true)` on a stop is its own entry,
   docs/upgrading/next/a-stopped-task-kills-a-contained-childs-tree.md.
3. Who it hits. No one.

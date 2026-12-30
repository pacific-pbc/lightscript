---
kind: new
fix: none
pr: 41596
---

# Explicit tracked process-tree containment on macOS

1. `proc.start` and `proc.output` accept `contain: .tracked`, through
   `proc.Contain = bool | .tracked` (default `false`). Existing
   `contain: true` calls are unchanged: Linux requires delegated cgroup
   v2, and macOS refuses with `UnsupportedError`, starting nothing. On
   Linux, `.tracked` uses the same strict cgroup backend and still
   refuses if delegation is unavailable.
2. On Apple Silicon macOS, `.tracked` tracks ordinary descendants across
   nested groups, `setsid()` and double forks. Use
   `now p.killTree(force: true)!` followed by
   `p.waitTree(timeout_ms: 5000)` to kill and settle them; only a
   successful `waitTree` reports settlement, and a timeout leaves that
   unproven. `proc.output(..., contain: .tracked)` kills and settles the
   tree before returning, or reports an error.
3. Read-only `p.containKind: str | null` reports `"cgroup"`,
   `"macos-tracked"` or `null`, including after `p.wait()`. A wrapper
   that wants to forward `.tracked` widens its existing `contain: bool`
   parameter to `contain: proc.Contain`; boolean callers still work.
4. Inside a macOS tracked tree, LightScript automatically preserves the
   reserved `__LSC_CONTAIN` tracking token across `proc.start` calls,
   **even with `env: []`**. Other environment names remain explicit.
   Do not copy the token outside the operation or include it in a
   whole-environment cache key. Programs outside a tracked tree retain
   their empty-environment default.
5. macOS tracking is weaker than a Linux cgroup: it has two nesting
   levels, refuses an already-sandboxed parent, and is not a security
   boundary against hostile same-user code or daemon handoffs. A
   privilege-changing orphan whose creator exited can escape tracking.
   macOS's `cs_restricted` checks can also omit protected executables'
   environments from `KERN_PROCARGS2` **even when the query succeeds**.
   If inherited Mach rights were also cleared and the creators exited,
   that environment-withheld orphan can escape `killTree` and falsely
   appear settled to `waitTree`, just as an orphan that cleared its
   token can. Clearing inherited tracking state or copying the token
   outside the tree has further limits described in the reference.
   Positive `stop_grace_ms:` is refused with either contained mode.
   See [Processes](../../reference.md#processes).

This entry adds the opt-in API only. It does not change `lsc test`'s
macOS containment default.

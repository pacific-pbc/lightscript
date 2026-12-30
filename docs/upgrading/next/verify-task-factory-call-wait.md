---
kind: new
fix: lsc fix
pr: 41527
---

# Declared-waits verification catches task factory call-wait/join flips

1. With `LSC_WAITS_DECLARED_ONLY=verify`, waiting on an unannotated factory
   returning `Task<T>` or `List<Task<T>>` now explains the ambiguity at that first wait when OFF
   treats it as a call-wait returning a handle but ON would join that handle
   immediately. The check does not need a later join. Existing verify effect/parity checks already rejected the unannotated factory; this improves its first diagnostic.
   The error explains the call-wait versus immediate-join change and names
   both mode-specific repairs. Default OFF and ON behavior is unchanged.
2. For code that must work in OFF and ON, add `waits` to the factory:
   `fn spawn[proc, net, task, clock]() waits -> Task<int>:`. Its caller's
   `started <= spawn()` then keeps returning a handle in every mode.
   `lsc fix --waits` makes this signature change using legacy inference,
   including when the invoking compiler's ambient mode is verify or ON.
3. Only for code already cut over to ON, and whose callee itself needs no `waits`, use `started = spawn()` (or drop postfix `.await` in an expression) to keep
   the handle without joining it. Do not remove the wait as a dual-mode
   migration. Pure task factories and local task handles that were genuine
   joins in both modes remain legal. Run verify before switching to ON:
   ON alone cannot infer whether a task join was intended. The caller edit does not repair other missing declarations in its factory or worker.
4. `lsc fix --waits --calls` leaves a task's direct entry call alone instead of adding a postfix `.await` that makes `task work().await` fail with “`task` needs a function call”. Arguments still receive ordinary call-site migration. This fixer derives legacy semantics: do not use it as a general refactor of ON-only code whose `<=` intentionally joins a factory's returned task.

Loud: `compiler/lsc/waits_declared.test.lsc`, “Task-returning call-wait semantic flip”, rejects the old source at its first wait in verify mode and checks dual-mode repair and the limits of an ON-only caller edit; `compiler/lsc/fix_waits_sig.test.lsc` checks the safe automatic migration.

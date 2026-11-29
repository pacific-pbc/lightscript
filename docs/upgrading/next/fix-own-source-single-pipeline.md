---
kind: behaviour
fix: none
pr: 30317
---

# Own-only fix repairs reuse the verified candidate

An ordinary whole-program `lsc fix` repair whose complete output set touches
no declared local dependency folder now writes that same verified candidate
without two extra repair pipelines. This includes programs with clean loaded
dependencies. Root dependency bindings are revalidated before writing; a
changed or unresolved binding refuses without writing sources. The
automatic repair's same-checkout refusal and cancellation checks still apply.

Own-only folder repairs create no source-lock metadata and do not join
another root's dependency lock on the same folder. The import-free lone-file
shared-lock route remains. If any proposed output touches a declared
dependency directory, the existing source-directory lock, reload and
verification route remains, including its unwritable-lock refusal. No new
source authority, dependency discovery or timeout increase is added.

## Behaviour change

Own-only folder repairs avoid source locks and repeated compiler pipelines,
even with dependencies loaded. They therefore do not serialize against a
different root repairing that folder as its dependency. With
`LSC_FIX_TIMINGS=on`, the accepted reused candidate preserves its actual
fine phase measurements without rerunning the compiler just to report them.

Not loud: these are fixer command effects and diagnostic timing output,
not compiled-program semantics, so no source compile error can announce
them. ☑️ The own-file-only amendment explicitly chooses this
serialization/performance trade-off. Tests in `tests/fix_local_scope.rs`
and `tests/fix_lone_lock.rs` assert one ordinary pipeline for own-only
writes and the unchanged locked dependency route.

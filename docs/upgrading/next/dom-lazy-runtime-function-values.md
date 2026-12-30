---
kind: behaviour
fix: none
pr: 39063
---

# UI builders called through tasks carry their lazy runtimes

1. A page built with `--target dom` now carries a lazy UI runtime when
   its shaken JavaScript references the builder indirectly, not only
   when it calls the builder directly. This includes hint, visibility,
   drag, scroll, observation and accepting-paste entries.
2. No source change is needed. For example, a supported
   `h: Task<ui.Attr<int>> = task ui.hintFor("t")` followed by `attr <= h`
   lowers to a task helper receiving the builder as a function reference.
   That page now carries the hint runtime. The same applies to
   `task ui.scrollRoot()` and `task ui.onPasteOnly(1, [.url])`.
3. This does not make named functions source-level values, change a
   page's grants or change the DOM membrane's checks. Literal text and
   a declaration kept only because a string names it still do not carry
   a runtime. Pages without a reachable entry still omit that runtime.

## Behaviour change

A UI builder called through a task now has the runtime its patches need,
where previously the membrane could refuse those patches because the
runtime was missing. Direct calls keep their existing behaviour.

Not loud: ☑️ This repairs lazy runtime selection for already-valid task
calls; rejecting those calls would forbid supported source rather than
repair the missing runtime. Held by
`task_builders_carry_their_lazy_page_runtimes` in `tests/dom_membrane.rs`
and `lazy page runtime reachability` in `compiler/lsc/js_reach.test.lsc`.

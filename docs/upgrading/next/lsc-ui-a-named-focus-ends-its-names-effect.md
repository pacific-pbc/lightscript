---
kind: behaviour
fix: none
pr: 2639
---

# lsc/ui's components: `ui.named(name, ui.focus(id))` ends the pending effect of that name

From a follow-up, item 8, of the component engine (a design
decision, unit F6 before F4; lib/ui/component.lsc).

1. What changed. A step's effect `ui.named(name, ui.focus(id))` now
   does what `ui.named` says for every effect: it ends the instance's
   pending effect named `name` (its reply is dropped, a timer or a
   subscription gets a `ui.Stop`, and one asked for earlier in the same
   step is never asked for), then focuses `id`. Before, the engine
   focused `id` and ignored the name, so the older effect stayed
   pending. A focus is still never pending itself, so nothing holds the
   name after it, and a later effect of that name in the same step
   leaves the focus alone. An unnamed `ui.focus(id)` is unchanged.
2. What they see. No error: the step's `Ran` has a `ui.Stop` in `stops`
   for a timer or a subscription the named focus ended, one fewer
   request when it ended one asked for earlier in the step, and later
   replies for an ended read or post give no event.
3. Who it hits. Code that names a focus with the name of another effect
   it wants to keep. A search of the consumers' checkouts
   found no `ui.named` or `ui.focus` outside this repository: the engine
   first shipped in lsc-26c7831a on Nov 7 2026, and only lib/ui's tests
   use it.
4. What to do. To keep the pending effect, write `ui.focus(id)` with no
   name. To end it and focus in one step, keep the named focus, or
   write `ui.cancel(name)` and `ui.focus(id)`.

## Behaviour change

lsc/ui's `ui.named(name, ui.focus(id))` ends the instance's pending effect
named `name`, as `ui.named` does for every other effect, then focuses
`id`; before, the name was ignored and that effect stayed pending. Find it
by searching for `ui.named(` whose effect is a `ui.focus(`.

Not loud: ☑️ the call compiles the same before and after, and only what
the engine does with the name changes, which no compile error can reach;
lsc/ui's component engine first shipped on Nov 7 2026 and has no user
outside this repository's tests.

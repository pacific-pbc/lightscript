---
kind: behaviour
fix: none
pr: 2667
---

# lsc/ui: a component instance's ids are scoped to it, and `Ran.focus` gives them scoped

From the components design,
for one instance's own view, before F4.

1. What changed.
   1. New: `ui.liveView(live, view)` gives the instance's view, as its
      `view` method gave it, with each `ui.id` and each id an attribute
      names (a label's `for`, `popovertarget`, `ui.anchor`,
      `ui.popupOf`, the ARIA references and a `#id` link) written
      `<mount>-<id>`, as `7-q`. `ui.html` and the page write it
      `lsc-<root>-<mount>-<id>`, so two instances of a view with
      `ui.id("q")` never clash, and a reference in one names its own
      view's ids only. The root's ids are written as before.
   2. Changed: a `ui.focus(id)` effect's id comes back in `Ran.focus`
      scoped to its instance, as `liveView` writes it: `ui.focus("q")`
      in instance 4 gives `"4-q"`, where it gave `"q"`.
   3. `ui.Attr`'s `kind` is `int in 0..10`, where 10 is a scoped id,
      which only `liveView` makes. A view's own ids still take only a
      letter then up to 63 of `A-Z a-z 0-9 _ -`, so `ui.id("7-q")` is
      still refused, and so is every reference written that way. The
      page's membrane takes either form in each place an id goes.
2. What they see. A page that passes `Ran.focus` to `page.focus` while
   it draws the instance's view without `liveView` focuses nothing,
   since the view's element is `lsc-<root>-q` and the focus names
   `lsc-<root>-4-q`. One that draws it with `liveView` focuses the
   instance's own element.
3. Who it hits. No program outside this repository imports the engine:
   lsc/ui has no app yet, and no downstream project has an
   `import lsc/ui`. The engine's own tests changed with it.
4. What to do. Draw each instance's view with
   `ui.liveView(live, live.props.view(live.state))`, and pass
   `Ran.focus` to `page.focus` as it is. A test finds an element inside
   an instance by its scoped id (`lsc-<root>-<mount>-<id>`), or by its
   label or `ui.data`.

Scoping keeps instances' ids apart. It is not isolation: any code of the
page still reaches every element, and a mount number in an element's id
is no secret.

## Behaviour change

A `ui.focus(id)` effect's id comes back in `ui.Ran`'s `focus` scoped to
its instance, `<mount>-<id>`, where it came back as written (next
release). A page that focuses it focuses the
element of that instance's view as `ui.liveView` writes it; drawn
without `liveView`, the view has no element of that id, and the focus
does nothing.

Not loud: ☑️ `Ran.focus` keeps its name and type, so code that reads it
compiles unchanged. Renaming it would make the change loud, but lsc/ui's
engine has no user outside this repository's tests to warn, and the component's
design chose that a focus names an id of the instance's own view.

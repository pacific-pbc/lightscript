---
kind: break
fix: none
pr: 39005
---

# `lsc check` refuses `--grant` for a file whose name marks a JS target

From a review.

1. What changed. `lsc check --grant` refused `--target node`, `dom` and
   `script`, since `--grant` holds a native program, but it read only
   the target `--target` gave. A `.dom.lsc`, `.script.lsc`,
   `.node.lsc` or `.js.lsc` name sets the target later, so
   `lsc check --grant log page.dom.lsc` ran the grants on a page. It
   is now refused as `--target dom` is.
2. What they see, before anything is checked:

   ```
   `--grant` holds a native program so far: these files build for `dom` by their names (.dom.lsc); check them without `--grant`
   ```

   (`script` and `.script.lsc` for a script file, `node` and
   `.node.lsc` for a node file, `js` and `.js.lsc` for a js file.)
3. Who it hits. A command that gives `lsc check` both `--grant` and a
   file whose name marks a JS target. No command in this repository
   does.
4. What to do. Check those files without `--grant`: a page or a script
   gets its capabilities from its target, not from grants.

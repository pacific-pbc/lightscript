---
kind: break
fix: none
pr: 1412
---

# `dom` is a capability, and a file's `.native`, `.node`, `.js` or `.dom` suffix marks its target

From the dom-views change (docs/j1-js-backend.md, "The `dom` target").

1. What changed. `dom` is a page's capability (`dom.tree`, `dom.links`,
   `dom.title`, `dom.keys`), which only `lsc build --target dom` and a
   `x.dom.lsc` file have. As a capability's name, an import may not bind
   it. A file named `x.native.lsc`, `x.node.lsc`, `x.js.lsc` or
   `x.dom.lsc` now builds only for that target (`x.js.lsc` for `js`,
   `node` and `dom`): a folder leaves it out of other targets' builds,
   and naming it on the command line of another target's build is an
   error. Files that share a base name with such a suffix
   (`store.node.lsc`, `store.dom.lsc`) must define the same `pub fn`s.
   A package.lsc may list `targets: [native, dom]`; one that lists
   them refuses a build for any other target.
2. What they see.

   ```text
   main.lsc:1:1: error: `dom` is a capability's name: import it with `as` and another name
   error: `main.node.lsc` builds for target `node` only, and this build is for target `native`: build it with `--target node`
   ```

3. Who it hits. No one we know of: a search of this repository and
   our downstream projects found no `import .../dom` and no
   `.lsc` file with one of these suffixes. A local or parameter named
   `dom` still works; it hides the capability, as `fs = 3` hides `fs`.
4. What to do. Bind the import to another name, as `import ui/dom as
   view`. Rename a file whose suffix was not meant as a target, as
   `x.node.lsc` to `x_node.lsc`.

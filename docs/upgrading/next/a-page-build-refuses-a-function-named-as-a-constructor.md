---
kind: break
fix: none
pr: 1619
---

# A page build refuses a library's `pub fn` named as a constructor it exports

From the page-build follow-ups (item 1;
docs/j1-js-backend.md, "Page builds").

1. What changed. In `lsc build --target js|node --page <dir> <lib>...`, a
   library's facade exports the constructor of each `pub struct` its
   exports reach, as `Point` for `shapes.Point`. A library that also had
   its own `pub fn Point` built, but `lsc-page.mjs` exported
   `$<lib>$Point` twice, so the page failed to load with a `SyntaxError`.
   The build now fails instead: "`pub fn Point` and the constructor of
   the struct `shapes.Point` would both be `Point` in `draw.mjs`: rename
   the function". A lone build is unchanged.
2. What to do. Rename the function, as `pub fn point`. The page could
   never load with both, so no working page changes.

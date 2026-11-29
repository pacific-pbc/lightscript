---
kind: break
fix: none
pr: 4368
---

# lsc/ui's void tags take a block, so their calls count against a function's 512 inlined copies

From `lsc/frontend-ui-fu-2` (a UI change, follow-up 1).

1. What changed. Every void tag of lsc/ui but `switch` (`ui.input`,
   `ui.img`, `ui.br`, `ui.path` and their kin, as functions and as
   `Kids` methods) now takes `body: (.NoKids) -> List<Node<M>> = []`, a
   block that holds no children, so each call is inlined where it is
   written, as the other builders' calls are. Each such call now costs 2
   of the 512 blocks and block functions one function may copy in
   (src/inline.rs, `BUDGET`), whether it is given a block or not.
2. What they see. A function that held more than 256 block-builder calls
   only by counting void calls as free, as a `ui.div():` with 200 `.span`
   items and 100 `.br()` items, is refused: "the block calls in `view`
   copy in more than 512 blocks and block functions", with help that says
   to call a plain function from the block.
3. What to write instead. Move part of the view into a plain function
   that returns its nodes, and `.add(...)` its result, so each function
   stays under 256 builder calls. Nothing else changes: a void tag's call
   with no block makes the same node as before.

---
kind: new
fix: none
pr: 3766
---

# A `.` line after a block call's indented block chains onto the call

1. What changed. When a block call's block is on indented lines and the
   call is its statement's whole value, a line right after the block
   that starts with `.` and calls a method, at the indentation of the
   call's `:` line, chains onto the call's value, as the same chain after
   the call in `( )` would:

   ```lsc
   names = q.collect(): name =>
     name.upper()
   .join(", ")
   ```

   A run of such lines chains link by link, a link with its own block,
   as `.map(): r =>`, takes chain lines in turn, and a statement's own
   wait, `x <= f(): ...`, waits for the whole chain. A call that waits
   takes `.await` before its `:`, as in
   `names = q.collect().await: name =>`
   (tests/help/block-chain-wait.lsc). A bare case line, `.yes` alone,
   keeps its meaning, and so does a
   `.` line after a block on the call's line or in `{ }`. `lsc fmt`
   keeps a chained block on indented lines and each chain line on its
   own, and never moves a block so that a `.` line's meaning changes.
2. What they see. Outside a receiver block, such a line was the error
   "`.join` needs a block whose function gives it a receiver"; it
   compiles now. After a block on the call's line, or a block call that
   is no whole value, the same error says why the line does not chain
   (tests/help/block-chain-one-line.lsc and
   tests/help/block-chain-not-whole.lsc). In a receiver block, the line
   was an item, and the checker refuses it
   (docs/upgrading/next/a-dot-line-after-a-block-call-chains-in-a-receiver-block.md).
3. What to do. Nothing: a chain on a block call's value may now follow
   its block instead of a binding.

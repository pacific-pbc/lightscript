---
kind: break
fix: none
pr: 3766
---

# In a receiver block, a `.` line after a block call's indented block chains onto the call, and the checker refuses it

1. What changed. A line that starts with `.` and calls a method, right
   after a block call's block on indented lines and at the indentation
   of the call's `:` line, now chains onto the call's value
   (docs/upgrading/next/a-dot-line-chains-onto-a-block-call-above-it.md).
   In a receiver block, such a line was the block's next item. Where an
   item would reach a receiver, the checker now refuses it, so a program
   that meant an item gets an error, never a new meaning. After a `.`
   item's own block, as `.ul:` and its lines, the next `.` line is still
   the next item.
2. What they see.

   ```
   error: this `.li` line chains onto the block call above it, but it stands in the receiver block of `Html.ul`, where a line that starts with `.` was an item
     help: to chain, bind the block call and call the method on the binding, as in `x = ...` then `y = x.li(...)`; to add an item, bind the block call before `Html.ul`'s call, or put a line that is no `.` line, such as `pass`, between its block and this line
   ```
3. Who it hits. A receiver block with a statement other than a `.` item,
   as `label = row.cells.collect(): c =>`, whose block call's block is
   on indented lines, and an item right after that block. A text scan of
   the 5,081 tracked `.lsc` files here and the 351 in a downstream project found
   none: each `.` line after an indented block there follows a `.` item,
   a `for`, an `if` or a `~` group.
4. What to do. Bind the block call before the receiver block's call, or
   put a line that is no `.` line, such as `pass`, between the block and
   the item (tests/help/block-chain-receiver.fixed.lsc). `lsc fix` does
   not rewrite it.

## Behaviour change

In a receiver block, a line that starts with `.` right after a block
call's indented block, at the indentation of the call's `:` line, and
after a statement that is no `.` item, was the receiver block's next
item. It chains onto the call now, and the checker refuses it there.
Loud: "this `.li` line chains onto the block call above it, but it stands
in the receiver block of `Html.ul`, where a line that starts with `.` was
an item" (`tests/help/block-chain-receiver.lsc`).

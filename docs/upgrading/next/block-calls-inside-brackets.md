---
kind: new
fix: none
pr: 3751
---

# A block call may stand inside brackets, with a one-statement block

1. What changed. Inside `( )`, `[ ]`, a call's arguments, a `~` group's
   lines or `${...}`, a block call may stand anywhere, as an argument,
   an item or an operand: `log.out(q.collect(): name => name.upper())`,
   `[q.first(): r => r.id, 0]`, `(q.collect(): n => n.upper()).join(", ")`.
   Its block is one statement that starts on the call's line and ends
   where a closure's body ends. Each of these was a parse error before,
   so no program that compiled changes meaning. The `:` of a head inside
   brackets (a comprehension's `for` and `if`, an `if` expression) and of
   a Map pair still ends the head or the key: `Map(f(x): v)` is the key
   `f(x)`, and a block call there goes in `( )`. Outside brackets nothing
   changes: a block call as an operand goes in `( )`,
   `1 + (q.sum(): r => r.size)`.
2. What they see. A second statement in a bracketed block, or one on the
   lines below the call, is an error:

   ```
   error: expected `,` or `)`, found `shout`
     help: a block inside `( )` holds one statement on its call's line; for more, bind the call first, as in `names = q.collect(): name =>` and its lines, then use `names`
   error: a block inside brackets holds one statement, on its call's line
   ```

   A block call as an operand outside brackets keeps its error with a
   new help, and the help for a block after a call where none may stand
   is reworded:

   ```
   error: expected a new line, found `:`
     help: a block call inside a larger expression goes in `( )`, as in `1 + (q.sum(): r => r.size)`
   help: a call with a block goes inside `( )` in a larger expression, as in `(q.collect(): n => n.upper()).join(", ")`
   ```

3. Who it hits. Nobody: it accepts forms that were errors, and changes
   only the text of help lines.
4. What to do. Nothing. A `bound = q.collect(): n =>` line used only to
   pass the value on may now be written in place.

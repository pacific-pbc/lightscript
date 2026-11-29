---
kind: break
fix: lsc fix
pr: 4388
---

# A collection `if` takes `elif` and `else`

1. What changed. A collection `if` in a list takes `elif` and `else`
   arms, and each arm is a list item, as the `if`'s own is:
   `classes = ["px-4", if big: "text-[20px]" else: "text-[13px]"]`. It
   also takes `|` arms, as a pipe-case `if` does (a later change), which
   is the same item as `if`, `elif` and `else`:

   ```lsc
   classes = [
     "px-4"
     if:
       | big: "text-[20px]"
       | wide: "text-[16px]"
       | else: "text-[13px]"
   ]
   ```

   The condition runs once; the `else` arm sees it narrowed false and
   none of the names it binds; the element type is the union of the
   arms'. An arm may be a spread, a `for` or `x?`. An `elif` or `else` on
   its arm's line joins the nearest open `if`; one that starts a line
   joins the `if` whose line starts at its column. `lsc fmt` writes an
   `if` item with one condition and an `else` on one line when it fits,
   holds no comment, neither arm holds an `if`, and it is not in the arm
   of an `if` item with no `elif` or `else`, and every other one with an
   `elif` or `else` with `|`
   arms. Before, such an `else` was the error "a collection `if` cannot
   have an `else`", so code wrote an `if` expression in parentheses,
   `(if big: "a" else: "b")`, which still works.

   The break: a line-leading `elif` or `else` at a column where the
   lines of a collection `if` and of an `if` expression in its arm both
   start used to join the `if` expression. Either `if` could take it now,
   so it is an error. The same holds with `elif`, with the `if`
   expression or the collection `if`'s arm on a line of its own, and for
   the brace form `if flag: if off { 1 }` then `else { 2 }`. Where only
   `if` expressions could take the `else`, or the collection `if`'s item
   has ended at a `,`, it joins as before.
2. What they see. For

   ```lsc
   values = [
     if flag: none ?: if off: 2
     else: 3
   ]
   ```

   the error is

   ```
   error: ambiguous `else`: put the inner `if` on its own line
     help: this `else` joined the inner `if` before; `lsc fix` puts that `if` and its `else` in parentheses, which keeps that meaning
   ```

   A line-leading `else` in a list at no open `if`'s line indent is the
   error "an `else` that starts a line goes at the indent of its `if`'s
   line".
3. Who it hits. Code that wrote item 1's break. We parsed each of the
   5,338 tracked `.lsc` files in the lightscript repo with the new lsc on
   Nov 9: none hits it.
4. What to do. Run `lsc fix`. It puts the inner `if` and its whole `elif`
   and `else` chain in parentheses, `if flag: none ?: (if off: 2` then
   `else: 3)`, which keeps what the code meant (the `collection-if-else`
   fix, in both compilers). It rewrites a file only when the whole file
   parses with the old joins, so fix any other error the file has first.

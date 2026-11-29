---
kind: break
fix: lsc fix
pr: 31405
---

# A statement whose dropped value does nothing is a compile error

A bare
`3` in the middle of a function, meant as `return 3`, compiled with no error
and the branch fell through.

1. What changed. A statement whose value is dropped, and that can do
   nothing, no longer compiles: a literal, a name, a field read, `-x`,
   `not x`, or an operator (arithmetic, comparison, `and`, `or`) on such,
   as `3`, `x`, `a.b`, `a + 1` or `a == b`. "Dropped" is as for a dropped
   error: a statement that does not end its block, the last line of a loop's
   body or of a branch of a dropped `if`, and the last line of a function
   that returns nothing or is a generator. The last line of a block whose
   value is used is still its value: `fn f() -> int:` ending in `3`, the
   branches of an `if` expression and the arms of a pipe-case whose value
   is used, and a closure body are unchanged. A pipe-case whose value is
   dropped is refused in each arm that does nothing (`| is null: null`). A call, an index read, `is`, `fits` and an f-string are not
   judged, so `xs[0]` as a statement still compiles.
2. What they see.

   ```
   main.lsc:5:5: error: this value is dropped and does nothing
     help: to return it, write `return` before it; to drop it on purpose, write `_ = ` before it; otherwise delete the line, or write `pass` if it ends a branch of an `if`
   ```

3. Who it hits. Code with a statement that did nothing, most often a bare
   `null` or a literal that ended a function or a branch. A replay of
   8,593 saved programs found 4 that now fail with this error first, 3 of
   which compiled before, and of this repo's files 18 when the replay ran (16 at the merge; two have since moved to other repos), most a trailing `null` ending a test body, plus 30 sites in
   other repos
   (a `null` arm, or a `null` ending a test body); no other repo of the
   fleet had one.
4. What to do. Write `return` before it where it was meant to end the
   function, `_ = ` where the drop is on purpose, or delete the line; where it ends
   a branch of an `if`, write `pass` (or a discard of the branch's last call,
   `_ = f().await!`), since deleting it can leave the branches with different types. `lsc fix` now repairs it (rule `dropped-value`, kind fix): the statement
   goes with its line and its trailing comment, or becomes `pass` where it
   is its block's only statement or a one-line arm's body (`| else: null`).
   The fix drops the value and keeps what the program does; it does not
   guess `return`, so where you meant `return`, write it yourself. A value
   that ends a branch of an `if` becomes `pass`, not a deleted line, so the
   branches' types still agree. A statement that runs over several lines, a string that spans lines, or, in a node or js build, a `null` on a line of its own that ends a method with no result (unless `lsc fix` declares that method `-> null`), is left for a hand edit.
   Loud: the error above (`tests/help/dropped-no-effect-literal.lsc`).

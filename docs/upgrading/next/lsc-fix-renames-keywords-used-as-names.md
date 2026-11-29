---
kind: new
fix: lsc fix
pr: 16076
---

# `lsc fix` renames a keyword used as a name (`keyword-names`); a labeled call of your own `open` says why it fails

1. What changed. A keyword used as a binding's, a parameter's or a loop
   variable's name (`task`, `error`, `now`, `type`, `match`, `in`,
   `struct`, `service`, `interface`, `enum`) was a parse error that
   suggested a name, and every use had to be renamed by hand. `lsc fix`
   now renames it to the suggested name, or to `myTask` and the like
   where the file already writes that one, with every use of it in the
   function that holds it. Fields and methods named so, as `job.task`,
   and a struct literal's labels stay as they are. And a call `x.open(...)`,
   `x.split(...)` or another method in the built-in label table, with a
   label the built-in does not take, now says that the parser reads the
   built-in's labels for every receiver, so a module's own `open` takes
   no labels: rename it or pass its arguments in order.
2. What they see. The same parse error, whose help now ends "`lsc fix
   <file>` makes this edit, with every use of it in its function"; `lsc
   fix` reports the rule `keyword-names`. The label error gains a help
   line.
3. Who it hits. Nobody's working program: each file it changes failed to
   parse.
4. What to do. Run `lsc fix <file>` where the parser names a keyword used
   as a name.

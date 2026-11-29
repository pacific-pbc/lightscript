---
kind: new
fix: lsc fix
pr: 21807
---

# `lsc fix` gives a tuple's part no name another file of its module writes (`closure-tuple-parts`, `tuple-param-parts`)

1. What changed. The names `closure-tuple-parts` and `tuple-param-parts`
   give a tuple's parts (`first`, `first_l`, `second_a`, ...) skipped
   only the names the file itself writes. A module's items are visible in
   all its files, so a part could take the name of a sibling file's `fn`
   or `const`, as `first` beside another file's `fn first()`, and hide
   that item where the part is bound. The names
   now skip every name the module's other files write too, on each
   route that writes files, a package's modules its root does not reach
   among them: `l => l.0` beside `fn first()` is
   `((first_l, _)) => first_l`. Where another file of the module does not
   lex, so no name it writes is known, the rule leaves the `.0` and its
   error as they are.
2. What they see. In a module of several files, a suffixed part name
   (`first_l`, `second_a2`) where the bare or first name is written in
   another file. Before, the part took that name and hid the other
   file's item inside the closure or function it binds in.
3. Who it hits. Nobody's working program: each file these rules change
   failed to parse. A lone file (`lsc fix main.lsc`) is its own module,
   and nothing changes for it.
4. What to do. Nothing; run `lsc fix` on the module's folder.

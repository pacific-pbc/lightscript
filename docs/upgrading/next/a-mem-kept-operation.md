---
kind: new
fix: none
pr: 17950
---

# `mem.kept()` gives the bytes of freed large blocks the heap keeps for reuse

1. What's new (`lsc doc capabilities`; docs/reference.md, the `mem`
   table): `mem.kept()`, an `int`. It is the bytes of freed blocks of
   1 MiB or more that lsc2's heap keeps for reuse rather than give back
   to the operating system, at most 128 MiB. `mem.taken()` counts them.
   With the default heap and no `mem.split`, `mem.taken() - mem.kept()`
   is what the program's own blocks hold. Under `--memory`,
   `mem.taken()` still counts unmapped large blocks, so the difference
   is higher. Under `mem.split(n)`, `mem.kept()` is the whole heap's, not
   the split's. It is 0 on node. It needs `mem` and does not wait.
2. What they see. Nothing that compiled changes: the name is new and
   `mem` is a capability, so a program's own `kept` keeps its meaning.
3. Who it hits. No one.
4. What to do. Nothing. A program that measured its own memory with
   `mem.taken()` after dropping large buffers can subtract `mem.kept()`
   to leave out what the heap keeps for its next large block.

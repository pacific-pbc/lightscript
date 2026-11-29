---
kind: behaviour
fix: none
pr: 25828
---

# Under `--stack`, a function nothing reaches whose frame is past the whole budget is a warning, not a build error

From a stack-budget follow-up.

1. What changed. Under `--stack`, `lsc build` refused a program where any
   function's own frame was larger than the whole stack budget, even a
   function the program never calls (item 14 of the stack-budget design). Now only a function
   the program reaches is refused. One that nothing reaches, such as a
   library function the program does not call, is a warning that names
   it, its frame and the budget, and the build goes on. `lsc test` and
   `lsc run --dev`, which lower only what they reach, are as before. Bare
   metal still refuses every such function.
2. What they see. Where `--stack 64_kib` and nothing calls `big`:

   ```
   big.lsc:1:1: warning: `big` needs a frame of 96024 bytes or more, past the whole stack budget (--stack 64 KiB), but nothing in this program reaches it, so it builds; a program that calls it could never run it: build that one with a larger --stack, or keep its large values on the heap, as in a List
   ```

   A function the program reaches still stops the build, as before:

   ```
   big.lsc:12004:1: error: `big` needs a frame of 96024 bytes or more, past the whole stack budget (--stack 64 KiB): it could never run; build with a larger --stack, or keep its large values on the heap, as in a List
   ```
3. Who it hits. A native build with `--stack` of a program that holds,
   or imports, a function whose frame is past the budget but never calls
   it: it builds now, with the warning, where it was refused.
4. What to do. Nothing in code. To fix the function itself, keep its
   large values on the heap, as in a List, or build the programs that call
   it with a larger `--stack`.

## Behaviour change

Under `--stack`, a function whose frame is past the whole budget stops
`lsc build` only where the program reaches it; one nothing reaches is a
warning and the build goes on. The refusal came in with item 14
of that design and stopped an importer over a library function it never called.
A build that was refused for such a function now succeeds and prints the
warning.

Not loud: ☑️ the program that builds now could never call the function,
so nothing it does changes; the warning still names the function to its
author.

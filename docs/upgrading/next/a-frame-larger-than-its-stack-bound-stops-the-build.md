---
kind: break
fix: none
pr: 3897
---

# A native build whose stack frame is larger than its bound stops, with an internal error

From a crash from an oversized frame.

1. What changed. Each function that lsc builds checks, on entry, that
   its stack bound fits the task's stack segment. The Rust lsc had LLVM
   compare each function's real frame with that bound as it generated
   the code, and stopped the build where a frame was larger, rather than
   make a program that could write past its segment at run time (which
   is what the program in that issue did, with a crash or worse). lsc2 checks its
   own frames the same way. The estimate that sets the bound now counts
   the stack slots of calls that return large structs and unions, which
   it missed. With the Rust lsc, at the default level no program in
   tests/programs, the examples or lsc2 itself stopped. At `--opt-level 0`
   LLVM could lay out larger frames than the estimate expected: 1 of the
   498 programs in tests/programs stopped (aggregate-results-stack).
2. What they saw with the Rust lsc, whose last release is lsc-89a37e35:

   ```
   lsc: internal error: a function's native frame is larger than the stack bound that its checked entry asks for, so lsc stops the build rather than make a program that would write past its stack segment. ...
   <unknown>:0:0: stack frame size (212568) exceeds limit (134480) in function 'FaCe.' [-Werror,-Wframe-larger-than]
   ```
3. Who it hit. A native build with the Rust lsc at `--opt-level 0` of code that passes or
   returns large structs or unions, or a program that hits a case the
   estimate still misses. The function's name is its compacted name in
   `lsc ir`.
4. What to do. With the Rust lsc, build at the default level (no
   `--opt-level 0`), and report such a program as an issue with the
   message: each such stop was a bug in lsc's estimate.

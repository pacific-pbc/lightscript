---
kind: new
fix: none
pr: 38740
---

# JS output carries no error-trace code when no trace can be read

1. What changed. `lsc build --target node`, `--target dom` and
   `--target script` add no trace location to an error, and keep no trace
   runtime, when the program never calls `e.trace()` and its `main` returns
   nothing that can hold an error. Before, every program kept all of it, whatever its
   `main` returned. The io-error member table is one
   frozen map, and the `$structProto` set-up stays only with `$Struct`. A
   drafts-like script is about 640 B gzipped smaller (7,920 to 7,277 optimized). No source changes, so
   `lsc fix` has nothing to do.
2. What stays the same. A program's output and exit status; a program that
   reads a trace, or whose `main` returns an error, gets the same traces.

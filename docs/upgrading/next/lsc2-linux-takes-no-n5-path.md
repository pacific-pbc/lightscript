---
kind: break
fix: none
pr: 1478
---

# lsc2 refuses a Linux build that only its older N5 path could compile

1. What changed. lsc2 built a program on its older N5 path where N7's
   checker stood aside at it, or where its typed path had no code yet for
   something the program does. That path has no scheduler, so `main` ran
   on the operating system's stack: a deep recursion ended in SIGSEGV,
   and `--stack` did not reach it. Every Linux program is
   scheduled now (docs/upgrading/next/lsc2-main-on-stack-segments.md), so
   for `x86_64-linux` and `arm64-linux` lsc2 never takes N5's path: it
   refuses such a program, as it already did with `--scheduled`. N5's
   path still goes on for `arm64-macos`.
2. Which programs stop building. Only one that N5 could build in full
   and that the typed path could not:
   1. a single file that imports nothing;
   2. inside N5's small subset (integers, `bool`, `print`, functions,
      `if` and `while`; no floats, no `f'...'`, no raw or multiline
      strings);
   3. that N7's checker stands aside at, or that uses something the
      typed path has no code for yet.

   Every program of N5's subset in this repository takes the typed path
   on Linux, so we know of none. A program outside N5's subset was
   refused before too; for it only the message changed.
3. What they see. Where the checker stands aside, a line that names the
   construct:

   ```
   prog.lsc: error: lsc stands aside: `const`
   ```

   Where the typed path has no code yet, its error, at the place of the
   construct it has no code for. N5 named the place of its own
   first refusal, often another construct on another line:

   ```
   prog.lsc:2:27: error: lsc has no `int128` to a float yet
   ```

   `lsc2 build` prints each line as shown. The bare
   `lsc2 <file> -o <out>` prints it after `CompileError: `, the name of
   the error its `main` returns, and so do `lsc2 run` and `lsc2 test`,
   which build with it and pass on what it prints. The `  at` lines of
   the error's trace in lsc2's own source follow it, as after any error
   a `main` returns (docs/upgrading/next/errors-carry-a-trace-and-main-prints-it.md):

   ```
   CompileError: prog.lsc:2:27: error: lsc has no `int128` to a float yet
   ```

4. Who it hits. Builds of such a program for Linux by `lsc2 run`, with
   or without `--dev`, `lsc2 test`, `lsc2 build --dev`, the bare
   `lsc2 <file> -o <out>`, and a prod `lsc2 build` where the typed path
   has no code yet: each of those took N5's path before.
5. What to do. Build the program with lsc's last Rust release, the one
   before R-day, or write the construct the error names another way,
   until lsc2's checker and typed path cover it.

---
kind: behaviour
fix: none
pr: 1058
---

# The heap budget's line names where it ran out (L3.4)

From `lsc/errors-abort-lines` (L3.4 part 2, the abort sites design).

1. What changed. When an allocation that cannot fail finds no room, the
   line on standard error before the `SIGKILL` names the place:
   `lsc: out of memory: the heap budget (64 MiB) ran out in fill
   (grow.lsc:8); build with a larger --memory`, its file named from the
   program's folder as an error trace names it. The place is the
   allocation's function and line, or, for an allocation inside the
   runtime, the calling function and the line of its `fn`. Where the
   runtime cannot be sure, the line is as before
   (docs/m4-strings-lists.md, "The memory budget", item 6).
2. What a project sees. The line is longer. The status (137 from a
   shell, 1 from `lsc run`) and the rest of the output are as they were.
3. Who it hits. No consumer test reads `lsc: out of memory`: 0 tests in
   the nine consumers (the scan of Nov 5).
4. What to do. Where a test or a tool compares the line in full, match
   its start, `lsc: out of memory: the heap budget (`, or take the new
   text.
5. Cost. An optimized build (`--opt-level` 1 or 2, the default) adds no
   code to a success path. It adds a 16-byte marker before each
   function, and the location table's entries for allocation lines.
   At `--opt-level 0` each program allocation passes its place, one
   register move. Measured on the 28 bench/efficiency programs (Nov 5,
   cachegrind, against the same build without places): 16 run the same
   instructions within 0.01%, `error_success` among them; 9 run fewer,
   up to 12.9%, and 3 more, up to 1.3%, likely from code layout. The
   code grows by 2.0 to 3.5 KB a program.
6. Node has no heap budget, so it writes no such line. lsc2 builds write
   the line without a place. A `--target aarch64-none` image writes no
   heap line, as before.


## Behaviour change

The heap budget's line names where the budget ran out, as
` in fill (grow.lsc:8)` before `; build with a larger --memory`
(next release, L3.4). The status is as it was. No consumer test reads
that line: 0 tests in the nine consumers. Where a test or a tool
compares it in full, match its start, or take the new text.

Not loud: ☑️ the line is written only when the heap budget runs out at
run time, just before the `SIGKILL`, and what compares it is a test or a
tool outside the program, which no compile error can reach; the
program's source and its status stay as they were (Nov 6).

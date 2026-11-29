---
n: 19
kind: break
fix: lsc fix
pr: 622
---

# Faster frees and task starts with many tasks

On main (`lsc/rc3-heap-perf`, a port onto RC3).
The count it changes takes a new name, so a program that calls
`mem.used()` stops compiling, and nothing else that compiled does. It removes the costs that the release's
default, the growable heap and OS-backed task stacks, has with many tasks
("Coming from an older pin", item 8).

1. What changed. A free finds whether a block is a task stack in a page
   table, with no lock, and no longer walks the live stack mappings
   (88fe3da5). A task's start reuses a freed stack mapping: freed
   mappings of 64 KiB or less stay mapped for reuse, up to 16 MiB in
   whole OS pages (1b9961ad, 15283967). The growable heap bumps fresh
   blocks from one region (519e565b) and maps at least 64 MiB at a time,
   of which the OS supplies only the pages a program touches (667cfb47).
2. What they see. Speed. On an Apple Silicon Mac, with 10,000 live task
   handles, 2,000,000 freed strings took over 240 s on main at de2094f1
   and take 0.18 s, and bench/efficiency's 100,000 task starts take
   0.16 s, not 1.36 s. That is within 3 to 10% of `--memory 64mb --stack
   16mb`. docs/growable-native-heap.md and docs/native-stack-growth.md
   have the rest, Linux included. With the default heap, the heap's count
   moves in steps of at least 64 MiB, not 1 MiB, and can be far above the
   memory the process holds (docs/reference.md, "Capabilities"), so it is
   `mem.taken()` now: `mem.used()` is a compile error, "`mem.used` is now
   `mem.taken`", whose help says how the count moves
   (tests/help/mem-used-taken.lsc). A process that keeps
   10,000 task handles live still holds a page for each: 167 MB on an
   arm64 Mac, as at 47decb3c.
3. Who it hits. A program on the default that keeps many task handles
   live or starts many tasks: it runs faster. No consumer calls
   `mem.used()` (the CI host's copies of the nine consumers).
4. What to do. Nothing, unless a program calls `mem.used()`: run
   `lsc fix`, which rewrites it to `mem.taken()` and prints a warning at
   each call, and compare the count only with itself, or run with
   `--memory <size>`. A program that set `--stack <size>` only to avoid
   the release default's costs may drop it.

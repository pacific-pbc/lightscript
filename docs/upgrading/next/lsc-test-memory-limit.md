---
kind: behaviour
fix: none
pr: 7016
---

# `lsc test` runs each native test under a memory limit, and takes `--memory`

From an incident on a build host on Nov 13: a test binary grew to 50.9 GiB in
under two minutes, inside its 15-minute `--timeout`.

1. What changed. On Linux, `lsc test` sets each native test's soft data
   size limit (`ulimit -S -d`, RLIMIT_DATA) before it starts, unless a
   lower one is already in force: `--memory <size>`, else a quarter of the
   machine's memory (MemTotal in /proc/meminfo) and at most 8 GiB. On
   macOS there is no default, and `--memory` sets the same limit, which
   macOS may not enforce on the heap's mappings. `lsc test --memory` used
   to be refused; now a size under 1 MiB, or `--memory` with `--target
   node`, is refused instead. Tests under `--target node` get no limit.
   The build is the same with any limit, so `lsc run --dev` of the same
   test still shares it.
2. What they see. A test that allocates past the limit fails with the
   heap's line and a note from `lsc test`:

   ```
   lsc: out of memory: the operating system refused a heap allocation
   [lsc test: the test ran out of lsc test's default memory limit, a quarter of this machine's memory and at most 8 GiB; `lsc test --memory <size>` raises it]
   ```

3. Who it hits. A test that really needs more than 8 GiB (or a quarter of
   a small machine's memory) of data, and the programs it starts, which
   inherit the limit.
4. What to do. Give such a run `--memory <size>`, such as `--memory 32_gib`.

## Behaviour change

`lsc test` runs each native test with its data size limited to `--memory`,
else a quarter of the machine's memory and at most 8 GiB, so a test that
allocates past it fails with the heap's out-of-memory line and a note that
`lsc test --memory <size>` raises it. tests/compiler_lsc2_test.rs,
`a_test_whose_memory_grows_without_end_fails_at_its_limit`, holds it.

Not loud: ☑️ the limit is `lsc test`'s run-time default, not anything a
program's source says, so no compile error can catch it; a test under the
limit runs as before, and `--memory` raises it (the project lead's call
on the default, Nov 13).

# Build speed: the cache, the split link and `--dev`

Status, Nov 4 2026: branch `lsc/fw-build-speed` on `lsc/next-2026-11`
(97eb94d0). It answers a downstream project's friction log of Nov 2: "Toolchain and
builds" items 8 to 11 and "Runtime and performance" item 2.
docs/upgrading/2026-11.md, "Next release: faster builds", says what a
consumer sees; docs/script-mode.md, "The build cache", has the rules.

## What changed

1. `lsc build` uses the `lsc run` cache (Toolchain 9, Runtime 2). A build
   of a program built before copies the kept program to its output.
2. Historical, the Rust lsc's; lsc splits no link and keeps no part cache
   ("The self-hosted lsc", below). A program's IR of 1 MiB or more links split
   (src/split.rs): each function goes to one of 4 to 32 parts by a hash of
   its name, each part compiles in its own clang, at once, and each object
   is kept in the cache (src/part_cache.rs). A rebuild after an edit
   compiles only the parts whose text changed. Each part holds copies of
   the small and `alwaysinline` functions it calls in other parts, for
   clang to inline, and an internal function with one caller stays beside
   it, so a large program runs about as fast as linked whole (Decisions,
   item 3).
   1. For that, names had to stop moving. Compaction named globals and
      types `a`, `b`, `c`... in the order it met them, and code
      generation numbered strings, closures, tasks and services across
      the module, so a one-character edit to a string renamed things in
      about 92% of a large application's 9,399 functions. Now a renamed global or type
      takes its name from a hash of its old name, a string from a hash of
      its text, and a helper from its function and its count there. The
      same edit now changes 1 or 2 functions: `lsc ir` of that application before and
      after three edits (a digit in `app/cli/parser.lsc`, and two edits
      of a string in `app/cli/output.lsc`), compared function by
      function, differs in 1, 1 and 2 of 9,399 functions, and in no other
      line but the new string.
3. Historical, the Rust lsc's: `--dev` still compiled at `-O2` (Toolchain
   9); lsc runs no clang and has no opt level. Measured then, `-O1` saved
   4% of clang's time and `-O0` breaks the stack check (Decisions,
   item 4). A dev build gains what a release build gains: the cache and
   the split link.
4. The output's bytes no longer depend on the `-o` name (Toolchain 8).
   Since lsc signs a macOS program under its file name, as Apple's
   linker does, a macOS program's bytes depend on its file name again,
   not its folder (docs/upgrading/next/a-macos-program-is-signed-under-its-file-name.md).
5. The run cache's limit (`lsc/run/`) is 8 GiB, the top of the Rust
   lsc's tenth of the free disk, from 1 GiB to 8 GiB, until lsc reads
   the free disk, and an eviction says so with `LSC_RUN_CACHE_LOG=1`
   (Toolchain 10). lsc's build cache (`lsc/build/`) keeps 1 GiB
   (`LSC_BUILD_CACHE_MAX_BYTES`).
6. `lsc sources` prints each file a build reads, with its sha256
   (Toolchain 11).

## Comparing two lsc builds

On warm or edit builds, the check cutoff re-checks one kept run in 50
(compiler/lsc/check_cache.lsc, `checkCutoffSampled`). Before a
fix of Nov 26, the draw came from each run's key, so a change
that moved keys, or the same tree built under another commit id,
re-checked other runs: on the repository's merge tool the draw alone moved a no-edit
check by up to about 0.3 s and 100 MB. Now the draw comes from the
checker's own digest and the run's group and first function names, within
a budget of a 50th of the functions, so both arms of an A/B on one checker
draw the same runs. An A/B in which either arm predates the fix, or whose
two arms have different checkers, sets `LSC_CHECK_CUTOFF=off` on both arms.

Since a follow-up (Nov 26), the sample runs by
default only in CI and on our own runners (`fixInCi`: `CI`, `LSC_STRICT_RUNNER=1`,
`LSC_RESERVED_HOST` set, a sandboxed
PR runner's user `pr-run`, a Mac CI host's `MAC_CI_SANDBOX`, any job a build
host's reservation tool starts with `PICK_HOST` set), and within 250 ms of checking
again a check as well as its functions' budget. A developer's or agent's
edit build keys by the checker's digest and checks nothing again. A bench
run under a build host's reservation counts as our runner, so to measure what an edit
build pays, set `LSC_CHECK_CUTOFF=keys` (the cutoff's keys, no sample) on
both arms; `LSC_CHECK_CUTOFF=on` forces the sample anywhere.

## Times

Each time is one `lsc build` of a `git archive` copy of a large application at
66c73f1 (`lsc/trial-rc3-2026-11`), with an empty cache before "cold".
"Warm" builds it again unchanged. "Edit" builds a second copy with one
change, after the cold and warm builds of the first: a digit in
`app/cli/parser.lsc` for main, and a string in
`app/messages/view/format.lsc` for messages_main.
Before (97eb94d0) there is no build cache, so every build is a full
one: its "edit" is a cold build of the edited copy, and it has no
"warm". Both machines were shared with other agents' builds and tests
(load average 30 to 75 on the Mac, 340 to 415 on build host A), so a wall time
can be off by a third either way; the user times and the part counts
are steadier.

1. app/main.lsc: 24 MB of IR, 32 parts and the runtime's unit.

   | machine | mode | build | before | after | parts compiled |
   | --- | --- | --- | --- | --- | --- |
   | Mac (arm64) | `--dev` | cold | 178 s | 108 s | 33 of 33 |
   | Mac (arm64) | `--dev` | warm | 178 s (a full build) | 1.6 s | none |
   | Mac (arm64) | `--dev` | edit | 378 s (a full build) | 79 s | 1 of 33 |
   | Mac (arm64) | release | cold | 194 s | 75 s | 33 of 33 |
   | Mac (arm64) | release | warm | 194 s (a full build) | 3.8 s | none |
   | Mac (arm64) | release | edit | 118 s (a full build) | 68 s | 1 of 33 |
   | build host A (x86-64) | `--dev` | cold | 147 s | 105 s | 33 of 33 |
   | build host A (x86-64) | `--dev` | warm | 147 s (a full build) | 2.8 s | none |
   | build host A (x86-64) | `--dev` | edit | 167 s (a full build) | 69 s | 1 of 33 |
   | build host A (x86-64) | release | cold | 144 s | 119 s | 33 of 33 |
   | build host A (x86-64) | release | warm | 144 s (a full build) | 2.9 s | none |
   | build host A (x86-64) | release | edit | 148 s (a full build) | 71 s | 1 of 33 |

   On build host A a cold build's CPU time fell from 287 s to 258 s to 265 s,
   and its peak memory from 948 MB to 305 MB: llvm-split and ThinLTO are
   gone (Decisions, item 3).
2. app/messages_main.lsc: 3 MB of IR, 16 parts.

   | machine | mode | build | before | after | parts compiled |
   | --- | --- | --- | --- | --- | --- |
   | Mac (arm64) | `--dev` | cold | 32 s | 8.1 s | 16 of 16 |
   | Mac (arm64) | `--dev` | warm | 32 s (a full build) | 0.7 s | none |
   | Mac (arm64) | `--dev` | edit | 25 s (a full build) | 5.9 s | 1 of 16 |
   | Mac (arm64) | release | cold | 25 s | 9.8 s | 16 of 16 |
   | Mac (arm64) | release | warm | 25 s (a full build) | 0.7 s | none |
   | Mac (arm64) | release | edit | 25 s (a full build) | 6.2 s | 1 of 16 |
   | build host A (x86-64) | `--dev` | cold | 22 s | 11.7 s | 16 of 16 |
   | build host A (x86-64) | `--dev` | warm | 22 s (a full build) | 0.7 s | none |
   | build host A (x86-64) | `--dev` | edit | 20 s (a full build) | 5.9 s | 1 of 16 |
   | build host A (x86-64) | release | cold | 22 s | 11.3 s | 16 of 16 |
   | build host A (x86-64) | release | warm | 22 s (a full build) | 0.8 s | none |
   | build host A (x86-64) | release | edit | 20 s (a full build) | 5.9 s | 1 of 16 |
3. Where an edit's time goes now. Main's edit compiles 1 of 33 parts;
   nearly all of its 68 to 79 s is lsc's own front end and code
   generation of the whole program (26 s of CPU on the Mac and 67 s on
   the loaded build host A, the one part's clang included), which must run before
   the part cache can tell which parts changed. That is now the floor of
   the edit loop, and the next thing to make incremental. A warm build's
   1.6 s to 3.8 s is the parse of every source for the cache key and the
   catalog override check.
4. The scripts and raw output are in the batch's report;
   `LSC_RUN_CACHE_LOG=1` prints the "parts compiled" line of each build.

## Decisions

Each is a language or toolchain choice the maintainers may veto; each says what
else was weighed.

1. Names from hashes, not from order (src/codegen/compact.rs). A renamed
   global is four letters of a hash of what it names and a `.`; a type is
   three; an interned aggregate `%T` and three; a string's identity is its
   text; a closure, task or service helper is its function and its count
   there. A collision takes the next try of the hash, so the global that
   compaction meets first keeps the name: about 13 of its 15,000 do.
   1. Rejected: keeping the old order-numbered names and splitting with
      llvm-split. Every edit renamed most of the module, so no part's text
      survived it and the part cache could never hit.
   2. Rejected: keeping each symbol's full name. It needs no hash, but
      compaction exists because those names were most of that application's IR, and
      the numbered strings and helpers would still move.
2. Parts by a hash of each function's name (src/split.rs). A global goes
   with the first part that uses it; an internal function that one other
   function alone names goes with that function; a definition another part
   uses becomes `hidden`, and the other parts declare it `hidden` too, but
   a thread-local `dso_local`: a part at `-O0` drops its copies uncompiled,
   and a `hidden` thread-local that only a copy named is left as an
   undefined symbol without the thread-local type, which GNU ld rejects.
   The count is one part per 256 KiB of IR, as a power of two from 4 to
   32, and none under 1 MiB, so it depends on the IR's size and never on
   the host: the same IR gives the same bytes on a laptop and on a 64-core
   machine.
   1. Rejected: llvm-split's own partitions, which balance by size and so
      move functions between parts after any edit.
   2. Rejected: a part per source module. It follows the source better,
      but parts would be as uneven as the modules, so the largest would
      set the time, and lsc would have to carry each function's module
      through code generation and compaction.
   3. Rejected: an object per function: 9,000 clang processes.
3. No link-time optimization across parts. Each part holds a copy,
   `available_externally`, of each `alwaysinline` function and each
   function of at most 64 instructions that it calls in another part, so
   clang inlines across parts much as in one module, and the parts' objects
   link as they are. The cost, measured on build host A with lsc checking itself
   (medians of 3 to 5 runs, all builds of the same lsc):

   | lsc linked | check time | against before |
   | --- | --- | --- |
   | before: llvm-split and ThinLTO | 35.8 s | |
   | split, `alwaysinline` copies only | 93 s | +160% |
   | split, copies up to 16 instructions | 54 s | +51% |
   | split, copies up to 64 instructions | 39.7 s | +11% |
   | split, copies up to 128 instructions | 40.7 s | +14% |
   | split, copies up to 64, internal functions with their caller (chosen) | 39.3 s | +10% |
   | split, then ThinLTO across the parts | 37.9 s | +6% |

   A later run of the committed Rust lsc, with its own build of the
   self-hosted lsc, took 39.3 s against 35.2 s before: +12%.

   1. Rejected for now: ThinLTO across the parts, the last row. It is 4%
      faster at run time, but its link compiles every part's code again,
      so an edit costs a full backend unless the linker's own ThinLTO cache
      is set up, which differs by linker (gold's `cache-dir`, ld64's
      `-cache_path_lto`, lld's `--thinlto-cache-dir`) and has no macOS
      precedent in lsc. A cold build costs about the same either way (a
      build of the self-hosted lsc on the loaded build host A: 655 s with
      ThinLTO, 644 s as chosen, 700 s before). It is the follow-up if 10%
      matters more than the edit loop, for release builds only.
   2. Rejected: a part per source module, or by call graph, to keep
      callers with callees: it trades stable parts for fewer calls across
      them (item 2).
   3. A safety rule comes with it: a module where a call across parts would
      pass a first-class aggregate of more than 512 bytes past its size
      (a `[12288 x i8]` by value takes 98,304 bytes of stack: a register or
      an 8-byte slot per scalar) links as one module. In one module clang
      can fold such a call to an internal function, and the stack check's
      bound counts the aggregate's size only; split, the test
      `checked_entries_handle_aggregate_arguments_and_returns_larger_than_initial_segment`
      overran its segment. The right fix is for that bound to count a
      call's lowered arguments (src/codegen/stacks.rs), a follow-up. No
      program measured comes near: the most is 28 bytes in that application's
      messages_main, 112 in its main and 98 in the self-hosted lsc.
4. Historical, the Rust lsc's (lsc runs no clang and has no opt level):
   `--dev` stays at `-O2`. Measured on build host A over that application's 32 parts compiled
   at once: `-O0` 17.9 s wall and 55 s of CPU, `-O1` 40.9 s and 130 s,
   `-O2` 39.9 s and 136 s. `-O1` saves 4% of the CPU, which is not worth
   a second set of objects in the cache. `-O0` saves 59%, but it breaks
   the stack check: `lsc_stack_fits` keeps 1 KiB below a task's stack for
   the runtime helpers a check does not cover, and a task's stack has no
   guard page; at `-O0` the deepest chain of those helpers takes
   1,360 bytes, where it takes 744 at `-O2`. A dev build at `-O0` would
   need a larger reserve for dev builds and a test that measures the
   helpers' frames at each level; that is the follow-up, and the times
   above say what it would buy: about 20 s of a cold dev build of the application,
   and a few seconds of an edit.
5. The cache's limit is a tenth of the disk free to it, counting the
   cache's own bytes, from 1 GiB to 8 GiB. `LSC_RUN_CACHE_MAX_BYTES` still
   sets it. lsc reads no free disk yet: until an `fs.freeBytes`
   operation (statfs) lands, it keeps a fixed 8 GiB, the top of that
   range, as an interim (compiler/lsc/run.lsc, `runCacheLimit`; Nov 14).
   1. Rejected: a fixed limit. 1 GiB, as before, holds about 40 builds
      of the application (an 11 MB program and 14 MB of objects), but `lsc test`
      keeps a program for each test file, and one machine's checkouts,
      branches and lsc versions share the cache; a larger fixed limit
      fills a small disk.
   2. Rejected: no upper bound. A tenth of a 2 TB disk is more than any
      consumer has asked to keep.
6. `lsc sources` prints `<sha256>  <path>`, `sha256sum`'s format, sorted
   by path, and lists files on disk only: each source, `package.lsc`,
   `package.lock` and `catalog-read-overrides.toml`. The packages lsc
   carries are left out, since lsc's own hash covers them.
   1. Rejected: JSON. A shell script and `sha256sum -c` read this as it
      is; a tool that wants JSON gets it with one line of `jq -R`.
   2. Rejected: naming carried packages by a made-up path. Nothing could
      check those lines, and a build rule already keys on lsc.
7. Historical, the Rust lsc's; lsc signs an arm64 macOS program under its
   output's file name ("The self-hosted lsc", below), so there the bytes depend on that
   name. With the Rust lsc, each native program linked as `program` in a
   directory of its own, and was copied to the output. macOS's linker
   signed a program under its file name, and the ELF symbol table named
   the `.ll` beside it, so this made the bytes independent of `-o`.
   1. Rejected: re-signing with a fixed identifier after the link. It
      needs `codesign`, which a Linux cross build does not have, and it
      leaves the ELF name.
   2. Rejected: a hard link from the cache to the output. It saves the
      copy, but a later `strip` or `chmod` of the output would change the
      kept program too. The self-hosted lsc makes that link where no clone
      can be made only with `LSC_OUTPUT_LINK=on` (off by default): it makes
      the entry read-only (0555) and serves it only while its size, inode,
      mtime, status change time and mode hold, recording them again after
      the link. It is off because the output shares the entry's inode: a
      write, `chmod` or removal of the output sets the entry's status
      change time, so the next build is a miss; and a confined child with
      `fs.write` where the output is, alive while it is linked, may
      `chmod` it, write it in place and set its mtime back in the moment
      before lsc records the linked entry's identity, which the cache
      would then serve.
      A confined start's walk for second names no longer removes the
      linked entry: it leaves `build/` out, as the status change time
      holds what the walk held there (since Dec 9 2026).
8. `lsc build` and `lsc run` share a cache entry only when `lsc run`
   warns of no node gaps (`// targets: native`, or `LSC_NODE_GAPS=off`).
   `lsc run` warns of them and `lsc build` does not, and an entry replays
   the warnings of the build that made it, so a hit prints exactly what a
   miss would. Rejected: keeping one entry and checking for the gaps on
   a hit, which needs the front end that a hit is there to skip.

## The self-hosted lsc

The self-hosted lsc (compiler/lsc) keeps both caches: `lsc run`
and `lsc test` keep programs in `lsc/run/`, and `lsc build` keeps its
executables, with each module's check, lowering and link, in
`lsc/build/` (compiler/lsc/build_cache.lsc), so items 1 and 5 hold with
their own limits (`lsc/run/` 8 GiB, `lsc/build/` 1 GiB), and it prints
`lsc sources` (item 6). It writes its own executables with no clang, so
items 2 and 3, the split link, its part cache and clang's `-O` levels,
have no counterpart there. Item 4 holds for the output's folder: lsc's
ELF writer names no file, but it signs an arm64 macOS program under its
file name, as Apple's linker does (compiler/lsc/home_file.lsc,
`signedFor`), so there the bytes depend on the file name.

## The summary line

`lsc build` and `lsc check` end with one line on standard error that says
what the caches gave and how long the command took, so a slow build says
how much it read back from the caches: a cold build reads nothing back, a
no-op takes the executable whole from the build cache, and an edit should
read back all but the modules it touched.

```
checked 144 modules (130 cached) in 4.6 s
built build/app: checked 144 modules (130 cached), lowered 726 runs (708 cached) in 10.5 s
built build/app from the build cache in 0.1 s
```

1. "modules" are the modules the check cache ran over, each module with
   a run of its own (a module whose only function is the check's last one
   has none, and is not counted), and their "cached" the modules it read
   back whole: each of a module's runs (its body, and with `--tests` its
   tests) was read back (compiler/lsc/check_cache.lsc,
   `checkModuleCount` and `checkModulesKept`). A module checked again
   because it warns is not cached. "runs" are the module runs the
   lowering cache keyed, and their "cached" the runs it read back
   (compiler/lsc/lower_cache.lsc, `reuseFor`): a count of runs, not of
   modules. A part whose cache did not run is left out. `built out in
   2.0 s` reports no check or lowering counts; unit or link caches may
   still have been used. Node, js and dom builds use this form and name
   the module they wrote (`built main.mjs in 0.4 s`).
   `LSC_BUILD_CACHE_LOG=1` names each module that missed.
2. It prints where the command took 1 s or more and standard error is a
   terminal; `lsc build --timings` always prints it, after its `lsc
   timing: build` line (`lsc check --timings` prints the check's own
   phases, `lsc timing: load` to `lsc timing: typecheck`, and `withheld`
   for a folder). A tool that
   reads lsc's standard error through a pipe sees no new line unless it
   passes `--timings` or sets `LSC_BUILD_SUMMARY=on`.
3. `LSC_BUILD_SUMMARY=on` prints it after every `lsc build` and `lsc
   check` that passes, but for those of item 4, as for a measurement
   script; `LSC_BUILD_SUMMARY=off`
   never, even with `--timings`. An unset or empty `LSC_BUILD_SUMMARY`
   uses the default behavior; a nonempty value other than `on` or `off`
   is refused before source loading.
4. `lsc run` and `lsc test` print none. Compiler children receive
   `LSC_BUILD_SUMMARY=off`. This prevents a successful check's summary
   from becoming a warning; successful build output is discarded.
   `lsc build --page` prints none either. `lsc check --each` prints
   none, from itself or its children, under any setting: it ends with its
   own `lsc check --each: N programs, ...` line.
5. A failed build or check prints none.

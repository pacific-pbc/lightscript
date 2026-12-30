# Efficiency benchmarks

Small programs behind the project's efficiency audit.
Each one measures one mechanism, and prints a result so that the optimizer
cannot remove the work.

## Run

1. `cargo build --release`
2. `lsc run bench/efficiency/run -- 5`, from the repository root, builds
   every `.lsc` file with `lsc build` (but read_split, compare_medians and
   testrunner_affected, which read input only compare passes: it says it
   skipped them; testrunner_affected reads a private tree and is not in the
   public copy),
   builds the `.c` baselines with `clang -O2`, and prints the median wall
   time of 5 runs of each.
3. It also times `lsc build` on steady (the largest LightScript program),
   and `lsc ir` alone (the front end, without clang).
   1. The input is a frozen copy in `bench/efficiency/steady/`: `main.lsc`
      and `lib/*.lsc` from lightscript 8c75e23c. Steady itself moved to
      its own repository on Oct 7 2026; the copy keeps the timings comparable.
      A breaking change that the copy hits gets its `lsc fix` migration
      and nothing else, as the 9 waits did.
4. It prints the load average first. On a loaded machine, compare only
   numbers from the same run.
   - To time a program on node, build it with `lsc build --target node
     --main`. Without `--main`, `--target node` makes a library that never
     runs `main`: node prints nothing, and in a script that also runs the
     native build, every timing line comes from native (Nov 25, 2026:
     json.quote's first JS comparison was native numbers for that reason).
5. `lsc run bench/efficiency/m25-run -- 21`, from the repository root,
   compares generator and `while` sums over 10 million integers in
   alternating paired trials. It checks both sums and retains original and
   optimized LLVM IR for inspection. It times each run with
   `clock.monoNs()` (CLOCK_MONOTONIC nanoseconds), one run per sample, as
   the node runner it replaced did.

## Against C, Rust and Go

The comparison harness, which stays outside the public copy, times these programs
against their ports in `ports/c`,
`ports/rust` and `ports/go`. The method and the results are in
[docs/runtime-speed.md](../../docs/runtime-speed.md).

1. It needs clang 19 or later (for lsc on x86-64), cargo and go on
   `PATH`. From the repository root, after `cargo build --release`, run the
   harness with these flags (`lsc run <harness folder> -- [flags]`, where
   `<harness folder>` is the comparison harness's folder; the harness is
   not in the public copy).
2. The flags:
   1. `--runs <n>`: rounds, 11 by default. Each round runs every variant
      of a program once, in an order that rotates each round.
   2. `--only arith,spawn`: only these programs.
   3. `--phase build` builds every variant into `<work>/bin` and stops;
      `--phase measure` times what is there. Build on one host, copy
      `<work>/bin` with `rsync -a --delete` (so no older copy survives),
      and measure on a quieter one. The build phase also
      builds the harness itself into `<work>/bin/compare`, so the quiet
      host needs no lsc: run `<work>/bin/compare --phase measure --work
      <work>` there. It deletes each old binary before it builds it, and
      writes `<work>/bin/tools.txt` last, with a `built=` line for each
      variant it built and a `failed=` line for each it could not (a
      failed `cargo build` fails every Rust variant). The measure phase
      times only the `built=` variants, so not a binary left from an
      earlier build or one outside the build's `--only`: it lists the
      others as not built. It stops when there is no tools file, and the
      build phase exits 1 when the harness does not build. All of that
      assumes a build phase that exited 0: after one that didn't, an
      older `tools.txt` can be left behind to vouch for old binaries.
   4. `--work <dir>`: where the binaries, outputs and results go
      (default `$TMPDIR/lsc-runtime-compare`).
   5. `--max-load <per CPU>` (0.25) and `--wait-quiet <s>` (0): before
      each run it waits up to that many seconds for the 1-minute load to
      drop under the limit. The record counts the runs above it.
   6. `--lsc`, `--clang`, `--cargo`, `--go`: the tools; `--lsc-commit`
      and `--label` go into the record.
   7. `--lsc2 <compiler>`: also build every program with this second
      compiler (`<compiler> <file.lsc> -o <out>`, from the repository root,
      where it reads `runtime/`), as the `lsc2` column, the harness's name
      for it. The report adds `lsc2 ÷ lsc` to each table and the cut-over
      gate: the median of that wall-time ratio over the 16 programs pinned
      in report.lsc's `gatePrograms` (those where the Rust lsc took at least
      40 ms in the baseline), slowest first. A program counts only when all
      its runs with both compilers were good; the report names any other,
      with why, and lists the programs outside the gate after the table.
      The measure phase takes the column from the build's
      `<work>/bin/tools.txt`, so it needs no `--lsc2`. `--lsc-commit` names
      the commit of both compilers. See docs/runtime-speed.md, "lsc against
      the Rust lsc -O2".
   8. `--out <file.json>`: the record (default
      `<work>/results/<host>-<time>.json`).
   9. `--tree-tar <file.tar>`: a `git archive` tar of a large program,
      which the measure phase unpacks into `<work>/tree/<tar name
      without .tar>/` for `testrunner_affected`, and again only when the
      tar's identity (the commit `git get-tar-commit-id` reads, its path,
      size and modified time) differs from the last unpack's, emptying the
      folder first. The record's `tree_tar` names that identity. Without
      the flag that program is not measured. The nightly bench passes its
      pinned one (4fe5c691) when the measured commit's compare takes the
      flag, and otherwise notes on its line that it didn't.
      testrunner_affected reads a private tree and is not in the public
      copy, so there this flag measures nothing.
  10. `--recheck on|off` (default off; acts only with `--lsc2`). The
      register-allocation step gates pass `--recheck on`. The cut-over gate,
      which compares lsc with the Rust lsc and has most rows over 1%, leaves
      it off. With it on, a program whose `lsc2 ÷ lsc` wall median is over
      1.01 is rerun alone, both compilers' builds in 11 interleaved rounds.
      It loses only when all 11 rounds count, that rerun's median ratio is
      over 1.01, and the `--lsc2` build is slower in at least 8 of the 11. A row that loses is built again
      at three shifted code placements (pads of 3, 5 and 8 statements) and
      rerun at each. It is a loss when it loses at 3 or more of the 4
      placements (the one as built and the three pads); otherwise it is
      `placement-sensitive`.
      - The shift is a never-called function appended to a copy of the
        program's main file. It moves the code compiled after that file
        (imported modules and the runtime helpers) by an odd multiple of
        32 bytes, and leaves the instructions a run executes unchanged
        (the harness's recheck script has the measured offsets).
      - The copy is written beside the source and removed after the build;
        compare removes any a killed run left when it starts. Two compare
        runs must not share one checkout.
      - The output's "lsc2 rows over 1%" section and the record's
        `lsc2_rechecks` give each placement's ratio, slower count and load.
      - A rerun with fewer than 11 counted rounds, a padded build that
        failed, and the measure phase (which builds nothing) leave a row
        `unsettled`.
  11. `--base-tree <dir>` (default: this tree). The lsc column builds from
      that checkout: its source, its working folder, and its padded copies
      under `--recheck on`. The `lsc2` column and the ports still build from
      this tree. With `--lsc` set to the compiler built from that checkout,
      the base side gets its runtime and the head side this tree's, so a
      change that touches the runtime goes through `--lsc2 --recheck on`.
      The harness itself is then built with `--lsc2`, this
      tree's compiler. For
      example, to compare a runtime change against main, with lsc built in
      each tree (`lsc build compiler/lsc -o <out>`, run from that tree), run
      the harness with `--lsc <main's lsc> --lsc2
      <head's lsc> --base-tree <main checkout> --recheck on --only spawn`
      (the whole command is `lsc run <harness folder> --` followed by these flags, with `<harness folder>` as in item 1).
      Without the flag, both columns read this tree's `runtime/`, and a
      runtime change shows on neither side, or on both. The build phase
      writes the base tree and its commit to the tools file, and the
      record's `tools.base_tree` and the report read them from there, so a
      `--phase measure` run on another host keeps them. The commit is named
      only when the base tree is the top of its own git checkout; a `git
      archive` tree gives "an unknown commit".
3. Before timing, each port runs once and must print what the lsc
   program prints, with the numbers after `ms=`, and after `_us=` or
   `_ns=` when its name is the line's first word with no space before
   it (`page_ns=1265`), taken out (a self-timed program's times;
   `tokens=` and compare_medians' `  <program>/<variant> n=<N>
   median_us=<V>`, whose V is its output, are no times). So must the `--lsc2` build. A row printed in us or ns keeps its
   unit: the report shows it there, and the record gives its `ms` (to 9
   decimals) with its `unit` and its `value` in that unit.
4. Records of past runs stay with the harness, outside the public copy,
   and so do the sample records that the `compare_medians` program reads
   as its input.

## Judging a change

A change that moves code (inlining, register allocation, code layout,
cold-path placement, a runtime function's size) can move a program's
cycles by 3 to 6% through alignment alone, with no change to the work
it does (the spread jsonbench showed between the two layouts below on a
bench host, Dec 1-2, 2026). A win measured on one program at one layout can be that luck.
So, for such a change:

1. Judge it on cycles (`perf stat`, 3 or more runs on each side, base
   and head alternating, with the host's load beside each run) and on
   wall time over 21 interleaved rounds of base and head, beside an A/A
   (base against itself) that shows the noise. Fewer instructions or
   fewer store-to-load forwards are not evidence on their own: changes
   that cut either have measured slower.
2. Measure it at two layouts at least: as built, and built with
   `LSC_FUNC_ALIGN=off` set for the `lsc build` (and for the harness's
   build phase), not only for the run. Check that it took effect, for
   example with `nm -n` on the binary: some functions should start on an
   odd multiple of 32 bytes. A win that is gone, or reversed, at the
   second layout is alignment, not the change.
3. Measure it on a large real program too, such as the compiler building
   one of these programs, not only on the small programs here. jsonbench,
   which is not one of them, is especially layout-sensitive.

`--recheck on`'s placement pads (above) shift the code after a program's
main file; they do not change function alignment, so they do not replace
item 2. The harness does not yet run both layouts by itself.

## Programs

| Program | Measures |
| --- | --- |
| `empty.lsc` | startup and teardown, with the budgets reserved (older numbers include the prefault) |
| `spawn.lsc` | 100,000 task starts and waits |
| `then.lsc` | 100,000 task starts, each with a `.then` continuation that is waited |
| `narrowed_writes.lsc` | narrowed calls under `fs.write.under(dir)` that make 0, 1 and 100 writes (200,000, 20,000 and 200 calls); each line is the mean nanoseconds a call. It guards the cost of resolving a narrowing's root once at the call |
| `pingpong.lsc` | 100,000 channel round trips between two tasks |
| `select_pingpong.lsc` | `pingpong.lsc` with the replier waiting in a two-arm `select`; in compare's set (C, Rust tokio, tokio on 1 thread and Go ports; no plain std Rust one, as `std::sync::mpsc` cannot select): it times a select's wait and wake |
| `select_fanin.lsc` | 300,000 values from three producer tasks, each taken by a three-arm `select`; in compare's set (the same ports) |
| `service.lsc` | 100,000 service calls |
| `map_int.lsc`, `map_string.lsc` | 200,000 inserts and 200,000 lookups |
| `map_grow.lsc` | 2,000,000 inserts into a `Map<int, record>` and a `Set<int>`, each timed, printing every insert of 2 ms or more and the count; not in compare's set: it checks that no insert pays for a whole growth |
| `map_churn.lsc` | 700,000 `int` keys, then 3,000,000 timed steps that each remove the oldest key and insert a new one, printing every step of 2 ms or more, the count and the total; not in compare's set: it checks that compaction never takes one step a whole rebuild |
| `map_drain.lsc` | 1,000,000 `int` keys loaded, then drained to 600,000, 300,000, 140,000 and 60,000, printing VmRSS, `mem.taken()`, `mem.kept()` and the map's own share after each stage; not in compare's set: it shows what a draining map holds |
| `concat.lsc` | 1,000,000 appends to one string |
| `concat_bytes.lsc` | 1,000,000 appends of 10 bytes to one unaliased `Bytes`, as `concat.lsc` appends to a String: `now b = b + piece` takes `b`'s buffer and appends in place, with no atomic step (`lower_strings.lsc`, `takesBinding`); not in compare's set (no ports) |
| `bytes_codec.lsc` | `u32Le` over a 1 MiB `Bytes`, then `pushU32Le` into a fresh one, 20 rounds: the fixed-width codecs that gained an offset add (`lower_bytes.lsc`, `bytesReadNumber`); not in compare's set (no ports) |
| `field_append.lsc` | 1,000,000 calls of a method that appends a chain of three pieces to a field, the shape of `JsonWriter.key` (`lib/json/writer.lsc`): `now self.output = self.output + ",\"" + key + "\":"`, a 6-byte key, 10 bytes a call; in compare's set with a Rust port only, which makes three `push_str` calls in a method that is never inlined |
| `chain_text_field.lsc` | 1,000,000 calls of a method that appends a chain with a built-in `.text()` piece to a field, a derived JSON encoder's int member: `now self.out = self.out + ",\"" + key + "\":" + n.text()`; the chain takes `n.text()` in place; in compare's set with no port |
| `chain_text_binding.lsc` | 1,000,000 appends to a binding of a chain whose built-in text pieces read the binding: `now s = s + "," + i.text() + ":" + s.length().text()`; lsc's chain takes them in place; in compare's set with no port |
| `push.lsc` | 1,000,000 list pushes and a sum |
| `push_strings.lsc` | 20,000,000 pushes of `"a"` onto `List<String>`s, timed; not in compare's set: it checks that a push of an element that holds a buffer stays in line |
| `arith.lsc` | 100,000,000 saturating adds |
| `sum.lsc` | 10,000,000 saturating adds, sized for the node target |
| `signed_div.lsc` | 50,000,000 rounds of signed `/` and `%` by the constants 10, 7, -3 and 8, of dividends of both signs, which native code takes without a divide instruction; not in compare's set (no ports) |
| `m25-generator.lsc`, `m25-while.lsc` | 10,000,000 integers, summed through a generator or a direct loop |
| `generator_nested.lsc` | 10,000,000 integers through nested generators, 1,000 outer items of 10,000 inner ones, with a `continue` and a `break` in the inner loop |
| `generator.lsc`, `generator-waiting.lsc` | 1,000,000 integers from a generator, summed by a `for`, sized for the node target; the second file makes every `Seq<int>` reader take the waiting protocol ([Slice T4](../../docs/j1-js-backend.md)) |
| `cow_copy.lsc`, `cow_copy.c` | 100 copy-on-write copies of an 8 MB list, against `memcpy` |
| `closure_map.lsc` | 10 rounds of `xs.map` over 1,000,000 items |
| `print.lsc`, `print_write.c`, `print.c` | 100,000 lines of output: against the same two unbuffered `write` calls per line, and against buffered `printf` |
| `segment_cross.lsc` | 1,000,000 calls that each cross one stack-segment boundary (depth 1,000; at 300 nothing crosses, so builds that match at 300 and differ at 1,000 differ in a crossing's cost; each call at 1,000 also makes 700 more calls): a spare segment's take and give-back; not in compare's set |
| `alloc_serial.lsc`, `alloc_parallel.lsc` | the same 1,600,000 small allocations on one task, then on 8 tasks |
| `alloc_handoff.lsc` | 8 consumers each drop 20,000 short strings that a producer task made, which fills their threads' heap caches, then make 200,000 small allocations each |
| `alloc_fresh_serial.lsc`, `alloc_fresh_parallel.lsc` | 1,600,000 small strings kept until summed, so each is a fresh block, on one task, then on 8 tasks; it guards lsc's per-thread heap chunks |
| `literal_serial.lsc`, `literal_parallel.lsc` | 8,000,000 evaluations of two string literals on one task, then on 8 tasks, which share each literal's buffer (small-string literals need no writes) |
| `value_copy.lsc` | 10,000,000 copies and calls of a union that holds 0, 1, 4 or 16 buffers: the cost of copying a value |
| `field_read.lsc` | 10,000,000 reads of an `int` field of a struct that also holds 0, 4 or 16 strings |
| `element_read.lsc` | 10,000,000 element locals, `x = items.get(i) ?: continue`, of a list of structs that hold strings and a list; with `LSC_BORROW_ELEMENTS` on and off |
| `small_eq.lsc` | 10,000,000 structural `==` on small structs and unions, with and without a list |
| `small_eq_varying.lsc` | 10,000,000 structural `==` per row on small values whose operands change each pass, so no compare can be kept from one pass to the next (`lower_invariants.lsc`): the cost of the compare itself, which `small_eq.lsc`'s loops over values that never change no longer show; a `Name` row and a `Units` row, each printing its own ms; not in compare's set (no ports) |
| `borrow_chosen.lsc` | structural `==` on operands a flag chooses each pass, `x = if flip: a else: b`, 10,000,000 times each, on a `Name`, a `Units` and a `Name \| Units` union; each row prints its own ms. It guards `x` borrowing the chosen parameter (`lower_moves.lsc`, `borrowedArms`), where it copied the arm and counted each buffer it held; not in compare's set (no ports) |
| `list_pass.lsc` | 1,000,000 calls that pass a 1,000-item list; about 200 s on the node target, which copies the list at each call |
| `small_eq_paths.lsc` | 2,000,000 structural `==` per row on `List<int>` paths of length 1 to 8, and on a small struct; each row prints its own ms, on native and on node (`lsc build --target node --main`) |
| `str_eq_same.lsc` | 20,000,000 String `==` per row on 64-byte texts: `same` (one String against itself), `equal` (the same bytes in two buffers), `differ_end`, `differ_first` and `lengths`; each row prints its own ms; the measure for any change to String `==` (a same-data shortcut was dropped on Nov 26: in its runs on a bench host, `differ_first` rose to 1.149 of base); not in compare's set (no ports) |
| `read_split.lsc` | `fs.readTextStrict` of jsonbench's 10 MiB input and `split("\n")` of it, 5 times; each row prints its median ms (the compare harness passes the input) |
| `read_files.lsc` | 1,000 files of about 1 KB in a temporary folder: `fs.list` and `fs.readTextStrict` of each, 20 times a round; prints the median ms of 5 rounds (the Rust port reads them with `read_dir` and `read_to_string`) |
| `trim_lines.lsc` | 850,000 generated source-like lines (30 MB, about 10% starting with `import `, ASCII and non-ASCII White_Space at the ends, non-space non-ASCII in the middle), split on `"\n"`, each trimmed and tested with `startsWith("import ")`, 5 times; `split_ms`, `trim_ms` and `total_ms` are the medians, and the time to generate the text is in the wall time only. It guards `trim` reading only the ends of a line: on Nov 13 a `trim` that looked up every code point made that program's `testrunner.affected` 16 times slower. Rust's `str::trim` and Go's `strings.TrimSpace` strip the same set, Unicode White_Space, and every port prints the same `trimmed_bytes` |
| `find_text.lsc` | 500 generated source files of about 10 KB (5 MB), and `contains` of 12 paths and words in each, most of them in few files or none, 5 times; `contains_ms` is the median. Then `periodic_ms`: 20 searches of 1 MB of `a` for 80 bytes of `a` with one `b` in the middle. It guards `contains` skipping to the bytes that can start a match, as Rust's and Go's searches do: on Nov 14 a search that tried every offset was 18 times Rust's time in testrunner_affected's `mentioning`; and the periodic row guards its worst case staying linear. Every port prints the same `found` |
| `error_success.lsc` | 20,000,000 calls that succeed, each passed up with `!`, through `int \| Bare` (an error with no field), `int \| Bad` (one String field) and `int.parse`; each loop prints its own ms (error traces, L3.3) |
| `read_at.lsc` | `FileHandle.readAt` of 4 KiB pages of a cached 4 MiB file, 200,000 a round, each a page 7 on from the last, then 200,000 reads of its first 100 bytes, as lib/sqlite_disk reads a database; `page_ns` and `header_ns` are the median ns a call over 5 rounds. It guards small reads going direct on the task's thread (runtime/files.lsc, `readChunk`): through the I/O thread each one cost about 21 µs (the Rust port uses `read_at`) |
| `sqlite_commit.lsc` | A database service's request shape on lsc/sqlite (a read, then BEGIN IMMEDIATE, an UPDATE of the row, an audit INSERT and COMMIT at synchronous=FULL, in WAL mode; lib/sqlite/tests' `--wbench app-full` workload), 1,000 commits a round on a new database, in `heap` (that service's open of today) and `shared` (the opt-in mode on the real `-shm`); rows `<mode>_1000_commits` and `<mode>_p99_commit`, the medians over 3 rounds. compare lists it, and carries the runtime's direct-write line, where `LSC_IO_DIRECT_LOG=1` prints one, as rows `io_slow_writes` and `io_slowest_write`. |
| `compare_medians.lsc` | a real JSON read: 8 of the harness's records of Nov 5 to 13 (1.4 MB, kept outside the public copy with the harness), parsed with lsc/json (serde_json's `Value` in Rust), every run of every variant walked, and the median wall time and self-timed row of each program and variant taken and formatted as a line in microseconds, all inside each of 30 timed rounds; the last round's lines are printed once, after the rounds; `parse_ms` (reading the 8 files and parsing them), `walk_ms`, `medians_ms` (sorting the keys and taking each median, making the printed lines) and `total_ms` are each phase's total over the 30 rounds. lsc/json's `Doc` decodes a string or number when `getString` or `getFloat` asks for it, in the walk, and serde_json's `Value` while it parses, so only `total_ms` (and the wall time) compares like with like |
| `long_label.lsc` | a real scan: a large program's browser guard reading a 100 KB label ("lorem ipsum dolor sit amet " 1,850 times, "City ", the filler again; at a pinned commit): its camelCase word split and ASCII runs, every join of two to five neighbours, then the pool's distinct tokens by `unique` and by `Set` adds, 5 times; `split_ms`, `joins_ms`, `unique_ms`, `set_ms` and `total_ms` are the medians. It guards counted-key map inserts: until Nov 14 each hashed and probed two or three times, and lsc's `unique` took 2.2 times the Rust lsc's time and its `Set` adds 1.4 times (on a CI host). That was a small part of the guard's decide() gap to the Rust lsc (+10% to +9%); `split_ms` times the per-character work behind the rest. The Rust port's sets hold borrowed `&str`s |
| `pipeline_cpu.lsc` | a producer and a consumer that each do about 2 µs of CPU work per value, 20,000 values through a channel of 8 places, on default workers; not in compare's set (no ports): on main the pair runs in parallel (54.6 ms on default workers, 96.0 ms on one worker, a bench host, Nov 24), so a placement change that puts the pair on one worker shows as about the one-worker time |
| `phase_change.lsc` | a producer and a consumer that hand off 100,000 cheap values through a channel of 16 places, then 10,000 values with about 2 µs of CPU work on each side, on default workers; not in compare's set (no ports): it guards against a reverted scheduling option under which a wake would move the producer to the consumer's worker in the cheap part and give it back once its runs turned long, so the CPU-heavy part still runs in parallel |

### Structural == rows

`small_eq.lsc` and `small_eq_paths.lsc` measure what one structural `==`
on a small value costs when a real program pays it: on a different pair of
values each time.

1. Each loop compares `xs[k]` with `ys[k]`, where k is `i & 1`: two pairs,
   built up front, four separate values, all equal (or, in
   `path8_last_differs`, all unequal). Every value has its own buffer, so
   no pointer-equality shortcut applies, except in `path8_same_buffer`,
   where `xs` and `ys` are one list on purpose. The Rust and Go ports pick
   their operands the same way, so every column pays the same indexing:
   one bounds test per list. lsc indexes with `xs[k]` under
   `if k < xs.length() and k < ys.length()`, not `xs.get(k) ?: ...`:
   on Nov 13 (a CI host, lsc 46775b59) `get` took `path8_equal` from 16 ms
   to 63 ms, since each `get` retains the element it returns, so the row
   would have measured `get` rather than `==`. For the same reason k is
   `i.bitAnd(1)`, one `and`, not `i % 2`, which lsc compiles to `idiv`.
   lsc's loops (disassembled, lsc 46775b59) hold no `idiv`, no `lock`
   instruction and no call: the compare is inlined.
2. The loop's own cost, per pass: the `and`, two length loads and bounds
   tests, and the element addresses. The same loop with the compare taken
   out takes about 1.45 ns a pass in lsc (a CI host, Nov 13: 3 ms for
   2,000,000 passes, 14 to 15 ms for 10,000,000, 145 ms for 100,000,000). Rust's and Go's loops run the
   same steps (their disassembly shows the `and` and both bounds tests
   each pass), so the overhead is in every column.
3. Before this change, each loop
   compared the same two values `count` times. LLVM hoisted the compare
   out of the Rust loop, and folded the `small_eq_paths` loops to a
   constant: those Rust rows read 0 ms, so the ratio measured
   loop-invariant hoisting, not `==`. Hoisting a test that never changes
   is not counted as a gap of lsc's in these rows.
4. `std::hint::black_box` was rejected: it exists only in Rust. Go has no
   equivalent and lsc has none, so the columns would no longer run the same
   program. Varying operands is portable and is what real code does.
5. Numbers for these two programs from before the merge that added this
   section (`small-eq-varying-operands`) are not comparable with
   numbers after it, in the harness's records, the nightly's
   records or docs/runtime-speed.md. The rows keep their names and their
   `true=` totals.
6. Checked for the same shape and left alone: `value_copy`, `field_read`
   and `list_pass` also repeat one operation on unchanging values, but
   they measure what lsc pays to copy or pass a value that Rust borrows
   for free, so a hoisted borrow in Rust still shows the cost they are
   about.

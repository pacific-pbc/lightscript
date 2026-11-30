# cgclass: executed instructions by kind

The callgrind classifier of the project's study of keeping lsc2's values
in registers across calls (the study's files here are named `22njkv`). It
sorts a program's executed instructions into kinds, for
the whole program and each function: register-to-register moves, the kinds
of instructions on a value's frame slot, frame setup, saves of callee-saved
registers, constants, calls. It is a port of throwaway scripts
(classify.py, slots.py, leaf.py, which measured the study's tables), and
keeps their rules. `lsc run bench/efficiency/cgclass -- --help`
lists the kinds and what each counts.

## Inputs

Build the program with `--symbols`, so the listing names its functions,
then list it and run it under callgrind with per-instruction counts:

```sh
lsc build --symbols lib/json/tests/benchmark -o /tmp/js
objdump -d --no-show-raw-insn /tmp/js > /tmp/js.s
valgrind --tool=callgrind --dump-instr=yes --callgrind-out-file=/tmp/cg.js /tmp/js <work>/json/input.jsonl /tmp/js.out
```

`<work>/json/input.jsonl` is the input the comparison harness makes in its
build phase: from this repository's root, run
`lsc run <harness folder> -- --phase build --work <work>`, where
`<harness folder>` is bench/efficiency/compare in the private repository
that now holds the harness, outside the public copy
(bench/efficiency/README.md, item 1).

## Run

From the repository root:

1. `lsc run bench/efficiency/cgclass -- /tmp/cg.js /tmp/js.s` prints the
   kinds for the program and its 20 most executed functions (`--top n`),
   in millions of instructions; name functions to list only those
   (`jsonTape` or `lsc/json::jsonTape`). A checked entry `f.entry` counts
   with `f`, as the doc's figures do.
2. `--slots jsonTape` lists one function's value slots by their rbp
   displacement, by slot kind. lsc2's allocation report
   (`LSC_ALLOC_REPORT=jsonTape`, compiler/lsc2/alloc_report.lsc) gives each
   value's slot at the same displacement, so the two join: which values
   the slot instructions are on, and why each is in its slot.
3. `--leaf` prints frame setup in leaves (no `call`) and in functions that
   call, and lists the functions that call and run `--small` (30)
   instructions an entry or fewer.
4. `--digest` prints every function's raw counts as tab-separated rows.

`lsc test bench/efficiency/cgclass` runs its unit tests.

## Rechecking the study's figures

The study's callgrind data (`cg.js`, `js.s`: jsonbench; `cg.lsc`,
`sym.dis`: testrunner_affected) was built by release lsc fe3dc9a1. It is
not in the repository (6 and 4 MB of listing). Its digest is:
`data/22njkv-jsonbench.tsv` and `data/22njkv-tra.tsv`, this tool's
`--digest` of each, a row of raw counts for each function that ran and one
for the whole program. Each figure below is a column of a digest's
`PROGRAM` or `lsc/json::jsonTape` row, in millions; the tool gives each
from the data, and so does the digest:

| Doc's figure | Doc | Tool |
| --- | --- | --- |
| jsonbench, all | 3,840.9 M | 3,840.9 |
| register-to-register `mov` | 387.1 | 387.1 |
| values in frame slots | 292.7 | 292.7 |
| - stores / loads / constants / compares | 69.0 / 68.3 / 65.0 / 47.1 | 68.9 / 68.3 / 65.1 / 47.1 |
| - pointer in a slot / slot-to-slot and `cmov` | 27.4 / 15.8 | 27.4 / 16.0 (12.9 + 3.0) |
| frame setup / saves and restores | 202.0 / 169.5 | 202.0 / 169.5 |
| `mov $imm` not paired / `movabs` / `call` and `ret` | 85.5 / 46.1 / 80.8 | 85.5 / 46.1 / 80.8 |
| jsonTape, all / slots / moves | 929.5 / 222.6 / 74.4 | 929.5 / 222.7 / 74.4 |
| testrunner_affected, all / moves / slots | 4,446.6 / 591.0 / about 311 | 4,446.5 / 591.0 / 311.7 |
| - stores / loads / compares / arithmetic / pointer | 114.1 / 75.6 / 49.8 / 58.3 / 13.5 | 114.1 / 75.6 / 49.8 / 58.3 / 13.5 |
| frame / saves / `mov $imm` / `movabs` / calls | 213.1 / 134.4 / 147.0 / 179.6 / 85.3 | the same |
| frame in leaves / in functions that call (both programs) | 12.6 / 189.5, 49.4 / 163.8 | the same |

The study's Amendment 1 re-measured jsonbench and testrunner_affected (on a large program at a pinned commit) at main 4f55cb79
(step 4), built with `--symbols` by that tree's stage 1:
`data/22njkv-a1-jsonbench.tsv` is jsonbench's digest, `data/22njkv-a1-tra.tsv` is testrunner_affected's digest, `data/22njkv-a1-tra-webs.txt` joins testrunner_affected's slot counts with its allocation reports' webs (step 2), and
`data/22njkv-a1-jsontape-paths.txt` is the per-loop and per-path table the
amendment's "The measurement" defines.

The digest's whole-program `all` is the listing's instructions, 136 fewer
than callgrind's total for jsonbench (code outside the binary, as the vDSO).
One row is not reproduced: "functions of 30 instructions an entry or
fewer" (93.0 M in jsonbench, 98.0 M in testrunner_affected). This tool gives
78.1 and 99.4: the doc's five jsonbench functions include `jsonDigitsEnd`,
which runs 32.3 instructions an entry, and leaf.py's exact rule is not
known. The functions `--leaf` lists, with their entries and frame counts,
recheck the row by name.

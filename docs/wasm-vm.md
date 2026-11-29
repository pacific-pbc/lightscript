# The WebAssembly VM (lsc/wasm): W2's unit plan

Nov 13 2026. This builds W2 of the fast-start WebAssembly plan ☑️: a
WebAssembly VM written in LightScript, with a reader, a validator and an
interpreter with fuel, measured by the core spec tests. W1 builds the
back end; W3 adds the runtime's imports and W4 `lsc run --vm`. The
calls marked ☑️ here are this work's, open to reversal.

## Where it lives ☑️

`lib/wasm`, the package `lsc/wasm`. It has no capability: it reads
`Bytes` and runs code, and every effect a module has goes through its
embedder (below). So W4's `lsc run --vm`, `comptime`'s budget (W6) and a
user's `wasm.run` sandbox all import the same package. It builds for
every target lsc does, but validates and runs modules natively only: on
node and in a browser `validate` and `instantiate` refuse (item 7 under
"The API"). Its tests are
`lib/wasm/tests`, a program that `lsc test` and CI run like every
other lib package's. The spec tests are vendored in `tests/wasm/spec/`.

## The API ☑️

```lsc-fragment
import lsc/wasm

m = wasm.decode(bytes)!                  // Module | DecodeError
wasm.validate(m)!                        // null | ValidationError
mut store = wasm.Store(limits: wasm.VmLimits(call_depth: 10_000, memory_pages: 16_384))
w = now store.hostFunc(type, "lsc:print", "write")  // an import the embedder answers
inst = wasm.instantiate(mut store, m, [wasm.Extern(kind: wasm.func_kind, address: w)])!
main = store.export(inst, "main") ?: ...
r = wasm.invoke(mut store, main.address, [], 1_000_000)  // args as slots, then fuel
// r is a wasm.Outcome:
//   Returned(values)   the call ended
//   Trapped(message)   unreachable, out of bounds, divide by zero, bad
//                      conversion, call_indirect mismatch, stack
//                      exhausted: a value, never a crash
//   OutOfFuel          suspended; `wasm.resume(mut store, fuel)` goes on
//   HostCall(func, module, name, args)
//                      the module called an import the embedder answers,
//                      with `wasm.answer(mut store, results, fuel)` or
//                      `wasm.answerTrap`; `wasm.cancel` drops the call
```

1. The interpreter never recurses in LightScript: wasm frames live in the
   store's own stack, so a deep wasm recursion is a `Trapped` "call stack
   exhausted" at `call_depth`, never a native stack overflow (goal 7),
   and any call can stop and resume anywhere.
2. Fuel is an instruction count. Each instruction costs 1 (`nop`,
   `block`, `loop` and a block's `end` cost 0), and size-based work (a
   bulk memory or table operation, `memory.grow`, a call's locals and
   its callee's operand room, the first frame, a branch's or a return's
   values) adds one fuel per complete group of 16 bytes or slots.
   Initial-frame setup (`invoke`'s args, locals and operand room) adds
   debt before execution. Nested calls charge their locals and operand
   room after setup and can incur debt mid-run. The loop charges a
   straight-line run of instructions (from a branch target to the next
   branch) whole, before it starts, and stops only between runs or
   before or after a bulk operation or `memory.grow`. A run charge
   exceeding the remaining fuel stops the call unless the call began
   with positive fuel after debt and has spent none of that balance.
   This holds for `invoke`, `resume` and `answer`. Bulk memory and table
   operations (and `memory.grow` and `table.grow`) defer when
   insufficient fuel remains after earlier instructions, but may run at
   a call's start and leave debt when the call has fuel after its debt.
   The first-operation overspend exception requires positive fuel after
   debt; a run permits no intervening charge, and a bulk operation
   permits at most one unit spent. A bulk operation that overspends the
   call's fuel ends the call; a zero balance can finish the already-paid
   remainder of its run, after a bulk operation or when `resume` or
   `answer` continues a run a host call stopped. A call starting with
   zero fuel after debt may continue instructions in an already charged
   run, but cannot overspend a new run or bulk-operation charge.
   Nested-frame setup and branch/return value moves remain charged
   without deferral and may create debt. When fuel policy suspends
   execution, the VM
   returns `OutOfFuel` and keeps its state for `resume`; reaching a
   return, trap or host call keeps that outcome even when no fuel
   remains. Fuel is charged for whole runs before execution; completion
   and suspension therefore differ from instruction-at-a-time
   execution, and a call can finish owing fuel. What a call overspends
   is `Store.fuel_debt`. The next call's fuel pays it first, before any
   instruction executes, and a call whose fuel doesn't cover it runs
   nothing: so fuel bounds the total work across calls, and a call can
   overshoot its fuel by the charge of one bulk operation (up to one
   fuel per 16 bytes of a whole memory, 256 MiB by default), one
   straight-line run or, in `invoke`, the first frame's setup, plus
   the nested-frame setup and branch/return value moves charged without
   deferral.
   `memory_pages` and `table_elements` bound bulk work; neither bounds
   the length of a straight-line run, so these limits alone do not
   guarantee a tighter execution slice.
   A call (`invoke`, `resume` or `answer`) also compiles each function
   it reaches for the first time, for no fuel (fuel counts the
   instructions run, as when `instantiate` compiled every function). A
   call can compile previously uncompiled functions in any reachable
   instance, its imports' included, so one call's pause can include
   compiling the code of every module it reaches, once per function:
   about 3 ms for all of W1's 70 KB hello. Fuel slices don't bound
   that pause. Bound the total reachable uncompiled code to bound that
   work; calling each export once warms only the paths those calls
   execute.
3. Imports are answered by the embedder, not called as closures: the VM
   returns `HostCall` and waits for `answer`. So the VM holds no
   capability and no callback, and W3's import layer, which checks each
   call's handle against its leaf and narrowing (the plan's import design), is
   a plain loop around `invoke`. Functions, tables, memories and globals
   exported by one instance can be another's imports, as the spec's
   linking tests need.
4. Values are `int64` slots: i32 and i64 as integers, f32 and f64 as their
   bits (so NaN payloads survive, as the spec requires), and references as
   an address or `wasm.null_ref`.
5. Memory is one `Bytes` per memory. One memory holds at most 32,767
   pages (the longest `Bytes`), and `VmLimits.memory_pages` caps all the
   store's memories together (4,096 pages, 256 MiB, by default); past a
   cap `memory.grow` returns -1, as the spec allows, and a module whose
   memory starts past it doesn't link. The embedder reads a memory with
   `store.memoryBytes(address)`, the address from its export.
6. What the embedder must do itself: cap the size of the bytes it hands
   to `decode` (decoding and loading spend no fuel, and a module's
   decoded form is up to 50 to 100 times its size); call `validate` before
   `instantiate`, which trusts it; and invoke `Instance.start`, when
   there is one, before any export. A host function can't call back into
   the module while its `HostCall` is pending (`invoke` traps "a call is
   already in flight"); W3 decides how imports that need the module's
   allocator get it.
7. Natively only, for now. On node and in a browser the runtime has no
   reference counts: each write to a Bytes builds a new buffer of the
   whole thing (compiler/lsc2/carried/jsgen-runtime-bytes.js,
   `$bytesWrite`), and binding a List from a field copies it
   (compiler/lsc2/js_gen.lsc). The VM binds lists a module can make
   large (its code, tables, segments and type lists) on paths that fuel
   and the validation budget can't price one by one, so on a JS target
   `validate` and `instantiate` refuse with a message that says so
   (lib/wasm/cost.js.lsc). Reading, assembling and decoding still work
   there. A JS runtime that shares lists and writes Bytes in place would
   lift this; the plan's browser path (W5) runs modules in the
   browser's own engine, not this VM.
8. Implementation limits, each a loud refusal: a function may have at
   most 50,000 locals ("too many locals", params included), the
   validator spends at most 50 million units of work on a module and
   holds at most 4,000,000 types on a function's operand stack (a bound
   on that stack, not on total validation memory), refusing before a push
   (a block's or call's whole result list included) would pass that
   ("the module is too large to validate"), and the text assembler takes
   nesting 250 deep (node's stack, the tightest, overflows past 600
   from a program's top; an embedder that calls `assemble` from deep in
   its own stack has less room). Peak host memory can pass
   `memory_pages`: a Bytes append may double its buffer, and on a JS
   target a fill builds a piece as large as its range.

## The order: one unit per PR

| # | Unit | Done when |
|---|---|---|
| 1 | This plan; the vendored spec tests; the binary reader (`decode`) with its `DecodeError`s; the `.wast` reader for `(module binary ...)` | the spec's binary-format checks pass (binary, binary-leb128, custom, utf8-*: `assert_malformed` of binary modules), and every `(module binary ...)` in the suite decodes |
| 2 | The text assembler: `.wat` and `.wast` text to binary (`wasm.assemble`) | every text module in the suite assembles and decodes; its `assert_malformed` text cases fail |
| 3 | The validator | every `assert_invalid` fails and every module that should validate does |
| 4 | The interpreter: load-time rewrite with branch targets resolved, numeric ops, control, calls, memory, traps, fuel, call depth | the numeric and control sets below pass, by Mon Nov 16 6 PM ET |
| 5 | Linking and the host: imports, exports, `register`, the spec's `spectest` module, `HostCall`, tables and memories shared between instances | imports, linking, exports, start, data, elem and the rest of the 2.0 suite |
| 6 | W1's golden programs as the third column of `tests/golden_wasm.rs`; start-time benchmark | W1's list runs the same on native, node and the VM |

Units 2 and 3 can run beside 1 and 4 once 1's `Module` types land.

## Scope: what the VM reads ☑️

WebAssembly 2.0 without SIMD: the MVP, sign extension, non-trapping
float-to-int, multi-value, bulk memory and reference types. W1's
first slice emits the MVP plus sign extension, the saturating
conversions and `memory.copy` and `memory.fill` (agreed by mail on Nov
13), so those come first; multi-value and reference types follow in
unit 5 where the control tests need them earlier. SIMD (`v128`), threads,
tail calls, memory64, exceptions and GC are refused by name at decode.

## The spec tests, and how the count is reported

Vendored: `test/core/*.wast` of github.com/WebAssembly/spec at tag
`wg-2.0` (commit fffc6e12), all 90 `.wast` files outside `simd/`, 3.5 MB, with
its Apache 2.0 `LICENSE` and a README giving the tag and the command
that refreshes them. No generated `.wasm`: unit 2's assembler reads the
text, so we depend on no C++ tool (wabt) to turn it into binary.

`lib/wasm/tests` runs every command of every file (`module`,
`register`, `invoke`, `assert_return`, `assert_trap`,
`assert_exhaustion`, `assert_invalid`, `assert_malformed`,
`assert_unlinkable`, `assert_uninstantiable`) and prints a line per
file, `PASS i32.wast 516/516` or `FAIL f32.wast 2400/2516`, then one
per set and the total. A command the VM can't run yet counts as a
failure, never a skip, so the number only moves when behaviour does. The
test fails if a file that passed in full on main fails a command (a list
in the test names the files that pass in full; a PR that makes one pass
adds it). Each PR's description quotes the set lines.

The sets (28,018 commands in all, pinned in the test):

1. **numeric** (14,579): i32, i64, f32, f64, f32_cmp, f64_cmp,
   f32_bitwise, f64_bitwise, conversions, int_exprs, int_literals,
   float_exprs, float_literals, float_misc, const.
2. **control** (2,237, with some multi-value and reference-type
   modules): block, loop, if, br, br_if, br_table, return, call,
   call_indirect, nop, unreachable, select, switch, labels, local_get,
   local_set, local_tee, fac, forward, stack, unwind, left-to-right,
   func, traps.
3. **binary**: binary, binary-leb128, custom, utf8-custom-section-id,
   utf8-import-field, utf8-import-module, utf8-invalid-encoding.
4. **all**: the 90 files.

## Start time

Each PR from unit 4 on gives the time to decode, validate, instantiate and
run a hello module (W1's `print` hello, or a hand-made one until it
lands) on a quiet build host, median of 11 runs, against the plan's targets:
a hello hit of 3 ms on Linux and 15 ms on the Mac, and its estimate of 40
ms for a VM miss. The VM's own part is measured inside the program
(`clock.monoMs` around decode-to-return, in microseconds where the clock
allows) and the process as a whole by wall time.

What keeps it short (the start-time work, Nov 15), each from a profile of a
real module, W1's 70 KB hello (195 functions, 166 data segments):

1. Each function compiles at its first call (below, "The interpreter's
   layout"); the hello calls few of its 195.
2. The body reader (decode.lsc, `expr`) and the validator's
   per-instruction helpers (validate.lsc, `Checker`) return plain values
   and record the first error on the cursor or checker, instead of
   returning a union of a value and an error from each byte read and each
   pop: lsc2 builds such a union on the stack and copies it, and that was
   about half of decoding and most of validating. The first error, and
   where it is, are the same as before (lib/wasm/tests, `bodyRefusalCases`
   and the spec suite's messages).
3. A new memory, and each page `memory.grow` adds, is copied from one
   zeroed 4 KiB piece (ops.lsc, `zeroPages`): `Bytes(size: n)` writes a
   byte at a time, three quarters of instantiating before.
4. The validator reads a local's type from a flat list in a function with
   at most 256 locals, and dispatches the commonest instructions first;
   instantiation places all data segments with the memory taken out of
   the store once.

On a build host (Nov 15, load about 30 on 48 cores, 31 interleaved runs),
the hello took 5.0 ms as a whole process against 9.9 ms before (an empty
LightScript program 1.5 ms), and its steps, cold, decode 1.1 ms, validate
1.6, instantiate 0.65 and the run 0.39 (its compiles included), against
2.1, 2.9, 6.0 and 0.06 before. A W4 cache hit, which skips validation,
would be about 3.4 ms.

## The golden programs (unit 6)

tests/golden_wasm.rs builds each program tests/wasm/programs.txt lists
with `--target wasm32` and runs the module twice: under node through
tests/wasm/host.mjs, and on this VM through lib/wasm/harness/run, which
the test builds once per run (tests/support/shared_build.rs). The VM's
run must print what the program's `// expect:` lines say, and the same
standard output, standard error and status as node's, byte for byte.

The runner gives the module host.mjs's imports (`lsc:print` `write` and
`error`, `lsc:random` `fill`) and words its own lines as host.mjs does,
with `wasm run: ` where host.mjs writes `host.mjs: `. `the module did
not load: <why>` and status 125 come where host.mjs gives them too (a
file that can't be read, in node's words; decode, validation or linking,
an import it doesn't give, a trap in the start function or segments, or
a print or fill of any bytes from the start function, all of which
node's `instantiate` rejects), and in two cases of the runner's own
choice, where host.mjs instead fails with an uncaught TypeError (status
1, no marker) or runs on its own way: a module with no `main`, and an
import whose type has a param or result that is not an i32, f32 or f64,
or more than one result. Imports of those three types take host.mjs's
conversions: each argument as `>>> 0` reads it, and a result of
`undefined`, 0 for an i32 and the canonical NaN for a float. A trap
gives `the module trapped: <message>` and 134. host.mjs has no memory until `instantiate` returns,
so a start function's print or fill of any bytes gives V8's words,
`Cannot read properties of null (reading 'buffer')`, under both; one of
no bytes does nothing. A trap's message is the VM's, not V8's. `--fuel
<n>` bounds the whole run, start function included: the runner hands
out fuel a round at a time and charges every round that ran once, the
last one too. Each VM call incurs `given - fuel_left + debt_after -
debt_before` new fuel charges, using the signed change in debt; a
round's allowance adds the debt already charged, so it can settle with
nothing left of the total. The runner also charges each
byte a host call prints or fills, before the bytes go out, so the budget
bounds a run's output as well as its instructions. With `--fuel`, the
runner reports `the module ran out of fuel: <n>`, which node has no
counterpart of. Status 124 reports a detected total overrun, an
exhausted budget requiring more fuel, or unaffordable host bytes; a
nonempty start-function host call remains a load error. The VM may
execute beyond the remaining total. The runner detects this before
accepting a return or trap or serving a host call; a nonempty
start-function host call retains its load error. Finishing on the
last unit succeeds. Any other flag, an empty argument, or a second path
is a usage error (status 2), as is a `--fuel` count that is missing,
empty, negative, not a number or too big (`--fuel takes a count`). The test gives each module
`VM_FUEL` (2 billion, instructions and host bytes) and a CPU limit of its own, so a
runaway program fails rather than hangs. A change under lib/wasm runs
golden_wasm in CI (the affected rules' naming rule).

Measured Nov 15 on a CI host (main's VM, 2 cores held): all 406 programs
match their `// expect:` lines and status when run in full, in 992 s of
CPU time, 961 s of it in 16 programs; the VM runs about 30 million
instructions a second, and large-blocks-reuse takes 235 s where node
takes 0.46 s. A sped-up VM took 280 s for all 406. So the 13 programs
over 10 s are listed in tests/wasm/vm_slow.txt, and the test runs them
only to 100 million fuel, holding what they print by then to
the start of node's output; the list shrinks as the VM gets faster.

## What could go wrong

1. **Speed.** An interpreter in LightScript, with every slot access
   bounds-checked, could be 50 to 100 times slower than native at first.
   Correctness lands first; then the hot loop gets the treatment
   lib/gzip's inflate got (state in locals, no struct rebuilds).
2. **Floats.** The spec wants exact NaN bits, `nearest` ties to even and
   exact `min`, `max` and conversions; LightScript has no
   `roundEven` or rotate, so the VM writes them from `bits()` and
   `fromBits`. The f32/f64 files catch any slip.
3. **The text assembler is big** (the spec's text format, with its
   abbreviations and hex floats). It is still smaller than vendoring and
   regenerating thousands of binaries, and W1's tests and our own get a
   `.wat` reader out of it.

## Status (Nov 15, unit 6)

Unit 6 lands here: tests/golden_wasm.rs runs every program of
tests/wasm/programs.txt on this VM as its third column, beside node
("The golden programs (unit 6)" above). All 406 match their `// expect:`
lines and status when run in full; 393 run in full in CI and match
node's stdout, stderr and status byte for byte, and the 13 of
tests/wasm/vm_slow.txt run to 100 million fuel.

Compute speed, measured with the golden programs (CI host, 2 cores held,
Nov 15): main's VM runs about 30 million instructions a second, and
takes 992 s of CPU time for all 406 programs, 48.7 s of it for the 393
outside vm_slow.txt; the slowest are node-bytes-loops (350 s, where node
takes 1.96 s) and large-blocks-reuse (235 s, node 0.46 s). The
speed-up takes all 406 to 280 s (node-bytes-loops 88 s,
large-blocks-reuse 65 s). The hello start time was not measured again.

## Status (Nov 13, first PR)

Units 1 to 5 were built in one evening and land together: the spec
runner needs the reader, the assembler, the validator and the
interpreter at once to count anything, and each file stands alone for
review (module.lsc and decode.lsc the reader; text_*.lsc and wast.lsc the
text format; validate.lsc; compile.lsc, exec.lsc, ops.lsc, numeric.lsc
and store.lsc the interpreter). Unit 6 waits for W1's back end.

1. Spec tests (lib/wasm/tests, about 4 s for the whole suite
   once built): **28,018 of 28,018** commands in all 90 files; numeric
   14,579/14,579, control 2,237/2,237, binary 942/942.
2. Start time (lib/wasm/harness/bench, load 15 to 20 on 64 cores, 2
   cores held): the hello module's decode, validate, instantiate and run
   took 120 to 176 us in five runs (decode 8 to 14, validate 6 to 11,
   instantiate 52 to 73, mostly its 64 KiB memory, run 53 to 77, which
   includes the write). The whole process, a native program holding the
   VM, took a median 2.45 ms over 11 runs (min 2.30, max 3.21), where
   `/bin/true` timed the same way took 0.51 ms. The plan's hello hit
   target is 3 ms on Linux; `lsc run --vm` (W4) adds the cache's check
   on top.
3. Compute speed was not measured in this first PR; Nov 15's status
   above has the first measure of main's VM, and the loop and its
   numbers are in "The interpreter's layout" below.

## The interpreter's layout

The loader rewrites each function into register form: `local.get` and
constants fold into the instruction that reads them, a `local.set` of the
value just computed makes that instruction write the local, and a value
read only by the next instruction skips the operand stack. A compare
fuses into the `br_if` or `if` that reads it. The op_bin, op_bin_imm,
op_unary, op_load, op_select and op_global_get forms pack their opcode,
operation and destination into the first word; other forms use their
documented layouts. All functions share one code list per store, and a
call table of plain ints (`Store.calls`) gives each callee's code start,
params, extra locals, operand room, memory and whether its locals all
start at 0; `call_indirect` compares the callee's `FuncInst.type_id`. Each branch pays for the run it jumps to. Fuel is
charged for whole runs before execution; completion and suspension
therefore differ from instruction-at-a-time execution, and a call can
finish owing fuel (item 2 under "The API"); a bulk operation waits for a
call of its own when the fuel left can't cover its size, and its size
is charged when it has run. A small inner loop runs the common
instructions.

A function is compiled at its first call, not at `instantiate`
(exec.lsc, `compileFunc`): its `Store.calls` entry starts as
`not_compiled`, and the call that finds it so compiles the body against
its instance's `Linking` (kept in `Store.links`), appends it to
`Store.code` and sets its code start and operand room, then goes on as
any call. `validate` still checks every body before `instantiate`, so a
module with an invalid function never instantiates and a compile can't
fail. Compiling spends no fuel, as compiling at `instantiate` didn't, and
the call charges the same for the callee's locals and operand room, so
fuel counts as before. The store keeps each instance's decoded function
bodies (`Linking.bodies`) for the functions not compiled yet, and never
lets them go: a store whose functions have all run holds both the decoded
and the compiled code of its functions, about double the code it held
when `instantiate` compiled everything. Besides its type list
(`Linking.types`), it keeps no other part of the decoded module, so data
segments and custom sections are not held: data that `data.drop` or
instantiation dropped is freed as before.

On W1's benchmarks this runs 2 to 6 times faster than the first
loop (Nov 14: arith 34.6 s to 7.2 s, fib(27) 95 to 45 ms), still
far from native (arith 0.05 s). Next in lib/wasm: calls and returns and
floats inside the inner loop, packed operand slots, and skipping the
`br_table` header of W1's dispatch loops. Outside it: a Bytes write
costs about 39 ns (runtime/bytes.lsc) and every list read a bounds check.

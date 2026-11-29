# The runtime in LightScript, step 1

> **History.** This note was written for the Rust `lsc`, whose sources went in
> 14f0e75ac9. Its `src/...rs` paths, `build.rs` and `runtime_units::`
> names are the Rust lsc's files as they were at 46bff09fc4, the last commit
> before that deletion, readable with `git show 46bff09fc4:<path>`. The
> decisions about runtime/ still hold; lsc2 now reads, checks and links the
> units itself: compiler/lsc2/units_read.lsc, unit_typing.lsc and
> runtime_check.lsc (`lsc2 --check-unit`), units.lsc and embedded_units.lsc.

It was ruled on Oct 11 2026: LightScript uses no C anywhere and no Rust escape.
The runtime is written once, in LightScript. Today's Rust `lsc` compiles each
LightScript runtime unit in place of its C file, one file at a time, and every
existing test passes at each step. Step 1 replaces `src/runtime-strings.c`,
then `src/runtime-maps.c`. This note gives the decisions; the open questions
are at the end.

## 1. A runtime unit, and how it replaces a C file

1. **Home: `runtime/` at the repository root.** Not `lib/rt/`: build.rs embeds
   every `lib/<package>/` as a package that any program can import, and a
   runtime file must not be importable. Not `src/`: that is the Rust compiler.
   A separate top-level directory also keeps the trusted code visible in
   review.
2. **A unit is a list of files**, named in one table in the compiler
   (`src/runtime_units.rs`):
   1. `strings`: `runtime/strings.lsc` (slices, search, split, replace, case,
      normalization, trim), `runtime/numbers.lsc` (float and `int128` text,
      float parsing), and `runtime/unicode-tables.lsc`, the Unicode data as
      `rt.table` constants (section 4).
   2. `maps`: `runtime/maps.lsc` (SipHash, the ordered map, the `==` work
      stack).
3. **No checked-in LLVM.** `lsc` embeds the unit sources. The first time a
   process emits a runtime, it compiles each unit: parse, check in runtime
   mode, generate in unit mode. It keeps the IR for the rest of the process.
   `src/runtime.rs` puts each unit's IR exactly where `runtime-strings.ll` and
   `runtime-maps.ll` went, in the hosted and the freestanding runtime. So:
   1. `tools/generate-runtime.lsc` loses its `string` and `map` units, and
      both `.ll` files are deleted with their C files;
   2. no host clang and no macOS regeneration is needed: these units have no
      host-dependent constant, so the IR is the same on every host;
   3. a change to a runtime file is a normal source change, tested by the
      normal suite.
4. **Unit mode** is the ordinary code generator with four differences:
   1. no `main`, no root task and no capabilities;
   2. no segmented-stack transform and no safe points: like the C helpers,
      unit functions run on the caller's segment, inside the reserve that
      `lsc_stack_fits` keeps;
   3. every function is emitted, and each program's compaction drops the
      ones it does not reach, as it drops unused C functions today;
   4. an internal function is named `@"rt.<unit>.<name>"`, so it never meets
      a program function's `@"lsc.<name>"`.
5. **The ABI is unchanged.** `@export("lsc_string_slice")` on a function
   gives it that external symbol, so code generation keeps calling exactly
   what it calls today. Types map one to one: `int8` to `int64` and `uint8` to
   `uint64` are `i8` to `i64`, `float64` is `double`, `float32` is `float`,
   `Addr` is `ptr`, and a function with no `-> T` returns `void`. C's `int` is
   `int32`. An exported function takes and returns only those types: no
   `bool`, no `mut` parameter, no managed value, no capability, no type
   parameter.
6. **Calls into the C that remains** (`runtime.ll`'s allocator: `lsc.alloc`,
   `lsc.data`, `lsc.must`, `lsc.release`, ...) are the `rt.*` primitives
   below, each with a fixed signature. When the allocator moves to
   LightScript, they become ordinary calls between runtime files.

## 2. The runtime-only primitives

Each is a compiler built-in, as `+` and `arch.mmio.read32` are: the checker
types it (`src/check/runtime.rs`) and code generation lowers it to plain LLVM
instructions (`src/codegen/runtime_unit.rs`). None is C, and none is Rust in
the runtime.

1. **`Addr`**, a raw address. It is `ptr` in LLVM, it is not reference
   counted, and it has no arithmetic operators. Its methods:
   1. `a.offset(n: int) -> Addr`: `n` bytes on (`getelementptr i8`);
   2. `a.load(T) -> T` and `a.store(T, v)`, for `T` an integer type,
      `float32`, `float64` or `Addr`: one unaligned load or store, as
      generated code already does. `a.loadAligned(T)` and
      `a.storeAligned(T, v)` are the same access at `T`'s natural
      alignment, its size: the unit states that `a` is a multiple of it,
      as for a field at its own offset in an `rt.data` payload, which is
      8-byte aligned. Nothing checks it, and an address that is not is
      undefined, as in LLVM;
   3. `a.loadAcquire(T)`, `a.storeRelease(T, v)` and
      `a.compareSwap(T, expected, new) -> bool` for an integer `T`: atomic,
      naturally aligned, acquire, release and acquire-release;
   4. `a.isNull()`, `a.same(b)` and `a.word() -> uint64` (the address as an
      integer, to hash a buffer by identity);
   5. `a.call(T, args...)`: an indirect call of a C-convention function,
      such as a map's key hash or a list's drop callback; `T` is the return
      type, `unit` for none.
2. **`rt.*`**, the runtime's own namespace:
   1. the allocator: `rt.alloc(bytes, drop)`, `rt.must`, `rt.data`,
      `rt.setLength`, `rt.release`, `rt.releaseInto` and `rt.dropNow`, which
      lower to calls of `lsc.alloc` and the rest; and `rt.extend(buffer,
      capacity) -> Addr`, which moves a buffer of 1 MiB or more on whole
      pages, held by its caller alone, to a larger mapping with no copy of
      its pages, or gives null where it cannot (lsc2's heap, `extendOps`);
   2. `rt.copy(to, from, bytes)`: `llvm.memcpy`;
   3. `rt.null() -> Addr`, and `rt.function(f) -> Addr`, the address of a
      function of the same unit (a drop callback);
   4. `rt.table(T, [literals]) -> Addr`: constant data, such as the Unicode
      tables, as an internal constant global;
   5. `rt.cell(T, n) -> Addr`: `n` zeroed words of `T` that live for the
      whole process, one per call site (the map seed);
   6. `rt.frame(T, n) -> Addr`, `n` from 1 to 512: `n` words of `T` in the
      calling function's stack frame, zeroed each time the expression runs,
      such as the 56-byte hasher state that each map lookup fills (an
      `alloca` in the entry block, as C's local was). Added on Oct 11 for
      the maps unit, which otherwise needed a heap buffer per lookup. **The
      slot dies when the function returns**, so the checker refuses its
      address, or an `offset` from it, wherever it would outlive the call:
      1. returned, by `return` or as the function's value: ``"an
         `rt.frame` address cannot be returned: the slot dies when `f`
         returns"``;
      2. stored, by `store` or `storeRelease`, into memory that outlives
         the call (a runtime unit has no struct fields; this is its field):
         ``"... cannot be stored: ..."``;
      3. captured by a closure: ``"... cannot be captured: ..."``.

      A local bound or assigned such an address carries the mark for the
      rest of the function. Passing the address to a call is allowed: the
      call returns before the slot dies. What the checker trusts, and does
      not check (from the project lead's review):
      1. a callee neither keeps an `Addr` it is given, in a global or
         through a pointer, nor returns it, since a call's result carries
         no mark;
      2. `a.word()` and `rt.address(word)` leave the check: an integer
         carries no mark, so an address made back from one has none.

      `src/runtime_units.rs` has one error test for each kind of escape,
      and accepted cases for each route above, so that a change that
      closes one shows there.

      6.1. `rt.scratch(T, n) -> Addr` is the same slot, not zeroed, as the
      IR's allocas were. It is for a buffer the function fills before it
      reads. Print has two such buffers on each line's path: the line,
      which the copy fills before the write reads it, and the `struct
      stat`, which fstat fills and which is read only when fstat returns
      0 (runtime/print.lsc). Its `pollfd`s, digit buffer and one newline
      byte are `rt.scratch` too: `pollOut`, the digit loop and a store
      fill them first. So is `lsc.text`'s 21-byte digit buffer
      (runtime/sequences.lsc), which `lsc.text_bytes` fills. A program
      that prints 100,000 strings and 100,000 ints to a file runs 112.28 M
      instructions with runtime.ll's print, 401.18 M with print's uses
      each an `rt.frame`, and 112.28 M with `rt.scratch`
      (from the project lead's review). Nothing checks that a read stays inside
      what was written. Programs may not use it, and the checker holds its
      address as it holds `rt.frame`'s (the same misuse tests). The stack
      bound counts it as it counts `rt.frame`: it is the same `alloca`.
3. **`@export("symbol")`** on a function, item 1.5.
4. **`asm` and `@target`** (section 5), for system calls and
   architecture code. Step 1 needs neither: these two units call no system
   and no C library. The maps unit's random word is
   runtime/capabilities.lsc's `lsc.random_word`, which it names with
   `@extern` (until Nov 5, the `rt.randomWord` primitive, which
   `src/runtime.rs` turned into hand-written IR).

**The checker allows them only in runtime files.** A program is a runtime
unit only when `lsc` compiles a unit from its own table (item 1.2): the
parser never sets the mark, and no flag, annotation or file name can claim
it. Outside a runtime unit:

1. `Addr` is not a type, so a program may still define its own (lib/ot does);
2. `rt.alloc(...)` is ``"`rt.alloc` is a runtime primitive: only the
   runtime's own files (runtime/) use it"``;
3. `@export` is ``"`@export` goes only in the runtime's own files
   (runtime/)"``.

Inside a runtime unit, the checker refuses every managed value (`String`,
`Bytes`, lists, maps, closures, tasks), capabilities, type parameters and
`print`: a runtime unit sits under the managed layer, so its own data is
scalars and `Addr` (128-bit integers too, inside a function: `int128`'s
text divides one by ten). The integer rules do not change. Overflow must be
proven or explicit, so each wraparound the C relied on (SipHash, hashing by
address) is now written as `add(…, wrap)`. The naming rules hold too, and a
naming warning in a runtime file is an error, since no one would see it.

## 3. Differential test before deleting the C

1. Corpus programs in `tests/runtime-corpus/` drive each exported function
   through the language: every string operation over generated text (ASCII,
   Final_Sigma, Hangul, combining marks, emoji ZWJ sequences, regional
   indicators, invalid boundaries) and all of `GraphemeBreakTest`; float text
   and parsing over fixed edge values (zeros, subnormals, powers of two and
   ten, halfway cases, the largest finite values) and 100,000 pseudo-random
   bit patterns for `float64` and `float32`; `int128` text; and map insert,
   overwrite, remove, rebuild, copy-on-write and `==` sequences, whose output
   does not depend on the hash seed.
2. Before a C file is deleted, its programs are built with origin/main's
   `lsc` (the C runtime) and with this branch's (the LightScript unit). Both
   outputs must match byte for byte.
3. The C build's output is checked in beside each program, and
   `tests/runtime_differential.rs` compares against it, so the comparison
   with the C behavior survives the C's deletion.
4. The SipHash reference-vector test in `src/runtime.rs` keeps its 64 vectors
   and runs them through the LightScript hasher instead of the C.

## 4. The Unicode tables

Decided on Oct 11: the rewritten Unicode generator (due Oct 12) writes
LightScript tables directly, and `vendor/unicode/tables.h` is retired, since
it is C. The tables' file is `runtime/unicode-tables.lsc`:

1. one function per table, returning `rt.table(uint32, [...])`, and one per
   table's length. The tables are `unicodeRanges` (first, last, property
   bits), `unicodeScalars`, `unicodeLower`, `unicodeUpper` and `unicodeNfd`
   (code point, offset, length), and `unicodeCompositions`, a
   `uint64` table of the pair key and the composed code point. The data is
   the same as in `tables.h` was;
2. `tools/generate-unicode.lsc` writes this file, in `lsc fmt`'s layout,
   one number per line. It is LightScript, a maintainer tool that no build
   runs, and it reads the Unicode 17.0.0 UCD files, each checked against
   its pinned sha256 (vendor/unicode/README.md, item 4). It replaced the C
   extractor `tools/generate-unicode.c`, which read ICU 78.3: its tables are
   the C's, byte for byte, and only the file's first comment changed.
   Before that, the checked-in file was converted once from `tables.h`, and
   with ICU 74 the C extractor's output equaled the old one's converted the
   same way, byte for byte;
3. build.rs makes node's tables from this file instead of from `tables.h`,
   with the same number reader. That is simpler than reading the generator's
   output, because the file is checked in and the generator is not run in a
   normal build.
4. `rt.table`'s check takes each item's literal value directly, not as an
   expression, which halved the unit's check time (section 7).

## 5. `asm` and `@target`

`asm` is an expression, allowed only in runtime files, like the primitives
in section 2. It names its architecture and the registers that hold its
results, if any. Its block holds the instructions as string lines,
`use register = value` lines for the registers it reads, and `clobber`
lines for what it changes:

```
// Linux x86_64 write(2): the number in rax, the arguments in rdi, rsi, rdx.
@target("linux-x86_64")
fn systemWrite(fd: int, data: Addr, length: uint64) -> int:
  asm x86_64 -> int in rax:
    "syscall"
    use rax = 1
    use rdi = fd
    use rsi = data
    use rdx = length
    clobber rcx, r11, memory

// Linux arm64 write(2): the number in x8, the arguments in x0, x1, x2.
@target("linux-arm64")
fn systemWrite(fd: int, data: Addr, length: uint64) -> int:
  asm arm64 -> int in x0:
    "svc #0"
    use x8 = 64
    use x0 = fd
    use x1 = data
    use x2 = length
    clobber memory

// darwin arm64: the result in x0 and x1, and the carry flag, set on an
// error, read into x2 (the layout lsc-apple uses for macOS).
@target("macos-arm64")
fn systemCall3(number: int, a: int, b: int, c: int) -> (int, int, int):
  asm arm64 -> (int in x0, int in x1, int in x2):
    "svc #0x80"
    "cset x2, hs"
    use x16 = number
    use x0 = a
    use x1 = b
    use x2 = c
    clobber x16, x17, cc, memory
```

1. **Architectures and registers.** `x86_64` and `arm64`. A block may name
   the general registers except the stack pointer and the frame pointer:
   rax, rbx, rcx, rdx, rsi, rdi and r8 to r15, or x0 to x28 and x30 less
   x18. A clobber may also be `memory`, `cc`, or a vector register: xmm0
   to xmm15, or v0 to v31. A vector register is never a `use` or a result,
   since those are integers.
   1. x18 is the platform register on Apple targets. LLVM reserves it there
      and never keeps a value in it, so no block needs to say it changes
      it. `clobber x18` is refused, because clang warns about it on
      every build. On Linux, x18 is a temporary register, so a block that
      changes it restores it, as the task switch does.
2. **Values and results.**
   1. A `use` takes an integer of at most 64 bits, widened to 64 (sign
      extended when it is signed), or an `Addr`.
   2. A result is a 64-bit integer or an `Addr`. Several results make a
      tuple, `-> (int in x0, int in x1)`, which the block's function can
      return or bind (`(r, _, failed) = systemCall3(...)`).
   3. Inside a unit, functions may take and return tuples of scalars.
      Exported ones may not, since C has no tuples.
   4. With no `->`, the block's type is unit.
3. **The lowering:** one LLVM inline-assembly call with `sideeffect`.
   1. The constraints are results first, then values, then clobbers. The
      first example is
      `call i64 asm sideeffect "syscall", "={rax},0,{rdi},{rsi},{rdx},~{rcx},~{r11},~{memory},~{dirflag},~{fpsr},~{flags}"(i64 1, ...)`.
      Every x86_64 block ends with `~{dirflag},~{fpsr},~{flags}`, as clang
      gives every x86 block, so a block may change the flags without
      saying so. On arm64 a block that changes them says `clobber cc`,
      which is `~{cc}` (NZCV), as the macOS example does.
   2. A value in a result's register is tied to that result (rax above).
   3. A value in a clobbered register (x16 above) is tied to an extra
      result, which is dropped. Clang refuses a register that is both an
      input and a clobber, so this keeps to the constraints clang itself
      would emit.
   4. Instruction lines are joined with newlines, and `$` is doubled, so
      `"addq $1, %rax"` reaches the assembler as written and no operand is
      substituted. x86_64 uses AT&T syntax, LLVM's default.
4. **`@target("linux-x86_64", ...)`** on a function of a runtime unit keeps
   it only in a build for one of the targets it names: linux-x86_64,
   linux-arm64, macos-x86_64, macos-arm64, or none-arm64, bare metal
   (`--target aarch64-none`, since plan item 5.8.1).
   1. So one unit can hold one function per target under the same name.
      A function without `@target` is in every build.
   2. `src/runtime_units.rs` (`compile_for`) drops the others before
      checking. An `asm` block for another architecture than the build's,
      in a function it keeps, is an error that says to put the function
      under `@target`.
   3. lsc builds for its host (stage 1), so the host's target is the build's.
5. **What is checked.** The checker proves nothing about the instructions:
   they are trusted, as `Addr` loads and stores are. It checks the
   architecture, the register names, that no register holds two results or
   two values, that no result is clobbered, and the types.
   1. lsc2, which assembles the lines itself, also refuses a block that
      writes a vector register that no `clobber` line names, and says
      which to add. A call or a jump through a register counts as writing
      every vector register, but for a call that the next line traps
      after (`ud2`, `udf`, `brk`), which never comes back into the block.
      With its register allocator on, lsc2 also refuses a block that
      writes a register a call keeps (rbx and r12 to r15, or x19 to x28)
      that no `clobber`, `use` or result names.
6. **Tests:** `src/runtime_units.rs`.
   1. The lowering for each target, compiled by clang for its triple with
      no warning.
   2. A raw `write(2)` on Linux, run.
   3. Two results, a tied clobbered value and `$`, run on the host.
   4. Each error.

## 6. Later steps of the no-C plan

This section names the remaining steps and gives no dates, so it cannot
fall behind a schedule.

1. `src/runtime.ll` (1,588 lines) is hand-written LLVM IR, not generated
   from C. So are `runtime-bytes.ll`, `runtime-capabilities.ll`,
   `runtime-concurrency.ll`, `runtime-copy.ll`, `runtime-services.ll`,
   `runtime-linux.ll` and `runtime-macos.ll` (3,184 lines in all on Oct
   11). Since then `runtime-concurrency.ll` has become
   `runtime/channels.lsc`, `runtime-services.ll` `runtime/services.lsc`,
   `runtime-linux.ll` `runtime/linux.lsc`, `runtime-copy.ll`
   `runtime/copy.lsc`, `runtime-bytes.ll` `runtime/bytes.lsc` (section
   8) and `runtime-capabilities.ll` `runtime/capabilities.lsc`, with
   `fs.readText` and `fs.writeText` in `runtime/io.lsc` on Linux. They
   contain no C, but they call libc (`mmap`, `write`, the pthread mutexes,
   `getrlimit`) and are no more LightScript than the C is. They are replaced
   by runtime units in the same way:
   1. `runtime/heap.lsc` (planned as `runtime/alloc.lsc`): the arena, free
      lists, reference counts (atomic `Addr` operations) and the drain
      (section 8);
   2. `runtime/print.lsc` and the capability, byte-buffer and copy helpers;
   3. their libc calls become `asm` system calls by plan item 5.7, after
      which no program links the C library on Linux.
2. Each step keeps this note's rules: the same symbols, the full suite at
   each step, and a differential corpus before each deletion.

### System calls on Linux, as built on Oct 11

`runtime/linux.lsc` is the `system` unit: the system calls the
hand-written runtime makes, through `asm` (section 5), with no C library
between.

1. `call0` to `call6` make the call: `syscall` on x86_64, `svc #0` on
   arm64. `number(x86_64, arm64)` gives the call's number for the target.
   Every function names both Linux targets, so on macOS the unit is empty.
2. Each `@export("lsc_sys_*")` takes the C call's arguments and returns
   what the kernel returns: the result, or a negated error number from
   -4095 to -1. Nothing reads or sets `errno`. `src/runtime.ll` and
   `runtime-capabilities.ll` call `lsc_sys_read`, `write`, `open`, `close`,
   `mmap`, `poll`, `fstat`, `getpid`, `kill`, `getrlimit`, `getrandom` and
   `clock_gettime`, and an error is any result below 0. `sysinfo` was an
   export too, until item 8.
3. Where arm64 has no such call, the export makes its replacement: `open`
   is `openat` from the working directory, `getrlimit` is `prlimit64`, and
   on arm64 `poll` is `ppoll`, with the timeout as a timespec.
   `clock_gettime` is a system call, not the vDSO's.
4. `systemOpenat`, `systemPread`, `systemPwrite`, `systemFstat`,
   `systemFtruncate`, `systemFsync`, `systemFcntl` and `systemClose` are for
   other units (the io rewrite, the file handle's native half). They return
   the same way. A unit that lists `runtime/linux.lsc` among its files calls
   them by name. The io unit names them with `@extern` instead, so
   `lsc_sys_openat` and `lsc_sys_fcntl` are exports too, with the calls
   only it makes: `fstatat`, `mkdirat`, `unlinkat`, `renameat2`,
   `symlinkat`, `readlinkat`, `fchmodat`, `fchmodat2` (452, Linux 6.6),
   `fchmod`, `getdents64`, `lseek`, `getcwd`, `geteuid` and `umask`.
   Its resolver adds `socket`, `connect` and `uname`. The file handle's unit, `runtime/files.lsc`, goes only
   into a program that opens a file, and names its calls with `@extern`
   too, so `lsc_sys_pread`, `pwrite`, `ftruncate` and `fsync` are exports
   as well.
5. On macOS arm64, `runtime/darwin.lsc` defines the same `lsc_sys_*`,
   raw. macOS has no `clock_gettime` system call, so its clock is
   `gettimeofday` (116) for realtime, and for monotonic, mach_continuous_time
   as libSystem makes it: the timer plus the commpage's offsets, in
   nanoseconds by mach_timebase_info (Mach trap 89, read once).
   On macOS x86_64, `src/runtime-system-libc.ll` defines them over the C
   library, turning `-1` and `errno` into the negated error number. In the
   freestanding build, runtime/freestanding.lsc defines them (Oct 13; "The
   freestanding platform, as built on Oct 13", below).
6. As of Oct 12, a program on Linux links the C library only where its
   code calls a libm function that runtime/math.lsc does not define (its
   36, 18 functions at two widths, are listed in
   `runtime_units::MATH_SYMBOLS`). Any other starts without it (plan item
   5.7, "The start without the C library", below).
7. `runtime_units::tests::the_system_unit_runs_each_call` runs every
   function on a real file and process, and runs the arm64 build too, under
   qemu, where qemu and lld are installed.
8. `lsc.physical_memory`, which `lsc.init` checks the budget against, is
   the unit's too, in place of `src/runtime-linux.ll`. It is a dotted
   export (section 8 item 11), so it stays internal, and it reads
   sysinfo(2) through `systemInfo`, which nothing outside the unit calls
   now, so it is private. The arithmetic is the `.ll`'s: `totalram` times
   `mem_unit`, or 0 when the call fails, either is 0, or the product
   passes 64 bits. `runtime_units::tests::the_memory_query_answers_what_sysconf_does`
   checks it against the C library's `sysconf`, and item 7's test runs it
   on arm64 too. On macOS arm64, `runtime/darwin.lsc` defines it: sysctl
   (202) reads hw.memsize, `{CTL_HW, HW_MEMSIZE}` = `{6, 24}`, as
   libSystem's `sysctlbyname` does, and
   `runtime_units::tests::the_darwin_memory_query_answers_what_sysctlbyname_does`
   checks it against that call on a Mac. Only macOS x86_64, which has no
   darwin layer, keeps `src/runtime-macos.ll`.

### Ed25519, as built on Oct 12

`runtime/ed25519.lsc` is the `ed25519` unit: a port of Monocypher 4.0.3's
Ed25519, in place of `src/runtime-ed25519.c`, its generated `.ll` files and
`vendor/monocypher/` (docs/ed25519.md, "On native"; docs/bindings.md,
"Ed25519").

1. It is not in `runtime_units::all()`. `runtime_units::ed25519()`
   compiles it on first use, and `lsc::link` links it as a module of its
   own, only beside a program that names `lsc_ed25519_*`, as the C was.
   Its entries run on a system stack through `lsc_system_call`, so they
   stay apart from the main module's task-stack code.
2. The forms it needs are section 2's and section 5's: `Addr` loads and
   stores, `rt.table`, `rt.frame`, `rt.scratch`, `storeVolatile` and
   `loadVolatile` for the constant-time masks, `@noinline`, and an `asm`
   block per architecture for the stack wipe.
3. The differential test (section 3): 100,000 random keys and messages
   printed the same with the unit as with the C. `tests/ed25519.rs` keeps
   1,000 of them, against the sha256 of the C's output.
4. `tools/generate-runtime.lsc` loses its `ed25519` unit and the
   `entries` field that only that unit used.

### Tasks, as built on Oct 12

`runtime/tasks.lsc` is the `tasks` unit: the scheduler, the stack arena
and the task switch, in place of the hosted build of `src/runtime-tasks.c`,
its generated `runtime-tasks-macos.ll`, `runtime-tasks-linux.ll` and
`runtime-tasks-linux-aarch64.ll`, and `src/runtime-context-aarch64.S` and
`src/runtime-context-x86_64.S` (plan item 5.7, its first step).

1. `runtime.rs` joins it after the heap and before `channels`, in every
   hosted program. The freestanding build kept the C's
   `runtime-tasks-none-aarch64.ll` until Oct 13, when it took the unit too
   ("The bare-metal scheduler, as built on Oct 13", below).
2. The switch is `contextSwap(from, to)`, `@noinline`, with one `asm` block
   for each architecture.
   1. The block names as clobbers all the general registers that section 5
      lets it name. So the function's prologue saves the callee-saved ones
      on the stack that it leaves, and its epilogue restores them from the
      stack that it resumes.
   2. It names the vector registers as clobbers too: xmm0 to xmm15, and v0
      to v31. A caller then keeps no value in them across the switch, even
      where LLVM allocates registers across functions (`-enable-ipra`).
      1. On arm64 the prologue saves d8 to d15, the halves of v8 to v15
         that a call keeps, as it saves x19 to x28.
      2. Without the clobbers, the switch test's `-enable-ipra` build loses
         a double on x86_64. On arm64, a block that pushed d8 to d15 itself
         and did not name v8 to v15 loses a vector's upper half there.
   3. The block pushes what it cannot name: the frame pointer, its resume
      address, the floating-point control state, and on arm64 x30 and x18.
      1. Section 5 refuses `clobber x18`, which macOS reserves. On Linux,
         x18 is a temporary register. Without the push, the switch test's
         arm64 `-enable-ipra` build keeps a pointer in x18 across the
         switch and faults.
   4. It first steps 128 bytes down, past x86_64's red zone.
3. A new task's stack starts as the frame that the block pops: the task's
   entry function as the resume address, and its argument in the first
   argument register (`contextInit`). Its return address is 0, where a
   backtrace stops; no entry returns.
4. Two records that the C kept in a frame are elsewhere, since a unit
   cannot store a frame's address.
   1. A worker's record is in the thread buffer that `lsc_scheduler_run`
      maps on its first run and keeps. Like the C's thread stacks, it is
      outside the heap and stack budgets. A record is 144 bytes, which
      `workerMain` zeroes, and the records are 256 bytes apart from the
      mapping's first page (`schedulerRun`), so no two workers share a
      cache line:
      128 bytes on Apple's arm64 cores, 64 on x86_64.
   2. A segment call's record (`lsc_stack_call`) is at the top of the new
      segment. The segment's bytes are its stack's, below the record.
5. `lsc_stack_contains` and `lsc_stack_fits` return `bool`, which an
   export with a C name may not. The unit exports them as
   `lsc.tasks.stack_contains` and `lsc.tasks.stack_fits`. Since Nov 5 the
   runtime's own code calls `lsc.tasks.stack_contains` by that name (the
   unit's `lsc.free_batch`, which splits a drained batch by arena, and
   lsc2's release of a task's handle), and `runtime.rs` defines only
   `lsc_stack_fits` over the unit's (`STACK_CHECKS`).
   1. `runtime.rs`'s `lsc_stack_fits` reads this thread's worker word from
      `lsc.tasks.current_worker` itself, and passes it to
      `lsc.tasks.stack_fits` as its first argument.
   2. The reason: generated code calls `lsc_stack_fits` at each checked
      entry. Through `rt.threadLocal`'s accessor, which is a call, `frames`
      ran 88 M more instructions than on the C, 73 M of them in the
      accessor. With the inline read, it runs 13 M more (0.6%).
   3. The C read its `__thread` the same way. The read is this thread's:
      each checked entry reads it afresh, so a task moved at the tick's
      hand-off reads its new thread's.
   4. No unit form makes that read in place, so `lsc_stack_fits` stays
      hand-written IR (☑️, Nov 5): `rt.threadLocal` is the accessor's
      call by design (section 8), and an `asm` block's result is a named
      register, so the TPIDRRO_EL0 or TPIDR_EL1 read would first move the
      checked entry's first argument out of x0. A unit form for a read in
      place, which lsc2's checked entries already make
      (compiler/lsc2/stacks.lsc), would let the unit define it.
6. The C library calls that stay are in the next section. The arena's
   `mmap` and `getrlimit` are `lsc_sys_mmap` and `lsc_sys_getrlimit` now.
7. A program runs with the threads that start. The C, and
   the unit before, stopped the process with SIGKILL when one did not.
   1. The start order is worker 0, I/O thread 0, the other workers, then
      the other I/O threads. After the first failure no other worker
      starts; the I/O threads still try.
   2. `lsc_scheduler_run` holds the scheduler lock until one worker and
      one I/O thread run, so a started thread runs no task before then.
   3. With fewer, it writes one line to stderr, such as `lsc: cannot start
      a thread: pthread_create: EAGAIN`, and exits with status 1
      (`lsc_sys_exit`: exit_group(2) on Linux, exit(2) on macOS arm64,
      `_exit` in `src/runtime-system-libc.ll`). An error with no name in
      the unit's list is `error <number>`.
   4. On Linux, the core unit's two threads stop the same way when their
      start is refused: the event loop's readiness thread
      (runtime/streams.lsc) and the signal thread (runtime/signals.lsc).
      Both call the tasks unit's `lsc.thread_start_failed`.
   5. `tests/thread_start.rs` gives the program a `pthread_create` that
      starts the first 0 to 3 threads and refuses the rest.
8. Tests in `src/runtime_units.rs`:
   1. `the_tasks_unit_compiles_for_each_target` checks 20 of the 21
      functions' types against the C's, and `lsc.tasks.stack_fits`'s
      worker-word argument. It compiles the unit for all four targets.
   2. `the_task_switch_keeps_each_side_s_registers_on_the_host_and_on_arm64`
      runs the switch, on arm64 under qemu too. Each side keeps integers,
      doubles and two-double vectors across it. Each side sets or keeps
      its own rounding mode (MXCSR or FPCR) and finds it after each
      switch. Each target runs a second build with `-enable-ipra`.
   3. The task, stack-budget and M8 runtime tests run on the unit, as does
      every program test.
9. The CPU workers, as built on Oct 14. `schedulerRun` starts
   `workerCount()` CPU workers and four I/O threads. Before, the count was
   the affinity count alone, so a process with 64 CPUs in its mask and a
   16-CPU quota started 68 threads.
   1. `LSC_CPU_WORKERS`, a whole number from 1 to 8192, sets the count.
      Any other value writes one line on stderr, such as `lsc:
      LSC_CPU_WORKERS=abc is not a whole number from 1 to 8192; using the
      default, 64`, and the default holds. Of a value longer than 64
      bytes, the line shows the first 64 and `...`. An empty value is
      unset.
   2. The default is the CPUs (`cpuCount`), at least 1. On Linux the
      cgroup v2 CPU quota caps it:
      1. `/proc/self/cgroup`'s `0::` line names the process's cgroup.
      2. `/proc/self/mountinfo` gives the cgroup2 mount that holds it
         (`cgroupMount`), as Go's `parseCPUMount` (Go 1.26 and
         later) finds it, but a line that Go cannot read is skipped:
         1. The mount is the first line whose type, after the ` - `, is
            `cgroup2`, and whose root, field 4 in proc(5), holds the
            cgroup. The root holds it if the root is `/`, or the cgroup's
            path, or a directory above it.
         2. The cgroup's directory is the mount point, field 5, plus the
            path below the root. So in a container that mounts its own
            cgroup2 in its cgroup namespace, or under a mount of part of
            the tree, the walk reads only the part that the process sees.
            Under `bwrap --unshare-all` with the host's `/sys` bound in,
            `/proc/self/cgroup` reads `0::/` and the host's cgroup2 line
            has a root such as `/../../..`, which holds no cgroup of the
            namespace, so there is no cap (item 9.2.5.3).
         3. The kernel writes a space, tab, newline or `\` in a path as `\`
            and 3 octal digits, such as `\040`. Both fields are read back
            from that form, on every line. A malformed escape, or one over
            255, makes its line hold nothing, and the search goes on.
         4. Where Go cannot read a line, it ends the search and sets no
            cap; the unit skips the line and goes on. So the two differ:
            1. on a line whose root does not start with `/`. The kernel
               writes such lines: an nsfs mount, such as `ip netns`'s
               `/run/netns/a`, has a root such as `net:[4026531840]`. Where
               one comes before the cgroup2 line, Go sets no cap, and the
               unit finds the mount;
            2. on a line with a missing field or no ` - `;
            3. on a malformed escape. Go reads the escapes of a cgroup2
               line's root, and of the mount point of the line it takes
               only. The kernel writes no such escape.
         5. The file is read 4,096 bytes at a time and parsed as it comes.
            A mount table has no size limit; a build host's is 40 lines and 10,508
            bytes. The fields are matched byte by byte, so no line is kept
            whole. A mount point goes into `path` up to `path`'s 4,096
            bytes only. Any user can make a longer one in a mount namespace
            of their own; where it is the line taken, it does not fit, and
            there is no cap (item 9.2.5.5), as in Go.
      3. Each `cpu.max` from that directory up to the mount point is
         "$MAX $PERIOD". Its limit is ceil($MAX / $PERIOD) CPUs, so 3.5
         CPUs is 4. The walk never goes above the mount point.
      4. The tightest limit caps the count, and so do LSC_RESERVED_JOBS (else
         the older PICK_JOBS; 1 to 8192) and a ceiling of 64 (`workersCeiling`), but never below 2,
         unless the CPUs are fewer.
      5. These set no cap:
         1. "max", or a missing or unreadable file;
         2. a host with cgroup v1 alone;
         3. no cgroup2 line in the mount table, or none whose root holds
            the cgroup;
         4. a path below the root with a name "..": a cgroup above this
            namespace's root, which the mount cannot reach;
         5. a mount point and path that do not fit 4,096 bytes with
            `/cpu.max`.
   3. The quota cap is Go 1.25's default GOMAXPROCS
      (https://pkg.go.dev/runtime, https://go.dev/doc/go1.25,
      golang/go#73193), with two differences; Go has no LSC_RESERVED_JOBS cap and
      no ceiling.
      1. Go reads the limit of the process's own cgroup only.
         `src/internal/runtime/cgroup/cgroup_linux.go` says: "a parent
         cgroup may have a tighter limit", and "container runtimes tend to
         hide parent cgroups from the container anyway". The unit takes
         the tightest of every level, as Rust's `available_parallelism`
         does (`library/std/src/sys/thread/unix.rs`, `quota_v2`). Rust
         rounds down, where Go and the unit round up. Rust's cgroup v2
         walk starts at `/sys/fs/cgroup`; only its v1 code reads
         mountinfo. The unit finds the mount as Go 1.26 and later does,
         but for the lines of item 9.2.2.4.
      2. Go reads cgroup v1's `cpu.cfs_quota_us` too, and reads the limit
         again up to once a second. The unit reads cgroup v2 only, once,
         when the scheduler starts.
   4. Go's floor of 2: "GOMAXPROCS=1 disables all parallelism in the Go
      scheduler" (golang/go#73193). A task here runs until it waits, with
      no preemption, so one worker runs no task beside a CPU-bound one.
   5. `LSC_CPU_WORKERS_LOG=1` writes one line on stderr when the scheduler
      starts, in one write, so lines of processes that share stderr do not
      mix: `lsc: cpu workers=16 affinity=64 quota=1600000 period=100000
      cgroup=/sys/fs/cgroup/ci.slice override=none pick_jobs=none
      ceiling=64`. The quota, period and cgroup are the level's that set
      the cap, or `none`. The override is its count, `none` or
      `invalid`; then the reservation's count (LSC_RESERVED_JOBS, else PICK_JOBS) or `none`, and the ceiling.
   6. With a valid `LSC_CPU_WORKERS` and no log, the unit reads no
      cgroup file and no mount table.
   7. The four I/O threads, the start order of item 7, and its line when
      a start is refused stay as they were.
   8. Tests:
      1. `the_worker_count_takes_the_tightest_cgroup_quota_and_the_override`
         (`src/runtime_units.rs`) calls `workerCountAt`, which
         `workerCount` calls with `/proc/self/cgroup` and
         `/proc/self/mountinfo`. It uses membership files, mount tables
         and cgroup trees of its own under the temporary folder. It checks:
         1. 31 cases of the rule, such as a quota below the CPUs, a
            fractional quota, "max", a parent tighter than its child, a
            missing file and invalid overrides;
         2. the warning of each invalid override, cut at 64 bytes;
         3. the log line, from the shared tree and from a mount of `/a`,
            and its cut to 4,096 bytes from the longest cgroup path that
            fits;
         4. 23 walks of `cgroupLimitAt`, among them:
            1. a path that leaves the namespace, the longest path that
               fits and one byte more, and a membership file of 4,096
               bytes whose `0::` line may be cut;
            2. a mount table of 8 KiB: a line longer than one read, whose
               mount point of 5,005 bytes is longer than `path`; the
               cgroup2 line across the second read's end; and before it a
               cgroup v1 line, a tmpfs and a `cgroup2fs` type at the same
               mount point, and a container's root, `/` of type `overlay`,
               whose type has 7 bytes as `cgroup2` does;
            3. a cgroup2 mount at a path other than the shared tree's;
            4. a mount root of `/a`, with the cgroups `/a/b/c` and `/a`;
            5. the paths `/z/x` and `/ab/c`, outside that root, with no
               cap;
            6. a table with the mount of `/a` first and the whole tree
               second: each cgroup takes the first mount that holds it;
            7. an escaped root and mount point, `/r\040s` and
               `sp\040ace\134b`;
            8. a root of `/..`, which holds `/../a/b/c` and not `/a/b/c`;
            9. a table with no cgroup2 line, and no table;
            10. after a tmpfs at the shared tree, malformed mount points
                (the escapes `\457`, `\05`, `\018` and `\00/`, and an
                empty one) and malformed roots (`\457`, `\05` and an empty
                one), before a good line;
            11. the cgroup `/.a/b.`, whose names start or end with a `.`
                and are not `..`.

            The test folder, above each mount, has a `cpu.max` of 1 CPU.
            A walk that went up to it would set a cap of 2. The program
            runs in that folder, so a walk that opened a relative
            `cpu.max`, as one with no mount would, finds it too.
      2. `tests/cpu_workers.rs` runs a program with 1,000 tasks, a
         channel and a file read. It checks the log line and counts the
         `pthread_create` calls: at the host's default, under `taskset`
         with two CPUs, with overrides of 1, 3 and 9, with invalid
         overrides, with a 100,000-byte one, and in eight processes at
         once. With two threads allowed, the program still finishes at an
         override of 1 or 8.
      3. A test cannot set a quota without root or a systemd bus, so the
         quota cases run on the tree of test 1 only. A test cannot make a
         cgroup or mount namespace on a build host either: an unprivileged
         `unshare --user` is refused there. So the mount cases run on
         test 1's tables only.
      4. `the_worker_count_reads_the_cgroup_files_of_this_process`
         (`tests/m11.rs`) runs a program under strace. It checks that the
         program reads `/proc/self/cgroup`, `/proc/self/mountinfo`, and
         the `cpu.max` of its own cgroup and of the mount, as this
         process's mount table places them. The two `cpu.max` checks run
         only where a cgroup2 line's root holds the process's cgroup, and
         the root and the mount point have no escape. Under
         `bwrap --unshare-all`, as in item 9.2.2.2, no root holds `0::/`, so
         only the two `/proc` reads are checked.
      5. The task and M8 runtime harnesses set `LSC_CPU_WORKERS` to their
         stubbed CPU count, so a host quota does not change their pools.

### Sleeping locks on Linux, as built on Oct 12

Plan item 5.7, its second step. On Linux, the scheduler's mutex and
conditions and the print mutexes are `runtime/heap.lsc`'s sleeping locks,
over futex(2), in place of the C library's pthread mutex and condition.

1. A mutex is a 32-bit word: 0 free, 1 held, 2 held and maybe waited
   for. It is glibc's lock for a default mutex (Drepper, "Futexes Are
   Tricky", mutex 2):
   1. a lock takes 0 to 1 with one compare-and-swap, else sets 2 and waits
      on the word while it is 2;
   2. an unlock sets 0, and wakes one waiter only when the word was 2.
   3. It does not spin, and keeps no owner: a relock by the holder
      deadlocks, as a default pthread mutex on Darwin does.
2. A condition is two 32-bit words: a sequence that each signal bumps, and
   the number of threads in a wait.
   1. A waiter counts itself and reads the sequence with the mutex held,
      unlocks it, and sleeps only while the word still holds that value
      (`FUTEX_WAIT_BITSET`). So a signal between the unlock and the sleep
      is never lost.
   2. A signal or broadcast bumps the sequence, and makes a system call
      only when a thread waits. So every caller signals with the mutex
      held, as every caller in `runtime/tasks.lsc` does.
   3. A timed wait takes an absolute `CLOCK_MONOTONIC` time, as the
      scheduler's `pthread_cond_timedwait` did with its
      `pthread_condattr_setclock`. It answers 1 at the deadline.
   4. A wait can return with no signal, as a pthread wait can; each caller
      checks its state again in a loop.
3. A zeroed word is a free mutex and a zeroed pair a new condition. So the
   print mutexes need no initializer on Linux, and the scheduler's "init"
   and "destroy" zero them.
4. The other calls are system calls in `runtime/linux.lsc`:
   1. the core count, from `sched_getaffinity(2)`, as Go and Rust count
      cores: under `taskset` or a cgroup's CPU set it is the CPUs this
      process may run on, fewer than `sysconf`'s online CPUs;
   2. `sched_yield`;
   3. `SIGPIPE`'s `SIG_IGN`, through `rt_sigaction(2)`. An ignored signal
      runs no handler, so it needs no restorer.
5. `pthread_create`, `pthread_join` and `clock_gettime` stay the C
   library's where a program links it. Where it does not, the start
   without the C library (next section) makes the threads with clone(2)
   and reads the clock through the vDSO.
6. On arm64 macOS, as built on Oct 13, the same locks wait
   on the word with `ulock_wait` and `ulock_wake` (`runtime/darwin.lsc`),
   in place of futex(2):
   1. `UL_COMPARE_AND_WAIT` (1) sleeps while the 32-bit word holds the
      value; `ULF_WAKE_ALL` (0x100) wakes every waiter, for a broadcast.
   2. ulock takes the time left in microseconds, not a deadline. The
      wait reads `CLOCK_MONOTONIC` (`clock_gettime`, `runtime/darwin.lsc`)
      and rounds the time left up, so a wait never ends before its
      deadline. A wait past the 32-bit limit (71 minutes) waits the limit
      and returns as an early wake.
   3. The core count is `sysctl`'s `hw.ncpu` ({CTL_HW, HW_NCPU}, {6, 3}),
      the value libSystem's `sysconf(_SC_NPROCESSORS_ONLN)` reads (Apple
      Libc, gen/FreeBSD/sysconf.c); `sched_yield` and `SIGPIPE`'s
      `SIG_IGN` (`sigaction`) are system calls in `runtime/darwin.lsc`.
   4. Of libSystem, the scheduler keeps `pthread_create` and
      `pthread_join`. x86_64 macOS keeps the C library's calls.
7. The freestanding build takes the units compiled for lsc's host
   (`runtime_units::freestanding`). On a Linux or arm64 macOS host, its
   print mutex is the sleeping lock, and runtime/freestanding.lsc answers
   its futex or ulock calls: it runs one core with no preemption, so no
   thread waits on a lock, a wait answers at once, and a wake wakes no
   thread.
8. Tests: `the_sleeping_locks_exclude_time_out_and_wake`
   (src/task_runtime_tests.rs) runs four threads that add under the mutex,
   a trylock on a held mutex, a timed wait to its deadline and a signal to
   a waiter. With the mutex's exclusion taken out, the total comes up
   short; with the signal's wake taken out, the waiter never wakes. The
   task and M8 runtime harnesses set the core count through
   `sched_getaffinity` on Linux, and stop if the runtime counts it another
   way. They set `LSC_CPU_WORKERS` to the same count, so a host's CPU
   quota does not change it ("Tasks, as built on Oct 12", item 9).

### The start without the C library, as built on Oct 12

Plan item 5.7, its third step. On Linux, a program whose code calls no C
function is a static executable with no C library: the kernel enters it
at `lsc_start` (runtime/start.lsc), and the runtime does what the C
library's start, threads, `posix_spawn` and `sigaction` did. IR that
declares a C function that no runtime unit defines, such as libm's
`cbrt`, links the C library as before, and the C library's start calls
`main` (item 10).

1. The choice is the IR's (`lsc::starts_without_c`): it is static when
   every function it declares is weak, an LLVM intrinsic that compiles to
   instructions, or defined by a runtime module linked beside it (the
   ed25519 and math units), and it has no `frem` (`fmod`). The module
   must pass the same check. The saturating float to integer conversions
   are such intrinsics. `lsc::link` then links with
   `-nostdlib -static -no-pie -e lsc_start` and the compiler's builtins
   library, for 128-bit division.
2. The five C functions that the runtime calls only where the C library
   is there are weak (`codegen::weak_c_library`): `pthread_create`,
   `pthread_join`, `clock_gettime`, `getenv` and `fflush`. The units call
   `lsc.thread_create`, `lsc.thread_join`, `lsc.clock_read` and
   `lsc.environment_value` (runtime/linux.lsc), which call the C library's
   function where it is not null, and do the work where it is. `fflush`'s
   callers, `main` and `lsc.must`, check it for null. A static link makes
   each of the five null in the IR (`without_c_library`), so LLVM drops
   the calls and the executable has no undefined symbol.
3. The entry. `lsc_start` is only an asm block, so it has no frame, and
   it passes the kernel's stack pointer to `run` on a 16-byte aligned
   stack. `lsc.start` reads the arguments, the environment and the
   auxiliary vector, gives the main thread its thread-local block, and
   `run` calls `lsc.main(argc, argv, envp)`, then exit_group(2) with its
   status. Code generation defines `lsc.main` beside `main`: it calls
   `main` with the three where `main` takes them, and with none where the
   program reads no startup value, so `main` keeps the form that
   instrumentation renames (tests/m7_ir.rs).
4. The thread-local block is standard ELF TLS, so one runtime serves lsc
   and lsc2:
   1. the template is the PT_TLS program header, found through AT_PHDR
      and AT_PHNUM, with PT_PHDR's load bias;
   2. x86_64 (variant II): the data ends at the thread pointer, padded as
      musl pads it for the image's alignment; a 64-byte control block
      starts there, and its first word holds the thread pointer;
   3. arm64 (variant I): a 16-byte control block at the thread pointer,
      then the data at the template's alignment;
   4. the thread pointer is aligned to the larger of 64 and the template's
      alignment, and set by arch_prctl(ARCH_SET_FS) or `msr tpidr_el0`.
5. A thread is one mapping: a guard page, an 8 MiB stack (the C library's
   default under the usual RLIMIT_STACK), its block, and a 64-byte record
   of its id, the mapping's address and its size. clone(2) shares the
   memory, files and signal handlers, sets the thread pointer
   (CLONE_SETTLS), and stores the id at creation and clears it at exit
   (CLONE_PARENT_SETTID, CLONE_CHILD_CLEARTID). The new thread starts in
   the same asm block, calls its entry, then exit(2). The join waits on
   the id word with a shared FUTEX_WAIT, since the kernel's wake at exit is
   shared, then unmaps the thread.
6. The clock is the vDSO's `clock_gettime`, found as the C library finds
   it: AT_SYSINFO_EHDR, then the image's dynamic section, symbol table and
   hash table. Where there is no vDSO (qemu may map none), it is the
   system call.
7. `getenv`'s stand-in searches the environment that `lsc.start`
   recorded, for $TMPDIR.
8. A process starts as `posix_spawn` starts one (runtime/processes.lsc):
   1. every signal is blocked, then clone(2) with CLONE_VM, CLONE_VFORK
      and SIGCHLD runs the child on a 4 KiB stack while the parent waits;
   2. the child sets each signal but SIGKILL and SIGSTOP to its default
      action, makes its session or process group, runs the file actions
      (dup3, close, open, chdir), restores the mask and calls execve(2);
   3. a step that fails stores -errno in the job for the parent, and the
      child exits; the parent reaps that child and returns the error.
9. Signals use the kernel's own calls (runtime/signals.lsc): rt_sigaction
   with SA_RESTORER and `lsc_signal_return`, an asm block that calls
   rt_sigreturn, as the C library's restorer does; rt_sigprocmask,
   rt_sigsuspend and, at a terminal child's last reap, rt_sigtimedwait,
   with the kernel's 8-byte mask.
10. libm: runtime/math.lsc defines every libm function that
    code generation calls, at both widths (`runtime_units::MATH_SYMBOLS`):
    floor, ceil, trunc, round, remainder and sqrt; sin, cos, tan, atan2,
    hypot, log10, exp, exp2, log, log2 and pow; and ldexp. A program that
    calls them links the math unit beside it and starts without the C
    library. `lsc` emits no other libm call and no `frem` now; the test
    of the C library's start adds a declaration of `cbrt` to the IR.
    Since S1-10 (Q11) a macOS program links the math unit too, in place
    of libSystem's libm, and the node target runs its JavaScript port
    (src/jsgen-runtime-math.js), so each function gives the same bits on
    every target (tests/node_math.rs).
11. Tests:
    1. `the_start_runs_main_and_a_thread_without_the_c_library`
       (src/runtime_units.rs) links the system and start units with a
       `main` in IR and no C library, natively on x86_64 and under qemu
       on arm64. It checks the template's values in two threads, a
       64-byte aligned thread-local, the join, the environment, the
       arguments, the vDSO clock and the exit status.
    2. `the_start_and_the_signal_return_have_no_frame_before_their_asm`
       assembles `lsc_start` and `lsc_signal_return` for both targets and
       finds nothing before their asm that moves the stack pointer.
    3. tests/linux_start.rs builds three programs. Two are static, with no
       PT_INTERP or PT_DYNAMIC header and no undefined symbol: one with
       tasks on worker threads and a temporary directory under $TMPDIR;
       one that starts a shell, takes the SIGTERM the shell sends as an
       event, and fails to start a missing file. The third's IR
       declares `cbrt`, which no runtime unit defines, so it links the C
       library, has a PT_INTERP header and starts at `__libc_start_main`.
    4. Most program tests in the suite now build static executables, the
       process and signal tests (m8, m13, proc_terminal) included.

### The freestanding platform, as built on Oct 13

Plan item 5.7, its fourth step. runtime/freestanding.lsc,
the `platform` unit, replaced src/runtime-freestanding.c, the C layer that
`--target aarch64-none` linked beside the boot stub. The image now links
two objects: the boot stub and the program, whose module holds the whole
runtime.

1. The unit is compiled for `none-arm64` (`runtime_units::FREESTANDING_TARGET`),
   whatever lsc's host, so its `asm` is arm64's: it reads `TPIDR_EL1` with
   `mrs`. No `@target` names that target, so the unit has none. The other
   freestanding units are still compiled for the host (item 7 above).
2. It defines the `lsc_sys_*` that the heap and print units call, so the
   freestanding build no longer takes `src/runtime-system-libc.ll`, which
   is macOS's alone now:
   1. `lsc_sys_mmap` bumps through the region that the boot stub found,
      and answers -12 (ENOMEM) when it is spent;
   2. `lsc_sys_write` writes to the UART through the stub's
      `lscbare_console_write`;
   3. `lsc_sys_poll` answers every request ready, and `lsc_sys_fstat`
      answers a regular file, so print always takes its own write;
   4. `lsc_sys_kill`, which lsc.must calls when an allocation fails,
      panics with "memory budget exhausted";
   5. the futex calls answer at once, and `lsc_sys_getpid` answers 1.
3. It defines the C names that other code calls: `mmap` (the task
   module's stack arena, until the tasks unit replaced that module on Oct
   13, below), `memcpy` and `memset` (LLVM's lowering),
   `arc4random` (the maps unit's seed), `fflush` (`lsc.entry`), and on a
   macOS host print's `pthread_mutex_*`. It also defines the boot stub's
   and the program's `lscbare_*` entry points: `lscbare_core_online`,
   `lscbare_preempt_request`, `lscbare_preempt_count`, `lscbare_panic_regs`
   and `lscbare_region_size`.
4. The data that the stub and the task module share moved to the stub
   (src/runtime-boot-aarch64.S): `lscbare_cpu0`, `lscbare_cpus` and
   `lscbare_smp_started`. A unit's `rt.global` is internal, and the stub
   names these. The unit reads the stub's globals with `rt.external`,
   made `dso_local`, so clang addresses them with `adrp` and `add`.
5. Compaction keeps the names of `irq::RUNTIME_LEAVES`, the functions that
   `[irq]` code may call, since the walk of the compacted module finds
   them by name.
6. The per-core block's accesses stay whole 8-byte ones: a
   unit's plain load or store may be at any byte address, so the preempt
   count is read and written with relaxed atomics.
7. Tests: tests/freestanding_image.rs measures the platform's frames and
   calls in the program's own IR, where it read the C file before.
   `every_external_global_is_dso_local` checks item 4.

### The bare-metal scheduler, as built on Oct 13

Plan item 5.8.1, its Linux and bare-metal half. The tasks
unit, runtime/tasks.lsc, replaced the last of src/runtime-tasks.c: its
`LSCBARE_FREESTANDING` branches, which `tools/generate-runtime.lsc task`
compiled into `src/runtime-tasks-none-aarch64.ll`, and the 36-line task
switch `src/runtime-context-none-aarch64.S`. The three files are deleted,
with the generator's `task` unit and its regeneration test.

1. `none-arm64` is a fifth `@target` (section 5, item 4), in the Rust lsc
   (`runtime_units::TARGETS`) and in lsc2 (`runtime_check.lsc`'s
   `unitTargets`, and `lsc2 --check-unit --target arm64-none`).
   1. A function that differs on bare metal has a `@target("none-arm64")`
      version, and its hosted version names the four hosts. The other
      functions are in every build.
   2. `runtime_units::freestanding_tasks` compiles the unit for that
      target, whatever lsc's host, as `platform` does.
2. `runtime.rs` joins it after the heap and before `channels`
   (`emit_freestanding`). The unit's `rt.external` globals,
   `lscbare_cpus` and `lscbare_smp_started`, are the boot stub's, so every
   external global of the module is `dso_local`.
3. The bare-metal functions are the C's branches, one for one:
   1. one worker, inline on the boot stack; the per-core block at
      `TPIDR_EL1` holds it (offset 32), in place of the thread-local;
   2. the scheduler lock masks IRQs (`DAIF.I`) and counts its depth, so it
      nests, and the outermost unlock restores the saved `DAIF`;
   3. with no task ready, the loop waits for an IRQ (`wfi`, with IRQs open
      for one instruction), or panics with the deadlock line when nothing
      outside the tasks can wake one;
   4. `lscbare_safe_point`, `lscbare_start_core` (PSCI `CPU_ON`, with the
      MMU checks), and the stack arena's map through `lsc_sys_mmap`, so
      the platform unit's `mmap` export is gone;
   5. each panic text is an `rt.table` that ends in a 0 byte, for the
      stub's `lscbare_panic`.
4. The switch, `contextSwap`, is one `asm arm64` block, `@noinline`, as on
   the hosts. It pushes 48 bytes: the frame pointer and its resume
   address, x30 and a pad, the argument and x18.
   1. It names x0 to x17, x19 to x28 and x30 as clobbers, so the
      function's prologue saves x19 to x28.
   2. It names no vector register and keeps no FP control state: the
      image is built with `-mgeneral-regs-only`, and the FP unit stays off.
   3. It takes no step past a red zone: a task runs on SP_EL0, and an
      exception on SP_EL1.
5. A checked entry's `lsc_stack_fits` reads the worker word from the
   per-core block (`FREESTANDING_STACK_CHECKS`), as the hosted one reads
   the thread-local, and stays hand-written IR for the hosted one's reason
   ("Tasks, as built on Oct 12", item 5.4). The dispatch stores the
   segment's bound in the block's `stack_limit` word, as the C did. The
   allocator's slot, `lsc.worker_slot_get`, and its physical-memory query
   are the platform unit's (runtime/freestanding.lsc): the slot is the
   block's `cpu_index`.
   1. `lsc_stack_call` is `@noinline`, as the C's was. Inlined into each
      checked entry, it grew the entries' frames and the images.
   2. `lsc build --dev --target aarch64-none`, in bytes, the C (main at
      3335a92e) against the unit: `return 7` 23,486 and 22,321;
      `print("hello")` 25,810 and 23,570; 1,000 strings in a list and
      1,000 map entries 44,034 and 42,821.
6. Tests:
   1. `the_tasks_unit_compiles_for_each_target` covers the five targets.
      It checks the 21 hosted exports' types against the C's, and the two
      bare-metal exports. clang compiles bare metal with the image's
      flags, and the test refuses a thread-local, an FPCR or FPSR access,
      and a vector clobber there.
   2. tests/freestanding_image.rs boots the same programs under QEMU. Its
      helper-reserve test counts the switch's frame and its 48 pushed
      bytes. The tests of a program's own MMIO, DMA and barrier `asm`
      leave the switch's block out.
   3. `block_v2_the_boot_stub_offsets_are_the_platform_unit_list` checks
      the stub's `.equ LSCBARE_CPU_*` offsets against
      runtime/freestanding.lsc's list. It replaces the C's
      `_Static_assert`s on `struct lscbare_cpu`.

## 7. The cost per `lsc` run

Compiling the units in each process costs time on every build. Measured on
Oct 11 on the Linux x86_64 box, for a hello-world program
(`print("hello")`), as the median of 22 runs, with origin/main's `lsc` (the C
runtime) against this branch's, with the strings unit:

1. `lsc build`: 436 ms before, about 525 ms after, so about +90 ms.
2. `lsc ir`, which runs no clang: 51 ms before, 145 ms after, so +94 ms.
   Compiling the strings unit takes 12 ms to lex, 23 ms to parse, 53 ms to
   check and 19 ms to generate. Before `rt.table`'s direct check (section
   4, item 4), it took about 120 ms.

The maps unit adds to this, and by Oct 12 a hello-world program took 11
units. Two ways were weighed:

1. **A disk cache of each unit's IR**, read in place of compiling the unit.
2. **Or a unit only when it is used**, with no disk state: `lsc` compiles and
   links a unit only when the program's IR calls one of its exports. Hello
   world would pay nothing, but every program with a map or a string
   operation would still pay. It also needs the runtime text to be built
   after the program's body, not before it as now.

The first is built (src/unit_cache.rs):

1. Each unit's IR is kept in `$XDG_CACHE_HOME/lsc/units/`
   (`~/.cache/lsc/units/` without it), as `<key>.ll`. The key is the
   sha256 of the compiler's key, the unit's name, the target, and each
   file's path and text.
2. build.rs computes the compiler's key once per cargo build, from every
   file under `src`, `pkg/src`, `lib` and `runtime` (a file that
   `include_str!` reads counts, not only `.rs`), `Cargo.lock`, build.rs
   itself and `rustc -vV`, and passes it in as `LSC_COMPILER_KEY`. Hashing the
   11 MB `lsc` binary at each run, as `lsc run`'s program cache does,
   would itself cost tens of milliseconds.
3. An entry's first line holds the IR's sha256, and a run checks it before
   it uses the entry. An entry is written to a temporary name and renamed,
   so concurrent builds are safe. The directory rules are `lsc run`'s
   (src/cache_dir.rs): private to the user, and off with
   `LSC_UNIT_CACHE=off` and in lsc's own `cargo test`. Where the cache
   cannot be used, `lsc` compiles the unit as before.
4. The entries are kept to 256 MiB (`LSC_UNIT_CACHE_MAX_BYTES`), those used
   least recently going first. A hello world fills 15 entries, 1,672 KB, on
   Linux x86_64; `ed25519` adds one for a program that signs.

For hello world on a build host on Oct 12, as the median of 11 runs under a load
of about 23: `lsc ir` takes 0.21 s with the cache off and 0.06 s with it
warm, and `lsc build` 0.62 s and 0.42 s. Under callgrind, `lsc ir` runs
1,368.5 M instructions with the cache off and 407.9 M with it warm.
`io`, `resolver` and `ed25519`, units that came after the cache, went
through it too from the next change, after `core` and `environment`
(section 8): a warm hello world's `lsc ir` went from 1,630.3 M
instructions to 566.4 M, and from 288 ms to 95 ms (medians of 11 runs
under a load of about 30).

## 8. The hand-written IR into units: the forms it needs

The hand-written IR (section 6 item 1: 3,202 lines and 108 functions on
Oct 11) uses LLVM that no unit can write yet. Counted from the files, here
is each form and the unit form that replaces it. Each is allowed only in
runtime files, as section 2's are.

1. **External functions** (24 names): the task module's `lsc_task_yield`
   and `lsc_task_must`, `lsc_service_spawn`, the C library's `fflush`,
   `realpath`, `sysconf`, `sysctlbyname` and pthread mutexes, and
   `lscbare_region_size`. A unit declares one as `@extern("symbol")` on a
   function with no body, `fn name(params) -> T` alone. It lowers to a
   `declare`, and its parameters and result are scalars or `Addr`. The
   `lsc_sys_*` calls need none: a unit lists `runtime/linux.lsc`.
2. **Named state** (14 internal globals: the arena, its free list, the
   budget, locks, hooks, the worker cache). `rt.global(T, n, "symbol")`
   is `rt.cell` with a name: the address of `n` zeroed `T`s that live for
   the whole process, the same address at every use of the name, so
   several functions share it. The symbol keeps its name (`@lsc.arena`),
   which tests read. `rt.global` takes an optional initial value for `n`
   = 1. No runtime global needs one now: `@lsc.worker_slot`, which starts
   at -1, is item 3's thread-local.
   `rt.external(T, "symbol")` is the address of one `T` that another part
   of the program defines: it lowers to `@symbol = external global T`. The
   channels read `@lsc.event_epoch` and `@lsc.event_hook` this way.
   The runtime's text (`runtime.rs`'s `PRELUDE`, once `src/runtime.ll`)
   defines both, and the task module bumps and sets them. `rt.external(T, n, "symbol")` names `n` of them, `[n x T]`: print
   names its two mutexes, `[8 x i64]` each, this way, since
   PTHREAD_MUTEX_INITIALIZER differs by target and the runtime text holds
   each build's. `runtime::with_units` drops the line when the text before
   the unit defines the global. Within one unit, every use of a symbol
   must agree on its form, type, count, initial value and alignment, or
   the check refuses it. Against the runtime, `with_units` checks the type
   (item 11).
   `rt.alignedGlobal(T, n, "symbol", align)` is `rt.global` at a stated
   alignment, a power of two from 16 to 4096, for `@lsc.worker_cache`'s
   `align 128` (the cache-line rows). `rt.global` aligns to 16. The
   alignment is a form of its own, not a named argument, because the
   parser's argument labels are positional and the AST does not keep
   them, so `align: 128` would read as an initial value.
3. **A thread-local** (`@lsc.worker_slot`): `rt.threadLocal(T, "symbol",
   initial)` for an integer `T`, the calling thread's copy's address. It
   lowers to `@symbol = internal thread_local(localexec) global T initial`
   and an accessor, `@"rt.threadLocal.symbol"`, which returns the result
   of `llvm.threadlocal.address`. Local-exec is the model of a variable in
   the executable, as every lsc output is. With no model named, a PIC
   module with no PIE level reads it as local-dynamic: a call of
   `__tls_get_addr`, which the linker rewrites, but around which each
   function that reads it in place (`lsc_stack_fits`, `runtime.rs`) kept
   its arguments in callee-saved registers (frames ran 13%
   more instructions). Mach-O ignores the model. Each use calls the
   accessor. LLVM 18 declares that intrinsic `memory(none) speculatable`,
   so a use of it in place can be merged with an earlier one or hoisted
   out of a loop, across a call that parks the task (from the project
   lead's review). Since the work-sharing change (`shareWaiting`), a started
   task can resume on another worker, so the fresh address is needed. The accessor is `noinline
   optnone`, so LLVM infers nothing about it and makes the call at each
   use, after any call before it. A test checks this at -O2 on x86_64 and
   arm64 (`a_thread_local_address_is_taken_again_after_each_call_at_o2`).
   Each use costs a call. The accessor and its calls are
   `preserve_mostcc`: it keeps every register but its result, so a caller
   saves nothing around it (`lsc.alloc` and `lsc.release`
   ask for the worker slot at each small buffer, 3.8% of frames'
   instructions). An address held in a local stays the copy of the thread
   that took it, so take it again after any call that can park.
   The freestanding build (`--target aarch64-none`) has no thread-local
   storage: its boot sets only TPIDR_EL1, and its link script has no
   `.tdata` or `.tbss`. So `runtime_units::freestanding()` refuses a unit
   with the form. That build's per-core slot is TPIDR_EL1's `cpu_index`.
4. **Memory orders**, written as `wrap` is, as a last argument: `relaxed`,
   `acquire`, `release` or `acquireRelease`. The IR uses relaxed loads and
   stores (i32, ptr), compare-and-swap relaxed and release, and three
   read-modify-writes: exchange acquire (i8, i32, ptr), add relaxed and
   subtract acquire-release (reference counts). So `a.load(T, order)`,
   `a.store(T, v, order)`, `a.compareSwap(T, expected, new, order)`,
   `a.exchange(T, v, order) -> T`, `a.add(T, v, order) -> T` and
   `a.sub(T, v, order) -> T`. `loadAcquire`, `storeRelease` and the
   three-argument `compareSwap` stay as they are.
5. **Volatile accesses** (the channel copy's word-then-byte loops and
   the C-named copies' byte loops, so the backend does not turn them into
   calls of the `memcpy` they define): `a.loadVolatile(T)` and
   `a.storeVolatile(T, v)`. Each is one access at `align 1`, as `load`
   and `store` are (section 2, item 1.2). The code generator gives every
   load and store that names no alignment `align 1`, so a `uint64` at an
   odd address is defined. A lowering test pins this for the volatile
   forms.
   1. **`rt.copyBlock(to, from)`** (Oct 11, the project lead):
      32 bytes, all read before any is written, volatile, at `align 1`,
      in runtime units only. It lowers to one `load volatile <4 x i64>`
      and its `store`, as `runtime-copy.ll`'s wide loop did, so the copy
      unit's machine code is the IR's. Reading the block whole is what
      lets a forward `memmove` use the same loop for close overlap. It
      exists only for `lsc.copy_bytes`'s wide loop. A second user needs a
      change to this item first.
6. **`@noinline`** (5 functions: `memcpy`, `memmove`, `memset`, `bzero` and
   `lsc.copy_bytes`).
7. **An address from an integer** (2: the mapped arena): `rt.address(word:
   uint64) -> Addr`, the inverse of `a.word()`. runtime/darwin.lsc also
   uses it for the macOS commpage, at its fixed address.
8. **Per-target constants** (EAGAIN, EINTR, SIGKILL, the poll bits, the
   FIFO mode, O_NOFOLLOW, the stat offsets): `@target` functions that
   return them, as `number` in runtime/linux.lsc does.
9. **Per-program settings** (`BUDGET_BYTES`, `PRINT_FAST_LIMIT`, the heap
   message): `src/runtime.rs` replaces these words in the text today. A
   unit reads one with `rt.setting(T, "symbol")` for an integer `T`: a
   load of `@symbol = external global T`, which the runtime text before
   the unit defines as an internal constant with the build's value.
   `with_units` drops the unit's line and checks its type (item 11). The
   line ends with `; rt.setting`, so `with_units` tells it from
   `rt.external`'s and stops the build when the text before the unit has
   no define. At -O2 the load folds to the constant, as the replaced word
   was. `--dev` changes no setting: the settings differ by `--memory` (the
   budget and the heap message), by target (`PRINT_FAST_LIMIT` is 512 on
   macOS and 1,024 on Linux) and in the freestanding build (a budget of
   0). Each setting's define comes with the code that reads it:
   `PRINT_FAST_LIMIT` with print, the budget and the heap message with the
   allocator.
10. **`%lsc.seq` by value** (27 functions; the only aggregate passed by
    value): a runtime-only value type `Span`, with `data: Addr` and
    `length: int`, that lowers to `%lsc.seq`. An exported function may
    take and return it. Compiled programs call these functions with
    `%lsc.seq` by value, so going through memory would change the ABI
    between code generation and the runtime, and the IR would stop
    matching main's. The project lead's conditions (Oct 11):
    1. `Span` is a type only where `Addr` is, in a runtime unit, and
       `tests/errors` has a program that names it;
    2. an exported function's `Span` parameter or result is exactly
       `%lsc.seq`, and a test compares a call site's IR before and after;
    3. `Span` is a value of two fields and nothing else: `s.data` and
       `s.length` read them, `Span(data: a, length: n)` makes one, and it
       has no methods. The node runtime keeps its own sequences.
    The name is `Span`, not `Seq`, which programs already use for M25's
    generators (`Seq<T>`). As built: a program that names `Span` gets
    "unknown type", as for `Addr`. A function whose symbol has a dot,
    exported or `@extern`, takes and returns it as `%lsc.seq`, and one
    with a C name does not. A literal names each field once. A unit uses
    the runtime text's `%lsc.seq` (`runtime.rs`'s `PRELUDE`) and defines no
    type of its own.
    1. **Tuple results** (Oct 11, the project lead): a dotted
       export may return a tuple that lowers to one of five literal
       structs, `{ i1, i8 }`, `{ i1, i32 }`, `{ i1, i64 }`,
       `{ i1, i64, i64 }` and `{ i1, %lsc.seq }`. These are the results
       of `runtime-bytes.ll`'s functions, which return them in registers.
       A dotted export has no stable C ABI and is internal to the module,
       so only the same module's code calls it. A C-named export or an
       `@extern` returns no tuple, and no export takes one. A new shape
       goes into `runtime_units::TUPLE_RESULTS` with a unit test that
       lowers it.
11. **Linkage.** The IR's functions are `internal`, so LLVM may drop or
    change any it inlines everywhere. Everything links into one module.
    As built with the channels: an `@export` whose symbol has a dot
    (`lsc.channel_send`) is the runtime's own, called from the same module.
    It is `define internal`, as the IR's `lsc.*` were, and it may take and
    return `bool`, which lowers to `i1` as the IR's did. An export with a
    C name stays external, with scalars and `Addr` only. The step that
    moves the allocator checks the 9-task counts for this above all.

    A unit keeps one table of the symbols it names, across `@export`,
    `@extern` and the global forms (`rt.global`, `rt.alignedGlobal`,
    `rt.external`, `rt.threadLocal` and `rt.setting`): a function's
    symbol is named once, and a global's uses agree (item 2). No symbol
    starts with `rt.`, the prefix of the unit's own function names. Where
    a unit meets the runtime, `runtime::with_units` stops the build when a
    declaration it drops has another type than the runtime's line, when a
    runtime declaration has another type than the unit's definition that
    replaces it (as runtime.ll and runtime-capabilities.ll declared 11 of
    the 12 `lsc_sys_*` that runtime/linux.lsc defines), or when a unit
    defines a name the runtime before it has. The twelfth,
    `lsc_sys_getrandom`, is declared by the capabilities unit's `@extern`,
    so its compare is a unit's against a unit's. With opaque pointers,
    LLVM checks none of these (from review, should-fixes 1 and 2). The runtime's placeholders, such as
    `NFDS_TYPE`, are filled before it meets the units, so the types
    compared are the build's.

    A plain `load` or `store` is `align 1` (section 2 item 1.2), as a
    struct field's access in the IR was not. On x86-64 and aarch64 Linux
    nothing changes, but `--target aarch64-none` builds with
    `-mstrict-align`, so clang splits each 8-byte access into byte loads.
    For the channels, the ping-pong Image grew from 8,036 to 8,399
    instructions, and `channel_send` read its capacity and count with 16
    byte loads where the IR had two `ldr`. So a field at its natural
    alignment goes through `loadAligned` and `storeAligned` (section 2
    item 1.2), as each channel field and the hook do. The
    ping-pong Image is then 8,034 instructions with 145 byte accesses, as
    with the IR (8,036 and 145). The service fields use it too, and the
    service program's Image goes from 372 byte accesses to 101. The form
    also covers any other address the unit knows is aligned, such as a
    binding's `%lsc.seq` slot, which codegen places 8-byte aligned and
    passes by address (the bytes unit). The allocator's header
    fields will use the same form.

The order is by size and risk: the copy and service files and the
channels (21 functions, forms 1 to 7), then `runtime-capabilities.ll`
and `runtime-bytes.ll` (forms 8 to 10), then `runtime.ll` itself with the
allocator (form 11). Each step carries the 9-task table, and each deletes
the IR it replaces. As built, `runtime-bytes.ll` went before
`runtime-capabilities.ll`, as `runtime/bytes.lsc`: it needs items 10 and
10.1 and none of 8 and 9. `runtime-capabilities.ll` followed, as
`runtime/capabilities.lsc`. Its `fs.readText` and
`fs.writeText` keep two limits of the IR. On macOS the open goes by the
checked path, so a directory swapped for a link after the check is
followed; Linux opens by descriptor. On both, the check compares paths,
so a hard link inside a narrowing to a file outside it is read or
truncated (from the reviewer's audit). On Linux, each opens
its file with O_NONBLOCK on an I/O thread, and a FIFO's descriptor goes
back to the task, which reads or writes it on the event loop. A write retries ENXIO, a FIFO with no reader yet, on a
timer of 1 to 64 ms; the next open neither creates nor truncates, so a
FIFO removed meanwhile fails. EAGAIN, a regular file under a lease
(nfsd, Samba), opens again without O_NONBLOCK on the I/O thread, which
waits for the holder as before. Before, the open of a FIFO waited on the
I/O thread for the other end, so a reader and a writer of one FIFO hung
once every I/O thread held one of them. On macOS a FIFO still holds an
I/O thread.
`runtime.ll` then goes in four parts: the forms its allocator and print need (items 2, 3 and
9), then the sequence layout's own functions, then print, then the
allocator, which deletes the file. The sequence functions (`lsc.data`,
`lsc.set_len`, `lsc.grow_capacity`, `lsc.unique`, `lsc.string`,
`lsc.concat`, `lsc.concat_owned`, `lsc.equal`, `lsc.text` and
`lsc.text_bytes`) are `runtime/sequences.lsc`. It joins first, since
`runtime/bytes.lsc` names three of them with `@extern`, and the
freestanding build takes it too.
Print (`lsc.print`, `lsc.print_int`, `lsc.write_line` and its fast and
waiting paths, `lsc.write_fd`, `lsc.write`, the print mutex's lock,
unlock and trylock, and `lsc.print_kind_reset`, which a standard
Stream's close calls) is `runtime/print.lsc`, second. It reads the build's
fast-path limit, `st_mode`'s offset and EAGAIN with `rt.setting`, and it
names the two print mutexes with `rt.external(int, 8, ...)`: their
initial value differs by target (Darwin's signature word), so the
runtime text defines them, as it defines the settings.
The allocator is `runtime/heap.lsc`, first, and `src/runtime.ll` is gone
(5737's fourth part). It holds the arena, the free list,
the per-worker cache, the reference counts and the drain, the two spin
locks (`lsc_lock`, `lsc_unlock`, external under their C names), and the
fatal stops (`lsc.must`, `lsc.deadlock`) and `lsc.init`. Each function
keeps runtime.ll's symbol and types
(`the_heap_unit_defines_what_runtime_ll_did_with_its_types`). Its own
state is `rt.global` and `rt.alignedGlobal` (the 128-byte rows of the
cache). It reads the budget, `RLIMIT_AS`'s number, mmap's flags and the
out-of-memory line's length with `rt.setting`, and it names the
messages and the stop hook with `rt.external`. The line is padded with
zero bytes to 128, so the unit names one type for every budget. The
hosted thread's cache slot is `runtime/worker.lsc`, second: an
`rt.threadLocal`, whose accessor call replaces the earlier `noinline`. The
freestanding build takes the heap unit but not the worker; its slot is
the core's `cpu_index`, as before. What runtime.ll held besides code,
the types, those constants, the hooks other modules set and the shared
declarations, is `runtime.rs`'s `PRELUDE`. The poisoned test build
overwrites freed buffers through `lsc.on_free`, an empty function that
`lsc.drain` calls on each buffer it frees.
The io C, `src/runtime-io.c` (3,026 lines), goes in three parts on Linux; on macOS the C keeps them all. The first is
`runtime/io.lsc`: the 15 file system calls (`lsc_fs_*`)
and six leaves (`lsc_main_error`, `lsc_stdio_fill`, `lsc_env_user_name`,
`lsc_proc_pid`, `lsc_proc_umask` and `lsc_args_executable`), each under
the C's symbol and types (`the_io_unit_compiles_for_each_linux_target`).
These 21 share no static state with the rest of the C, so
`runtime::emit_program_with_io` dropped the C's definition of each and
joined the unit after the C. realpath(3) is the unit's own `resolve`,
opendir and readdir are getdents64, and the user name comes from
/etc/passwd. Each call opens the checked path's directory with no link
followed (`parentOf`: from the root, one at a time with O_NOFOLLOW, and
one `openat2` first, the walk where it fails), and names the last
component relative to that descriptor. So a directory swapped for a link
after the check is never followed (`the_walk_refuses_a_directory_swapped_for_a_link`), and `fs.removeTree`
needs no /proc re-check. The error texts and path constants are globals
that compiler/lsc2/lower_io.lsc defines (`ioTexts`, `ioBytes`) and the unit reads with
`rt.external`. The second part is the host resolver,
`runtime/resolver.lsc`, a unit of its own after `io`: in
one unit with io.lsc it added 759 M instructions to `lsc ir`, against
364 M alone. `lsc_getaddrinfo` and `lsc_freeaddrinfo` have
getaddrinfo(3)'s and freeaddrinfo(3)'s signatures and `struct addrinfo`,
and `emit_program_with_io` renamed the C's two calls to them. It reads
/etc/hosts, then asks DNS over UDP, and over TCP for a truncated answer,
with the socket, connect and uname calls that runtime/linux.lsc gained
for it (`the_resolver_reads_hosts_then_asks_dns_as_the_c_library_does`);
docs/m8-runtime.md lists what the C library did that it does not. The
third part is the core: startup, the standard streams, the
readiness thread, signals, processes and sockets, in two steps. The
first is `runtime/environment.lsc`, a unit of its own after the resolver:
`lsc_startup_init` copies the arguments and environment, as
docs/m9-runtime.md says, and `lsc_args_list`, `lsc_args_script`,
`lsc_env_list` and `lsc_env_get` read the copies (and, since L2.4,
`lsc_env_get_raw` the exact entries). The C's process start,
which stayed until the second step, read the environment's copy for
`inherit:` and the PATH search: `emit_program_with_io` dropped the C's
`io_environment` and renamed its uses to the unit's `@lsc.io.environment`.
The unit calls io.lsc's `lsc.io.lossy_string`, and adds 45.9 M
instructions to a hello world's `lsc ir` (2,550.8 M to 2,596.7 M). The
second step is the `core` unit, one change with a file for each of three
parts: runtime/streams.lsc, the readiness thread with the standard
streams, pipes, sockets, sleep and polls; runtime/signals.lsc, M13's
signals and `terminal:`'s ignored SIGINT and SIGQUIT; and
runtime/processes.lsc, the process starts and the children's reaping. The
three share the C's lock, its pending requests and its children, so no
part can move alone. With it, `emit_program_with_io` takes no C on Linux:
the four units define all 55 of the C's functions, and
src/runtime-io-linux.ll and src/runtime-io-linux-aarch64.ll are gone. The
C library stays where no system call does the work: pthread_create for
the readiness and signal delivery threads, and pthread_join for the
readiness thread at shutdown (nothing joins the delivery thread);
`signal`, sigaction, sigprocmask, sigsuspend, sigfillset and
sigemptyset, whose restorer and reserved signals are the C library's;
posix_spawn with its file actions and attributes, which runs the child
on a stack of its own until exec; fflush; and clock_gettime, whose vDSO
makes no system call. Three units outside `core` keep C library calls
too: heap's fflush, which flushes C stdio before `lsc.must` and
`lsc.deadlock` stop the process; io's getenv, for $TMPDIR, since the
environment unit's copy exists only when main holds `args` or `env`; and
print's pthread_mutex_lock, trylock and unlock, one mutex per
descriptor, so that a waiter sleeps while the holder blocks in poll
(runtime/print.lsc). Core's other calls are
system calls, 16 of them new in runtime/linux.lsc. Of the C's two weak
symbols, the child's closefrom action (glibc 2.34) becomes
close_range's CLOSE_RANGE_CLOEXEC in the parent, or a walk of
/proc/self/fd, and `cwd:`'s chdir action links as glibc 2.29's
(docs/m8-runtime.md). `core` and `environment` go through the unit cache:
a hello world's `lsc ir` runs 1,625.0 M instructions before this step and
1,624.8 M after it with the cache warm, and 2,594.2 M and 3,755.6 M with
it off. On Linux, the start without the C library (section 6) then
replaced each of these C calls with system calls, but libm's.

The four units take macOS's values on macOS arm64, though runtime.rs links
them on Linux only: open, `AT_*` and spawn flags, error numbers and the
named errors of `osTextIndex`, the `struct stat64`, `struct sigaction`,
`struct addrinfo` and socket address layouts, the socket options, TIOCGETA
and CLOCK_MONOTONIC (6), from xnu's bsd/sys headers, Libc's include/_time.h
and Libinfo's netdb.h. Linux-only calls keep Linux's flags, which
runtime/darwin.lsc converts. What is still Linux's is logic, not a value:
epoll, close_range and /proc/self/fd, /proc/self/exe and /etc/passwd
(`the_units_take_macos_values`).

**lsc2 needs every runtime-only form too.** Once lsc2 compiles the
runtime's units itself, it has to check and lower each of them as `lsc`
does: N10's runtime is these units, and from N12 on, lsc2 builds itself.
The forms are section 2's primitives with 2.6.1 (`rt.scratch`), section
5's `asm` and `@target`, and this section's items 1 to 11 with 5.1
(`rt.copyBlock`) and 10.1 (tuple results).

## Open questions

The coordinator asks these. If they are not answered, the choice beside each
question stands.

1. The new forms: the type `Addr`, the `rt.*` namespace and
   `@export("symbol")`. Default: these names.
2. `Addr` loads and stores are unchecked, the one exception to "no traps",
   as `arch.mmio` is. Default: the runtime is the trusted base.
3. Constant data is an expression, `rt.table(T, [...])`. Default: it stays.
   The stage 2 N5 helper also hit the missing module-level constants, so a
   top-level `const NAME: T = ...` that takes integer lists would serve both,
   and `rt.table` would become a `const` of a list.
4. Decided on Oct 11 (section 4).
5. `asm`'s syntax and `@target`, section 5. Default: as built.
6. The forms of section 8 for the hand-written IR: `@extern`, `rt.global`,
   `rt.threadLocal`, memory orders as a last argument, volatile loads and
   stores, `@noinline`, `rt.address`, `rt.setting` and `Span`. Default: as
   listed there.

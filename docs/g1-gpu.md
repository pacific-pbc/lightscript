# G1: `gpu` functions

This design follows the tentative ruling in the
GPU-compute-as-a-runtime-capability design,
with the project lead's corrections. A `gpu` function is
a kernel: a LightScript function in a checked subset, which a GPU runs once
per thread. It is also an ordinary function, and its CPU build is the
reference and the fallback.

This doc states what is built. G0 a builds the syntax and the subset
check. G0 b emits MSL, with `lsc msl` ("Lowering to MSL"). G0 c builds the
kernels for the CPU, natively and on node ("Numbers in a kernel", "Calling
a kernel from ordinary code"). G1 a adds the `gpu` capability, `GpuBuffer<T>`
handles and `gpu.run` to the checker; G1 b compiled them natively on macOS
and ran them on the Metal device ("Running a kernel on the GPU (G1)",
"The Metal runtime (G1 b)").

Today every target refuses `gpu.run` and GPU buffers, macOS included. The
no-C work
deleted G1 b's Objective-C runtime, its header, its checked-in LLVM, its
`.metallib` step and its tests. macOS refuses them until the GPU milestone
(planned). `lsc msl`, the MSL golden files and a
direct call of a `gpu fn` on the CPU stay on every target.

## Syntax

1. `gpu` is a modifier word before `fn`, as `pub` is:
   ```
   gpu fn scale(i: uint32, input: GpuBuffer<float32>, mut output: GpuBuffer<float32>, factor: float32):
     now output.set(i, (input.get(i) ?: 0.0) * factor)
   ```
   1. `pub gpu fn` exports a kernel.
   2. `gpu` marks only a top-level function. Elsewhere `gpu` stays an
      ordinary name.
   3. `lsc fmt` keeps `gpu fn` and `pub gpu fn`.
2. Any `gpu` function takes parameters valid in the subset. A function used
   as a dispatch entry point takes the thread index first, typed exactly
   `uint32`; G1 checks that at the dispatch site, so helpers are exempt
   (the project lead).
3. `GpuBuffer<T>` is a buffer that the GPU reads or writes.
   1. `T` is `uint8`, `float32`, `int32`, `uint32`, `int64` or `uint64`,
      written as one of those names: `` a `GpuBuffer` holds `uint8`,
      `float32`, `int32`, `uint32`, `int64` or `uint64`, not `int8` ``.
      G4 adds `uint8`, whose MSL type is `uchar` (the project lead, Oct 2
      2026).
   2. In a `gpu` function, only a parameter's whole type may be
      `GpuBuffer<T>`, written by that name, not through an alias. Anywhere
      else in a `gpu` function it is an error: `` in a `gpu` function,
      `GpuBuffer<T>` is only a parameter type ``.
   3. To the checker and the CPU build, a `gpu` function's `GpuBuffer<T>`
      parameter is `List<T>`. So a diagnostic about a buffer's type names
      `List<T>`, and a direct call passes a list.
   4. In ordinary code, `GpuBuffer<T>` is the host handle of G1 ("Running a
      kernel on the GPU (G1)", item 2).
4. A buffer read is `b.get(i) ?: d`, as for a list. `b.length()` gives the
   buffer's length as a `uint32`, so it compares with the thread index
   without a conversion. The checker gives it the range 0 to 2^31 - 1,
   and the kernel wrapper faults on a longer buffer ("Entry points",
   item 4).
5. A buffer write is `now b.set(i, v)`.
   1. `b` is a `GpuBuffer` parameter declared `mut`.
   2. `set` exists only in a `gpu` function. Elsewhere:
      `` `set` is only for `GpuBuffer` in a `gpu` function ``.
6. In a `gpu` function, the index of `get` and `set` may have any integer
   type, so the `uint32` thread index needs no conversion.
7. The other parameters are numbers or `bool`. A `gpu` function returns a
   number, a `bool`, or nothing.
8. `lsc check` checks a `gpu` function, and `lsc msl` prints its MSL.
   `lsc build`, `lsc run` and `lsc ir`, native or node, compile it for the
   CPU (G0 c). The node target refuses the export of a `gpu` function:
   `` exporting `gpu` function `f`: not yet on the node target ``. It takes
   the `math` functions, with native's bits and flush (S1-10).
9. `main` cannot be a `gpu` function: `` `main` cannot be a `gpu` function ``.

## The kernel subset

The pass is `src/check/gpu.rs`. It runs after the type check, on `gpu`
functions only. Each rule has its own error, and each error has a case in
`tests/errors/g1-*.lsc`.

1. No allocation.
   1. No list literal, `List<T>()`, `Map<K, V>()` or `Map(pairs)`.
   2. No `String`: no string literal, interpolation or concatenation.
   3. No `Bytes`.
   4. No struct literal whose fields allocate. A struct of numbers is
      allowed.
   5. No local bound to a buffer, since a binding copies the list.
   6. A buffer is used only as the receiver of `get`, `set` or `length()`,
      or as an argument to another `gpu` function. So `for x in b` is an
      error.
   7. No `for` loop over any other value: `` `for` is not allowed in a
      `gpu` function (G0): use `while` ``. Every other value that `for`
      takes allocates.
2. No closures, tasks, capabilities, type parameters, recursion or
   interface values.
   1. No closure and no closure call.
   2. No `task`, `<=`, `await`, `.then`, `tasks` block or channel.
   3. No capability list on the function. A call that needs a capability
      is a call outside the subset (rule 4).
   4. No type parameters.
   5. No recursion: a `gpu` function may not call itself, directly or
      through other `gpu` functions, since the compiler inlines kernel
      calls.
   6. No interface value and no `as`.
3. No `float64`, in a parameter, a result, a local or any expression.
   1. The error names the type: `` `float64` is not allowed in a `gpu`
      function; Apple GPUs have no double precision. Use `float32` ``.
   2. A float literal with no `float32` context is a `float64`, so it is
      this error. `x: float32 = 0.5` and `input.get(i) ?: 0.0` give the
      literal its context.
4. Calls only to other `gpu` functions, and to:
   1. `math.sin`, `math.cos`, `math.tan`, `math.exp`, `math.exp2`,
      `math.log`, `math.log2`, `math.pow` and `math.atan2`, in their
      `float32` forms (rule 3). These have a G0 bound
      ([docs/g0-gpu-measurements.md](g0-gpu-measurements.md)).
      1. G0 b adds `math.exp2` to the language, for `float64` and
         `float32`, on the native build. Its GPU bound is 2 ULP in the
         normal range, as for `exp`. The node target gives the native
         build's bits for it, as for every `math` function since S1-10
         ([docs/m24-numbers.md](m24-numbers.md)).
      2. `math.hypot` and `math.log10` are errors: `` `math.hypot` is not
         allowed in a `gpu` function: it has no measured bound on the GPU
         (the G0 table in docs/g0-gpu-measurements.md) ``.
   2. The integer methods with a mode: `add`, `sub` and `mul`, and `to`
      with `wrap`, `saturate` or `checked`. Conversions between numeric
      types with `to` are allowed too. A conversion of an integer to a
      named integer type, such as `int32(n)`, is allowed.
   3. (G0 b) The other integer methods, with the CPU's rules:
      1. `min` and `max`;
      2. `abs()`, which compiles only when the range proves that the
         result fits, and `abs(wrap)`, `abs(saturate)` and `abs(checked)`
         (docs/m2-integers.md);
      3. M16's bit methods: `bitAnd`, `bitOr`, `bitXor`, `bitNot`,
         `shiftLeft(n, wrap)`, `shiftLeft(n, checked)` and `shiftRight(n)`
         ([docs/m16-bits.md](m16-bits.md)).
   4. The float methods `abs`, `sqrt`, `floor`, `ceil`, `round`, `trunc`,
      `min` and `max`. Other float methods, such as `isNan`, are errors.
   5. On a buffer, only `get`, `set` and `length()`. `b[i]` and
      `now b[i] = v` are errors that name `get` and `set`.
   6. Any other method is an error that lists what a kernel may call.
5. A plain `int` is a warning, not an error. In MSL it is a 64-bit `long`.
   1. The warning: ``a plain `int` in a `gpu` function is a 64-bit `long`
      on the GPU; use `int32`, `uint32` or a range that fits 32 bits, such
      as `int in 0..4095` ``.
   2. It is given for each `int` written with no range: a parameter, the
      result, a local's annotation, and the target of `to`.
   3. `int64` says the width on purpose, and is not warned about.
6. (G0 b) Values that MSL has no simple form for are errors:
   1. A union value, such as `T | null`, except as the left operand of
      `?:` where it is a buffer read `b.get(i)` or a `checked` operation:
      `x.add(y, checked) ?: d`, and `checked` forms of `sub`, `mul`, `to`,
      `abs` and `shiftLeft`. So a `checked` result is not bound to a local,
      and a float converts to an integer only with `saturate`. The error:
      ``a union value, such as `T | null`, is not allowed in a `gpu`
      function: read a buffer with `b.get(i) ?: d`, a `checked` result
      with `x.add(y, checked) ?: d`, and convert a float with
      `x.to(T, mode, saturate)` ``.
   2. A tuple: `` a tuple is not allowed in a `gpu` function (G0): use
      separate values ``.
   3. `int128` and `uint128`: `` `int128` and `uint128` are not allowed in
      a `gpu` function: MSL has no 128-bit integers ``.
   4. A type test, `is` or `fits`: `` a type test is not allowed in a `gpu`
      function (G0): a kernel has no union values ``.
   5. A pipe `if`: `` a pipe `if` is not allowed in a `gpu` function (G0):
      use `if` and `elif` ``.
   6. `==` or `!=` on structs: `` comparing structs is not allowed in a
      `gpu` function (G0): compare their fields ``.
   A struct of numbers, as a local value, is allowed, with field reads and
   `now p.x = v`.

### Threads do not share writes

Ruled by the project lead, Oct 2 2026. The CPU build runs a kernel's
threads one after another, in index order; the GPU runs them at once. If
two threads touch one element of a `mut` buffer, the two builds can give
different answers. So the checker proves that no two threads do. The pass
is `Races` in `src/check/gpu.rs`, and it runs after the other subset rules.

1. In an entry kernel (it returns nothing and takes a full-range `uint32`
   thread index `i` first), every index into a `mut` `GpuBuffer`
   parameter, in `get` and in `set`, is one of:
   1. the thread index `i`, or `i.to(T, mode)` where `T` holds every
      `uint32`: `uint32`, `int64` or `uint64`;
   2. `s * K + c`, where `s` is a form of item 1.1, `K` is a constant of
      at least 1 (an expression whose proved range is one value), and `c`
      is a constant or any value whose proved range lies in `0..K-1`.
      `K * s`, `c + s * K`, `.mul(K, mode)` and `.add(c, mode)` count too;
   3. an immutable local bound to one of these forms, such as `at =
      i.to(int64, wrap) * 16`. `at + c` adds to `c`, so `at + 1` through
      `at + 15` are allowed and `at + 16` is not.
   One stride per buffer. Every `get` and `set` on one `mut` buffer, in
   the kernel and the entry-shaped functions it calls, uses one `K` (the
   thread index alone is `K` = 1), and a callee's `K` for a `mut`
   parameter carries over to the buffer its caller passes. So each thread
   owns slots `iK` to `iK + K - 1` of each `mut` buffer, for that buffer's
   one `K`. Two strides on one buffer race: `out.set(i, ..)` beside
   `out.set(i.to(int64, wrap) * 2, ..)` has threads 2 and 1 both reach
   element 2 (the engineering reviewer and the project lead). Otherwise:
   `` `out` is indexed with stride 1 here and stride 2 at line N: index a
   `mut` buffer with one stride ``.
2. No wrap. Whatever mode `*` or `+` is written with, `s * K + c` must not
   wrap in its type. With `s` up to 2^32 - 1, the checker requires `K *
   (2^32 - 1) + (K - 1)` to be at most the type's largest value. In
   `uint32`, `i` itself passes and any `K` of 2 or more fails: ``
   `out` is written by every thread, and the thread index times 3 can
   wrap in `uint32`: convert the index first, as in `i.to(int64, wrap) *
   3` ``.
3. Any other index is an error, with the buffer's name: `` `out` is
   written by every thread: index a `mut` buffer only by the thread index
   `i`, or `i * K + c` with `c` in `0..K-1` ``. So is a data-dependent
   index, such as a histogram's `counts.set(bucket, ...)`, and a read of a
   neighbour's element, `out.get(i.to(int64, wrap) + 1)`.
4. A helper (any other `gpu` function) has no thread index, so it cannot
   index a `mut` buffer parameter at all, in `get` or in `set`: `` a `gpu`
   helper cannot index a `mut` buffer; write the `set` in the entry kernel
   ``. It may still take one, pass it on as `mut`, and call `length()`.
5. Calls between `gpu` functions keep the rule:
   1. A `mut` buffer goes to another `gpu` function only as `mut`, since a
      read-only parameter may be read anywhere: `` `out` is written by
      every thread: pass it to another `gpu` function only as `mut` ``.
   2. A call to an entry-shaped function that takes a `mut` buffer is made
      from an entry kernel, with that kernel's thread index first: ``
      `clear` writes a buffer at its thread index: call it from an entry
      kernel, with that kernel's thread index first ``.
6. Two positions of one call. The same local passed twice to a kernel, at
   least once as `mut`, is an error, from `gpu.run` (a handle) and from a
   direct call in ordinary code (a list): `` `x` is passed twice, once as
   `mut`: a kernel must not read a buffer that other threads write ``.
   Passing it as `mut` twice is the error of "Running a kernel on the GPU
   (G1)", item 3.5.4.2. Two copies of one handle are not tracked.
7. Read-only buffers are free: a buffer parameter without `mut` takes any
   index, in an entry kernel or a helper.
8. Atomics, reductions and scatter writes, which threads share on
   purpose, come later. Until then a kernel that needs one, such as a
   histogram, is an error (`tests/errors/g1-race-histogram.lsc`).

## Lowering to MSL

`src/msl.rs` emits MSL from the checked program, as `codegen.rs` and
`jsgen.rs` do. `lsc msl <source>...` prints it for every `gpu` function.

1. The output starts with:
   ```
   #include <metal_stdlib>
   #pragma METAL fp math_mode(safe)
   #pragma METAL fp contract(off)
   using namespace metal;
   ```
   Then come the structs that kernels use, the helper functions that
   lowerings need, one `static inline` function per `gpu` function, and a
   `kernel void` per entry point.
2. Types:
   1. `float32` is `float`, and `bool` is `bool`.
   2. `int32` and `uint32` are `int` and `uint`; `int64` and `uint64` are
      `long` and `ulong`.
   3. A signed 64-bit integer (`int`, `int64`) whose range fits 32 bits is
      an `int`: a parameter or local by its declared range, a constant by
      its value's range, and a value inside an expression by the range the
      checker proved. A `let` with no annotation takes its type's full
      width, since later values may need it.
   4. The narrow types keep their width: `int8`, `uint8`, `int16` and
      `uint16` are `char`, `uchar`, `short` and `ushort`. Their arithmetic
      runs as `int`, as in C++, and the result is converted back.
   5. A struct is an MSL `struct` named after its type, with its fields in
      order. A generic instance's name spells its type arguments, such as
      `Box_float32`.
3. Integers give the CPU build's results:
   1. Range-proved `+ - * / %` and unary `-` run in an MSL type that holds
      every operand and the result, so they cannot overflow. `/` and `%`
      truncate, as on the CPU.
   2. `wrap` computes in `uint` or `ulong` and converts back.
   3. `saturate` and `checked` call a helper, such as
      `lsc_add_fits_long(a, b, r)`, that gives the wrapped result in `r`
      and whether the exact result fits. A type narrower than 64 bits
      computes in `long`, or `ulong` for a `uint32` product. A 64-bit
      type uses comparisons, and `mulhi` for a product. A division test,
      `b <= MAX / a`, crashes Apple's GPU compiler for `ulong` (measured on
      an Apple M5 Pro), so no helper uses one.
   4. `x.op(y, checked) ?: d` gives `d` when the helper says the result
      does not fit; `d` is evaluated only then.
   5. `to`, `abs`, `min`, `max` and the bit methods follow the CPU's rules,
      including every shift count (M16) and `abs` of the minimum.
4. Floats:
   1. A literal is the shortest decimal that reads back as the same
      `float32`, with an `f` suffix: `0.1f`, `1e-40f`, `(-0.0f)`.
   2. `+ - * /` and comparisons are MSL's operators. The math mode is
      safe and contraction is off, so there is no FMA.
   3. `math.sin` and the other `math` functions are `precise::sin` and so
      on. `sqrt` is `precise::sqrt`; `abs`, `floor`, `ceil` and `trunc` are
      `metal::fabs`, `metal::floor`, `metal::ceil` and `metal::trunc`.
   4. `round` is `metal::copysign(metal::round(x), x)`. `metal::round`
      takes halfway cases away from zero, as C's `round` does, but gives
      `+0.0` for `-0.0` and for inputs in `(-0.5, 0)`, where C gives
      `-0.0` (measured on an Apple M5 Pro).
   5. `min` and `max` are helpers: NaN if either operand is NaN, and
      otherwise IEEE `totalOrder`, so `min(-0.0, 0.0)` is `-0.0` (M24).
      MSL's `fmin` and `fmax` return the operand that is not NaN.
   6. `x.to(T, mode, saturate)` rounds, then clamps; NaN gives 0. An
      integer converts to `float32` with `(float)`.
   7. msl.rs adds nothing for flush to zero: the GPU flushes subnormals
      itself ("Numbers in a kernel").
5. Buffers:
   1. A `GpuBuffer<T>` parameter `b` is `device const T* b` and
      `uint lsc_len_b`, its length; `device T*` when the parameter is
      `mut`.
   2. `b.get(i) ?: d` is `(i < lsc_len_b ? b[i] : d)`. A signed index also
      tests `i >= 0`, unless its range proves it. `b.length()` is
      `lsc_len_b`, a `uint`.
   3. `now b.set(i, v)` stores `v` when `i` is in bounds. Otherwise it does
      not store, and it sets `WritePastEnd`'s bit of the dispatch's fault
      word with `atomic_fetch_or_explicit(lsc_fault, 2u,
      memory_order_relaxed)`: kind `k` sets bit `1 << k` ("Calling a kernel
      from ordinary code", item 4). The engineering reviewer's condition 4: G1
      turns the word into an error value, as the CPU build does.
   4. A function with a buffer parameter also takes
      `device atomic_uint* lsc_fault`, last.
6. Entry points. This rule is provisional: G1's dispatch decides which
   functions are entry points.
   1. A `gpu` function gets a `kernel void` wrapper when it returns
      nothing and takes a full-range `uint32` thread index first. The
      thread index is bound to `[[thread_position_in_grid]]`. `pub` is
      module visibility, not a dispatch marker, so a `pub` helper does not
      become a kernel (the project lead).
   2. Every `gpu` function is also an MSL function named `lsc_fn_<name>`,
      which other `gpu` functions call. A call that passes a `mut`
      argument runs as its own statement, so calls run in the CPU build's
      order.
   3. The wrapper's buffer slots, in this order:
      1. each parameter after the thread index, one slot each, in order: a
         buffer as `device T*`, a scalar as `constant T&` (an integer at its full LightScript width);
      2. then `constant uint* lsc_lengths`: each buffer's length, in
         parameter order;
      3. then `device atomic_uint* lsc_fault`: the fault word, which the
         host zero-fills before the dispatch.
      For example, `gpu fn scale(i: uint32, input: GpuBuffer<float32>, mut
      output: GpuBuffer<float32>, factor: float32)` binds `input` at
      slot 0, `output` at 1, `factor` at 2, the lengths at 3 and the fault
      flag at 4.
   4. The wrapper checks every value the host supplies before it calls the
      kernel, because the range proofs assume them (the engineering reviewer). It ORs each failed check's kind bit into `uint lsc_bits`; when
      any is set, it ORs them into the fault word and returns, and the
      kernel body does not run:
      1. each buffer length must be at most 2^31 - 1, or `BufferTooLong`;
      2. each integer scalar arrives at its full LightScript width, such
         as `long` for `n: int in 0..1000`, and must lie in its declared
         range before it is narrowed, or `ScalarOutOfRange`;
      3. each integer field of a struct parameter, nested structs
         included, must lie in its declared range, or `ScalarOutOfRange`.
      The checks are `lower_gpu::guards`, which the CPU build shares.
      G1's dispatch takes the lengths from each `MTLBuffer`'s size, never
      from the caller.
7. Names:
   1. A LightScript name keeps its spelling, unless it is a C++ or MSL
      keyword, an MSL type such as `float4` or `half3x3`, an MSL library
      name such as `min`, `step` or `isnan`, or it starts with `lsc_` or
      `_`. Then it takes the prefix `lsc_`: `float` is `lsc_float`, and
      `lsc_x` is `lsc_lsc_x`.
   2. Generated names start with `lsc_` and never collide with a prefixed
      name: `lsc_fn_<name>`, `lsc_len_<buffer>`, `lsc_t1`, `lsc_gid`,
      `lsc_lengths`, `lsc_fault`, `lsc_bits`, and the helpers.
   3. A kernel is named by the same rule, so `gpu fn kernel` is
      `kernel void lsc_kernel`.

## Numbers in a kernel

Built in G0 c. The pass is `src/lower_gpu.rs`: it runs after the check, on
`gpu` functions only, and both CPU backends lower what it records.
`msl.rs` does not use it: the GPU flushes in hardware.

1. `float32` inside a `gpu` function flushes subnormals to zero, on the GPU
   and in the kernel's CPU build, so a program prints one answer whether or
   not it holds the `gpu` grant. A flushed value keeps its sign:
   `0x0de2fbb3 * 0x2f39b284` is `+0.0` (`0x00000000`), and
   `0x8de2fbb3 * 0x2f39b284` is `-0.0` (`0x80000000`), as measured on an
   Apple M5 Pro.
2. Where the flush applies, as measured on that GPU:
   1. `+ - * /` flush both operands, and flush their result when its exact
      value is below 2^-126 in magnitude, before it rounds. So
      `0x3f000001 * 0x00fffffe`, just below 2^-126, is `+0.0`, where
      IEEE 754 rounds it up to the smallest normal, `0x00800000`.
   2. Comparisons (`< <= > >= == !=`) flush both operands: two subnormals
      compare equal.
   3. `sqrt`, `floor`, `ceil`, `round` and `trunc` flush their operand, so
      `floor` of a negative subnormal is `-0.0`, not `-1.0`. A conversion
      to an integer, `x.to(T, mode, saturate)`, flushes its operand too.
   4. The `math` functions flush their operands and their result.
   5. A move does not flush: a read of a buffer, a parameter or a field, a
      store, `-x`, `abs`, `min` and `max` keep a subnormal's bits, as the
      GPU does. (The ruling had the CPU build flush each read too; the GPU
      measurement showed that a copy kernel would then differ from the GPU,
      so the CPU build flushes where the GPU does.)
   6. Metal's compiler folds `x * 1.0`, with the literal, to `x` (measured),
      so there a subnormal passes unflushed on the GPU, while the CPU build
      flushes it; other identities with a literal operand may fold the same
      way (not measured). A literal subnormal is stored as it is written on
      both.
3. The CPU build flushes explicitly, and does not set the ARM FPCR.FZ bit,
   which is per thread, or x86's MXCSR; node has no such mode.
   1. Native: `@lsc.ftz32` flushes an operand by its exponent bits.
      `+ - * /` run in double precision, and `@lsc.ftz32.round` flushes
      the double result below 2^-126, keeping its sign, and otherwise
      rounds it to `float32`. A double holds the exact result of `*`, and
      the correctly rounded result of `+ - /`, so the second rounding to
      `float32` is still correct (53 >= 2 * 24 + 2 bits). Quotients at and
      next to 2^-126 are tested against the device.
   2. Node: `$ftz32(v)` is `|v| < 2^-126 ? v * 0 : Math.fround(v)`, on
      the operands and on the double result.
4. `float32` and `float64` outside `gpu` functions stay IEEE 754, with
   subnormals ([docs/m24-numbers.md](m24-numbers.md)). The same expression
   can differ between a `gpu` function and an ordinary one for subnormal
   values.
5. NaN payloads in a kernel are unspecified, and tests compare any two NaNs
   as equal.
6. Each `math` function's bound, from G0
   ([docs/g0-gpu-measurements.md](g0-gpu-measurements.md)), holds in the
   normal range; outside it, the result is flush to zero:

   | Function | GPU max ULP, normal range | CPU libm max ULP |
   |---|---|---|
   | `sin` | 3 | 1 |
   | `cos` | 3 | 1 |
   | `tan` | 4 | 1 |
   | `exp` | 2 | 1 |
   | `exp2` | 2 | 1 |
   | `log` | 3 | 1 |
   | `log2` | 3 | 0 |
   | `pow` | 5 | 1 |
   | `atan2` | 3 | 1 |

   `+ - * /` and `sqrt` are exact to the bit between the builds, flush
   included. `hypot` and `log10` stay out of the subset.

## Calling a kernel from ordinary code

Built in G0 c, as the project lead ruled.

1. Ordinary (non-`gpu`) code runs a kernel's CPU build by calling its entry
   point directly, once per thread index, with plain lists:
   ```
   r = scale(i, input, mut output, 2.5)
   ```
   1. An entry point is a `gpu` function that returns nothing and takes a
      full-range `uint32` thread index first, as for `msl.rs`'s `kernel
      void` ("Entry points").
   2. From ordinary code, the call's type is `null | GpuFault`. The program
      handles it as any error union: with `if r: | is GpuFault: ...`, with
      `!` in a function that returns an error union, or not at all, since
      LightScript has no must-use rule for errors.
   3. A `gpu` helper, any other `gpu` function, is not callable from
      ordinary code: `` `twice` is a `gpu` helper: ordinary code calls only
      an entry-point `gpu` function, which returns nothing and takes a
      `uint32` thread index first ``.
   4. Nor is an entry point a task: `` `fill` is a `gpu` function: call it
      directly, not as a task (G0) ``.
2. Calls between `gpu` functions stay as they are. A `gpu` function with a
   buffer parameter takes the call's fault word as a hidden last argument,
   as in `msl.rs` (a pointer natively, an object on node), so a fault in a
   called function reaches its entry point's result.
3. The call runs the entry checks of `msl.rs`'s wrapper (`lower_gpu::guards`)
   on its arguments: each buffer's length is at most 2^31 - 1, and each
   integer scalar, and each integer field of a struct parameter, nested
   included, lies in its declared range. On a failure the body does not
   run. In a checked program, the checker already proves each argument's
   range at the call, and a list longer than 2^31 - 1 does not fit the
   memory budget, so on the CPU these checks mirror the GPU and do not fail
   in practice. A test lowers the CPU's length limit with `lsc`'s hidden
   flag `--test-gpu-max-length <n>`, which can only lower it. It is a flag,
   not an environment variable, so nothing in the shell changes a compiled
   program (both reviewers).
4. `GpuFault` is one built-in error struct, `GpuFault(kind: GpuFaultKind)`.
   LightScript has no `enum`, so `GpuFaultKind` is the built-in union
   `WritePastEnd | ScalarOutOfRange | BufferTooLong` of three built-in
   empty structs. The kinds are numbered, and kind `k` sets bit `1 << k` of
   the fault word on both builds:
   1. `WritePastEnd`, 1: a `set` past the end of its buffer, which stores
      nothing;
   2. `ScalarOutOfRange`, 2: a scalar or struct field outside its declared
      range;
   3. `BufferTooLong`, 3: a buffer longer than 2^31 - 1.
   When a call (or a GPU dispatch) has two faults, its `GpuFault` names
   the lowest-numbered kind. G0 carries no index or parameter name.
5. `GpuFault`, `GpuFaultKind`, `WritePastEnd`, `ScalarOutOfRange` and
   `BufferTooLong` are reserved built-in type names, like `IoError` and
   `NotFinite`.
6. A `set` outside a `gpu` function is refused by the checker, by
   `lower_gpu.rs` before either CPU backend runs, and by each backend
   (the engineering reviewer).

## Running a kernel on the GPU (G1)

Ruled by the project lead, the language owner, and the engineering reviewer,
Oct 2 2026. G1 a builds this section in the checker. G1 b added
`src/runtime-gpu.m` and the code generation (the design's "G1
split"), natively on macOS. The no-C work deleted both, so every target
refuses it until the GPU milestone (item 7). The runtime's rules are in
"The Metal runtime (G1 b)", which records the design for that milestone.

1. The `gpu` capability.
   1. `fn main[gpu, log]()` requests it, as for `proc`. A function that
      uploads, runs or downloads lists `gpu`, and a call passes it as it
      passes any capability (docs/m5-capabilities.md). Without it:
      `` `gpu.upload` needs `gpu`; `main` does not hold it ``.
   2. A function that holds `gpu` may be called with or without `<=`, as
      one that holds `proc` (docs/m8-processes-sockets.md).
   3. Narrowing, in a call's capability list only, as `proc.only(path)`:
      `f[gpu.budget(GpuBudget(maxBytes: 64 * 1024 * 1024, maxMs: 2000))](x)`.
      The caller must hold `gpu`: `` `main` does not hold `gpu` ``.
   4. `GpuBudget` is a built-in struct of two fields:
      1. `maxBytes: int in 1..17179869184`, up to 2^34 bytes, a buffer of
         2^31 eight-byte elements, the longest a kernel takes;
      2. `maxMs: int in 1..86400000`, up to one day.
      A value that the checker cannot prove in its range is the ordinary
      error: ``cannot prove that the value fits in `int in
      1..17179869184`: it is in 0..0``.
   5. A narrowing never widens (the project lead). Each field's
      value is the smaller of the request and the holder's value, and a
      larger request is clamped, not refused, because the holder's value
      is known only at run time. Nested narrowings take the smaller value
      at each step.
   6. `maxBytes` bounds the total size of the live buffers made through
      one `gpu`, not each buffer alone (the project lead, Oct 2 2026). An
      upload or `zeros` that would take the total past it is
      `GpuError("out of memory budget")`, which G1 b enforces.
      1. A buffer counts `n * sizeof(T)` bytes from its upload or `zeros`
         until its `MTLBuffer` is released (item 8.5), not until its last
         handle drops.
      2. A buffer counts against each `gpu` above it, up to the unnarrowed
         one, so two narrowed siblings share the unnarrowed `gpu`'s total.
   7. `maxMs` bounds the caller's wait for one `gpu.run`, not the device's
      work. When it passes, the run gives `GpuError("timed out")`, and the
      command buffer can still be running. Later runs queue behind a stuck
      one, and each run's deadline counts from its own call.
      1. The wait includes a kernel's first compile, which `maxMs` counts
         but cannot cut short. A run whose compile ends past its deadline
         gives `GpuError("timed out")` before anything is dispatched
         (the project lead and the engineering reviewer, Oct 3 2026).
      2. The compile runs without the runtime's lock, so other runs,
         uploads and downloads do not wait behind it. Two runs that compile
         one kernel at once each compile it, and one result is kept.
   8. The unnarrowed `gpu` holds the device's limits, and narrowing is the
      only way to set a lower limit:
      1. `maxBytes`: the smaller of 2^34 bytes and the device's
         `recommendedMaxWorkingSetSize`;
      2. `maxMs`: 86,400,000, the type's maximum.
   9. A `gpu` function holds no capabilities, so it cannot take `gpu`.
   10. The node target has no GPU. A program that lists `gpu` does not
       build for node: `` `gpu` is not available on node yet; call the `gpu
       fn` directly for the CPU build ``.
2. `GpuBuffer<T>` in ordinary code is a handle to device memory, like a
   `Stream` or a `Process` (M8).
   1. `T` is `uint8`, `float32`, `int32`, `uint32`, `int64` or `uint64`.
      The host holds a `GpuBuffer<uint8>`'s contents as `Bytes`, never as
      `List<uint8>` (G4, the project lead, Oct 2 2026): see item 3.
   2. Copying a handle copies the handle: the copies name the same memory.
      A handle can be a parameter, a result, a local, a struct field or a
      list element.
   3. A handle is not a `List`, and a `List` is not a handle.
      1. A handle has no `get`, `push`, `length`, index or `for`: `` `get`
         is not a method of a `GpuBuffer` handle, which has only
         `download()` and `upload(xs)`; a `GpuBuffer` handle is not a
         `List`: copy its
         elements out with `xs <= b.download()` ``, and the second half of
         that message alone for `for` and an index.
      2. Where a handle is expected, a list is the type error ``expected
         `GpuBuffer<float32>`, found `List<float32>` ``; a handle passed to
         a direct kernel call is ``expected `List<uint32>`, found
         `GpuBuffer<uint32>` ``.
   4. The checker models it as its own type, `Type::GpuHandle(T)`, shown as
      `GpuBuffer<T>`. A `gpu` function's parameter written `GpuBuffer<T>`
      stays `List<T>` (Syntax, item 3), so G0's CPU build and direct calls
      do not change. `check::signatures` maps that one position
      (`check/gpu.rs`, `kernel_parameter`); every other `GpuBuffer<T>`
      resolves to the handle. G1 b's native code generator represented the
      handle as a runtime buffer that holds one buffer object
      (`codegen/gpu_host.rs`, deleted by the no-C work; "The Metal runtime
      (G1 b)", item 5); it is never a list, so it reaches no list retain or
      release.
3. The calls. Each needs `gpu`, waits with `<=` as I/O does, and gives an
   error union.
   1. `buffer <= gpu.upload(xs)`: `xs: List<T>` gives `GpuBuffer<T> |
      GpuError`. The data is copied in. A `List<float64>` is the element
      error of item 2.1.
      1. G4: `bytes: Bytes` gives `GpuBuffer<uint8> | GpuError`. A
         `List<uint8>` is an error: `` `gpu.upload` takes `Bytes` for a
         `GpuBuffer<uint8>`, not `List<uint8>` `` (the project lead, Oct 2
         2026).
   2. `out: GpuBuffer<float32> | GpuError <= gpu.zeros(n)`: a zero-filled
      buffer of `n` elements.
      1. `T` comes from the expected type, which has one `GpuBuffer<T>`
         member: an annotated local, as `[]` takes its type from one
         (docs/m26-recursive-types.md, "Language gaps", item 2). A call
         takes no type arguments here: since stdlib S1-21, which gives
         them to `json.encode` and `json.decode` only,
         `gpu.zeros<float32>(n)` parses as a typed method call and is the
         error `` `zeros` takes no type arguments ``, with help to drop
         them (before S1-21 it parsed as a chained comparison; item 1
         there).
      2. Otherwise: `` `gpu.zeros` cannot infer its element type: annotate
         the local with its `GpuBuffer<T>` type, as in `out:
         GpuBuffer<float32> | GpuError <= gpu.zeros(n)` ``.
      3. `n` is any integer. A length outside 0 to 2^31 - 1, or over the
         budget, is a `GpuError`.
      4. G4: `out: GpuBuffer<uint8> | GpuError <= gpu.zeros(n)` works the
         same way (the project lead, Oct 2 2026).
   3. `xs <= buffer.download()` gives `List<T> | GpuError`, a copy of the
      buffer. Without `<=`: `` `download` waits for the GPU; write `xs <=
      buffer.download()` ``.
      1. G4: on a `GpuBuffer<uint8>` it gives `Bytes | GpuError`
         (the project lead, Oct 2 2026).
   4. G3: `r <= buffer.upload(xs)` gives `null | GpuError`. It replaces
      the contents of an existing buffer with `xs`, so a program can reuse
      its buffers from one frame to the next (the project lead, Oct 2
      2026). `gpu.upload(xs)` makes a new buffer; `buffer.upload(xs)` and
      `download` are the pair on a buffer.
      1. `xs` is a `List<T>` with the buffer's `T`. Otherwise: ``
         `upload` on a `GpuBuffer<float32>` takes a `List<float32>`, not
         `List<int32>` ``. G4: on a `GpuBuffer<uint8>`, `xs` is `Bytes`
         only, with the same length rule and exclusive mark; a
         `List<uint8>` is `` `upload` on a `GpuBuffer<uint8>` takes
         `Bytes`, not `List<uint8>` `` (the project lead, Oct 2 2026).
      2. A list of another length is `GpuError("upload size differs from
         the buffer")`. There is no offset form in G3.
      3. The upload is exclusive: while it copies, every `gpu.run` that
         names the buffer, every download and every other upload is
         refused, and it is refused while any of them holds the buffer.
         The message is "buffer in use by another run, download or
         upload", or "buffer in use by a timed-out run".
         1. Tests: `tests/gpu/runtime_gpu_test.c` checked an upload and a
            download refused during a live run (`live`), and an upload
            refused during a timed-out one (`timeout`), until the no-C work
            deleted it with the runtime.
         2. The other direction, a run or a download during an upload,
            has no test. `lsc_gpu_upload` sets `writers` under `gpu_lock`
            and holds it only across one synchronous `memcpy`, so a test
            cannot place a call inside that window without a hook.
            `in_use` refuses on `writers` under the same lock that runs and
            downloads take (the engineering reviewer).
      4. It allocates nothing on the GPU, so the budget does not change.
      5. Without `<=`: `` `upload` waits for the GPU; write `r <=
         buffer.upload(xs)` ``.
      6. The CPU meaning: a later `gpu.run` behaves as if the buffer came
         from `gpu.upload(xs)`.
   5. `r <= gpu.run(kernel, n, args...)` gives `null | GpuFault |
      GpuError`.
      1. `kernel` is the name of a `gpu fn`, plain (`scale`) or by module
         path (`kernels.fill`), resolved when the program compiles. A
         local, a parameter, a closure or another expression is ``
         `gpu.run` takes the name of a `gpu fn` ``, with `` , and `k` is a
         local: the kernel is resolved when the program compiles `` for a
         local and `` , and `f` is not one `` for an ordinary function.
      2. The entry rule is checked here: the kernel returns nothing and
         takes a full-range `uint32` thread index first. Otherwise: ``
         `twice` is a `gpu` helper: `gpu.run` takes an entry-point `gpu
         fn`, which returns nothing and takes a `uint32` thread index first
         ``.
      3. `n` is the number of threads, a `uint32`: thread `i` runs with
         index `i`, for `i` from 0 to `n - 1`. G1 runs one dimension; two
         are G2. Otherwise: `` `gpu.run`'s thread count is a `uint32`, not
         `int`: G1 runs one dimension of threads ``.
      4. `args` match the kernel's parameters after the thread index:
         `` `gpu.run` runs `scale`, which takes 3 arguments after the
         thread index, found 2 ``.
         1. A `GpuBuffer<T>` parameter takes a host `GpuBuffer<T>`,
            `GpuBuffer<uint8>` included (G4).
         2. `mut` is written where the parameter is `mut`, as for a direct
            call: `` `scale` takes `output` as `mut`; write `mut output` ``
            and `` `scale` does not take `input` as `mut`; remove `mut` ``.
            A handle needs no `mut` binding, as `now s.close()` needs none:
            `mut out` marks that the kernel writes the buffer. One handle
            is passed as `mut` once per call: `` `out` is passed as `mut`
            twice in one call ``. A handle passed as `mut` and also
            without it is the error of "Threads do not share writes", item
            6. Two copies of one handle name the same memory, and the
            checker does not track copies.
         3. A scalar takes a value of its type, and the checker proves its
            declared range at the call where it can, as for any call. The
            kernel wrapper still checks it (`lower_gpu::guards`), as in
            G0.
4. `GpuError` is a built-in error struct, `GpuError(message: String)`. The
   messages G1 b gives:
   1. "no Metal device";
   2. "timed out";
   3. "buffer in use by a timed-out run";
   4. "buffer in use by another run, download or upload", for a buffer
      that another task's `gpu.run`, download or upload uses at that
      moment;
   5. "out of memory budget", for an upload or `zeros` past a `gpu`'s
      `maxBytes`, and for a download that does not fit the program's
      memory budget;
   6. "a buffer passed as mut is also passed in another position";
   7. "a GPU buffer holds 0 to 2147483647 elements", for a length outside
      that range;
   8. "the embedded Metal library does not match its recorded sha256";
   9. the command buffer's error, as Metal describes it, and the Metal
      framework's other failures (no command queue, a pipeline that does
      not build), each cut to 256 bytes.
5. The CPU-side meaning. For the same inputs, `gpu.run(k, n, args...)`
   followed by `download` gives what calling `k` directly gives, once per
   thread index `i` from 0 to `n - 1` on the downloaded lists: the same
   output bits ("Numbers in a kernel"), and `null`, or a `GpuFault` of the
   same kind. This one answer holds because of "Threads do not share
   writes": no thread reads or writes an element of a `mut` buffer that
   another thread writes, so the order the threads run in cannot change
   the result. The checker refuses one local passed both as `mut` and in
   another position, but it matches bare locals only: a copy of a handle,
   a struct field or an `if` expression can still alias a `mut` argument.
   The full guarantee is G1b's dispatch check, which refuses two arguments
   that share one `MTLBuffer`, one of them `mut`, with `GpuError("a buffer
   passed as mut is also passed in another position")`, before anything is
   encoded (the engineering reviewer). Two read-only positions may share
   one.
   Where several threads fault, the run's `GpuFault` names the lowest kind
   set in the dispatch's fault word ("Calling a kernel from ordinary
   code", item 4). A `GpuError` is the GPU's alone: no device, a
   timeout, a buffer in use or out of memory budget, a command buffer error. A
   program that runs the CPU build, by direct calls, sees none of them.
6. `GpuBuffer`, `GpuError` and `GpuBudget` are reserved built-in type
   names, as `GpuFault` is: `` `GpuError` is defined twice ``. `gpu` is a
   root capability, so no import binds it.
7. Where it builds. `lsc check` and `lsc msl` accept a program that uses
   item 3 everywhere. A program that calls `gpu.upload`, `gpu.zeros`,
   `download` or `gpu.run`, narrows `gpu.budget(...)`, or has a `GpuBuffer`
   handle anywhere (`check::gpu_host::host_use`):
   1. is refused natively on every host, macOS included, until the GPU
      milestone: `` `gpu.run` and GPU
      buffers run on Metal, which only macOS has; call the `gpu fn`
      directly for the CPU build `` (`check::refuse_build`). `lsc build`,
      `lsc ir` and `lsc run` refuse it before code generation. From G1 b
      until the no-C work it built on macOS and ran on the Metal device. The
      text is unchanged, so a native build gives the same diagnostic on
      every host;
   2. is refused on node, as is any function that lists `gpu`: item 1.9's
      error (`check::refuse_node`).
   A program that calls a kernel directly, holding `gpu` or not, still
   builds natively everywhere, as after G0 c.

## The Metal runtime (G1 b)

The engineering reviewer's G1b rulings (the design's "G1 split", and six
conditions) and the capability-grant review's five
conditions. The runtime was `src/runtime-gpu.m`, behind the plain C header
`src/runtime-gpu.h`; the code generation was `src/codegen/gpu_host.rs`.

The no-C work deleted these files, and
macOS refuses `gpu.run` and GPU buffers until the GPU milestone. This section records G1 b's design for that milestone.

- `src/runtime-gpu.m` and `src/runtime-gpu.h`
- `src/runtime-gpu-macos-arm64.ll` and `src/runtime-gpu-macos-x86_64.ll`
- `src/codegen/gpu_host.rs` and `src/metallib.rs`
- `tests/gpu/runtime_gpu_test.c`

`tools/generate-runtime.lsc` no longer has a `gpu` unit, and `lsc` embeds
no `.metallib` and links no Metal framework. `src/msl.rs` stays: `lsc msl`
and the golden files test it, and the milestone's host side will use its
kernel names and wire layout.

1. The file and the boundary.
   1. `src/runtime-gpu.m` is Objective-C, compiled with `-fobjc-arc` and
      `-fobjc-arc-exceptions`. Its header has only C types and opaque
      handles: `lsc_gpu_*` functions that take a packet struct. The FFI
      doc names `.m` as allowed for this one file.
   2. Its LLVM is generated and checked in, as the other runtime files'
      is: `lsc run tools/generate-runtime.lsc gpu` writes
      `src/runtime-gpu-macos-arm64.ll` and `src/runtime-gpu-macos-x86_64.ll`
      (an Objective-C call's ABI differs between the two).
      `tests/runtime_regeneration.rs` checks them against the `.m` when
      the clang and the SDK of their first line are present.
   3. `lsc` links that module, with `-framework Metal -framework
      Foundation`, only into a program that makes a host-side call (its IR
      calls `@lsc_gpu_*`), and only on macOS (`lib.rs`, `link`). A program
      that calls a kernel directly links neither.
   4. Stack: every `lsc_gpu_*` entry runs on a system stack, through
      `lsc_system_call`, or `lsc_system_call_worker` from a handle's drop.
      `lsc_gpu_run_done` runs on the readiness thread. No `.m` code runs on
      a task stack, and none suspends a task.
   5. Memory: an upload copies the list's elements into the new
      `MTLBuffer`; a download copies them into a list that the generated
      code allocates from the program's memory budget before the copy. The
      `.m` allocates no LightScript value and keeps no pointer into one.
      GPU memory is counted against `GpuBudget.maxBytes`, not the heap
      budget.
2. The `.metallib`.
   1. `lsc build` (and `lsc run` and `lsc ir`) compiles the program's MSL,
      the string `msl::generate` returns and nothing else, with `xcrun -sdk
      macosx metal -c -fno-fast-math -fmetal-math-mode=safe` and `xcrun
      -sdk macosx metallib`, in a new directory with a random name and
      mode 0700, which `create` refuses if it exists (`src/metallib.rs`).
   2. The library's bytes and their SHA-256, computed by `lsc` at build
      time, become three hidden globals of the binary:
      `lsc_gpu_metallib`, `lsc_gpu_metallib_length` and
      `lsc_gpu_metallib_sha256`.
   3. At the first host-side call, the runtime opens the device, then
      checks the digest (`lsc_gpu_digest_matches`, CommonCrypto's
      SHA-256), and only then calls `newLibraryWithData:`. A mismatch is
      `GpuError("the embedded Metal library does not match its recorded
      sha256")`, for that call and every later one.
   4. No path, flag or environment variable of `lsc` supplies MSL or a
      library, and the runtime never calls `newLibraryWithSource:`.
      `xcrun` itself picks its toolchain by Xcode's own settings
      (`DEVELOPER_DIR`), which choose the compiler, not its input. The
      hidden test flag `--test-gpu-max-length <n>` lowers the wrapper's
      length limit in the emitted MSL, as it does for the CPU build; it can
      only lower it.
   5. Without the Metal Toolchain the build fails: `` `lsc build`
      compiles the program's kernels with Xcode's Metal Toolchain, and
      `xcrun -sdk macosx metal` failed; install the toolchain with
      `xcodebuild -downloadComponent MetalToolchain` ``.
3. Buffers: `gpu.upload(xs)` and `gpu.zeros(n)`.
   1. The length is checked first: 0 to 2^31 - 1 elements. Then `n *
      sizeof(T)` is computed with a checked multiplication, and reserved in
      the holder's budget, and in each budget it nests in. Only then is the
      `MTLBuffer` allocated, with `storageModeShared`.
   2. Every byte is written before the buffer is returned: the buffer is
      zero-filled, then an upload copies its elements in. An empty buffer
      is a 16-byte zero-filled allocation, with a length of 0 elements.
   3. `sizeof(T)` is 1 for `uint8`, 4 for `float32`, `int32` and `uint32`,
      and 8 for `int64` and `uint64`. The runtime refuses any other size:
      "a GPU buffer element is 1, 4 or 8 bytes" (G4, the project lead,
      Oct 2 2026).
   4. G4: `Bytes` and a list are both one runtime buffer and a length, so
      a `GpuBuffer<uint8>`'s upload and download copy its bytes as they
      copy a list's elements. The download's `Bytes` comes from the
      program's memory budget, as a list does.
4. `gpu.run(kernel, n, args...)`.
   1. The deadline is taken first: the call's start, on the readiness
      thread's monotonic clock, plus `maxMs`.
   2. Two arguments that name one buffer object (so one `MTLBuffer`), one
      of them `mut`, are refused (the section above, item 5).
   3. Each argument goes to the wrapper's slot ("Entry points", item 3): a
      buffer by `setBuffer`; a scalar by `setBytes`, an integer at its full
      LightScript width and a `bool` as one byte. (The subset takes no
      struct parameter today; `codegen/gpu_host.rs` would lay one out as
      MSL does, each field at its MSL type, and one over 4 KB would go in
      its own buffer.) The lengths are each
      buffer object's byte length divided by `sizeof(T)`, recorded when it
      was made, never a LightScript value. The fault word is a zero-filled
      4-byte buffer.
   4. The dispatch is `dispatchThreads` with `n` threads in one dimension,
      and groups of at most the pipeline's
      `maxTotalThreadsPerThreadgroup`; the last group is partial, so no
      thread past `n` runs the body. A device without partial groups
      (neither Apple4 nor Metal3) is a `GpuError`. `n` of 0 encodes
      nothing and gives `null`, after the checks of item 6.
   5. The buffers are checked and marked in use under one lock, then the
      command buffer is committed, with a completion handler, and the task
      parks (item 7).
   6. After completion, the fault word's kind bits give the `GpuFault`,
      the lowest kind first, as on the CPU. A command buffer that ends in
      an error gives `GpuError` with Metal's description of it.
   7. Pipelines are built once per kernel and kept for the process.
5. Ownership and drop.
   1. A handle is a runtime buffer of one pointer: one reference to the
      buffer object, an Objective-C object that owns the `MTLBuffer`, its
      byte length, its in-use and poison counts, and a reference to its
      budget. Copying a handle retains the runtime buffer, so every copy
      names the same buffer object and sees its counts.
   2. When the last copy's runtime buffer is released, its drop gives
      back the handle's reference, on a system stack. If no run holds the
      buffer object, that frees it now: the `MTLBuffer` is released, and its
      bytes return to every budget that counted them.
   3. A run holds its own reference to each buffer object it names, and to
      the pipeline, the fault buffer and the command buffer. Only the
      completion handler gives those back, never the timeout's return (condition 2 of the
      rulings). So a buffer whose last handle drops while its run is
      still on the GPU is freed, and its bytes returned, when the handler
      runs.
   4. A `gpu.budget(...)` narrowing is a capability node whose text holds
      one reference to its budget object; a task or a closure that takes
      the narrowed `gpu` clones the node, and with it the reference. Each
      buffer holds a reference to its budget, so a budget outlives the call
      that made it while its buffers live.
6. Timeout and poison.
   1. When `maxMs` passes first, `gpu.run` gives `GpuError("timed out")`.
      The command buffer keeps running; the run keeps its Metal objects.
   2. The run's buffers are poisoned. The poison lives on the buffer
      object, so every copy of every handle sees it. Until the command
      buffer completes, a download and a `gpu.run` that names one give
      `GpuError("buffer in use by a timed-out run")`, and the buffer is
      neither freed nor reused. G1 b has no call that uploads into an
      existing buffer.
   3. A later run queues behind the stuck one on the one command queue,
      and its own deadline counts from its own call, so it can time out
      too.
   4. If the command buffer completes while the timeout is being taken,
      the run gives its real result instead.
7. Waiting (the project lead's correction 5).
   1. `gpu.run` parks the task in `lsc_io_poll_wait` (`runtime-io.c`), an
      I/O request that the readiness thread checks on each pass: it calls
      `lsc_gpu_run_done`, one atomic load, and wakes the task when it says
      done or the deadline has passed. No worker thread waits.
   2. The completion handler (`addCompletedHandler:`) records the result,
      updates the buffers' counts with atomics, releases the run's Metal
      references, and writes one byte to a pipe that the readiness thread
      watches with kqueue. It calls nothing in the LightScript runtime,
      takes no lock, and ignores a full pipe (`EAGAIN`): a byte is already
      there. The readiness thread drains the pipe on each pass. The pipe
      wakes the thread at once rather than at its 10 ms tick; both ends stay
      open until exit, since a handler can run after the program's last
      task.
8. Errors never crash. Every Metal call that can fail is checked; each
   entry point also catches an Objective-C exception and gives it as a
   `GpuError`. On every error path, each Metal object made so far is
   released (ARC), and a reserved budget is given back.

## Tests

1. `tests/errors/g1-*.lsc`: one case per error above.
2. `tests/gpu/*.lsc` with `tests/g1_gpu.rs`: kernels that pass
   `lsc check`, with the warnings each file's `// warning:` lines name;
   every one builds and runs natively; and the parse of `gpu fn` and
   `pub gpu fn`.
3. Each `tests/gpu/<name>.lsc` prints `tests/gpu/<name>.msl` with
   `lsc msl`. After a deliberate change, regenerate the file with
   `lsc msl tests/gpu/<name>.lsc`.
4. `tests/g1_gpu.rs` runs `tests/gpu/e2e.lsc`'s kernels through the CPU
   build, natively and on node, with a generated `main` that calls each
   one once per thread index:
   1. `arith` and `toint` over every pair of 29 inputs from every float
      class (zeros, infinities, NaNs, subnormals, the smallest normals,
      results just below 2^-126, ordinary values): `+ - * /`, `sqrt`,
      `abs`, `floor`, `ceil`, `round`, `trunc`, `min`, `max`, `-x`,
      comparisons and conversions to `int32`. Both CPU builds give the
      same bits, NaNs compared as equal, and `round(-0.3)` is `-0.0`.
   2. `faults`: a write past the end is `WritePastEnd`, and a buffer past
      the (lowered) limit is `BufferTooLong`, with no store.
5. On macOS, `tests/g1_gpu.rs` also did the steps below, until
   the no-C work removed them with the runtime. They come back with the GPU
   milestone. `tests/gpu/run_kernel.swift` stays for that; no test runs it
   today.
   1. compiles each emitted file with `xcrun -sdk macosx metal -c`, when
      Xcode's Metal Toolchain is installed, and with the Metal framework,
      safe math, building every kernel's pipeline
      (`tests/gpu/run_kernel.swift`);
   2. runs the same kernels on the Metal device and compares them with the
      CPU build: the same bits, and the same fault kind. The runner tells a
      kernel a buffer length past 2^31 - 1 (`f32:...@2147483648`), so the
      GPU's `BufferTooLong`, and a dispatch with both `ScalarOutOfRange`
      and `BufferTooLong`, which names `ScalarOutOfRange`, are tested
      there;
   3. checks that `min`, `max` and `round` follow M24 on the GPU, and that
      `saturate`, `checked`, `wrap` and shifts on `int32`, `int64` and
      `uint64` match Rust's integer methods for every pair of edge values.
   Each test skips with a note when `swiftc`, `xcrun metal` or a device is
   absent, except on CI (`CI` set), where the macOS runner has them all and
   a missing one fails the test.
6. `tests/programs/g1-cpu-kernel.lsc` and `g1-cpu-flush.lsc`: ordinary code
   that calls kernels and handles `null | GpuFault`, and the flush against
   ordinary code's subnormals, with `// expect:` output on native and node.
   `tests/programs/g1-race-forms.lsc` runs each index form that "Threads
   do not share writes" allows, and `tests/errors/g1-race-*.lsc` has one
   case per error there, with the histogram and the shared counters that
   need atomics.
7. `tests/fmt/g1-gpu.in.lsc`: `lsc fmt` keeps `gpu fn` and `pub gpu fn`.
8. G1 a ("Running a kernel on the GPU (G1)"):
   1. `tests/gpu/host/*.lsc` use every host call, the budget, and handles
      of each element type in locals, parameters, a struct and a list.
      `tests/g1_gpu.rs` checks that each passes `lsc check` with no
      warnings; that a native `lsc build`, `lsc run` and `lsc ir` refuse it
      on every host, macOS included; and that the node target refuses
      `gpu`.
   2. `tests/g1_gpu.rs` also builds and runs a program that holds `gpu` and
      calls a kernel directly, checks that every target refuses a program
      that only names a handle, and checks a kernel named by its module
      path.
   3. `tests/errors/g1-run-*.lsc`, `g1-handle-*.lsc`, `g1-list-as-handle`,
      `g1-needs-gpu`, `g1-download-needs-gpu`, `g1-zeros-uninferred`,
      `g1-budget-*.lsc`, `g1-host-element`, `g1-upload-element` and
      `g1-error-reserved`: one case per G1 a error.
9. G1 b ("The Metal runtime (G1 b)"), in `tests/g1_gpu.rs`'s `gpu_run`
   module, on macOS, until the no-C work deleted the module and the C
   harness with the runtime. They come back with the GPU milestone. Each
   skipped with a note without the Metal Toolchain or a device, except on
   CI (`CI` set), where a missing one failed it.
   1. The bit-identity harness once through `gpu.run`: `arith` over every
      pair of the 29 float classes, and `toint`, against the CPU build
      natively and on node, bit for bit (NaNs as equal). It runs on the
      Mac mini's M5 Pro and on CI's macOS runner, which the
      tentative ruling's condition 3 asks to compare.
   2. `scale`, `integers`, `floats`, `wide`, `unsigned64` and `narrow`
      through `gpu.run`, against their CPU build.
   3. The fault kinds through `gpu.run`: `WritePastEnd`, and
      `BufferTooLong` with `--test-gpu-max-length 3`. A checked program
      cannot pass a scalar outside its range, so `ScalarOutOfRange` is
      tested through G0's runner only.
   4. The budget: over the total, a released buffer's bytes returned, and
      lengths outside 0 to 2^31 - 1.
   5. The timeout, with `tests/gpu/spin.lsc`'s kernel, which runs for
      seconds and then ends: a 300 ms run times out, a second one behind
      it times out 300 ms after its call, the first buffer refuses a
      download and the second a run until the first command buffer
      completes, and then both work.
   6. A buffer in a `mut` position and another one, by a copy of the
      handle and by a struct field: the dispatch's `GpuError`.
   7. `tests/gpu/runtime_gpu_test.c`, the runtime through its C header
      with a generated library: the SHA-256 check function, a library
      with a wrong recorded digest (refused before `newLibraryWithData:`),
      the wake pipe's byte, the errors, the budget, and the poison.
   8. Ignored by default (`cargo test --test g1_gpu -- --ignored`): the
      harness under AddressSanitizer and under `leaks --atExit`, and a
      LightScript program under `leaks --atExit` (G1b condition 5). The
      macOS CI step that runs it is a workflow change in its own pull
      request, because the merge guard needs a formal review for one.
10. G4 (`GpuBuffer<uint8>`):
    1. `tests/errors/g4-upload-list-uint8.lsc` and
       `g4-buffer-upload-list-uint8.lsc`: a `List<uint8>` given to
       `gpu.upload` and to `buffer.upload`.
    2. `tests/gpu/kernels.lsc`'s `invert`: a `uchar` buffer in the MSL.
    3. Until the no-C work, `tests/g1_gpu.rs`'s
       `a_uint8_buffer_round_trips_as_bytes`: `Bytes` through `gpu.upload`,
       `gpu.run`, `buffer.upload` and `download`, against a direct CPU call
       with a `List<uint8>`.
    4. Until the no-C work, `tests/gpu/runtime_gpu_test.c`: a buffer of
       1-byte elements round-trips, and a 2-byte element is refused.

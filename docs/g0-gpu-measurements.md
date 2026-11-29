# G0: the GPU measurements

Condition 2 of the project's ruling on GPU compute as a runtime capability asks G0 to report its *unverified* items as measured results before G1 starts. This doc reports them. The harness is [tools/gpu-g0/measure.swift](https://github.com/pacific-pbc/lightscript/blob/main/tools/gpu-g0/measure.swift).

## Takeaways

1. With fast math off, Metal's float32 `+ - * /` and `sqrt` are bit-identical to the CPU for every input that is not subnormal. The test ran 4,194,304 cases per operation.
2. ❗ Metal flushes subnormals to zero, in inputs and in results. All 1,594 to 97,999 mismatches per operation involve a subnormal. So "bit-identical to the CPU" holds only if the kernel subset defines float32 with flush to zero, or rejects subnormals, or the CPU build of a kernel also flushes.
3. 64-bit integers: `+ * ^ >> /` on `ulong` match the CPU in all 262,144 cases, on an Apple M5 Pro, which reports GPU families Apple7 to Apple10.
4. Transcendental functions (`precise::`), in the normal range, against a correctly rounded reference:
   1. `exp` and `exp2`: at most 2 ULP each.
   2. `sin`, `cos`, `log`, `log2` and `atan2`: at most 3 ULP each.
   3. `tan`: at most 4 ULP.
   4. `pow`: at most 5 ULP.
   The CPU's libm stays within 1 ULP. MSL has no `hypot`, and the naive `sqrt(x*x + y*y)` fails by underflow.
5. `macos-latest` runs a Metal kernel, on an "Apple Paravirtual device". So the CI's existing `test` job can run kernel tests.

## Setup

1. The machine: the Mac mini, an Apple M5 Pro (Metal 4). `MTLDevice.supportsFamily` is true for Apple7, Apple8, Apple9 and Apple10.
2. The compiler: MSL is compiled at run time with `MTLCompileOptions.mathMode = .safe`, plus `#pragma METAL fp math_mode(safe)` and `#pragma METAL fp contract(off)`.
3. The inputs: 4,194,304 pairs per test, from a fixed xorshift seed. Half are raw 32-bit patterns, which cover subnormals, zeros, infinities and NaNs. Half are ordinary values in -1000 to 1000.
4. The reference:
   1. For arithmetic, the CPU result in Swift, which is IEEE 754 with round to nearest even.
   2. For transcendental functions, the `Double` result rounded to `Float`. That is correctly rounded except in rare double-rounding cases.
5. ULP distance: the difference of the two values' positions in the ordered float32 line. Two NaNs count as equal.

## Arithmetic

| Operation | Identical | Both NaN, payload differs | Differ | Differ with a subnormal |
|---|---|---|---|---|
| `+` | 4,176,471 | 16,231 | 1,602 | 1,602 |
| `-` | 4,176,479 | 16,231 | 1,594 | 1,594 |
| `*` | 4,081,150 | 16,231 | 96,923 | 96,923 |
| `/` | 4,080,074 | 16,231 | 97,999 | 97,999 |
| `sqrt` | 4,177,959 | 8,223 | 8,122 | 8,122 |

1. Every mismatch involves a subnormal input or a subnormal correct result, and the GPU gives zero there. Examples:
   1. `0x0de2fbb3 * 0x2f39b284`: the CPU gives `0x00029299`, a subnormal. The GPU gives `0x00000000`.
   2. `0x803285ee + 0x09e45b65`: the first operand is a subnormal. The GPU treats it as zero and returns the second operand.
2. NaN payloads differ, but both results are NaN. So a kernel's `bits()` on a NaN differs between CPU and GPU. M24 ordered NaN payloads with `totalOrder`, so a sort of NaN values could differ too. Since S1-10, `compare` takes every NaN as one, so a sort does not differ.
3. Division and `sqrt` are correctly rounded in safe math mode for normal numbers. The draft doc had marked division *unverified*.

## 64-bit integers

1. `ulong` `+`, `*`, `^` with `>>`, and `/` (with a zero divisor guarded) match the CPU in all 262,144 cases.
2. This covers one device only, but that device reports Apple7 to Apple10. Older families (Apple6 and earlier) were not tested, and Metal 4 does not target them.
3. The cost of 64-bit operations against 32-bit ones was not measured. G2 measures it, if the plane sweep needs it.

## Transcendental functions

| Function | GPU max ULP, normal range | CPU libm max ULP | NaN where a number is expected (normal range) |
|---|---|---|---|
| `sin` | 3 | 1 | 0 |
| `cos` | 3 | 1 | 0 |
| `tan` | 4 | 1 | 0 |
| `exp` | 2 | 1 | 0 |
| `exp2` | 2 | 1 | 0 |
| `log` | 3 | 1 | 0 |
| `log2` | 3 | 0 | 0 |
| `pow` | 5 | 1 | 0 |
| `atan2` | 3 | 1 | 0 |
| `hypot` | none in MSL; `sqrt(x*x + y*y)` fails by underflow | 0 | 0 |

1. "Normal range" excludes cases with a subnormal input, reference or GPU result.
2. Over all inputs, flush to zero produces huge errors near the edges. For example, `log` of a subnormal gives `-inf` on the GPU, which is millions of ULPs off. `exp` of a large negative number gives 0 instead of a subnormal.
3. So the ULP bound per function in the ruling is: the table's figure in the normal range, and flush to zero outside it.

## CI

1. The probe was a throwaway draft PR, https://github.com/pacific-pbc/lightscript/pull/263, closed unmerged. Its test ran a 64-thread Metal kernel through `swift` on each CI runner.
2. The result: yes. `macos-latest` ran the kernel on a device named "Apple Paravirtual device" and got the right value, `o[63] = 127` (run 36916809736, Oct 1 2026).
3. So kernel tests can run in CI. A paravirtual device may round differently from the Mac mini's GPU, and that was not measured. G1 should run `tools/gpu-g0/measure.swift` in CI once, and compare.

## Where the GPU flushes (G0 c)

Measured on the Mac mini's Apple M5 Pro, safe math, for the CPU build's
flush ([docs/g1-gpu.md](g1-gpu.md), "Numbers in a kernel"). The kernels are
`tests/gpu/e2e.lsc`'s `arith` and `toint`, compared bit for bit with both
CPU builds by `tests/g1_gpu.rs`.

1. A flushed value keeps its sign: `0x8de2fbb3 * 0x2f39b284` gives
   `0x80000000`, and `floor`, `ceil`, `trunc`, `round` and `sqrt` of a
   negative subnormal give `-0.0`.
2. The result flushes on its exact value, before rounding:
   `0x3f000001 * 0x00fffffe`, just below 2^-126, gives `0x00000000`, where
   IEEE 754 rounds to `0x00800000`. `0x00800000 / 0x3f800001` also gives
   `0x00000000`.
3. Operands flush in `+ - * /`, comparisons, `sqrt`, `floor`, `ceil`,
   `round` and `trunc`: `0x80029299 + 0.0` gives `+0.0`, and
   `0x00000001 < 0x00000002` is false.
4. Moves do not flush: a buffer read stored back, a scalar or struct field
   stored, `-x`, `fabs` and the bitwise `min`/`max` helpers keep a
   subnormal's bits. `precise::sin` of a subnormal returns it unflushed.
5. The compiler folds `x * 1.0f` to `x`, so that product keeps a subnormal;
   `x + 0.0f` is not folded and flushes.

## What G0 needs to decide

1. Subnormals in kernels. The candidate rules:
   1. Float32 in a `gpu` function is defined as flush to zero, on the GPU and in its CPU build. The CPU build sets the FZ bit of the ARM FPCR around a kernel call, or emits a flush after each operation. This is the simplest way to keep bit identity.
   2. Or kernels keep IEEE subnormals, and the CPU and GPU results may differ for subnormals. Bit identity is then tested in the normal range only.
2. Transcendental functions in the subset. Admit each with its bound from the table, and keep `hypot` out until a scaled version is written in LightScript.
3. NaN payloads: either accept that `bits()` and `totalOrder` on a NaN differ between builds, or canonicalize NaN results in kernels on both builds. (Since S1-10, `compare` reads no NaN payload; `bits()` still differs.)

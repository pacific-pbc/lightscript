# The bindings register

Status, Oct 9 2026, updated Oct 12: the register of foreign libraries
behind the standard library, as the FFI design requires (boundary rules 1
to 4). A claim not checked says "unchecked".

Takeaways.

1. No foreign library is bound now. The one entry, Monocypher 4.0.3 for
   the `ed25519` namespace on native, is ported to LightScript, as
   `runtime/ed25519.lsc` (Oct 12 2026; docs/ed25519.md).
2. The entry stays, since the port keeps the boundary: a system stack, no
   suspension, and an 8 KiB stack wipe after each key and sign.
3. The OS entries that the decision lists first, `libSystem` and glibc,
   are not written yet. The "no C" ruling of Oct 11 moves the runtime
   to raw system calls, with only `pthread_create` left from libSystem
   (the no-C plan).

Each entry gives, in the decision's order:

1. the library and its version;
2. its approver and reviewer (boundary rule 4);
3. its stack (rule 1), suspension (rule 2), and ownership rule with its
   peak memory (rule 3);
4. the capability or pure function that reaches it;
5. the plan to replace it with LightScript, or why it cannot be replaced.

## Ed25519 (was Monocypher 4.0.3)

Status, Oct 12 2026: no foreign library. Native's `ed25519` engines are
the `ed25519` runtime unit, `runtime/ed25519.lsc`, a port of Monocypher
4.0.3's Ed25519 to LightScript. It replaced the vendored
C under the ruling of Oct 11, "no C anywhere". The entry stays, since the unit keeps the C's boundary: it runs
on a system stack, and it wipes that stack.

1. The code.
   1. The unit ports the Ed25519 code of Monocypher 4.0.3 (monocypher.org;
      `monocypher.c` and `optional/monocypher-ed25519.c`). Monocypher is
      dual-licensed, 2-clause BSD or CC0 1.0; the port takes it under CC0
      1.0, and its header names the authors.
   2. Each function follows Monocypher's of the same job. The one change
      is the C build's: `checkEquation` is cofactorless (docs/ed25519.md,
      "Verification").
   3. `lsc::runtime_units::ed25519` compiles the unit for the host the
      first time a program needs it. `src/lib.rs:681-683` links it, as its
      own module, only beside IR that names an `lsc_ed25519_*` function.
   4. The compiled module's one outside symbol is `memset` (`nm -u`,
      x86_64 Linux). LLVM makes it from `sha512Final`'s two zero-padding
      loops, whose lengths vary; `rt.frame`'s zeroing has fixed sizes, and
      LLVM makes it inline stores.
   5. From Oct 9 to Oct 12 2026 the engines were Monocypher's C itself,
      vendored byte-identical in `vendor/monocypher/`, with the
      cofactorless check added in `src/runtime-ed25519.c`. Those files,
      and the generated `src/runtime-ed25519-*.ll`, are deleted.
2. Approval (rule 4).
   1. The binding of the C: the maintainers' tentative decision, 12:38
      UTC Oct 9 2026, and the reviewer's APPROVE, 13:02 UTC
      Oct 9. Rule 4 itself is
      tentative (the maintainers, Oct 1).
   2. The port: the review of its pull request.
3. Stack (rule 1).
   1. Each of the three entries, `lsc_ed25519_key`, `lsc_ed25519_sign`
      and `lsc_ed25519_verify`, runs through `lsc_system_call`
      (`src/codegen/ed25519_host.rs:113`, `132`, `164`). The task
      suspends, an I/O worker runs the entry on its own pthread stack, and
      the task resumes (`docs/m7-runtime.md:58`).
   2. The I/O threads take the default pthread attributes
      (`src/runtime-tasks.c:1168-1170`, `pthread_create(..., 0, entry, 0)`;
      since Oct 12, runtime/tasks.lsc's `schedulerRun`, which passes no
      attributes to `threadCreate`).
      glibc sizes them from RLIMIT_STACK, 8,192 KiB on a build host (`ulimit -s`).
      macOS gives a secondary thread 512 KiB. Both are far above the
      wipe's 8,192 bytes plus the peak below; macOS is not measured.
   3. Measured peak, on a build host (x86_64 Linux, clang 18.1.3 at `-O2`), Oct
      12 2026. `tests/ed25519.rs`,
      `each_step_fits_the_wipe_and_no_secret_is_left_on_the_stack`, runs
      `tests/ed25519/stack.rs` against the unit as `lsc::link` compiles
      it.

      | Call | Peak stack, bytes | Secret words left |
      | --- | --- | --- |
      | control: a 4,096-byte frame | 4,127 | 8 |
      | key step alone | 1,919 | 19 |
      | `lsc_ed25519_key` | 8,223 | 0 |
      | sign step alone | 2,047 | 23 |
      | `lsc_ed25519_sign` | 8,223 | 0 |
      | `lsc_ed25519_verify` | 2,367 | 0 |

      1. The peak counts from the probe thread's own frame, so it includes
         about 31 bytes of the probe: the control's 4,096-byte frame reads
         4,127.
      2. Monocypher's C, on aarch64 Linux on Oct 9, peaked at 2,028 bytes
         in each step, and its steps left no secret word, since its
         functions wiped their own buffers.
      3. arm64 Linux and arm64 macOS: the peak is not measured for the
         unit. The test runs on any host with clang and rustc.
   4. The wipe. `lsc_ed25519_key` and `lsc_ed25519_sign` call their step,
      then `wipeBelow`, which zeroes the 8,192 bytes below the stack
      pointer (`runtime/ed25519.lsc:1142-1198`).
      1. `wipeBelow` is an `asm` block for each architecture. It moves the
         stack pointer down 8,192 bytes, zeroes from there up, and moves
         it back, so that it never writes below the stack pointer.
      2. The steps are `@noinline`, so their frames lie below the entry's,
         where the wipe reaches. The test fails if a step reaches 8,192.
      3. The arm64 block runs under qemu on Linux, in `src/runtime_units.rs`,
         `the_ed25519_unit_signs_rfc_8032_test_1_on_the_host_and_on_arm64`,
         where qemu-aarch64 and ld.lld are installed. Without them the
         test prints a skip line, and fails where `CI` is set.
         With the block changed to restore 4,096 of the 8,192 bytes, that
         run crashed (Oct 12 2026).
   5. Leftovers, as the review asks.
      1. On the stack after an entry: none found. The probe searches the
         whole thread stack for 24 secret 8-byte words, in both byte
         orders:
         1. the seed;
         2. its SHA-512: the clamped scalar and the nonce prefix;
         3. for a sign, the nonce hash and the nonce.
      2. A step alone leaves 19 or 23 of them: no function of the unit
         wipes its own buffers, as Monocypher's did. The entries' wipe is
         the one guard.
      3. In registers: after the stack, `wipeBelow` zeroes each register
         a call may change: the general ones, xmm0 to xmm15 on x86_64,
         and on arm64 v0 to v7, v16 to v31 and the upper halves of v8 to
         v15, whose lower halves a call keeps. A call gives the rest back
         as its caller had them; clang's Linux arm64 build reserves x18 in
         the unit and in the copy unit it calls, as lsc2 does everywhere.
         tests/compiler_lsc2_secrets.rs checks, as lsc2 and as clang build
         the unit, that after an entry no register holds a secret word,
         each register the wipe names is zero or the caller's own value,
         and each one a call keeps holds what it held before.
      4. `lsc_ed25519_verify` holds no secret and wipes nothing.
4. Suspension (rule 2): met. The entries are pure computation: no lock, no
   wait, no allocation.
5. Memory (rule 3).
   1. Peak heap: 0. The unit allocates nothing; its buffers are
      `rt.frame` and `rt.scratch` slots in its own frames.
   2. The key is a 64-byte runtime buffer (the seed, then the public key)
      from `lsc.alloc` with the drop `@lsc.ed25519.key.drop`. The drop
      zeroes the buffer with the runtime's volatile `@bzero` before release
      (`src/codegen/ed25519_host.rs:28-30`, `104`).
      1. A copy of an `Ed25519Key` shares that buffer, so every copy route
         reaches the one drop: a struct field, a list element, a task
         message.
      2. `tests/programs/ed25519.lsc` signs through a struct field and a
         list element. A task message: not tested.
      3. `tests/ed25519.rs`, `a_key_is_allocated_with_a_drop_that_zeroes_it`,
         reads the drop and the 64-byte `@bzero` from the IR, since no run
         can read freed memory.
   3. The seed crosses by a pointer for the call. `keyStep` reads it and
      does not change it. The caller's seed `Bytes` is unchanged:
      `tests/programs/ed25519.lsc` prints it after `ed25519.key`, and
      `tests/ed25519/vectors.lsc` checks it for every sign vector.
   4. The message, the signature and the public key cross by a pointer into
      the caller's `Bytes`, which the caller holds for the call. No entry
      keeps a pointer after it returns. Rule 3.1 asks for a copy; the
      review asks only to record which (its "FFI boundary rules", item 3).
6. Reached by the pure namespace `ed25519`, with no capability:
   `ed25519.key`, `ed25519.publicKey`, `ed25519.verify`, `key.publicKey()`
   and `key.sign(message)` (docs/ed25519.md, "The API"). The entries are
   reachable only from the hidden module `compiler/lsc2/carried/ed25519.lsc`, after its
   strict checks.
   1. On node the namespace runs `node:crypto`, not the unit. Its limit:
      node's own JS reads objects that it makes itself, so a host that
      patches a built-in prototype after load can still reach those reads;
      the runtime guards only its own reads (docs/ed25519.md, "Secrets",
      node item 6).
7. Constant time.
   1. Monocypher's own claim: no secret-dependent index and no
      secret-dependent branch. 4.0.3 fixed `fe_cswap` and `fe_ccopy`, which
      compilers had turned into a secret branch or index.
   2. The unit keeps that fix. `feCcopy` and `feCswap` take their mask
      from `hiddenMask`, which stores it to a slot with `storeVolatile`
      and loads it back with `loadVolatile`, so LLVM cannot see that it
      is 0 or -1 (`runtime/ed25519.lsc:179-208`).
   3. The harness: `tests/ed25519/ctgrind.rs`, after Monocypher's
      `tests/ctgrind.c`, against the unit as `lsc::link` compiles it. It
      marks the seed undefined for Valgrind's memcheck, so a branch or an
      index that depends on it is an error. It needs Valgrind on Linux:

          cargo test --locked --test ed25519 -- --ignored --nocapture the_ed25519_unit_passes_ctgrind

   4. Run on a build host (x86_64 Linux, Valgrind 3.22.0, clang 18.1.3), Oct 12
      2026: 0 errors. With one branch on a seed byte added to the driver,
      after it marks the seed, the same run reported 1 error,
      "Conditional jump or move depends on uninitialised value(s)".
   5. arm64 Linux: not run. arm64 macOS, where Valgrind does not run,
      needs dudect: not built.
   6. Rerun it whenever the unit, the compiler or clang changes. Between
      reruns, `src/runtime_units.rs`'s
      `the_ed25519_unit_keeps_its_constant_time_guard` runs with every
      `cargo test`. It checks that `hiddenMask` keeps its volatile store
      and load, that `feCcopy` and `feCswap` take their mask from it, and
      that clang -O2 makes no `cmov` (x86_64) or `csel` family select
      (arm64) in `feCswap` or `lookupAdd`. A `feCswap` that branches on
      its mask fails it: clang makes a `cmovel` in `lookupAdd`.
8. The port against the C.
   1. The vectors (RFC 8032, Wycheproof, speccheck, a downstream project's) and the
      mixed-order cases pass on native and node (docs/ed25519.md,
      "Tests").
   2. `tests/ed25519/random.lsc`: for 100,000 random keys and messages,
      the unit printed the same 20,000,000 bytes as Monocypher's C: each
      public key and signature, and the verdicts on the signature and on
      four changes of it (Oct 12 2026). A test keeps 1,000 of the
      cases, against the sha256 that the C printed.
   3. Speed: 1.07% more instructions than the C under callgrind
      (docs/ed25519.md, "Speed").
9. Replacement: done, by the port. The FFI decision's plan (Oct 1
   2026: "bind one vetted library now; port verified fiat-crypto or HACL*
   output later") gave way to the ruling of Oct 11. Tests check the
   port; no proof does.

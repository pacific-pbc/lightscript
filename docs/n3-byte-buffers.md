# N3: byte buffers

`Bytes` (M8) is an immutable byte sequence. Code that builds binary data
today concatenates with `a + b`, so each append copies the whole value.
Only one fixed-width codec exists: `u32Be` and `Bytes.fromU32Be`.
`lib/json/doc.lsc` builds UTF-8 through `Bytes.fromU32Be(packed).slice(..)`.
The CRDT package (`lsc/crdt`, after the vectors in
[crdt-vectors](crdt-vectors.md)) needs a compact binary op log. That log
needs amortized appends and every fixed-width integer in both byte orders.

N3 makes `Bytes` a mutable value in the same way that `List` is one. It
uses `now` edits and copy on write, with amortized growth. N3 also adds a
full set of fixed-width codecs. It adds no new type.

This is a team-tentative design (Sep 28 2026: "you can always chug
along with tentative design decisions"). A later answer can change the
surface.

## Scope

1. Edits. Each edit is a `now` statement on a `mut` binding, as for `List`
   (M4, M19), or on a field of one (`now frame.body.push(1)`; "Language
   gaps" item 1).
   1. `now b.push(x: uint8)` appends one byte.
   2. `now b.append(other: Bytes)` appends a copy of `other`.
   3. `now b[i] = x`, where `x` is a `uint8`, takes a proven index, as
      `b[i]` does for reads.
   4. `now b.set(i, x) -> bool` returns `false` and changes nothing when
      `i` is out of range.
   5. `now b.truncate(n)` keeps the first `n` bytes. It returns `false`
      and changes nothing when `n` is greater than the length.
   6. `now b.clear()` sets the length to zero and keeps the capacity.
   7. `Bytes.withCapacity(n)` gives an empty `Bytes` with room for `n`
      bytes. It is the same kind of infallible allocation as a list
      literal: a failure ends the process under the M4 memory budget.
   8. `Bytes.tryWithCapacity(n) -> Bytes | null` is `withCapacity` that
      can fail. It returns `null` where `withCapacity` ends
      the process, as `now xs.tryPush(x)` returns `null` where `push` ends
      it ([M4](m4-strings-lists.md), "Lists", item 6). The caller maps `null`
      to its own error; std has no out-of-memory type.
2. Growth.
   1. An append grows capacity to at least twice the old capacity, as
      `List.push` does, so `n` pushes cost O(n).
   2. Copy on write: if the buffer is shared, the first edit copies it,
      and later edits do not. `copy = b` followed by `now b.push(1)` leaves
      `copy` unchanged.
3. Fixed-width reads. Each read returns `T | null`. It returns `null` when
   the value does not fit at `offset`: when `offset` is negative, or when
   `offset + width` is greater than the length.
   1. `u16Be`, `u16Le`, `u32Be`, `u32Le`, `u64Be`, `u64Le` return
      `uint16`, `uint32` and `uint64`.
   2. `i16Be` through `i64Le` return `int16`, `int32` and `int64`, in
      two's complement.
   3. `f32Be`, `f32Le`, `f64Be`, `f64Le` return the IEEE 754 value with
      its bits unchanged, NaN payloads included.
   4. `u32Be` keeps its M8 meaning.
4. Fixed-width writes, appended at the end:
   `now b.pushU16Be(x)` through `now b.pushF64Le(x)`, one method for each
   read in item 3. The argument type is the type that the read returns.
5. Writes in place:
   1. `now b.setU16Be(offset, x) -> bool` through `setF64Le`. Each returns
      `false` and changes nothing when the value does not fit, under the
      same rule as the reads.
   2. `now b.setBytes(at, src, from, to) -> bool` copies `src` bytes
      `from..to` over the bytes of `b` from `at`. It returns
      `false` and changes nothing when either range does not fit: when
      `from` is negative, `from > to` or `to > src.length()`, or when `at`
      is negative or `at + (to - from) > b.length()`.
   3. `now b.setBytes(at, src) -> bool` is `setBytes(at, src, 0,
      src.length())`.
6. Constructors. `Bytes.fromU32Be(n)` stays. N3 adds no other `from...`
   constructors. Use `mut b = Bytes.withCapacity(8)` and then
   `now b.pushU64Le(n)`. S2-10 later adds `Bytes()`, `Bytes(xs)` of a
   `List<uint8>`, `Bytes(size: n, fill: x)`, `now b.pushUtf8(s)`,
   `b.slice(from)` and base64 (docs/reference.md, "Bytes").
7. Unsigned LEB128, the varint of protobuf and WebAssembly:
   1. `now b.pushVarint(x: uint64)` appends 1 to 10 bytes.
   2. `b.varint(offset) -> (uint64, int) | null` gives the value and the
      offset of the byte after it.
   3. It returns `null` for a truncated varint, for more than 10 bytes, or
      for a tenth byte above `1`. It also returns `null` for an overlong
      encoding: a last byte of `0x00` after the first byte. So each value
      has one encoding.
8. Hex, for tests and logs:
   1. `b.hex() -> str` gives lowercase hex with no separators.
   2. `Bytes.fromHex(s) -> Bytes | null` accepts either case. It returns
      `null` for an odd length or a non-hex character.
9. Unchanged: `length`, `get`, `b[i]` reads, `a + b`, `slice` (which
   copies), `text`, and `s.bytes()`.

## Errors

1. An edit on an immutable binding gives the existing message for a
   `List`, with `Bytes` in place of `List`.
2. `now b[i] = x` with an index that is not proven gives the existing
   message for an index proof.
3. `now b.push(256)` gives the existing message for an integer literal
   out of range for `uint8`.

## Tests

1. `tests/programs/n3-*.lsc` programs, each with `// expect:` lines:
   1. Edits: push, append, index set, `set`, truncate, clear, and
      `withCapacity`. Each checks the length and the content.
   2. Copy on write: a copy taken before the first edit, and a field
      edit, each stay unchanged.
   3. Every fixed-width codec: a round trip at offsets 0 and 3, with
      boundary values (0, the maximum, the minimum for signed types,
      `-0.0`, a NaN with a payload, and the infinities). Each has a known
      hex encoding in both byte orders.
   4. Reads and in-place writes that do not fit: offsets -1, `length -
      width + 1` and `length`, and an empty buffer.
   5. Varint: 0, 127, 128, 16383, 16384, 2^63, and 2^64 - 1, with their
      known encodings. Also every refused form in Scope item 7.3.
   6. Hex: a round trip, uppercase input, an odd length, and `"zz"`.
2. `tests/errors/n3-*.lsc` for each message in Errors.
3. A performance test: 10,000,000 `push` calls finish in under 1 second
   on the Mac mini, in a release build under a 64 MiB memory budget. Time
   is reported, not asserted, as in L1.
4. `lib/json` replaces its `Bytes.fromU32Be(packed).slice(..)` UTF-8
   builder with `push`. Its tests must pass unchanged.

## Implementation notes

1. `Bytes` already shares the `%lsc.seq` layout and header with `str`
   and `List` (M4). The edits reuse the `List<uint8>` paths for append,
   uniqueness and growth. Do not write a new allocator path.
2. The codecs read and write through byte loads and stores, with no
   unaligned wide loads, so that the same IR works on arm64 and x86_64.
   (The plan as first written for N3. lsc has since read a little-endian
   codec with one unaligned load; see "Implemented behavior and
   choices" below.)
3. Keep the PR under 100 changed files. If a language gap blocks a clean
   design, record it under "Language gaps" with the workaround.

## Language gaps

1. Closed by the friction log, Compiler 8 (Nov 4 2026): a container field
   changes in place under `now p.f = v`'s rule. `now frame.body.push(1)`
   on a `mut frame` appends to the field; it was "a changing method
   requires a `mut` binding". An index write through a field,
   `now frame.body[i] = x`, also changes the field in place (Dec 18 2026).
   `tests/programs/n3-copy-on-write.lsc` tests copy-on-write,
   `tests/programs/field-in-place.lsc` the change in place, and
   `tests/programs/field-index-assign.lsc` chained field/index writes,
   each checking that an earlier copy stays unchanged.
2. Closed by value-copy Q6 (Sep 30 2026): `Bytes` can be a `mut`
   parameter, as `List` can. `fn putHeader(mut b: Bytes)` changes the
   caller's binding, called as `putHeader(mut buf)`. The rules are in
   [docs/m3-structs.md](m3-structs.md), "`mut` parameters";
   `tests/programs/mut-bytes-params.lsc` and `tests/errors/mut-bytes-*.lsc`
   test them.

## Implemented behavior and choices

1. `Bytes` stays one type. The checker marks it as a mutable value next to
   `List`, and `now b[i] = x` takes `uint8` as the element type.
2. `push` and `now b[i] = x` reuse the `List` code paths. The other edits
   and every codec push or write call runtime helpers in
   `src/runtime-bytes.ll` (now `runtime/bytes.lsc`, in LightScript). These
   helpers call the existing `grow_capacity` and `unique` routines, so N3
   adds no allocator path. A fixed-width read, `u32Be` and `u64Be`
   included, is inline in both compilers, after a range
   check with the runtime's unsigned compares.
   1. The Rust compiler (`read_number` in `src/codegen/bytes.rs`) emits
      one `align 1` load of the codec's width, and `llvm.bswap` for a
      big-endian codec. LLVM splits the load into byte loads where the
      target needs alignment. Few IR values keep the function's checked
      stack need small (`frame_bytes`).
   2. lsc (`lowerBytesRead` in `compiler/lsc/lower_bytes.lsc`) emits one
      unaligned load of the codec's width for a little-endian codec (since
      a later change), and one byte load and a shift for each byte for a big-endian
      one.
3. The codec writes use byte stores only, and no codec needs aligned
   bytes. Float reads and writes use `bitcast` between the float and
   integer of the same width, so NaN payloads such as `7fc00001` and
   `7ff80000000000ff` are kept.
4. `u32Be`, `u64Be` and `Bytes.fromU64Be` keep their M8 builtins. The new
   methods cover the other 14 fixed-width reads. Since the reads became inline in both compilers the two
   reads compile as the other 14 do, so the runtime no longer exports
   `lsc.bytes.u32_be`, `lsc.bytes.u64_be` or `lsc.bytes.read`.
5. `Bytes.withCapacity(n)` with a negative `n` gives an empty `Bytes`. A
   request above 2^31 - 1 bytes, or an edit that grows a buffer past that
   length, ends the process, as an allocation failure does. One rule, the
   same 2^31 - 1 (2147483647), applies everywhere and both edit paths
   already enforce it: `push` and `now b[i] = x` reuse the shared
   `List<uint8>` path in `src/codegen/collections.rs`, which allows a
   single-element growth exactly while the length before it is less than
   2147483647, so the length after it reaches at most 2147483647 and never
   more; `append`, `pushVarint` and the fixed-width `push*`/`set*` codecs
   call `lsc.bytes.extend` in `src/runtime-bytes.ll` (now `extend` in
   `runtime/bytes.lsc`, with the same bound), which allows an
   `extra`-byte growth exactly while `extra <= 2147483647 - length`, the
   same bound stated for an arbitrary growth size instead of one byte at a
   time. Both let the length reach exactly 2^31 - 1 and refuse to grow it
   past that; growing List's own element cap was not part of this change.
6. `truncate(n)` returns `false` for a negative `n`. `truncate` and `clear`
   keep the capacity.
7. If a program defines a function with the same name as a new `Bytes`
   method, a call of that method gives the error "`name` is both a method
   of `Bytes` and a function in scope; rename the function".
8. `lib/json/doc.lsc` built UTF-8 with `Bytes.withCapacity(4)` and one
   `push` for each byte (it now calls the built-in `int.codePointText()`).
   The `lsc/json` tree hash changed, so `apps/replay/package.lock` was
   relocked.
9. On September 28, 2026, the Mac mini ran 10,000,000 `push` calls in
   **10 ms** in a release build under a 64 MiB memory budget
   (`tests/n3_bytes.rs`).
10. `Bytes.tryWithCapacity(n)` (for the socket rings of
    trellis-os M5):
    1. `n` at or below zero gives an empty `Bytes`, as `withCapacity`
       does. `n` above 2^31 - 1 gives `null` and allocates nothing.
    2. Native and aarch64-none: `tryWithCapacity` in `runtime/bytes.lsc`
       calls `lsc.alloc` without `lsc.must`, and returns a flag with the
       buffer. Codegen makes `Bytes | null` from the flag, as for
       `fromHex`. A request that the heap budget refuses gives `null`.
    3. A refused request marks the heap as refused, as a refused `tryPush`
       does ([M4](m4-strings-lists.md), "The memory budget", item 6.6.1).
    4. Node has no memory budget (M4, "The memory budget", item 6.7). It
       gives `null` above 2^31 - 1, and when V8 cannot allocate the
       buffer: `new Uint8Array(n)` throws a `RangeError`.
    5. Tests:
       1. `tests/programs/n3-try-with-capacity.lsc`, on native, node and
          lsc.
       2. `tests/heap_exhaustion.rs`: a refusal under a 1 MiB budget, on
          native.
       3. `tests/freestanding_image.rs`: a refusal under a 64 KiB budget,
          on aarch64-none under QEMU.
11. `now b.setBytes(at, src, from, to)` (for lsc-sqlite's
    page writes and the socket rings of trellis-os M5):
    1. Native and aarch64-none: `setBytes` in `runtime/bytes.lsc` checks
       both ranges, then makes the buffer unique (`edit`) and copies the
       range with one `rt.copy` (`llvm.memcpy`). A buffer that is already
       unique is written in place.
    2. The caller owns `src`, as for `append`. So
       `now b.setBytes(1, b, 0, 3)` copies the buffer first and reads the
       bytes from before the edit. `now b.setBytes(1, b)` always returns
       `false`: all of `b` does not fit from 1.
    3. Node makes one copy of `b` per call: the runtime has no reference
       count, so it cannot know that a buffer is unique. The copy is one
       loop over the bytes, against one copy per byte for a `set` loop.
    4. The two-argument form passes the length of `src` as `to`.
    5. Tests:
       1. `tests/programs/n3-set-bytes.lsc`, on native, node and lsc: the
          bounds, an empty range, a copy into itself, and copy on write.
       2. `tests/freestanding_image.rs`: the same edits on aarch64-none
          under QEMU.
       3. `tests/compiler_lsc_n9/frees-bytes-sources.lsc`, under a 64 MiB
          heap on native (`tests/n3_bytes.rs`) and lsc: `append`'s and
          `setBytes`'s source is released when it is a new value, and when
          a later argument returns or leaves a loop.
12. Loops and searches (S1-19, friction log Stdlib 5):
    1. `for x in b:` binds each byte as a `uint8`, in statements and in
       `[for x in b: ...]`. The loop reads the value it started with: an
       edit to `b` in the body makes a new value, as for a `List`. There
       is no `for i, x in b`, since lists have none; the error says to
       write a `while` loop with `b[i]`.
    2. Native reuses the `List<uint8>` loop over the shared `%lsc.seq`
       layout. Node reads the private record once and indexes its
       `Uint8Array` directly (`$bytesRecord(b).buf.u8[i]`), with no copy
       and no runtime call per byte. Four loops over 16 MiB take about 1
       CPU second, against about 5 for the same loops written as `while`
       over `b[i]` (a loaded Mac, November 2, 2026).
    3. `indexOf`, `lastIndexOf`, `contains`, `startsWith`, `endsWith` and
       `split` take a `Bytes` needle and compare exact bytes. Native calls
       the `str` searches in `runtime/strings.lsc` (`lsc_string_find`,
       and `lsc_string_list` with a new kind 3 that steps one byte, not
       one character, when the separator is empty). Node has
       `$bytesIndexOf` and its neighbours in
       `src/jsgen-runtime-bytes.js`.
    4. An empty needle matches at 0 (`lastIndexOf`: at the length), as
       for `str`. `split` with an empty separator gives each byte as
       its own `Bytes`; an empty value split by a non-empty separator
       gives one empty piece.
    5. A `str` needle gets help to pass `s.bytes()`, and an integer
       needle help to build a one-byte `Bytes`.
    6. Tests: `tests/programs/s1-bytes-for.lsc`,
       `tests/programs/s1-bytes-search.lsc` and
       `tests/programs/node-bytes-loops.lsc` on native, node and lsc, the
       last also under `tests/golden_node.rs`'s CPU limit;
       `tests/errors/s1-*.lsc` on the Rust lsc and lsc; and `tests/help/bytes-*.lsc`
       for the help.
13. `a.equalSecret(b) -> bool` (S1-09, for MACs, tokens and password
    hashes; docs/reference.md, "Random numbers and secrets"):
    1. It answers whether `a` and `b` hold the same bytes, in time that
       depends only on their lengths. It needs no capability and does not
       change either value.
    2. Lengths that differ answer false at once, as Go's
       `subtle.ConstantTimeCompare` does: the time can tell the lengths.
       To hide a length too, compare fixed-size values, such as the
       SHA-256 of each.
    3. Native: `equalSecret` in `runtime/bytes.lsc`
       (`lsc.bytes.equal_secret`) XORs each byte pair and ORs the result
       into a one-byte cell with a volatile store, then reads the cell
       back with a volatile load. LLVM must make every volatile access,
       so it cannot stop at the first difference or branch on one, as
       `runtime/ed25519.lsc`'s `hiddenMask` keeps its mask.
       `src/runtime_units.rs` checks that the IR keeps both volatile
       accesses. No timing measurement (ctgrind, dudect) has been run.
    4. lsc calls the same export (`compiler/lsc/lower_bytes.lsc`). Its
       code generator (`compiler/codegen/ops.lsc`) turns each load and
       store into an instruction of its own, so the loop stays as written.
    5. Node: `$bytesEqualSecret` in `src/jsgen-runtime-bytes.js` runs the
       same loop with no early exit. A JavaScript engine makes no promise
       about time, and the reference says so.
    6. For Strings, write `a.bytes().equalSecret(b.bytes())`. A guess at
       another language's name, such as `timingSafeEqual`,
       `compare_digest` or `ConstantTimeCompare`, gets a help line that
       names `equalSecret`.
    7. `lib/catalog_server` compares cursor tags with it, in place of its
       own `constantTimeEqual`.
    8. Tests: `tests/programs/n3-equal-secret.lsc`, on native, node and
       lsc: equal values, a difference in the first, a middle and the
       last byte, lengths that differ, empty values, a slice, a buffer
       with spare capacity, and 64 KiB values that differ only in the
       last byte. Also `tests/random_secret.rs` and
       `tests/node_random_secret.rs`.

## Out of scope

1. A view or slice that shares its buffer. Slices keep copying, as M23
   does for strings.
2. Streams that read into a caller's buffer.
3. Signed varints (zigzag).

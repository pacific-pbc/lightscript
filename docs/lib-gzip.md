# The `lsc/gzip` package

DEFLATE compression for LightScript, written in LightScript in
`lib/gzip/`, the same on native and on node, with no capability. It
compresses Bytes with DEFLATE (RFC 1951) and reads them back, raw or in
the gzip (RFC 1952) or zlib (RFC 1950) format, and computes CRC-32 and
Adler-32. Before it, a program that needed gzip carried its own encoder
(a downstream project's gzip encoder, 591 lines), and a friction-log
item was "no compression: no gzip/deflate, no brotli, no CRC32" (stdlib
roadmap S3, bytes). `lsc doc gzip` is the reference; this page has the
design.

## The package

1. `lib/gzip/package.lsc`: name `lsc/gzip`, version `0.2.0`, no
   capabilities and no dependencies. Code imports it as `lsc/gzip` from
   the packages lsc embeds (docs/script-mode.md), or as `gzip` with
   `Dep(name: "gzip", path: ...)`.
2. Files: `gzip.lsc` (the public calls: `gzip`, `gunzip`, `deflate`,
   `inflate`, `zlib`, `zlibWithin` and its limit `zlib_limit`, `unzlib`,
   `unzlibAt` and its result `Unzlibbed`, and the gzip and zlib headers
   and trailers), `deflate.lsc` (the encoder), `huffman.lsc` (code lengths and
   canonical codes for the encoder), `inflate.lsc` (the decoder) and
   `checksum.lsc` (`crc32`, `crc32Update`, `adler32`, `adler32Update`).
3. `lib/gzip/tests/` is its test program; tests/lib_gzip.rs runs it
   natively, on node and on node under the poisoned prelude.

## The calls

| Call | Returns |
| --- | --- |
| `gzip(b, level)` | `Bytes`: one gzip member |
| `deflate(b, level)` | `Bytes`: raw DEFLATE |
| `zlib(b, level)` | `Bytes`: the zlib format |
| `zlibWithin(b, level, max_bytes)` | `Bytes \| IoError`: `zlib`'s bytes, or a `TooLargeError` once they pass `max_bytes`: stored data is measured before it is written, compressed data checked after each block (under 64 KiB); `max_bytes` is kept to `zlib_limit` (2147352575), so that block always fits in a `Bytes` |
| `gunzip(b, max_bytes)` | `Bytes \| ParseError \| IoError` |
| `inflate(b, max_bytes)` | `Bytes \| ParseError \| IoError` |
| `unzlib(b, max_bytes)` | `Bytes \| ParseError \| IoError` |
| `unzlibAt(b, start, max_bytes)` | `Unzlibbed \| ParseError \| IoError`: the stream at `b[start]`, as `bytes`, and `end`, the offset past its Adler-32 |
| `crc32(b)`, `crc32Update(crc, b)` | `uint32` |
| `adler32(b)`, `adler32Update(adler, b)` | `uint32` |

1. `level` is `int in 0..9`, a range type, so a level the checker cannot
   prove in range is a compile error at the call, not a run-time one.
2. `max_bytes` is required: no call reads compressed data without a cap.
3. A parameter's name is its label (blocks step 3, docs/reference.md),
   so `gzip.gzip(b, level: 9)` and `gzip.gunzip(b, max_bytes: n)` work,
   as does the positional form. A label on a call that takes none, as a
   builtin's, has a help line that names the call (gzip round 2), as
   "`xs.push` takes its arguments in order, with no labels: drop
   `item:`". Round 3 tells a type's literal from a call by its PascalCase name, as
   the parser does for a struct spread: `Point(1, y: 2)` and
   `json.JsonError(0, message: m, path: p)` get "`Point` is a type, so
   label every argument with its field's name, as `y:` is", since
   dropping the label would not compile (tests/help/label-struct-positional.lsc,
   tests/help/label-module-type.lsc); a method of a value that is not a
   name is "the method `slice`" (tests/help/label-chained-method.lsc).
   lsc prints the same lines.

## Compressing

1. The parse is zlib's (deflate.c). Hash chains over the last 32 KiB find
   candidates for a match at each byte. Levels 1 to 3 take the longest
   match among the first few candidates and send it (zlib's
   `deflate_fast`); levels 4 to 9 then look at the next byte for a longer
   match and send the first as a literal when there is one (zlib's
   `deflate_slow`, "lazy matching"). Each level uses zlib's
   `configuration_table`: how far to follow a chain, when a match is good
   enough to stop, and when to skip the lazy look. A 3-byte match more
   than 4 KiB back is dropped, as zlib's `TOO_FAR` does.
2. The hash has zlib's 15 bits for 16 KiB of input and more, and as few
   as 9 for less, so a short input does not fill 64 Ki chain entries;
   positions are uint32s and the chain a `List<int32>`, which node holds
   as numbers.
3. A block holds at most 16,383 symbols, as zlib's does at its default
   memory level. Each block is written as whichever of the three block
   types is shortest, counted in bits: stored, fixed codes, or dynamic
   codes, a tie going to fixed over dynamic and to either over stored.
4. Dynamic code lengths are minimum-redundancy lengths (Moffat and
   Katajainen's in-place method), cut to 15 bits (7 for the code length
   code) the way miniz cuts them. Ties are broken by symbol number, so the
   lengths depend only on the frequencies.
   1. The codes go out through a 32-bit accumulator that holds fewer than
      8 bits before each symbol. A length code and its extra bits are at
      most 20 bits, so they go in together; a distance code (up to 15
      bits) and its extra bits (up to 13) are not, so whole bytes are
      written between them. Round 1 put them in together, and when a rare
      far distance code had a code of 13 bits or more the top bits were
      lost: the output was corrupt with no error, for 12 of the 48 inputs
      of the review's skewed-distance generator (8 of 40 from the tests'
      port of it), though never for the tests' samples or the 3.7 MB of
      files below. The fix changes no output that was right: the pinned
      CRC-32s and a downstream project's asset hashes are as they were.
5. The output is a function of the input and the level alone: the same
   on every target and in every run, so a build can pin its hash
   (lib/gzip/tests pins the CRC-32 of each level's output). It is not
   zlib's output byte for byte: the block boundaries, the code lengths and
   the window differ (lsc/gzip matches up to 32,767 bytes back, zlib up to
   32,506).
6. The gzip header is `1f 8b 08 00`, a time of 0, XFL 2 at level 9 and 4
   at levels 0 and 1 (as zlib sets it), and OS 255 (unknown), with no
   name: two machines that compress the same bytes write the same file.
   The zlib header is `78` and the level's FLEVEL, as zlib writes it.

## Decompressing

1. The decoder accepts what zlib's inflate accepts and refuses the rest.
   It takes over-subscribed codes as errors; an incomplete code only for
   literals and lengths or distances, and only of one 1-bit code; a
   distance code with no codes, until a distance is read with it; a
   length of 258 written as code 284 with all its extra bits. It refuses
   a code length code with no codes, a block with no end code, more than
   286 literal and length codes or 30 distance codes, the fixed codes'
   unused symbols 286, 287, 30 and 31, and a stored block whose length
   and complement disagree.
2. Lookups go through a table of the next 10 bits (8 for distances, 7 for
   code lengths, 9 and 5 for the fixed codes), or of as many bits as the
   longest code when that is fewer, as zlib's inflate_table sizes its root
   table; a longer code is decoded a bit at a time, as zlib's puff.c does.
   The fixed codes are built the first time a call meets a fixed block and
   kept for the rest of that call, every gzip member included.
3. Every error is a `ParseError` whose `at` is the offset of the byte that
   holds the bad bits: a code that is not in the code, a distance before
   the start of the output, data that ends early ("the deflate data ends
   early"), or bytes after the end. The state of a decode is locals of
   one function, and input past the end is read as zero bytes that are
   counted, so a stream that ends early is found where its bits run out.
4. `max_bytes` is checked before each literal and each copy: the output
   never grows past it, and the result is `TooLargeError`.
   It bounds the output, not the time: see "The cost of hostile input"
   below.
5. A copy whose distance is shorter than its length (a run) is made in
   pieces that double: `distance` bytes, then twice that, and so on, each
   from the same start, so a run of one byte takes at most 9 appends, not
   258.
6. `gunzip` reads members one after another, as `cat a.gz b.gz` makes
   them, and joins their bytes; a distance never reaches back into an
   earlier member. It skips a header's extra field, name and comment,
   checks the header CRC (FHCRC) when there is one, refuses a reserved
   flag or a method other than 8, and checks each member's CRC-32 and
   length. Bytes after the last member that are not a member are an
   error, zeros too.
7. `unzlib` checks the header's check bits, method 8 and a window of at
   most 32 KiB, refuses a preset dictionary (FDICT), and checks the
   Adler-32. `unzlibAt` and `unzlib` share that code: `unzlibAt` reads
   the stream that starts at `start` and leaves what follows it to the
   caller, as a git pack's streams follow one another (lib/git), and
   refuses a `start` outside the data; its offsets are into the whole
   buffer. `unzlib` refuses bytes after its stream. `inflate` refuses
   bytes after the final block.

## Tests

1. lib/gzip/tests: known answers (the CRC-32 check value `cbf43926`,
   Adler-32 values, GNU gzip's and zlib's output read back, the headers),
   every refusal and limit with its message and offset, a header with
   every optional field, two members, two zlib streams back to back read
   with `unzlibAt` and each of its refusals with a start past 0, the 46 inflate vectors of zlib
   1.3.1's test/infcover.c with zlib's result for each, round trips of 11
   samples at every level and format, 1,000 damaged streams with a digest
   of their results, and the CRC-32 of each level's output for a fixed
   input.
2. tests/lib_gzip.rs runs it natively, on node and on node under the
   poisoned prelude, and requires the same output from each; checks that
   the system's `gzip -d` reads each level's output, that the program
   reads `gzip -9 -n`'s, and that level 9 is within 1% of `gzip -9`; and
   runs a prod script that imports the embedded package. Since round 2
   it also round-trips 9 inputs from a deterministic port of the review's
   skewed-distance generator (rare far distance codes with long codes) at
   levels 6 and 9, raw and gzip, on every target and through `gzip -d`;
   8 of them were corrupted by round 1's encoder. Since round 3 node runs
   the first of them, not all nine, under the poisoned prelude, which
   checks the generated code's built-ins whatever the input: with all
   nine the test took 226 s on a loaded build host. And it decodes four
   hostile inputs on every target within a limit, printing the times:
   300 KB of empty fixed blocks (raw and in a gzip member), 300 KB of
   empty gzip members, and 16 MiB of one byte from 106 KB of runs. The
   fixed blocks have a limit of their own, 15 s, which round 2's copies
   of the decode tables on node under the poisoned prelude (32.5 s)
   would exceed.
3. Outside the repository, a differential harness checked, natively and
   on node: every level of deflate, gzip and zlib on 3.7 MB of source,
   binary, random and repetitive files read back by Python's zlib and by
   `gzip -d`, node's bytes equal to native's; 20,000 damaged and random
   streams decoded as zlib decodes them (2,497 decoded, 17,503 refused, no
   disagreement); and GNU gzip's `-1`, `-6`, `-9`, named, two-member and
   every-flag files read back.

## Size and speed

A downstream project's `thread.mjs` (280,168 bytes), on a build host (x86_64), in one
process after the input is read; sizes are of the gzip file:

| Encoder | Bytes | Native | Node 22 |
| --- | --- | --- | --- |
| `gzip -1` / `-6` / `-9` (GNU gzip, C) | 86,290 / 69,875 / 69,519 | | |
| zlib levels 1 / 6 / 9 (C, from Python) | | 5 / 17 / 25 ms | |
| lsc/gzip levels 1 / 6 / 9 | 86,279 / 69,825 / 69,482 | 33 / 60 / 56 ms | 700 / 590 / 500 ms |
| that project's encoder | 69,481 | 76 ms | 212 s |

Reading it back takes zlib 2 ms, lsc/gzip 6 ms natively and 100 to 190
ms on node, and that project's decoder 9 ms natively and 1.0 s on node.

`crc32` takes 1 ms natively and 9 ms on node for the same file. Its
table is a list literal of 256 constants, made on each call; round 1
computed it (2,048 steps, with bigint counters on node). Round 2's review
found the literal cost about 20 µs a call natively: lsc stored a
literal's elements one at a time, each adding 80 bytes to the function's
stack bound, so the bound (21 KB) passed a task's first 8 KiB segment and
each call linked a new segment. Round 3 changes the compiler: a literal of
16 or more integer constants is copied from a private constant in one
`llvm.memcpy` (src/codegen/collections.rs, `constant_list`), for every
program. A literal with any other item, a string, a float or a computed
value, is stored an item at a time as before, so by the same arithmetic
one of about 100 items or more still links a segment on each call (not
measured): not changed, and an open issue. On a build host, 200,000 calls of `crc32Update` on one-byte pieces take
3.8 s before and 0.06 s after natively, and 0.25 s on node; 50,000 on
64-byte pieces, 1.1 s and 0.05 s natively, 0.24 s on node. So a call
costs what its bytes do, plus under 1 µs, on each target. Node is
about ten times slower than native: each output byte is a frozen `Bytes`
value, and each list write checks the array's prototype (see the node
runtime's `$listSet`). It is about 400 times faster than that project's
encoder on node, whose `int` locals were bigints.

Two compiler changes came with the package, for every program's byte
loops on node: an integer conversion such as `int(i)` of an `int32` is
rendered as the number it is, not a new bigint, where its range fits a
number (`Ctx::safe_for` in src/jsgen.rs); and `b.get(i)` passes its
index in its own representation, as `xs.get(i)` already did
(src/jsgen/bytes.rs). lsc's node target makes the same two changes
(`safe` and `bytesMethod` in compiler/lsc/js_gen.lsc), so it still
writes the Rust lsc's JavaScript byte for byte.

## The cost of hostile input

`max_bytes` bounds what a decode makes, not how long it takes. The time
is in proportion to the input and the output, but some input costs much
more per byte than ordinary gzip. On a build host (x86_64, under a load of 170
to 290 from other suites, so the node times are high), with zlib's
decode time for comparison:

| Input | Round 1, native / node | Round 2, native / node | Round 3, native / node / poisoned node |
| --- | --- | --- | --- |
| 100 KB of empty fixed blocks (10 bits each) | 1.65 s / 90 s | 0.07 s / 0.38 s | 0.05 s / 0.24 s / 0.23 s |
| 300 KB of empty fixed blocks | 4.9 s / 272 s | 0.16 s / 0.55 s (poisoned: 32.5 s) | 0.16 s / 0.24 s / 0.23 s |
| 300 KB of empty gzip members (20 bytes each) | 0.93 s / 18 s | 0.52 s / 0.49 s | 0.41 s / 0.28 s / 0.31 s |
| 16 MiB of one byte, from 16 KB of zlib's level 9 | 1.5 s / 19 s | 0.30 s / 1.6 s | 0.18 s / 1.5 s / 1.5 s |
| 1 MB of minimal dynamic blocks (zlib: 0.17 s) | 3.6 s / 60 s (from 100 KB) | 0.91 s / 16 s | 1.0 s / 16 s / 42 s |
| 1 MB of dynamic blocks with 15-bit codes (zlib: 0.15 s) | 1.24 s / 33 s | 0.96 s / 25 s | 1.0 s / 23 s / 59 s |

1. Round 1 rebuilt both fixed codes for every fixed block, a few
   thousand steps for 10 bits of input, and copied a run one byte at a
   time. Round 2 builds the fixed codes once a call, sizes each table to
   its longest code, reads code lengths in place where it took them out
   as lists of their own, copies runs in doubling pieces, and reads a
   long code's lists in place. Round 3 reads each block's decode tables
   in place too: a local bound to one is a copy on node, and under the
   poisoned prelude (tests/golden_node.rs, which makes each copy about
   135 µs) the 512- and 32-entry fixed tables copied for every 10-bit
   block took 32.5 s for 300 KB.
2. What is left is the work DEFLATE asks for: each dynamic block, which
   can be 12 to 23 bytes, brings up to 316 code lengths and a table of up
   to 1,024 entries, as zlib's inflate builds them. zlib does it about 7
   times faster than lsc/gzip natively; node, where `int` counters are
   bigints and each list write is checked, is 20 to 30 times slower
   again: about 1 µs an input byte natively and 16 to 25 µs on node, at
   worst. On node about a quarter of it is list writes (`$listSet`, filling
   each table) and a sixth the copies of a code's three lists into its `Code`
   at the end of `makeCode`, which jsgen makes though the locals are not
   used again. The poisoned prelude slows list writes more, hence its
   42 to 59 s; a deployed program does not run under it.
3. So a server that gunzips untrusted bodies on node should cap the
   input's size as well as `max_bytes`: a 1 MB body can cost 25 s of
   node's time. A builtin that decodes with node's zlib (Decisions, 1)
   would remove this.

## lsc

1. `lsc check --lib lib/gzip` printed what the Rust lsc prints
   (tests/compiler_lsc_n13_tools.rs, gone from main), and lsc's node target wrote
   the Rust lsc's JavaScript for a program that imports `lsc/gzip` while that
   test compared them.
2. lsc stands aside at lib/gzip/tests, which reads its standard input
   through `stdio.input.reader()`, as it does at any Stream's Reader.
3. lsc's native target cannot build a program that imports `lsc/gzip`
   yet: it has no List `take` or `drop` and no labeled `text`, which the
   package uses.
4. Since round 3, `lsc check` prints the Rust lsc's help line for a label on a
   call that takes none, a type's literal and a method of a value
   included (compiler/lsc/parser.lsc, `labelHelp`, which typer.lsc
   gives a call's refused labels; six cases in
   tests/compiler_lsc_n13_tools.rs, gone from main,
   `lsc2_check_prints_the_help_lines_lsc_prints`).
5. Round 3's copy of a constant list literal (Size and speed) is the Rust lsc's
   native code generator only. lsc's native lowering is unchanged: its
   lists are the same, and whether it pays the same cost for a large
   literal is not measured, since it cannot build the package yet.

## Decisions

1. A package, not a builtin. The stdlib conventions make an API a builtin
   when it needs the OS, constant-time code, closures or speed on node.
   gzip needs none of the first three, and one LightScript implementation
   gives the same bytes on both targets by construction. Node's own zlib
   cannot replace the encoder: its output depends on the zlib build and
   the CPU (Chromium's zlib), so it would break the same-bytes rule. A
   later builtin could read with node's zlib, which decodes exactly, and
   fall back to the package for the error, if node's decode speed is
   needed.
2. Positional arguments: `gzip(b, level)` and `gunzip(b, max_bytes)`. A
   package function could not take labels then. The alternatives were Bytes
   methods with labels (`b.gzip(level: 9)`, a builtin), an options struct
   (`gzip.gzipWith(b, gzip.options())`, as lsc/csv does), or labeled
   arguments for user functions (a language change). The range type on
   `level` and the required `max_bytes` give the checks a label would.
   Round 2 kept this and made the label error say what to do (a help
   line that names the call and the label to drop), where the friction
   log's spelling, `gzip.gzip(b, level: 9)`, gave only "unexpected
   argument label `level`". Since blocks step 3 (Nov 5), a parameter's
   name is its label for every function, so the log's spelling compiles.
3. A required output cap: no default, no unbounded form. It bounds the
   output, not the time ("The cost of hostile input").
4. Strict reading: bytes after the data are an error, as they are in
   lsc/csv and lsc/json, where `gzip -d` warns and zlib stops.
5. A fixed header: no name and no time, so outputs can be pinned.
6. Not yet: streaming compression and decompression (a state struct is
   slow on node, where a struct field write rebuilds it), brotli, zip
   archives, preset dictionaries and the window sizes below 32 KiB.

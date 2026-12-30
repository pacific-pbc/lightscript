# lib/json on the JS target: what parsing costs and what to do

A read of Nov 24 2026, with the decisions taken on it at the end.

Main at 5e62571e1b6, host lsc 77d5f764, node v26.4.0 (V8 14.6). Host: a CI build host, 4 reserved cores, host load 23 to 60 (busy). Every ratio below was measured in one session on that host. Input: jsonbench's 10 MiB, 86,751 lines (gen.py, the same line as compare's `jsonInput`). The harness and its logs are under "Harness" below.

## Headline

| jsonbench parse step, one pass over all lines | median of 7 (ms) |
|---|---|
| lsc, `--target node --main` | **767** (750 to 778) |
| `JSON.parse`, same node, first pass | 90 (70 to 99, 3 processes) |
| `JSON.parse`, warm passes | 57.3 (57.3 to 57.8, 3 processes) |
| lsc native, same host | 37 |

So **ours / JSON.parse = 8.5x (first pass), 13x (warm)**. Parse and write: 2,216 ms against 92 for `JSON.parse` plus `JSON.stringify` (24x, but different work). Native lsc is 20x faster than the node build and 1.5x faster than node's own `JSON.parse`.

## 1. What the parse loop becomes in JS

- **Ints are BigInt.** An `int` parameter, return value or struct field is a `bigint`. Only a `let` local the checker bounds within ±2^53 becomes a `number` (compiler/lsc/js_int_locals.lsc:1-16; the rule is `safe()` at js_gen.lsc:623-634 with `jsIntRepr` at js_gen.lsc:8015 and `jsFitsNumber` at js.lsc:139-148). In `jsonTape`, `at` (`JsonAt = int in 0..int.max`, parse.lsc:56) and all of `top*`, `depth`, `tag` and `key_end` are BigInts. The byte loops' `value_end` and `number_end` are numbers. Each token converts between the two (`$BigInt(...)`, `$Number(...)`).
- **Each `JsonNode` is 9 BigInts in a `$Struct`** (a private-field brand, jsgen-runtime.js:323), so a node allocates up to 9 BigInts. GC is 13% of the profile.
- **`.add(k, wrap)`** lowers to `$bigAsIntN(64, …)` (js_gen.lsc:4214-4221). lib/json uses `wrap` on purpose for native, so those steps stay BigInt.
- **Every byte read is a call chain.** `bytes[i]` was `$bytesAt` when this was measured; a build that ships now reads the typed array directly (js_gen.lsc `indexRead`), and a test or `--dev` build keeps `$bytesAt`. `$bytesAt` calls `$bytesGet`, then `$bytesRecord` (a private-field `in` check), then `$bytesFits` (a `typeof` check and a bigint-to-number conversion), then reads `rec.buf.u8[at]` (compiler/lsc/carried/jsgen-runtime-bytes.js: `$bytesFits`, `$bytesGet` and `$bytesAt` at :505-536, `$bytesRecord` at :89). That is 3 to 4 calls a byte, even where the checker proved `i < n`. `u32Le` goes through `$bytesReadInt` (jsgen-runtime-bytes.js:717). The bounds checks are not elided.
- **Strings are UTF-16, offsets are UTF-8.** `text.bytes()` runs TextEncoder on every parse (`$stringBytes`, jsgen-runtime-bytes.js:208; a line is over the 64-unit hand path). Measured with decomp (Harness item 4): 80 to 120 ms of its 736 ms parse. `compact()` is the identity on JS (js_gen.lsc:4336). Reading a key or raw text afterwards is `$strSlice`, which calls `$unitIndex` to walk byte offsets back to UTF-16 (jsgen-runtime-strings.js:308 and :181). That is why parse plus keys plus raw costs 1,246 ms against 736 for parse alone.
- **`Doc(nodes: nodes)` copies the whole node list** through `$listCopy` (js_gen.lsc:787, `copyValue`).
- **Profile** (whole jsonbench run, 3,685 ms): `jsonTape` self 19%, GC 13%, byte reads (`$bytesFits`, `$bytesGet`, `recordOf`, the `$BytesStamp.recordOf` that `$bytesRecord` calls, `$bytesReadInt`) about 16%, TextEncoder 6.5%, `$listCopy` 4.4%, `$bytesMake` 4.4%.

## 2. Is the BigInt representation the cost? Yes

I wrote a hand JS tape scanner with the same validation, the same 9 fields a node and byte offsets kept as it goes (jstape.mjs; no TextEncoder). Median of 7:

| layout | parse (ms) | vs JSON.parse |
|---|---|---|
| plain objects of numbers | **73** (first pass 110) | 1.3x |
| the same objects with BigInt fields (as lsc builds them) | 340 to 600 | 6 to 10x |
| `JSON.parse` | 57 to 58 | 1x |

One lib-only change does not get us there. Variant B (scratch, not for landing) typed `JsonAt`, the tape fields and the scanner indexes as `int in 0..2^53-1`. `lsc test lib/json` passed on native and node, and the outputs were identical. It made node **slower**: 1,007 ms against 791. A range-typed alias still crosses function and field boundaries as a BigInt, and the extra `jsonAt` clamps added conversions. Native was unchanged (38 against 40 ms, the medians of run 3's alternating rounds).

The idiom that works is lsc/regex's: `int32` everywhere hot (docs/l2-regex.md item 5). For lib/json that means rewriting about 120 field reads across doc, location, typed and writer (variant C stopped there).

## 3. Could lib/json use the host's JSON.parse? Not for `Doc`

JSON.parse loses things our decoding needs:

- **Spans and raw text.** `Doc` is a tape of byte spans. `doc.text(i)` (jsonbench writes it for every member), `doc.at(i)`, key spans, `jsonRawFits` and error paths all need offsets. JSON.parse gives none. Re-serialising does not restore the source: `-12.50` becomes `-12.5`, escapes change, and big ints lose digits.
- **Duplicate keys.** JSON.parse keeps the last value silently. `parseStrict` and typed decode's `jsonRepeatedKeys` (parse.lsc:707; typed.lsc:686) need every repeat.
- **Big ints and precision.** `getInt` reads int64 digits exactly; JSON.parse gives a double, wrong above 2^53. The reviver's `context.source` restores primitives' text but costs 400 ms, 7x plain JSON.parse, and gives no container offsets.
- **Errors.** V8's message and UTF-16 position differ from ours and vary by V8 version. There is no path and no 512 depth limit. This is fixable: on failure, rerun our parser for the exact error.
- **UTF-8 validation.** Unchanged. A JS string is already decoded, and `parseBytes` validates in LightScript first. JSON.parse does accept lone-surrogate escapes (`"\ud800"`), which we reject.

**How a JS-only path would be selected.** Twin files (`parse.js.lsc` beside `parse.native.lsc`, chosen by `buildsFor`, targets.lsc:156-175; lib/wasm/cost.js.lsc is an example) choose the code. But a `.js.lsc` file cannot call a JS global: `js.Value` exists only at a library's export boundary (js.lsc:1575, 1872), and `@extern` is only for runtime units: catalog.lsc refuses it in a program or library on every target (runtime_check.lsc:536-540, 672-673; catalog.lsc:1510-1515). So it needs an **intrinsic**: a built-in that the JS backend lowers to a carried runtime helper, as string methods are (js_gen.lsc:4290-4340), and native lowers to the LightScript code.

**Estimated speedup:**

- JSON.parse feeding a BigInt-field `Doc`: at most 1.3 to 2x. Building the nodes alone costs 270 to 500 ms.
- A **JS tape intrinsic** (jstape.mjs's scanner, the same messages and offsets) with number-represented nodes: parse 767 to about 80 to 110 ms, **7 to 10x**, about 1.5x JSON.parse. With today's BigInt fields: only 1.3 to 2.2x.

## Recommendation

1. Don't route `Doc` through JSON.parse. It breaks raw text, duplicate keys, int64 and errors, and the node building that remains eats most of the gain. At most, use it as a fast path for typed `decode<T>` when T has no int64 fields and no repeat check, falling back to our parser on any error. That is narrow; I would skip it.
2. Biggest lever, compiler-wide: **number-represented tape**. Either let range types that fit 2^53 (or `int32` fields) cross params, returns and fields as `number`, or rewrite lib/json's tape to `int32` as lsc/regex did. Upper bound from the prototype: about 5 to 8x on parse.
3. Cheap compiler wins for every program on JS:
   - Lower a proven-in-bounds `bytes[i]` to a hoisted `u8[i]` (js_gen.lsc:5507).
   - Skip `$listCopy` when a `mut` local is moved into a returned struct.
   - Expected 20 to 30% of parse between them (estimate).
4. If the most on node is wanted soon: a `jsonTape` intrinsic in the carried runtime that scans the UTF-16 string directly (this also drops the TextEncoder pass). It is gated on item 2's number fields for most of its gain.

Unverified: everything in item 3 and the intrinsic figures are estimates from the prototype, not from lsc builds. No bench host was used (one busy CI host only, but ratios same-session).

## Decisions (Nov 24)

The decisions on this read:

1. **No `JSON.parse` for `Doc`,** including the narrow typed-decode fast path in Recommendation item 1. Recorded here so it isn't proposed again. *Changed on Nov 30 for the typed-decode half:* on the JS targets `json.decode<T>` now tries the engine's `JSON.parse` first, guarded, with lib/json's own parse and decode as the fallback for every text the guard can't prove reads the same, so every refusal, offset and message is still lib/json's ("Guarded `JSON.parse` for typed decode (Nov 30)", below). The `Doc` half stands: `json.parse`, `parseStrict`, `decodeDoc` and every read of a `Doc` stay on lib/json's own parse, on every target.
2. **Number-represented ints** (range types that fit 2^53, or `int32`, kept as `number` across params, returns and fields): a separate decision later, not now. Don't start a lib/json `int32` rewrite.
3. **Two cheap JS-backend wins are approved,** as separate PRs, each with a JS-target jsonbench before and after and the node test suite, and program output byte-identical on both targets:
   - (a) a proven-in-bounds `bytes[i]` becomes a direct read of the backing `Uint8Array`, hoisted out of loops where it is loop-invariant;
   - (b) skip `$listCopy` when a `mut` local list moves into a returned struct (it is dead after the move).
4. **The `jsonTape` intrinsic waits for item 2.** Item 2 is built, and the intrinsic is not planned: JS jsonbench work stopped on Nov 24.

## Number-represented tape (Nov 30)

Item 2 is built in the compiler: a range type within ±(2^53 - 1) is a JS `number` in parameters, results and struct fields. lib/json now states such ranges, so its parse runs on numbers on node:

- `JsonAt` is `int in 0..2^53-2`, not `0..int.max`. A text is far shorter: the checker's range for `length()` is under 2^31, and no memory holds 2^53 bytes. The top is one under the last exact JS number, so an offset plus one is still a number ("Typed decode", below).
- A tape node's offsets, tag, next node and parent, and a frame's node and state, are `JsonSpan`, `int in -1..2^53-2`.
- A node's `count` and `slot` stay `int`. Their `wrap` step is one instruction natively, and a count kept in a range type costs a test for each value: 0.4% more instructions on jsonbench under callgrind.
- `jsonTape` and the raw scans start `at` at 0 and set it in a branch, not from an `if` value, which makes a local a `bigint` on JS. `jsonTape` writes `tag` from a binding of its own (`open_tag`, `literal_tag`): a write in each branch cost about 16 instructions per container natively. `jsonByte` returns `int in 0..255`.

This is variant B's types without its per-step `jsonAt` clamps: the `+` steps are proven from `at < n`, as before.

Measured on a bench host (7 cpus, node v26.4.0, load 1.2 to 2.8), 15 runs of each build, alternated, as [run6-number-ints.log](js-json-parse/run6-number-ints.log). "old" and "aa" are main's lib/json, built twice; "new" is this one. Both compilers were built in the job from one tree that differed only in lib/json. Medians of the runs, each run's median over warm rounds 1 to 8 for the queue bench:

| measure | old | new | new/old | aa/old |
|---|---|---|---|---|
| node, queue `parse` (µs) | 1,406 | 710 | 0.505 | 0.993 |
| node, queue `decode` (µs) | 3,588 | 3,088 | 0.861 | 1.012 |
| node, queue `decodedoc` (µs) | 1,846 | 2,080 | 1.127 | 1.002 |
| node, queue `restore` (µs) | 3,204 | 2,436 | 0.760 | 1.042 |
| node, jsonbench parse (ms) | 549 | 299 | 0.545 | 0.998 |
| node, jsonbench parse and write (ms) | 1,842 | 1,541 | 0.837 | 1.005 |
| native, queue `parse` (µs) | 87 | 90 | 1.034 | 1.000 |
| native, queue `decode` (µs) | 353 | 348 | 0.987 | 1.000 |
| native, jsonbench parse (ms) | 26 | 26 | 1.000 | 1.000 |

Outputs were identical on every build and target. Against the engine's own `JSON.parse`:

- On the queue text, JSON.parse took 200 to 212 µs warm, so lsc's gap went from 6.8x to 3.4x.
- On jsonbench, JSON.parse's first pass took 69 to 71 ms, so the gap went from 7.8x to 4.3x.

Natively, instruction counts are unchanged. callgrind gave 176,220,118 old and 176,214,745 new instructions for the queue bench, and 449.7 and 449.5 million for 20,000 jsonbench lines. `perf stat` on the queue bench gave the same instructions with 0.9% more cycles and 10% more branch misses. So the 3% on native queue `parse` is code layout and branch prediction, not more work.

What is left on node:

- `decodedoc` is slower. A generated codec takes its node as a plain `int` and steps a member's key offset with `saturate`, so each read of a now-numeric field converts to a `bigint`. The next section puts it back on numbers without changing the codec generator.
- The rest is section 1's: `TextEncoder` and the byte buffer for `text.bytes()`, node allocation, the `top_count` step and `depth` as `bigint`s, and string slicing.

## Typed decode (Nov 30)

With the tape on numbers, a typed decode's walk (`decodedoc`) got slower on node: the steps that read a node's offsets converted each to a `bigint`. Two changes put it back on numbers:

- `jsonDecode`, `jsonKeyIs`, `jsonKeyIsChecked`, `jsonKeyHash` and `typedKeyIs` take their offsets as `JsonSpan`. Every caller passes a node's fields or a scan's offsets, as generated codecs do, so codecs that an older lsc wrote still compile.
- The JS backend counts `x.add(y, mode)`, `sub` and `mul` as a `number` when the result's range fits one. A `saturate` step of an offset, such as `key_start.add(1, saturate)` in each generated struct decoder, was computed on numbers, made a `bigint` and made a `number` again. Off under `LSC_JS_NUMBER_INTS=off`.

The top of `JsonAt` and `JsonSpan` is 2^53 - 2 for the second change: an offset plus one stays within a number's exact range.

A generated codec still takes its node as a plain `int`. The helpers it calls take an `int` node too, so that the codecs an older lsc wrote keep compiling. Making the node a range type would then convert it at every helper call; that was not built, as the walk was already faster than main without it. A direct byte read for a member's first key byte, in place of `get`, cost 0.07% more native instructions on the queue bench for no node gain beyond the two changes above.

Measured as before, one bench host, 15 runs each, alternated, as [run7-typed-decode.log](js-json-parse/run7-typed-decode.log). "old" is main's lib/json and compiler, "tape" the section above, "new" both sections; "aa" is old's binaries run again:

| measure | old | tape | new | new/old | aa/old |
|---|---|---|---|---|---|
| node, queue `decodedoc` (µs) | 1,852 | 2,007 | 1,664 | 0.898 | 0.989 |
| node, queue `decode` (µs) | 3,570 | 2,994 | 2,132 | 0.597 | 1.006 |
| node, queue `restore` (µs) | 3,212 | 2,394 | 2,172 | 0.676 | 1.029 |
| node, queue `parse` (µs) | 1,408 | 684 | 680 | 0.483 | 0.993 |
| native, queue `decode` (µs) | 351 | 350 | 351 | 1.000 | 0.999 |
| native, queue instructions (callgrind) | 176,244,413 | 176,236,633 | 176,233,960 | 1.000 | |

Outputs were identical on every build and target.

## Guarded `JSON.parse` for typed decode (Nov 30)

On `--target node`, `js` and `dom`, `json.decode<T>(text)` now tries the engine's `JSON.parse` first, for a `T` whose every part a decoder over a JS value can read (the int types, `float64`, `bool`, `str`, their ranges, lists, maps whose key has no range, `T | null`, enums and plain structs; not `json.Raw`, `float32`, `Secret`, a tagged union, a model's rules other than `omit:` and `group:` (read since Dec 8: section "`omit:` and `group:` on the guarded path"), `@check` or a `fn new` that can fail). The runtime's helper gives a value only when its checks prove it is the one lib/json would read: the text is well formed (`isWellFormed`; an engine without it never takes the path), `JSON.parse` takes it, it holds no `\u` escape of a lone surrogate, no object repeats a key (a pass over the text outside strings counts the keys, and a walk of the value counts each object's), and nothing nests 512 deep. The decoder then reads the value as the tape's decoder would, and gives way wherever that one would give a problem or a warning, or where an int field's number equals a fraction or exponent token in the text (`2.0`, `1e2`, `-0.0`), so every refusal, offset and message is still lib/json's. Natively nothing changes. `LSC_JSON_HOST_PARSE=off` at build time builds programs without it.

Measured on a bench host (7 cpus, node v26.4.0, load 2.3 to 2.7 before each run), 15 rounds alternated, as [run14-guarded-parse.log](js-json-parse/run14-guarded-parse.log). Both compilers were built in the job from one tree: "old" with lib/json and the compiler as main had them, "new" with this change; "aa" is old's programs run again. The queue bench's figures are each run's median over warm rounds 1 to 8, then the median over runs. dq is a program that reads the queue text from a file and runs `json.decode<outbox.Saved>` alone, nine times: its round 0 is the first call in a fresh process on a string the engine has not seen.

| measure, on node | old | new | new/old | aa/old |
|---|---|---|---|---|
| queue `decode`, warm (µs) | 2,140 | 596 | 0.279 | 1.034 |
| queue `restore`, warm (µs) | 2,126 | 454 | 0.214 | 1.014 |
| queue `decode`, round 0 (µs) | 4,426 | 2,499 | 0.565 | 1.010 |
| dq, first call in a fresh process (µs) | 9,724 | 3,325 | 0.342 | 1.013 |
| dq, warm (µs) | 2,926 | 1,240 | 0.424 | 0.982 |

native.mjs's `JSON.parse` and plain walk took 246 µs warm in the same job, so a typed decode on the queue text went from 8.7 times that to 2.4.

A text the guard turns away pays for the guard and then lib/json's whole parse and decode. On the queue text with the change put in the last entry (dq, same job):

| text | outcome, both | first call new/old (aa) | warm new/old (aa) |
|---|---|---|---|
| a repeated key | refused | 1.112 (1.020) | 1.083 (1.025) |
| `"attempts":0.0` in an int field | refused | 1.121 (0.952) | 1.141 (1.009) |
| the last byte cut off | refused | 1.070 (1.008) | 1.035 (1.007) |
| an unknown member | read (the path serves it) | 0.340 (0.987) | 0.427 (1.003) |
| `queued_at` past 2^53 | read (the path serves it) | 0.342 (1.018) | 0.488 (1.017) |
| an unknown member `"extra":0.0` beside int fields equal to 0, a valid clash (run 15) | read (lib/json reads it) | 1.131 (0.990) | 1.147 (0.998) |

Each text gave the same value or the same problems (code, offset and path) on both builds.

Two more texts, measured in a third job on the same host ([run17-warning-and-lone-surrogate.log](js-json-parse/run17-warning-and-lone-surrogate.log), load 1.72 to 1.85 before each run), with both compilers built in the job the same way and 15 rounds alternated, old's programs twice a round. Each program reads the queue text from a file, makes its text from it before its rounds, and decodes it nine times; round 0 is the first call in a fresh process.

| text | outcome, both | first call, old / new (µs) | first new/old (aa) | warm, old / new (µs) | warm new/old (aa) |
|---|---|---|---|---|---|
| a decode that gives a warning: a type like `outbox.Saved` whose `entries` are `@wire(items: lenient)`, read with `warnings:`, entry 50's `key` written as an int | read, 96 entries and one `item_dropped` warning | 10,587 / 11,078 | 1.046 (1.030) | 3,144 / 3,208 | 1.021 (0.990) |
| a raw lone surrogate (U+D800, not an escape) in entry 0's `key`, decoded as `outbox.Saved` | read, the surrogate kept | 13,942 / 14,067 | 1.009 (1.017) | 3,516 / 3,443 | 0.979 (0.991) |
| the queue text as it is, for scale | read | 10,066 / 3,351 | 0.333 (0.978) | 2,884 / 1,213 | 0.421 (1.020) |

A call that passes `warnings:` never takes the path: new's module calls no host helper for it, and with `isWellFormed` wrapped to count, its decodes made no call. The lone-surrogate text pays one `isWellFormed` over its 130,637 units, which says false (two calls, both false, for two decodes), then lib/json's own parse. A string read from a file can't hold a lone surrogate, as it is decoded from UTF-8, so the program took it from its arguments, which node keeps as given: a module loaded first with `node --import` put U+D800 in `process.argv`, which the runtime copies at load.

[run15-guarded-parse-chrome.log](js-json-parse/run15-guarded-parse-chrome.log) is a second job on the same host (load 1.1 to 2.1 before each run), with both compilers built the same way:

- **Chrome**, tests/dom_queue.rs's measurement of a page's queue at its cap, as [run13-chrome.log](js-json-parse/run13-chrome.log), four runs alternated (new, old, new, old), three rounds each. `restore`, the decode alone:

  | Chrome CPU | first restore, old (ms) | first restore, new (ms) | later restores, old (median, ms) | later restores, new (median, ms) | later new/old |
  |---|---|---|---|---|---|
  | as it is | 3.5 to 4.0 | 1.0 to 1.2 | 1.9 | 0.6 | 0.308 |
  | slowed 4 times | 11.5 to 13.0 | 4.5 to 5.8 | 8.3 | 2.6 | 0.319 |
  | slowed 6 times | 17.5 to 20.8 | 5.8 to 6.7 | 13.3 | 4.1 | 0.311 |

- **The queue bench's `parse`.** In run 14 the queue bench's warm `parse` read 1.217 of old (aa 1.018), and here 1.328 (aa 1.001), though `json.parse` did not change. The same compiler with `LSC_JSON_HOST_PARSE=off` gives 1.004, and a program that runs `json.parse` alone gives 1.013 warm (whose own aa, 0.823, is wide) and 0.984 on its first call (aa 1.006). So it is the bench, not the parse: each of its rounds runs `json.parse`, `decodeDoc`, `decode` and `restore`, and with the path `decode` and `restore` no longer parse with lib/json, so `json.parse` runs once a round instead of three times and is less warmed by round 8. `decodedoc` moved the same way: 1.059 (aa 0.995), and 0.986 with the switch off.
- **Native.** callgrind counts the native queue bench at 71,001,389 and then 70,999,377 instructions for old's binary run twice, and 70,999,377 both times for new's, so native work is unchanged; the two binaries differ in bytes, as lsc/json gains a file.

## `omit:` and `group:` on the guarded path (Dec 8)

On Dec 7 a change added `@wire(omit: default)` to `outbox.Saved.forgot_through` and `outbox.Remembered.queued_at`. `codecHostShape` turned away any struct with `omit:`, so `json.decode<outbox.Saved>` went back to lib/json's own parse and decode, and the nightly json-queue-bench (night 20261208T073001Z, on its bench host) read warm `decode` 2,219 µs against a 482 µs median of the six quiet nights before.

The host decoder now reads a struct with `omit:` and `group:`. A member that is absent, or present at another value, is read as before. A member written out at its omit value (`codecOmitTest`), a group partly there, or a group written whole at its omit values gives `TypedBad`, and the entry takes lib/json's path, which gives the `written_default` or `partial_group` problem with its offset and path as before. tests/node_json_typed.rs, `omit_and_group_take_the_host_parse_and_refuse_as_before_on_node`, checks that json_typed/host_omit.lsc's 11 decodes print the same natively, on node, on node poisoned and on node with `LSC_JSON_HOST_PARSE=off`, and that the path serves exactly the 5 that give no problem.

Measured on a shared CI build host (16 reserved cores, node v26.4.0, load 0.6 to 1.5), as [run18-omit-fastpath.log](js-json-parse/run18-omit-fastpath.log): the queue bench three times with each build, alternated with the same compiler's `LSC_JSON_HOST_PARSE=off` build. "before" is main 54f319fc1cf with only the new test added (684214c7cd6), "after" this change (94c81ac4f97). Each figure is the median over the three runs of each run's median over warm rounds 1 to 8, in µs.

| measure, on node | before | after | after/before | after's host-off build |
|---|---|---|---|---|
| queue `decode`, warm | 2,029 | 613 | 0.302 | 2,013 |
| queue `restore`, warm | 1,877 | 610 | 0.325 | 1,827 |
| queue `decode`, round 0 | 5,324 | 2,838 | 0.533 | 5,553 |

Before, the bench's module held no call of `$jsonHostParse`; after, two (`decode` and `restore`). The host-off build of each compiler reads as before's default build, so the gain is the path alone. The queue bench's `parse` reads higher with the path on (684 against 555), as in runs 14 and 15 (section "Guarded `JSON.parse` for typed decode"): the bench, not `json.parse`.

## Harness

Each run was one job on an isolated CI build host, from a scratch commit of main 5e62571e1b6 that carried the harness; the scratch commit was never pushed. What is committed:

- [js-json-parse/run1.log](js-json-parse/run1.log), [run2.log](js-json-parse/run2.log) and [run3.log](js-json-parse/run3.log): the three runs' output as the job brought it back, with host, lane and private tool names replaced.
- [js-json-parse/decomp/main.lsc.txt](js-json-parse/decomp/main.lsc.txt): item 4's program, kept as a reference, as `lsc fmt` writes it (that changed only its layout). It is a `.txt` so no check takes it for one of the tree's programs: it does not build here (its `json` is the extracted package below), and as `main.lsc` it was the one file `lsc fix --write-baseline flag-catch --check` could not measure; copy it to `main.lsc` beside that package to build it. It was built as a package whose `package.lsc` gave it one path dependency, `json`, on main's `lib/json` at 5e62571e1b6 extracted beside it, with capabilities `args`, `fs`, `clock` and `log`: `lsc build --target node --main . -o decomp.mjs` in its folder. Its manifest and lock are not committed, as a package under docs/ would be locked and checked with the repository's own.
- [js-json-parse/variant-b.patch](js-json-parse/variant-b.patch): variant B (section 2) against that `lib/json`.
- [bench/js-json-parse/jp.mjs](../../bench/js-json-parse/jp.mjs) and [jstape.mjs](../../bench/js-json-parse/jstape.mjs): the JS baselines, kept under bench/ with the other code LightScript is measured against.
- [bench/js-json-parse/guard.mjs](../../bench/js-json-parse/guard.mjs): what a guarded `JSON.parse` path would cost on the queue text and jsonbench's lines: `JSON.parse`, each check such a guard makes, alone and together, and first calls in a fresh process (Nov 30).
- [js-json-parse/run11-guard.log](js-json-parse/run11-guard.log), [run12-cold.log](js-json-parse/run12-cold.log) and [run13-chrome.log](js-json-parse/run13-chrome.log): guard.mjs warm, alternated with the queue bench, jsonbench, jstape.mjs and native.mjs; first calls, a struct-building stand-in ([rebuild/main.lsc.txt](js-json-parse/rebuild/main.lsc.txt), kept as decomp's program is) and a CPU profile of `decodeDoc`; and tests/dom_queue.rs's Chrome measurement of a page's queue at its cap (Nov 30).
- [js-json-parse/run14-guarded-parse.log](js-json-parse/run14-guarded-parse.log) and [run15-guarded-parse-chrome.log](js-json-parse/run15-guarded-parse-chrome.log): the guarded `JSON.parse` path's two jobs, old and new compilers built in each from one tree (Nov 30). Each job also built the no-`isWellFormed` check below; both builds of it failed there (a `--main` program can't export, and one can't be imported), so their lines are left out of these two logs, and run 16 is that check.
- [js-json-parse/run17-warning-and-lone-surrogate.log](js-json-parse/run17-warning-and-lone-surrogate.log): a decode that gives a warning and a text holding a raw lone surrogate, old and new compilers built in the job from one tree (Nov 30).
- [js-json-parse/run18-omit-fastpath.log](js-json-parse/run18-omit-fastpath.log): the queue bench before and after `omit:` and `group:` were served (Dec 8), each build-host job's BENCH lines as it printed them.
- [js-json-parse/run16-no-wellformed.log](js-json-parse/run16-no-wellformed.log): what runs on node with `String.prototype.isWellFormed` deleted (Nov 30), from [no-wellformed/program.lsc.txt](js-json-parse/no-wellformed/program.lsc.txt) and [library.lsc.txt](js-json-parse/no-wellformed/library.lsc.txt), kept as decomp's program is, driven by [bench/js-json-parse/no-wellformed.mjs](../../bench/js-json-parse/no-wellformed.mjs).

The three driver scripts were shell and the input generator Python, which this repo does not commit, so here is what each did:

1. **Input.** jsonbench's line, the same as compare's `jsonInput`, written 86,751 times, one a line (10 MiB): `{"id":<i>,"nested":[[1,2],{"ok":true,"nil":null}],"text":"line\nquote\"slash\\ café 😀","value":-12.5,"small":1e-7}` for `i` from 0.
2. **Run 1** ([run1.log](js-json-parse/run1.log)). `lsc build --target node --main lib/json/tests/benchmark -o jb.mjs` and `lsc build lib/json/tests/benchmark -o jb-native`, with the host's lsc 77d5f764 and `LSC_DIAGNOSTICS_LOG=off`. Then 7 rounds of `node jb.mjs in.jsonl o-node.jsonl` and `./jb-native in.jsonl o-native.jsonl`, each round's `parse_ms` and `parse_write_ms` with the host's load; a `cmp` of the two outputs; `node jp.mjs in.jsonl 7` three times; `node decomp.mjs in.jsonl 5` (decomp built as jsonbench was); and one `node --cpu-prof jb.mjs ...` profile, summed by self time per function.
3. **jp.mjs** `<in> <reps>` times `JSON.parse`, `JSON.parse` plus `JSON.stringify`, `TextEncoder` alone and `JSON.parse` with a reviver reading `context.source`, each over all lines, first pass and the median of the warm passes, in one node process.
4. **decomp** ([main.lsc.txt](js-json-parse/decomp/main.lsc.txt)), built for node, times one pass of each step separately: `line.bytes()`, `line.compact()`, `json.parse`, parse plus every key and raw member text, and parse plus `getInt("id")` (section 1's 80 to 120 ms and 1,246 ms).
5. **Run 2** ([run2.log](js-json-parse/run2.log)). `node jstape.mjs in.jsonl 7` three times, then three jsonbench runs. jstape.mjs is section 2's prototype: a hand JS tape scanner over the UTF-16 string, keeping UTF-8 byte offsets as it goes, with jsonTape's validation (strings, escapes, control bytes, numbers, literals, nesting) and 9 fields a node, in three layouts (objects of numbers, objects of BigInts, one `Int32Array`).
6. **Run 3** ([run3.log](js-json-parse/run3.log)). Variant B built for node and natively; `lsc test lib/json` and `lsc test --target node lib/json` on it; 7 rounds alternating main's and variant B's jsonbench on each target; a `cmp` of all four outputs; one profile of variant B on node.
7. **Runs 14 and 15** ([run14-guarded-parse.log](js-json-parse/run14-guarded-parse.log), [run15-guarded-parse-chrome.log](js-json-parse/run15-guarded-parse-chrome.log)). Each built lsc twice in the job, stage 1 and then stage 2 as section "Number-represented tape" did: "new" from the tree as it is, "old" from the same tree with the change's compiler/ and lib/ files put back as main had them. Each built the queue bench with each lsc, and dq, which reads a text from a file and runs `json.decode<outbox.Saved>` nine times; run 15 also pq, the same with `json.parse`, and the queue bench built by new with `LSC_JSON_HOST_PARSE=off`. dq's texts were the queue bench's own and copies with one change in the last entry: in run 14 a repeated `group` key, `"attempts":0.0`, the last byte cut off, an unknown member `"extra":1` and `queued_at` 9007199254740993; in run 15 an unknown member `"extra":0.0`. 15 rounds, each running every program once in an order reversed on alternate rounds, the load before each run; old's programs ran twice a round, the A/A pair. Run 14 also ran native.mjs and a 200,000-case parity run of tests/json_typed/host_parity.lsc natively and on node (seed 20261201: 0 differ, the two outputs identical); run 15 ran callgrind on the native queue bench and then tests/dom_queue.rs's Chrome measurement with `LSC_TEST_COMPILER` set to each lsc in turn.
8. **Run 17** ([run17-warning-and-lone-surrogate.log](js-json-parse/run17-warning-and-lone-surrogate.log)). Both lsc built as in runs 14 and 15, and with each, the queue bench (to write the queue text), dq, and one program for the two new texts. That program reads the queue text from a file and, by its first argument, either decodes it with `warnings:` as a struct like `outbox.Saved` whose `entries` field is `@wire(items: lenient)`, after writing entry 50's `"k10050"` key as `50`, or decodes it as `outbox.Saved` after putting its fourth argument inside entry 0's key. For the second, a module loaded with `node --import` before the program replaced that argument in `process.argv` with U+D800. 15 rounds of each program old, new and old again, in an order reversed on alternate rounds, the load before each run; then one run of each with that module also wrapping `String.prototype.isWellFormed`, which the runtime captures at load, to count its calls and false answers (the COUNTED lines).

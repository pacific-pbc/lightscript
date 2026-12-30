# L1: the `lsc/json` package

A JSON reader and writer, written in LightScript, as a package in
`lib/json/`. Its first user is the model-replay eval runner of the AI
efficiency program (Sep 28 2026), which reads and writes
JSON lines.

When L1 shipped, LightScript had no recursive types: `struct Node` with
an `items: List<Node>` field was refused ("contains itself"). So L1 stores
a parsed document as a flat list of nodes, a "tape", and the caller walks
it by node index. M26 has since added recursive types through `List` and
`Map` (lib/jsonpath's `Value` is one), so a tree-shaped `json.Value` can
now be built on top of the tape; it is planned, not built.

## Scope

1. The package: `lib/json/package.lsc`, name `lsc/json`, version `0.2.0`,
   no capabilities. Code imports it as `json`.
2. Reading.
   1. `json.parse(text: str) -> Doc | JsonError`, strict RFC 8259:
      1. no comments, no trailing commas, no leading `+`, no leading
         zeros, no `NaN` or `Infinity`;
      2. whitespace is space, tab, LF and CR only;
      3. exactly one value, with only whitespace after it.
   2. `JsonError` is an error struct with `at: int` (the byte offset),
      `message: str`, such as ``expected `,` or `]` after a list item``,
      and, since S1-21, `path: str`, the JSONPath of the value the
      error is about, such as `$.items[3].name` (see "Typed decode and
      encode" below). A literal names it, as any struct literal names
      each field: `json.JsonError(at: 0, message: m, path: "")` is an
      error about no part of a document (item 8 below). It stays
      separate from the built-in `ParseError`
      (the maintainers' ruling, November 2026; docs/reference.md,
      "Built-in errors"), since it also reports a value of the wrong type
      and a missing key along a path.
   3. Strings are valid UTF-8 after unescaping. `\uXXXX` escapes decode,
      surrogate pairs included. A lone surrogate is an error.
   4. The nesting depth limit is 512. Deeper input is an error, not a
      stack overflow.
   5. A duplicate object key is allowed. `get` finds the last one, as
      JavaScript does.
   6. `json.parseStrict(text)` and `json.parseBytesStrict(bytes)` refuse a
      duplicate key in one object, as I-JSON (RFC 7493) requires.
      1. Keys compare after unescaping, by code point: `"a"` and
         `"\u0061"` are the same key; `"\u00e9"` and `"e\u0301"` are not.
      2. The error is `duplicate object key: <key>`, at the byte offset of
         the repeated key's opening quote. The key appears as a JSON string
         literal (`json.quote`), so a control character in untrusted input
         reaches a log escaped.
      3. If the text repeats keys in more than one place, the error names
         the repeat with the smallest offset.
      4. A syntax error anywhere wins over a duplicate key, because the
         check runs after a full parse.
      5. The same key in different objects, nested or sibling, is allowed.
3. The document.
   1. `doc.root()` is the index of the top value, `0`.
   2. `doc.kind(i)` gives one of `"null"`, `"bool"`, `"number"`,
      `"string"`, `"list"`, `"object"`. Use the current language's best
      form for this (a union of empty structs, or a string), and document
      the choice.
   3. Typed reads return the value or a `JsonError` that names the kind
      found:
      1. `doc.bool(i) -> bool | JsonError`;
      2. `doc.string(i) -> str | JsonError`, unescaped;
      3. `doc.float(i) -> float64 | JsonError`;
      4. `doc.int(i) -> int | JsonError`, only for number text that is an
         exact integer in the `int` range (`3`, `-7`, `1e3` is not
         accepted);
      5. `doc.isNull(i) -> bool`.
   4. Containers:
      1. `doc.len(i) -> int` for a list or an object, `0` otherwise;
      2. `doc.items(i) -> List<int>`, the child node indices of a list, or
         of an object's values, in order;
      3. `doc.keys(i) -> List<str>` for an object;
      4. `doc.members(i) -> List<(str, int)>`, each member's decoded
         key and value node, in order, in one pass, for an object;
      5. `doc.memberIndex(i) -> Map<str, int>`, each decoded key to its
         last member's node, built in one pass when called;
      6. `doc.get(i, key: str) -> int | null`, the value node for `key`
         in an object (its last member, when the key repeats), `null` if
         absent or if `i` is not an object. It scans the object's members,
         so a loop of lookups over every key of a wide object is quadratic:
         use `members` or `memberIndex` there. Parse builds no index, so
         it costs nothing a program does not ask for.
   5. Path helpers for the common case, each `T | JsonError`, with `null`
      handled by the caller's check first:
      `doc.getString(i, key)`, `doc.getFloat(i, key)`, `doc.getInt(i,
      key)`, `doc.getBool(i, key)`. A missing key is a `JsonError` that
      names the key.
   6. `doc.text(i) -> str`: the exact source text of node `i`, for
      copying a sub-value into output unchanged.
4. Writing.
   1. `json.quote(s: str) -> str`: a JSON string literal. Escape
      `"`, `\`, and each control character below U+0020; use `\n`, `\r`,
      `\t`, `\b`, `\f` where they exist, `\u00xx`, in lower-case hex,
      otherwise. Non-ASCII text
      passes through as UTF-8. `json.encode<T>` writes strings the same
      way, so U+0008 and U+000C are `\b` and `\f`, never `\u0008` or
      `\u000c`: a byte-pinned format whose hand writer wrote the long form
      differs there and only there, and no option writes it until a format
      that holds those characters needs one.
      `json.quoteInto(s: str, mut out: Bytes)` appends
      `json.quote(s)`'s bytes to `out`, with no `str` made, for a writer
      that builds its output in a buffer.
   2. `json.number(x: float64) -> str | JsonError`: M24's shortest text,
      with an integral value printed without `.0` (`3`, not `3.0`). NaN and
      the infinities are a `JsonError`.
   3. `jsonWriter()`, a builder for one value:
      1. `mut w = json.jsonWriter()`;
      2. `now w.objectStart()`, `now w.listStart()`, `now w.end()`;
      3. `now w.key(k)`, then one value;
      4. `now w.string(s)`, `now w.int(n)`, `now w.float(x)`,
         `now w.bool(b)`, `now w.null()`, `now w.raw(text)` (text that is
         already JSON, such as `doc.text(i)`);
      5. `w.text()` gives the compact JSON (no spaces), with the commas
         and colons placed;
      6. `now w.rawValue(r)` writes a `json.Raw`: one whose proof still
         covers its bytes (item 15) is placed with no scan, any other as
         `raw` places its text;
      7. `json.jsonRawWriter()` is the same builder, which also proves
         what it writes: `w.finishRaw()` gives its text as a `json.Raw`
         ("Model rules", item 15).
   4. Misuse (a value where a key is due, `end` with nothing open, `text`
      with a container still open) is a `JsonError` from the call that
      misuses it, or from `text()`. Choose which and document it.

## Lossless edits: `json.edit`

`json.edit(text) -> Editor | JsonError` parses strict JSON, rejecting duplicate
decoded keys at every depth. An editor preserves the original text and queues
disjoint replacements; it never decodes/re-encodes unselected values.

```lsc
import lsc/json

fn prepend(text: str, value: str) -> str | json.JsonError | json.DecodeError:
  ed = json.edit(text)!
  existing = ed.get(json.codec<List<str>>(), ["sets"])!
  if existing.contains(value): return text
  changed = ed.insert(json.codec<str>(), ["sets"], 0, value)!
  changed.render()
```

Every editing operation returns a **new** `Editor | JsonError`: bind it and propagate
errors. Even `ed.setRaw(path, raw)!` as a standalone statement drops the successful
new editor: `!` handles errors, not assignment, and the compiler permits this.
Rendering the old editor then returns old bytes without an error. For a sequence:

```lsc
fn replaceCount(text: str) -> str | json.JsonError:
  let ed = json.edit(text)!
  now ed = ed.set(json.codec<int>(), ["count"], 2)!
  ed.render()
```

Alternatively bind a fresh name as in the examples above. Ignoring a failed
operation then rendering an earlier editor does not apply that operation.
Operations are pure, without IO or waits. File reads,
atomic writes, modes and Markdown fence extraction remain caller-owned.

| Method | Result / meaning |
| --- | --- |
| `node(path: List<str \| int>)` | Original `Doc` node index or `JsonError` |
| `get(codec: Codec<T>, path)` | Original typed `T`, `DecodeError` or `JsonError` |
| `set(codec, path, value)` / `setRaw(path, raw)` | Replace an existing value |
| `insert(codec, path, at, value)` / `insertRaw(path, at, raw)` | Insert an array element at `0..length` |
| `add(codec, path, key, value, before: str \| null)` / `addRaw(path, key, raw, before: str \| null)` | New object member before an original key; `before: null` appends |
| `remove(path)` | Remove a non-root value/member |
| `render()` | Complete text or `JsonError`, strictly rechecked before return |

Both `add` and `addRaw` require `before` explicitly: `null` appends, and a
string inserts before that original key. For example:

```lsc
fn appendCount(text: str) -> str | json.JsonError:
  ed = json.edit(text)!
  changed = ed.add(json.codec<int>(), [], "count", 1, before: null)!
  changed.render()
```

Use `before: "existing-key"` to insert before that key. Neither method declares
a default; the raw and typed calls have the same explicit placement contract.

`[]` addresses the root; a string step is a decoded object key and an integer
step a zero-based array index. Wrong kinds, missing keys and invalid indexes
fail. `ed.doc` is the original document for existing low-level Doc reads.
**All paths and reads refer to that original snapshot**, never pending edits.
Render then call `json.edit` again to address inserted values or shifted indexes.
Existing Doc/read APIs are unchanged.

Set replaces only the value span, preserving key spelling, colon trivia and
outer/root whitespace. Typed values use the existing codec's encoding; raw
values AND codec-produced text are strictly parsed at operation time and
keep internal bytes, with outer whitespace removed. Even `Raw.verbatim` must have unique keys here. An
identical-byte set renders unchanged but still conflicts with another write
to the same value; semantic equality is not inferred (`1.00` set to integer
1 becomes `1`, while unselected `1.00` stays exact).

Insertion copies the local original whitespace separator, not a guessed
indentation: before a child, insert `item,separator` at its start; append
`,separatoritem` at the last value end. The separator is whitespace after the
preceding comma; prepending uses the first inter-item comma if there are
at least two original children, otherwise opening-delimiter whitespace.
New object entries copy their anchor sibling's complete colon/trivia span
(last sibling for append), or use bare `:` for an empty object. Empty containers insert the item
immediately after the opening delimiter, preserving interior whitespace after
it: `[ ]` becomes `[item ]`. Existing closing whitespace and final newlines
are retained; no new newline is synthesized.

Removing first/middle items removes through the following item's start,
including following comma/trivia. Removing the last of several removes from
the preceding value's end through this value's end. Removing the sole item
removes just that item's span, retaining both surrounding whitespace runs:
`[ 1 ]` becomes `[  ]`. This is a deterministic local footprint, not a claim
of globally shortest diff or pretty formatting.

Overlapping footprints, two insertions at one byte, insertions strictly
inside a set replacement, insertions touching a deletion's closed boundaries,
changes under a replaced/removed ancestor, and two adds of the same decoded
key fail. Set endpoints permit insertion, deterministically before a
replacement at the same start or after one ending there. An original key cannot be added
even if queued for removal. Adjacent removals may conflict because they own
the same comma; use successive snapshots for such combinations. Disjoint
operations render identically in any order.

Errors use existing `JsonError {at,message,path}`; operation coordinates are
in the original source. Overlap conflicts point at the new footprint's start;
a duplicate added key points at its containing object. Missing `before` points
at the object with the requested missing-key path. Raw/codec text validation
coordinates are local to that replacement; codec-returned errors keep their own coordinates;
final-parse coordinates are in the rendered result.
Typed decode errors keep `DecodeError`. Existing parser nesting limit 512
applies to the combined output. There is no new size/edit-count cap. Memory
holds source, parsed nodes, queued spans and replacements, output and its
validation parse. Queuing can be quadratic in edit count; sibling/path
lookup scans containers. This is not a streaming or large-file performance
promise. Treat editor representation fields as implementation details, just
as Doc fields: public fields are not an adversarial in-process boundary.

Tests: `lsc test lib/json` (native editor and typed adapter contracts).

## Tests

1. A test program in `lib/json/tests/` with a table of cases, run by a
   Rust test in `tests/` through `lsc run`:
   1. accepted inputs: each JSON type, nesting, every escape, surrogate
      pairs, `-0`, `1E+2`, deep nesting at 512;
   2. refused inputs, each with its error text and byte offset: each
      forbidden form in Scope item 2.1, a lone surrogate, bad UTF-8, depth
      513, an unterminated string, a raw control character in a string;
   3. round trips: `parse`, then write the document back through
      `Writer` with `raw` and with typed values; the result parses to the
      same structure.
2. A Rust test that parses a 10 MB JSON lines file (generated by the
   test, one object per line with nested lists, strings with escapes, and
   floats), writes each line back, and checks the output against Rust's
   own reading of it (a minimal Rust reader in the test, or byte equality
   on a canonical input; the crate keeps no outside dependencies).
3. Record the 10 MB parse time in the PR. The target is under 1 second on
   the Mac mini.

## Implementation notes

1. `Doc` holds the source `str` and a `List` of node records: kind,
   byte start, byte end, and the index of the next sibling, so `items` and
   `get` skip a subtree in one step.
2. Strings unescape on read, not at parse time; the parse checks that
   each escape and each UTF-8 sequence is valid.
3. If a language gap blocks a clean design, write it down in this doc
   under "Language gaps", with the workaround used. Do not change `src/`
   in this PR; the gaps become language milestones.
4. Keep the PR under 100 changed files.

## Language gaps

1. Recursive value types were unavailable when L1 shipped; M26 added
   them since. `Doc` uses a flat tape of value records. Each record carries its source span, subtree end, child
   count, and optional object-key span. An explicit stack limits container
   nesting to 512 without recursive parser calls.
2. `null` is reserved in method declarations and after a dot. Write
   `now w.nullValue()` in place of `now w.null()`.
3. `json.JsonWriter` is a struct whose fields all have defaults, so
   `json.JsonWriter()` is an empty writer, as `json.jsonWriter()` is, and
   `json.JsonWriter` is the type used in annotations, as in
   `fn asset(mut w: json.JsonWriter)`. Other writer calls follow the
   specified API.
4. `str` already guarantees UTF-8, so malformed bytes cannot reach
   `parse(str)`. The additional `parseBytes(Bytes)` entry point checks
   UTF-8 and reports `JsonError` with the original byte offset. It rejects
   overlong encodings, encoded surrogates, truncated sequences, stray
   continuation bytes, and code points above U+10FFFF.
5. No Unicode-scalar constructor exists. Unescaping constructs UTF-8 bytes
   with `Bytes.fromU32Be`, slices the encoded bytes, then converts to
   `str`. No decoded strings are allocated during parsing.
6. The builtin float parser rejects plain integer text. `Doc.float`
   appends `.0` to an integer token before conversion. No integer-text
   parser exists; `Doc.int` accumulates negative digits with checked
   arithmetic, including the signed minimum.
7. Container fields cannot mutate in place. The writer moves each field
   into a mutable local, clears the field, changes the local, and restores
   it. Clearing the field avoids a copy-on-write alias on every append.
   Strings use the runtime's existing amortized append operation.
8. Fields and methods of public structs cannot be private. Treat `Doc`
   and `Writer` fields as implementation details; use their public
   operations to preserve their invariants.
9. Package hashes include nested test files and their lock files. A test
   package inside its dependency therefore cannot maintain a stable tree
   hash in its own lock. The Rust harness copies each test application
   outside `lib/json`, then generates its lock against the library. The
   fixture directories intentionally omit generated lock files.

## Implemented behavior and choices

1. The capability-free `lsc/json` package is version `0.2.0`. The compiler
   sources remain unchanged. Programs import it through a manifest path
   dependency named `json`, then run `lsc pkg lock` before their first build.
2. `Doc.kind` returns the six specified strings. Nodes include values
   only; object keys are spans attached to their value nodes. Duplicate
   keys remain in source order. `get` returns the last match, comparing
   keys after unescaping (as raw bytes since S1-20, below). Child
   traversal skips entire subtrees.
3. Parsing validates JSON syntax and Unicode escapes. It accepts the full
   JSON number grammar, even when a number exceeds machine ranges.
   `float` reports a range error for overflow to infinity; underflow follows
   M24. `int` accepts only integer tokens within signed 64-bit bounds;
   fractions and exponents fail even when mathematically integral.
4. Error offsets count bytes from zero. Missing input reports the input
   length. A lone surrogate reports its backslash; an incorrect low
   surrogate reports the second backslash. Typed errors point at the value
   and name its actual kind. Missing-key errors name the decoded key and
   point at the containing object.
5. Invalid node indices produce `"invalid"` from `kind`, empty text and
   collections, zero from `len`, false from `isNull`, and null from `get`.
   Typed reads return `JsonError` at zero. Valid indices come from `root`,
   `items`, or `get`.
6. Writer methods return unit and retain the first error. `text()` returns
   that `JsonError`, or reports an empty writer or an unfinished container.
   An unfinished writer can still receive values and finish. Stored errors
   remain permanent. Writer offsets count bytes of output before the error.
7. `raw` validates one complete JSON value and preserves its exact text,
   including whitespace. The writer's own separators contain no spaces.
   The combined depth of raw values and open writer containers cannot
   exceed 512. `quote` uses lower-case hexadecimal digits for control
   escapes, as serde_json, Python and Go do (uppercase in earlier
   releases), short escapes where defined, and unchanged non-ASCII UTF-8.
8. `number` uses M24's shortest finite representation and removes a trailing
   `.0`. Negative zero becomes `-0`. NaN and both infinities return
   `JsonError`. The writer applies the same conversion.
   `serdeNumber` gives a `float64` as serde_json writes it (`2.0`,
   `1e16`, `1e-7`; `typedFloatText`, ryu's `format64`).
9. The generated JSON-lines benchmark contains 10,485,761 bytes (10 MiB
   plus one byte), across 86,751 objects. Every object includes nested
   containers, escaped strings, non-ASCII text, and floats. Rust verifies
   the rewritten file byte-for-byte against the canonical input without
   adding dependencies. Table tests separately rebuild values with typed
   writer calls and compare the parsed structures.
10. On September 28, 2026, the Mac mini (Apple M5 Pro, 18 CPU cores,
    64 GB memory, arm64 macOS 27) parsed that file in **825 ms** in the final
    dedicated run. A second pass parsed and rewrote it through `Writer`
    in **2,230 ms**. An earlier dedicated parse took 520 ms. Both dedicated
    results meet the target of under one second. These timings exclude
    compilation, process startup, input reads, line splitting, and the
    final output write; they include document destruction. Both passes
    use `clock.nowMs()` and the default 64 MiB process budget. A
    run concurrent with full-crate tests took 1,288 ms to parse and
    2,604 ms to parse and rewrite. Timing is reported, not asserted, to
    avoid a load-dependent test failure. Reproduce a dedicated benchmark
    with `cargo test --release --test l1_json ten_mebibytes -- --nocapture`.
11. Release build, the JSON integration tests, Clippy with
    `--all-targets -- -D warnings`, Rust formatting, and LightScript
    formatting passed. An independent review also compared 1,004
    generated parser cases with Ruby's JSON reader and checked Unicode
    scalar boundaries through U+10FFFF.
12. Full-crate verification cannot pass in this sandbox: Unix-socket binds
    return `Operation not permitted` (`PermissionDenied`, OS error 1).
    The original golden fixtures `net-only-path.lsc` and `unix-sockets.lsc`
    consequently produce no output. A standalone Rust `UnixListener::bind`
    probe confirmed the host restriction. These fixtures do not import JSON.
    A continuation also encountered socket permission failures in `m11`,
    `m21_fix_programs`, `m8`, `m9_review`, `steady_proxy`, `steady_session`,
    and `steady_ssh`.
13. The existing unit test
    `runtime::m11_tests::full_arena_file_calls_return_owned_static_strings_without_allocating_or_killing`
    passed in the first full run, then hit its ten-second timeout during
    the continuation and an isolated rerun. Reproduce with
    `cargo test --release --lib full_arena_file_calls_return_owned_static_strings_without_allocating_or_killing`.
    This test exercises the unchanged compiler runtime directly. It needs
    compiler follow-up; this package does not modify that runtime.
14. After `cargo test --release` stopped at the golden socket fixtures,
    verification continued with `--no-fail-fast`. That continuation skipped
    the already-run `programs_print_expected_output` and
    `checked_entries_handle_aggregate_arguments_and_returns_larger_than_initial_segment`
    tests. The latter passed in the original run. All remaining targets
    completed; the JSON tests passed again. No existing test was edited,
    disabled, or changed to accept a different result.

## Strict duplicate keys (follow-up, Sep 28 2026)

1. `parseStrict` and `parseBytesStrict` run `parse` or `parseBytes`, then
   walk the tape once (`jsonRepeatedKeys`), and so does `json.decode<T>`,
   which tells each repeat. Each key is compared with its object's earlier
   keys by an FNV-1a hash of its bytes (an escaped key's decoded text's),
   and by its decoded text only where two hashes are equal; from an
   object's 32nd key through a map of hash to member too. No key but an
   escaped one is decoded, so the walk builds no string per key, which a
   `Map<str, int>` of decoded keys per object did: on a 7.26 MB text of
   400 `json.Raw` payloads, that walk was most of `json.decode<T>`'s time
   (Nov 25; tests: lib/json/rawfits.test.lsc, "jsonRepeatedKeys", which
   holds it to that map's answer).
2. The tape lists an outer object before its nested objects. An outer
   object can repeat a key later in the text than a nested repeat, so the
   walk keeps the repeat with the smallest offset. It stops scanning an
   object at keys past that offset.
3. `parse` is unchanged: duplicates stay allowed, and `get` finds the last
   one.
4. Test cases in `lib/json/tests/main.lsc`, `strictCases`: escaped
   duplicates, a nested repeat before an outer one and after it, the
   empty key, a syntax error after a duplicate, and distinct keys that
   differ in case or normalization.

## Defaults and optional reads (S1-20, Nov 2 2026)

The stdlib roadmap's batch S1-20 and the friction log's Compiler item 3:
`doc.getString(node, key) ?: ""` does not compile, because `?:` replaces
only `null` and `getString` gives `str | JsonError`. A large downstream project wrote
`value = doc.getString(...)` then `if value is str: value else: ""`
(or the same for `getInt` and `getBool`) 34 times in 24 files, many of
them helpers such as `field(doc, key, fallback)` in
`recordings/ingest/common.lsc` and `app/tools/engine.lsc`, and wrote
`optionalString`-style helpers for nullable fields
(`app/model/codecs.lsc`).

1. For each of `String`, `Int`, `Float` and `Bool`, beside `getX(i, key)`:
   1. `doc.getXOr(i, key, fallback) -> T` never fails. It gives
      `fallback` wherever `getX` gives a `JsonError` (a missing key, a
      value of another kind, an `Int` read of a number that is not an
      exact `int`, an `i` that is not an object or no node at all), and
      for JSON `null`. This is that project's helper's behavior exactly.
   2. `doc.optX(i, key) -> T | null | JsonError` gives `null` for a
      missing key or JSON `null`, and the `JsonError` that `getX` gives
      for a value of another kind. An `i` that is not an object is an
      error, `expected object, found <kind>`, where `get` would quietly
      give `null`. `doc.optX(i, key)! ?: fallback` gives a default and
      still refuses a value of the wrong kind.
2. The names follow the roadmap's convention C2: `getX` for a required
   value, `getXOr` for a default, `optX` for a nullable one. The fallback
   is a positional parameter, as in `getStringOr(i, key, fallback)`.
3. `get` used to decode every member's key into a new `str` on every
   lookup. It now compares the key's source bytes with the wanted key's
   bytes, stopping at the first byte that differs. Bytes before a key's
   first `\` are the key's own, so only a key that has an escape is
   decoded, and only once its unescaped prefix matches; an escape is never
   shorter than the text it stands for, so a raw key shorter than the
   wanted one is skipped at once. Duplicate keys still mean the last one
   wins, so the scan still visits every member.
4. Measured on the Mac mini under load from other builds (12,000 lines,
   22 keys each, 20 `getString` calls per line, 240,000 calls in all):
   native went from 1,018 to 2,320 ms down to 146 to 181 ms; node from
   10.1 to 13.8 s down to 3.2 to 6.5 s. Parsing is unchanged.
5. The checker names the new readers. For `v ?: fallback`, where `v` is a
   call of `getX` or `optX` on a type that also has `getXOr`, an error at
   that `?:` (a type mismatch, or `log` — originally `log.out` — of a union) gets a first
   `help:` line with the call rewritten with its own arguments, as in
   `doc.getStringOr(0, "k", "")` and `doc.optString(0, "k")! ?: ""`. An
   unknown method of `Doc` names `lsc doc json`.
6. Tests: `defaults`, `optionals` and `keyLookups` in
   `lib/json/tests/main.lsc`, run natively by `tests/l1_json.rs` and on
   node by `tests/node_packages.rs`; the checker's help lines in
   `tests/l1_json.rs`.

## Typed decode and encode (S1-21, Nov 3 2026)

Since Nov 5 2026, `json.decode<T>` gives a `json.DecodeError` with every
problem, and ignores a member that names no field: the next section. The
items below on its errors and on unknown fields describe S1-21 as built.

The stdlib roadmap's batch S1-21, on the interim ruling:
`json.decode<T>(text) -> T | JsonError` and
`json.encode<T>(value) -> str | JsonError`, written by the compiler,
with unknown fields refused and a `T | null` field allowed to be absent.
A large downstream project reads a struct from JSON by hand, with one `getString` or
`getInt` per field and one error check each.

1. Syntax. `json.decode<Config>(text)` is a method call with type
   arguments, `TypedMethodCall` in src/ast.rs. The parser takes `<` after
   `.name` as type arguments only when what follows has the shape of
   types (`type_expr`'s, with names a type could have: PascalCase, a
   builtin type's, or `module.Type`; an integer only as a range bound
   after `in`), a matching `>`, then `(` on the same line
   (`type_arguments_call_at`).
   1. Comparisons do not chain, so `a.b < C > (d)` was never an
      expression. Two comparisons in one argument list can look like a
      typed call, though. With an integer or a snake_case name between
      them they parse as before: `f(t.n < 3, 4 > (1))` and
      `f(t.n < limit, most > (1))` are two comparisons.
   2. With names that have a type's shape there, the parse changed:
      `f(t.n < MAX, LIMIT > (1))` built before S1-21 (with naming-lint
      warnings, as such value names are not snake_case) and is now a
      typed call of `n`. That is an error, `` `n` takes no type arguments
      ``, whose help says to put the first comparison in parentheses.
      The downstream project the review checked has no such call (review of S1-21).
   3. Only `encode` and `decode` of `lsc/json` take type arguments; on any
      other call they are an error that says to drop them. So
      `gpu.zeros<float32>(n)` (docs/g1-gpu.md) is now that error, not a
      chained comparison.
   4. `json.decode(text)` without a type is an error that names
      `json.decode<T>(text)`. `json.decode<P>` with no argument list, and
      `decode<P>(text)` after `import lsc/json.{decode}`, which both read
      as two comparisons, are errors that write the call out:
      `json.decode<T>(text)`.
2. Codecs. When `modules::link` meets a typed call on the module that is
   `lsc/json` (built in, or a manifest dependency of that name), it
   resolves `T` in the caller's module and asks src/json_codec.rs for its
   codec. That writes, as LightScript text, one decoder and one encoder
   for each type `T` holds, once per program, plus a `type` alias of each
   type's linked name; link parses the text and links it into the json
   module, so the codecs call the package's private helpers
   (`lib/json/typed.lsc`) and are checked, like any code, by the checker,
   then compiled by both back ends. The call becomes a call of the entry
   function. Nothing in the language changes for this: a codec is a
   function a person could have written.
3. Shapes.
   1. A struct is an object with one member per field, written in the
      struct's field order. Generic structs are written once per list of
      type arguments; a recursive struct's decoder calls itself.
   2. `List<T>` is a list; `Map<str, T>` an object, in the Map's
      order. A key of `str in a..b` must have a length in bytes in
      that range, else it is an error at the key (``$.toolong: expected a
      key of 1..5 bytes, found 7 bytes``). A Map keyed by anything else
      has no JSON form. A `str in a..b` value is the same, an error at
      the string. An open range, `str in a..`, bounds only the
      length's low end: the high end is a plain `str`'s, which the
      root's `@wire(max_bytes:)` or the caller's read bounds.
      `List<T> in a..b`, written after the `>`, is a list of `a` to `b`
      items, and `List<T> in a..` of at least `a`; any other count is an
      error at the list (``$.few: expected a list of 1..3 items, found 0
      items``), and the items are still read, for their problems. It
      holds beside an element's range: `List<int in 0..9> in 1..` refuses
      `[]` at the list and `[10]` at the item. Under `@wire(items:
      lenient)` a list whose count is out of range is refused whole, at
      the list, and so is one whose items that read, once the others are
      dropped, are fewer than `a` (``found 0 items that read``). The range
      is the JSON form's: the checker reads the type as `List<T>`, so
      `encode` writes the list the value holds, whatever its length.
      A field's default on a ranged list (the field's own or one nested
      in it, as `List<List<int> in 1..>`, and a parameter's too) is a list literal whose count is in the range, which the compiler checks (``the default of field
      `xs` has 0 items, outside the list's range 1..``); any other
      default, whose count is known only when the program runs, is a
      compile error, while `null`, or a value of another member as `"a"`
      for `List<T> in 1.. | str`, has no count to check. So decode of a missing member, and the schema's
      `default`, stay inside the range.
      `in` binds tighter than `|`: `List<T> in 1.. | null` is a nullable
      ranged list, as `str in 1.. | null` is a nullable ranged string.
   3. `T | null` is `T` or `null`. As S1-21 was built, any other union
      had no JSON form: a tagged form needed a decision on the tag's name
      and place, which the interim ruling did not make. Since Nov 5 2026 a union of
      structs is an object with a tag ("Tagged unions" below).
   4. Integers of each width, and range types: an integer token, no
      fraction or exponent (`3.0` and `3e0` are refused, as `doc.int`
      refuses them), in the type's range. Overflow is an error, never a
      wrap or a clamp. `-0` is 0 for the unsigned types. A range type's
      error names the range whatever failed, as in ``expected an int in
      0..100, found number 1.5``. An open range, `int in 0..`, ends at
      the type's largest value.
   5. `float64` takes any number in its finite range: `1e400` is an
      error. `float32` takes one that rounds to a finite `float32`. A
      number too small for the type rounds to 0 and keeps its sign:
      `1e-400` is `0` as a `float64`, `-1e-50` is `-0` as a `float32`.
      Encoding writes the shortest text that reads back as the same value
      (a `float32` as its own shortest text, `0.1`); NaN and the
      infinities are an error, since JSON has none.
   6. `Bytes` are a base64 string, RFC 4648 section 4, padded. Refusing
      Bytes would have pushed every caller to a `str` field and a second
      decode step; base64 is what JSON APIs use, and a `List<uint8>` field
      is still there for a list of numbers. lib/json writes and reads it
      with the builtins `b.base64()` and `Bytes.fromBase64(s)` (S2-10),
      and names no dependency. RC2 imported lib/base64 instead, which
      made every vendored lib/json need a lib/base64 beside it and moved
      every lock through lib/json (json-compat, Nov 3 2026); RC3 carried
      its own copy of that code (`typedBase64` and `typedUnbase64`), which
      the next release dropped for the builtins, with the same messages
      at the same offsets. `tests/json_typed/bytes.lsc` holds the codec
      to the builtins: random bytes of each length to 64 encode as
      `b.base64()` does, and each text `Bytes.fromBase64(s)` refuses is
      refused for the same reason at the same byte.
   7. Tuples, interfaces, type parameters, handles (`Task`, `Stream`,
      `Reader`, ...), `Set<T>` and the built-in error structs have no JSON
      form. A Stream's `Reader` is a struct of lsc's hidden `stream`
      module, so the codecs refuse the hidden modules' structs before
      they look at the program's: the error says ``field `r` of `S`:
      `Reader` has no JSON form: it is a handle``, and does not name the
      Reader's hidden field `stream` (review of RC2). A program's own
      struct named `Reader` has a JSON form as any struct does. A `Set<T>` is refused for now, since a JSON list may repeat an
      element: the help says to use `List<T>` and convert with `Set(list)`
      or `s.toList()`. Each is a compile error at the call, naming the
      field path to the type, as in ``field `x` of `P`: `int | str`
      has no JSON form``.
   8. A struct that holds a larger instance of itself, as
      `struct Grow<T>: kids: List<Grow<List<T>>>`, would need a codec for
      each of unboundedly many types. The call is refused with the
      checker's own message for such a struct (``struct `Grow` needs
      unbounded instances: `Grow<int>` holds `Grow<List<int>>` ``); the
      first version of S1-21 overflowed the compiler's stack on it.
4. Decoding.
   1. The text is read by `parse`, `decode(text)` being `json.parse(text)`
      and then `json.decodeDoc<T>(doc, 0)` (the same decoder, so the two
      cannot drift), and the nesting limit is `parse`'s 512. A repeated
      key follows the rule in item 4 of "Problems".
   2. A member that names no field is an error at the member's key
      (``unknown field "x": `Item` has `name`, `qty` and `note` ``). A
      missing field is an error at its object, except a `T | null` field,
      which is `null`.
5. Errors. `JsonError` keeps its own type, with a new `path` field;
   it does not become `ParseError`.
   1. `ParseError` is the error of `int.parse`, `float64.parse`, time and
      URL parsing, whose input has no tree for a path to walk, and its
      fields are fixed by the built-in. A downstream project matches
      `is json.JsonError` in hundreds of places, which keep working.
   2. `path` is a JSONPath (RFC 9535) from `$`: `.name` for a key that is
      a name, `["a b"]` for any other key, `[3]` for a list index.
   3. `at` is the failing value's byte offset: a key's for an unknown
      field, the object's for a missing one.
   4. A typed error's `message` starts with the path, as in
      `$.items[3].qty: expected an int in 0..100, found number 300`,
      because `main` prints only an error's message.
   5. The untyped API fills `path` too, computed only when an error is
      made: `parse` from the containers open at the error
      (`jsonPathAt`), the accessors and `jcs` from the node
      (`jsonPathOf`), and a `Writer` from its text so far. Their messages
      are unchanged.
   6. A node's path costs steps of its depth, not of its place in its
      list. Each tape node holds its parent's index and its own index
      there (`parent` and `slot`), and `jsonPathOf` walks up from the
      node. The first version of S1-21 walked down from the root through
      each list's earlier items, so code that uses an accessor's error as
      a fallback over a large list, as a downstream project's `textAt` and
      `stringField` helpers do, became quadratic: 80,000 `getStringOr`
      fallbacks on JSON null took 15.5 s natively, against 0.12 s before
      S1-21 (review of S1-21). Now 100,000 items, with 400,000 fallbacks
      and 300,000 errors, take about 0.3 s natively and 0.4 s on node.
      The two fields add two ints per node; parsing 12 MB took the same
      time before and after, within the noise of a shared machine.
   7. `getXOr` checks the value's kind by its tag and makes no error for
      JSON null or a value of another kind; only an `int` or `float`
      token that does not fit makes one, and drops it.
   8. A literal names `path`, as any struct literal names each field;
      `path: ""` is the path of an error with no document, as
      `number(x)` gives. RC2 made `path:` required, which broke
      trellis-evals' `apps/replay`, whose
      `json.JsonError(at: 0, message: m)` literals built with RC1
      (json-compat, Nov 3 2026). RC3 added `path: ""` itself, in
      `modules::link` and lsc's linker, to a literal of lsc/json's
      `JsonError` with no `path`, but only where the Rust lsc knew the package as
      lsc/json, so a copy given with `--dep json=<dir>` still needed it.
      The next release dropped that special case: a literal without
      `path` is the checker's missing-field error, whose help says what
      to write and that lsc-89a37e35's `lsc migrate` wrote it in code
      written before it was required, for any `JsonError` of a module
      named `json` (`check::is_json_error`), and lsc-89a37e35's
      `lsc migrate` added `path: ""` after the literal's last field
      (`fix::add_json_error_path`; `lsc fix` did until 2026-11-05)
      (docs/upgrading/2026-11.md, "Next release").
6. Encoding writes compact JSON, as `Writer` does, and fails only for a
   float that is not finite or nesting past 512, with the path of the
   value.
7. Back ends. The codecs are ordinary LightScript, so native and node run
   the same code; `tests/node_json_typed.rs` holds node to native's
   output byte for byte. Building the round trips natively found that an
   interpolation and a `uint64.add(n, checked)` in one program declared
   `llvm.uadd.with.overflow.i64` twice, in two spellings; codegen now
   spells both the same way.
8. lsc. Its parser reads the typed call (node `typed-method`), and its
   dump matches the Rust lsc's. Its linker writes the codecs as the Rust lsc does
   (compiler/lsc/json_codec.lsc, a port of src/json_codec.rs):
   `tests/compiler_lsc_codecs.rs` held `lsc ast --codecs`
   to `lsc ast --codecs`, byte for byte, for each program of
   `tests/json_typed/` and 20 typed calls at their edges, and runs the
   programs on node and, on x86_64 Linux, natively. `lsc expand` prints
   the codecs now ("The fingerprint, `lsc expand` and derived code's
   errors", below), and `lsc ast --codecs` names it.
9. Tests.
   1. `tests/json_typed.rs`: every shape and error case
      (`tests/json_typed/shapes.lsc`, `errors.lsc`), the compile errors
      and their help, a manifest dependency named `json`, and 200 round
      trips of random values (`round_trip.lsc`, a fixed generator): each
      value decodes back equal, re-encodes to the same text, reads with
      `parseStrict`, decodes without its `null` fields, and fails with a
      path when cut short or given an unknown field.
      1. `errors.lsc` tries each integer type one past each end, by an
         add and by a multiply that overflows, an unsigned one at `-1`,
         `-0` as a `uint128`, and each end of a range type. A `uint64`
         reader that wraps, or a `uint128` reader that takes `-1`, fails
         it.
      2. Comparisons in an argument list that still parse, and the one
         form that now reads as type arguments, with its help.
   2. `tests/node_json_typed.rs`: the same programs on node, whose
      output must be native's.
   3. `tests/json_typed/literals.lsc`: `JsonError` literals with
      `path`, through an alias and with `...e`, on both targets, and
      `lsc migrate` writing that file from one without `path`, which
      `lsc fix` leaves;
      `tests/compiler_lsc_n7/modules/json-error-literal` holds lsc's
      check and node module to the Rust lsc's for them. `bytes.lsc`: lib/json's
      `Bytes` against the base64 builtins, on both targets.
      `a_vendored_lib_json_needs_no_other_package` copies lib/json alone,
      locks a package through it and runs it on both targets.
   4. `pathCases` in `lib/json/tests/main.lsc`: the untyped API's paths.
   5. Speed: `tests/json_typed/fallbacks.lsc` reads 100,000 items with
      error fallbacks and `getXOr`; `tests/l1_json.rs` holds it under 5 s
      natively and `tests/node_json_typed.rs` under 10 s on node. With
      the first version's path walk it ran past 30 s.
10. Not yet, each refused or recorded with what to do instead.
    1. Field renames. A field reads and writes the JSON key of its own
       name, and there is no rename (such as a `json:` field attribute,
       which the json-serialization audit asked about). A camelCase key,
       as in a browser debugger's `webSocketDebuggerUrl`, needs a field of that
       name, which the naming lint warns on, as it asks for snake_case.
       Deferred: a rename needs a ruling on its syntax (an attribute, or a
       key map passed to `decode`), which the interim ruling did not make. Until then,
       read such a struct with the untyped `Doc` accessors, or accept the
       warning.
    2. Tuples, and Map keys other than `str`: refused with help (3.7
       above). Tagged unions are built ("Tagged unions" below).
    3. lsc writes the codecs (8 above), tagged unions and `Secret<T>`
       included, and field defaults too, byte for byte as the Rust lsc does
       (tests/compiler_lsc_codecs.rs), but stands aside at a bare `Reader`
       or `Writer`.

## Every problem, and unknown members ignored (Nov 5 2026)

The typed-decode-errors design (B1, B2, B4
in part, B5), for the serialization design's ignore-unknown-fields decision and
its Takeaway 3 (every problem, with a path): `json.decode<T>(text)` gives
`T | json.DecodeError`. `json.encode<T>` and the untyped API keep
`JsonError`.

1. Unknown members. A member that names no field is ignored, so a member
   that an API adds does not fail a program that reads it. A struct that
   should refuse them says `@wire(unknown: reject)`: each such member is
   then an `unknown_field` problem at its key, with the message S1-21
   gave (``$.sku: unknown field "sku": `Strict` has `name` ``). It holds
   for that struct's objects only, not for the structs it holds.
   `@wire(unknown: ignore)` writes the default out. The configurations
   of CI and the release bot say `reject` on each struct but the
   release bot's `RetiredSection`, so a misspelled key is still an error
   at start.
2. `DecodeError` has `message` (the first problem's, then `(and 2 more
   problems)`), `at` (the first problem's byte offset), `problems` (the
   first 100 in the order of the text, whatever order the decode finds
   them in, as a repeated key or a missing field at its object's start)
   and `more` (how many past those). A list of 10,000 bad items gives 100
   problems and `more: 9900`.
3. Each `Problem` has:
   1. `path`, a JSON Pointer (RFC 6901): `/items/0/qty`, `""` for the
      whole text, `~0` and `~1` for `~` and `/` in a key
      (`jsonPointerOf` in lib/json/location.lsc). RFC 9457 documents,
      JSON Schema output and the Catalog standard use it.
   2. `at`, the value's byte offset: a key's for an unknown member, the
      object's for a missing field. The problems are in this order, the
      order of the text.
   3. `code`: `invalid_json`, `duplicate_key`, `wrong_type`,
      `out_of_range` (a number, a length or a key length outside its
      type, or a union's tag that names no member), `invalid_format`
      (base64), `missing_field` or `unknown_field`; and a model's
      ("Model rules" below): `written_default` (`@wire(omit:)`),
      `partial_group` (`@wire(group:)`), `too_large` and `too_deep`
      (`@wire(max_bytes:)` and `max_depth:`) and `check_failed`
      (`@check`).
   4. `expected`, as `an int in 0..100` or `a base64 string` (`no field
      of this name` for an unknown member), and `got`, the JSON kind the
      text has there, as `doc.kind` names it: `null`, `bool`, `number`,
      `string`, `list` or `object`, never the value, so a problem cannot
      echo a password or a card number. That is the Catalog standard's
      `got` (lib/catalog_server). `got` is `""` for a missing or unknown
      field and for text that is not JSON.
   5. `message`, which starts with the JSONPath, as every lsc/json
      message does, and names no value either: `$.items[0].qty: expected
      an int in 0..100, found a number out of range`. S1-21's messages
      showed a number or a literal as written. A name in it, a member's,
      a field's JSON name or a tag value, has its control characters,
      `"` and `\` escaped as JSON escapes them, so no raw `\r` from a
      `@wire("...")` reaches a log.
4. A decode goes on past a problem: each reader adds what it found to a
   `TypedSink` and gives `TypedBad`, and the decoder that holds the value
   goes on with the next member or item, so one pass finds every
   problem. Text that is not JSON is one `invalid_json` problem, and
   nothing more is read. A repeated key is a `duplicate_key` problem at the
   repeat, by this rule (the language and standard-library teams, Nov 26 2026),
   which depends on what reads the object:
   1. A struct that opted into strict refusals, by `@wire(unknown:
      reject)` or `@wire(absent: reject)`, refuses every repeated key of
      its object, whether a field names it or not, as I-JSON (RFC 7493)
      and `parseStrict` do, and the decode goes on to find the rest
      (`typedObjectScan`, over `jsonRepeatsIn` in lib/json/parse.lsc). A
      lenient read of an `absent: reject` struct (`nested: lenient`,
      `read: lenient`) has no `absent: reject` to refuse by, so it is
      tolerant unless the struct also says `unknown: reject`.
   2. Any other struct is tolerant: it refuses a repeat of a key that
      names one of its fields, a problem at the second member, found as
      the member is read through a flag of its own that no `bad: absent`
      or `bad: null` set-aside resets, and stops reading that object (no
      more problems from it, a missing field included). It fails the
      decode even inside a `@wire(items: lenient)` item, which is dropped
      (an `item_dropped` warning) and whose repeat is told like a scan's. A repeated key that names no field is ignored like any
      unknown key, as `serde_json` ignores it, unless the struct has an
      `@extra` field, which refuses it (`duplicate_key`), or says
      `@wire(repeats: reject)`: then its first member that names no field
      scans the object once for any repeat, and each such member's value
      is scanned for repeats inside it; under `@wire(unknown: reject)` it
      is strict, so it is refused (item 1). In a tagged
      union, a tolerant member refuses a repeated tag member too.
   3. A `Map` refuses every repeated key, and so does each object in a
      `json.Raw` value, since neither has a field to read it by.
   4. An object that no reader above reads (a member no field names,
      except in a struct with an `@extra` field, which reads it as the
      field's `T` or scans it for a `json.Raw`; an unread member of a union
      whose tag names no struct) is not looked at,
      except under a member no field names of a struct that says
      `@wire(repeats: reject)`, whose value is scanned for repeats (an
      `absent: reject` struct with the label scans those values too; an
      `unknown: reject` one refuses the member itself).
   Two values for one key are read differently by different parsers, which
   is why strict structs, maps and raw values keep refusing them. A change
   from before: a tolerant struct no longer refuses a repeated key of an
   object it ignores or of a key it does not name (the upgrade entry
   docs/upgrading/next/json-duplicate-keys-by-struct.md).
5. `e.problemsJson()` gives the problems as the JSON array of an RFC 9457
   document's `problems` member: `[{"path", "code", "expected", "got"}]`,
   the Catalog standard's item shape, with no `got` when it is `""`.
   `e.status()` is the document's status: 400 when the text is not JSON
   (`invalid_json`, RFC 9110 section 15.5.1), else 422 (section
   15.5.21). A repeated key is JSON (RFC 8259 says names SHOULD be
   unique), so it is 422. The web framework (lib/web) writes the
   document, with `more` always.
6. The break is loud (AGENTS.md principles 3 and 4):
   1. `json.decode<T>(t)!` in a function whose return type holds
      `json.JsonError` but not `json.DecodeError`; `r is json.JsonError`
      on a decode's result, which can never be true (N24); and a case
      `| is json.JsonError:` there, which is unreachable. Each error has
      the help line ``json.decode<T>` gives `json.DecodeError`, with
      every problem, where it gave `json.JsonError`; it also ignores a
      member that names no field, unless the struct says
      `@wire(unknown: reject)` ``, and `lsc fix` rewrites each: the return
      type gains `| json.DecodeError`, and the test or case names
      `DecodeError`.
   2. Inside `if r is json.JsonError:`, `r` is the `DecodeError`, so its
      `message` and `at` check, and the test's error is the one reported
      (`decode_stand_in` in src/check/unions.rs). Else a field read in
      the block, code that cannot run, would be the first error, and
      `lsc fix` would not reach the test.
   3. What `lsc fix` leaves, each with help: a decode's result passed
      where a type that holds `JsonError` is expected, as a parameter
      (``write `json.DecodeError` where the expected type has
      `json.JsonError` ``), and `e.path`, which a `DecodeError` has
      only in its problems.
   4. What compiles unchanged and behaves differently: code that tests
      only `is T` and treats anything else as a failure now succeeds for
      text with extra members. The upgrade guide lists it.
   5. No consumer calls `json.decode<T>` (Nov 5: four downstream projects,
      catalog, trellis-evals, steady, trellis-os). In this
      repository, `lsc fix` rewrote the tests of CI, the release bot
      and the agent tools; the two bots' configurations say
      `@wire(unknown: reject)`.
7. `@wire` (B4) is checked by the Rust lsc (src/catalog.rs, `check_wire`) and lsc
   (compiler/lsc/catalog.lsc, `checkWire`) with the same messages. Built:
   1. On a struct, `unknown: ignore | reject` and `case: snake | camel`.
      `case: camel` names each field's member in camelCase: each `_`
      after the name's first character is dropped and the character after
      it made upper case, so `order_id` is `orderId`, `a__b` is `aB`, `_a`
      stays `_a`, `__a` is `_A`, and a trailing `_` goes. `snake`, the
      default, is the field's own name. `case:` names that struct's fields only, not those of the
      structs it holds.
   2. On a struct's field, its JSON name, as `@wire("displayName")`,
      which wins over the struct's `case:`. It is one string, and not
      empty. It may hold any character, a control character too, which
      the codec writes escaped. On an interface's field `@wire` is an
      error: an interface has no JSON form.
   3. The decoder and the encoder read and write each member by its JSON
      name, and a problem names it the same way: `$.orderId: missing
      field `orderId` of `Order``. The field's own name is not read.
   4. Two fields with one JSON name are a compile error at the second,
      which says to give one its own `@wire("...")`. Two fields of one
      name are the error for a field declared twice.
   5. `lsc catalog --serve` refuses a struct that gives a field a JSON
      name, since its own codec names each member by its field.
   6. A union's tag, `@wire(tag: "kind")`, and a member struct's tag
      value, `@wire("visa")`: "Tagged unions" below.
   7. On a struct, `secrets: omit` (the default) or `secrets: send`,
      whether `encode` writes the fields that hold a secret: "Secrets on
      the wire" below.

   `unknown: keep` is an error that points at `@extra` ("Members no field
   names" below), which keeps them. `@tag` stays reserved.
8. Absent fields (B6): a missing member takes its field's default (friction
   log, compiler 14; `lsc/fw-decls`), in a struct and in a tagged
   union's member. A `T | null` field with a default takes the default
   when its member is missing, and `null` when the member is `null`.
9. Tests: `tests/json_typed/errors.lsc` prints every problem of each
   case, with checks that each message is its problem's, and covers a
   text with six problems, `@wire(unknown: reject)`, the cap of 100 and
   `problemsJson`; `round_trip.lsc` checks that each cut-short text is
   `invalid_json` and that an extra member decodes to the same value;
   `code_for_the_old_decode_error_is_refused_and_lsc_fix_rewrites_it` in
   `tests/json_typed.rs` holds the errors, their help and the `lsc fix`
   rewrite; `tests/errors/wire-*.lsc` hold `@wire`'s errors for the Rust lsc and
   lsc.

## Members no field names: `@extra` (Dec 2 2026)

One field of a struct may be marked `@extra`: a `Map<str, T>` (any `T`
with a JSON form) or a `json.Raw` holding an object. It is how a struct
keeps the members it doesn't name (what `unknown: keep` was reserved
for), and how it writes members whose names are data: Notion's block
form names a member after the block's type, and a record a program
holds as text can be tagged with members of its own.

```lsc
// run: lsc run --dev main.lsc
import lsc/json

struct Block:
  object: str
  type: str
  @extra
  body: Map<str, json.Raw>

fn main[log]() -> null | json.JsonError | json.DecodeError:
  mut body = Map<str, json.Raw>()
  now body["paragraph"] = json.Raw.of("{\"rich_text\":[]}")!
  log(json.encode<Block>(Block(object: "block", type: "paragraph", body: body))!)
  b = json.decode<Block>("{\"object\":\"block\",\"type\":\"quote\",\"quote\":{}}")!
  log(b.body.has("quote"))
  null
```

1. Encode writes the field's entries as the struct's own members, at the
   field's place among the others, so the order of fields says whether
   they go in front of the named members or after them. An empty map or
   `{}` writes nothing. A `json.Raw` writes each member's value as its
   bytes, and its key as encode quotes one.
2. A key that equals a named member's JSON name (or, in a tagged union's
   member, the tag's) is an encode error, a `JsonError`, checked before
   any member is written, so the output never repeats a key; so is a
   `json.Raw` that is not one object within the depth left. So a struct
   with an `@extra` field can fail to encode, and its `json.encode` gives
   `str | JsonError`, never the plain `str` of a type that can't fail
   ("Which encodes can fail" below).
3. Decode puts every member the struct doesn't name into the field. In a
   `Map<str, T>`, a member whose value is not a `T` is a problem at its
   path, as a field of the wrong type is; `@wire(items: lenient)` on the
   field drops it with an `item_dropped` warning instead, as for any
   map. A `json.Raw` keeps each member's bytes, its key as encode quotes
   one. A tolerant struct refuses a second member of one name
   (`duplicate_key`), as it refuses a field's second member.
4. Compile errors: two `@extra` fields; `@extra` with `@wire(unknown:
   reject)`, which refuses the members it keeps; `@extra` in a `shape:
   array` struct, whose members are positions; `@extra` on a field of
   another type; `@wire("name")`, `omit:`, `group:` or `bad:` on the
   field, which is no member of its own; and `@extra` anywhere but on a
   struct's field.
5. `lsc schema` writes no property for the field: a `Map<str, T>` gives
   `additionalProperties` the schema of `T`, and a `json.Raw` leaves the
   other members open, as JSON Schema does by default.
6. `@extra` passes members through unchecked beyond JSON syntax: a
   `json.Raw` is one object with no repeated key, and its contents are not
   checked against any schema. `secrets:` applies to `Secret<T>` values
   only: an `@extra` field of `Map<str, Secret<T>>` is left out of encode
   unless the struct says `@wire(secrets: send)`, as any field that holds
   a secret is, while a plain `json.Raw`'s text is written as it is,
   whatever it holds.
7. `json.fields<T>()` lists no member for the field, and a host decoder
   (the engine's `JSON.parse` on node) does not read a struct that has
   one.
8. Tests: tests/json_typed.rs, `extra_writes_and_reads_the_members_no_field_names`
   (native) and tests/node_json_typed.rs, `extra_on_node`
   (tests/json_typed/model_extra.lsc); `extra_makes_encode_fallible`;
   tests/json_schema.rs, `an_extra_field_is_additional_properties`; and
   tests/errors/model-extra-*.lsc.

## Tagged unions (Nov 5 2026)

The typed-decode-errors design (B4), as the
serialization doc's "Unions on the wire" has it: a union of structs is an
object whose tag member names its struct, so `json.decode<T>` and
`json.encode<T>` take any union of structs.

```
@wire("visa")
struct Card:
  number: str

@wire(case: camel)
struct BankAccount:
  routing_number: str

struct Cash {}

@wire(tag: "kind")
type Payment = Card | BankAccount | Cash

// {"kind":"visa","number":"4242"}
// {"kind":"bank_account","routingNumber":"011"}
// {"kind":"cash"}
```

1. The tag. The member named by the union's `@wire(tag: "kind")`, else
   `type`, holds the struct's tag value: its `@wire("visa")`, else its
   name in snake_case without its module (`BankAccount` is
   `bank_account`, `HTTPError` is `http_error`, `Box<int>` is `box`).
   The struct's own members follow, by their JSON names (`@wire` names
   and `case:`).
2. Encode writes the tag first. Decode reads the tag wherever it is in
   the object, then reads the member it names from that object; the
   member's `@wire(unknown: reject)` does not count the tag.
3. A union may be a field, a `List<U>`, a `Map<str, U>`, `U | null`
   (decided: `null` or the object, at no extra cost) and the type at the
   top, as `json.decode<Payment>(text)`.
4. Problems, with B2's codes as Catalog's `decodeEnum` uses them, each at
   the tag's path (`/payment/kind`), with `expected` listing the values,
   as ``one of `visa`, `bank_account`, `cash` ``:
   1. no tag: `missing_field`, ``$.payment.kind: missing field `kind` of
      `Payment` ``;
   2. a tag that is not a string: `wrong_type`, ``found a number``;
   3. a string that names no member: `out_of_range`, ``found another
      string``, which never shows the string;
   4. a value that is not an object: `wrong_type` at the value, expecting
      `an object`.

   Once the tag names a member, its problems are those of any struct of
   that type, collected with the rest. With no member named, the
   object's other members are not read.
5. A union that holds a union, as `type Tender = Payment | Voucher`,
   has its members flat (`Card`, `BankAccount`, `Cash`, `Voucher`). Each
   union that gives `@wire(tag:)` gives its tag, and those must agree, so
   that a member reads the same in each; else the call is an error that
   names both (``` `Payment | Wrapped` has two tags: `Payment` gives
   "kind", and `Wrapped` gives "type" ```). A union that gives no tag, as
   `type MaybePayment = Payment | null` or `json.decode<Voucher | Cash>`
   written in place, takes the tag of the unions it holds, or `type` when
   none gives one. So a nullable alias of a tagged union needs no tag of
   its own.
6. Generic unions. A type alias takes no type parameters, so a generic
   union is written in place, as `Box<int> | Cash`, or reached through a
   generic struct's field, as `Page<Payment>`. A member that is an
   instance of a generic struct has the struct's tag value, so two
   instances of one struct in one union, as `Box<int> | Box<str>`,
   have one tag value and are refused.
7. Refused at the call, each with what to write instead: a member that
   is not a struct (`int | Card`: "put `int` in a struct of its own, as
   a member of the union"), two members with one tag value, a tag that a
   member's field also has as its JSON name, and two tags that disagree
   (item 5).
8. Checked where it is declared: a union with `@wire(tag:)` is checked by
   the Rust lsc and lsc (src/catalog.rs `check_wire_union`,
   compiler/lsc/catalog.lsc `checkWireUnion`) with the same messages at
   the same member: each member is a struct, `null` or another union
   whose tag, its own or the one it takes, is the same (the call checks
   the unions further in); no two members have one tag value; no member
   has a field whose JSON name is the tag; and there are two members or
   more besides `null`, each counted once through aliases, since a tag on
   one member would be silently unused. A `Secret<T>` is no member: its
   object would hold no tag. A union's tag is its own, else the tag of
   the first union it holds that gives one, else `type`, as the codec
   reads it; so a union with no `@wire` that holds a union with a tag is
   checked too (`check_held_tags`, `checkHeldTags`): each union it holds
   has its tag, in both directions.
   `@wire` on a union takes only `tag:`, a string that is not empty;
   `@wire(tag:)` anywhere else, and a struct's tag value that is not one
   string that is not empty, are errors. `@tag` is an error that points
   at `@wire(tag:)`. A union without `@wire(tag:)` that holds no
   tagged union is checked at its call only, so a union a program never
   encodes, such as `Box<int> | Box<str>`, compiles as before.
9. `@wire("visa")` on a struct that no union holds is allowed, and
   means nothing there: the tag value belongs to the struct, so a library
   can name it for the unions its importers declare, and the struct
   encodes alone with no tag. An error would need every union of the
   program, and would refuse such a library built alone.
10. An enum, a union of structs with no fields, is an object with a tag
    too (`{"kind":"cash"}`), as the serialization doc has every union of
    structs. Catalog `--serve` serves an enum as its member's name
    (`"Cash"`, docs/c0-catalog.md), but one whose union has
    `@wire(tag:)` or whose member has a tag value, through an alias of
    the enum too, as `json.encode` writes it, so the two agree; it serves no other union but `T | null`.
    Follow-up: one wire form of an enum for both, with no `@wire` too.
11. Nothing that compiled before changes: such a union was refused at
    the call, and `@wire(tag:)` and a struct's `@wire("...")` were errors
    that said they were not built. So there is no upgrade-guide entry.
    The messages for `@wire` with no argument or an unknown label on a
    struct, and on a fn or an alias, now name the new forms.
12. Tests: `tests/json_typed/unions.lsc` decodes, encodes and round-trips
    each form above and prints every problem kind, natively
    (`tests/json_typed.rs`) and on node (`tests/node_json_typed.rs`);
    `a_union_without_a_json_form_is_refused_at_the_call` holds the
    refusals at the call, and
    `a_union_from_another_module_has_its_members_names` a union of
    another module; `tests/errors/wire-tag-*.lsc`, `wire-on-union*.lsc`
    and `tag-annotation.lsc` hold the declaration's errors for the Rust lsc and
    lsc, and `tests/programs/wire-annotations.lsc` the forms both
    accept; `tests/catalog/serve/test_serve.lsc` holds `--serve`'s refusal.

## Cases (Nov 6 2026)

A case of `type Effect = .read | .write` (trailing-blocks design, section 6, item 5) is its name, a JSON
string, never the number its holder keeps, so reordering the cases never
changes stored data.

```lsc
type Effect = .read | .write

struct Op:
  path: str
  effect: Effect

// {"path":"/a","effect":"write"}
```

1. A case may be a field, a `List<T>`, a `Map<str, T>`'s value,
   `T | null` and the type at the top, as `json.decode<Effect>(text)`.
2. Decode reads a string that names a case of the type. A value that is
   not a string is `wrong_type`, and another string `out_of_range`,
   ``found another string``, which never shows the string, as for a
   union's tag; each expects ``one of `read`, `write` ``. The codec
   checks the name, then builds the case from its number, which no
   program can read (lib/json's `typedCase`).
3. A union of types of cases, `type Either = Effect | Access`, is a
   name too, which says the type. Where two of them share a JSON name,
   the union has no JSON form: `.read` of `Effect` and of `Access`
   would read back as one, so the error says to rename one case or put
   each type in a struct field of its own. Where the shared name comes
   from a `@wire`, as with `.pr_merged @wire("pr-merged")` and
   `.x @wire("pr-merged")`, the error names that JSON name and says to
   give one case another `@wire` name too.
4. A union that mixes cases with other types, `Circle | .empty`, has no
   JSON form yet, and neither has a Map keyed by a case, as for any key
   that is not a `str`: the help says to convert each key with
   `.text()`.

### A case's JSON name: `@wire("...")` (Dec 3 2026)

A case whose JSON value is not a case name, as a model's reply enum
`pr-merged` or `missing top item`, says its JSON name after it:

```lsc
type Status = .open | .pr_merged @wire("pr-merged") | .closed

type Reason = (
  .missing_top_item @wire("missing top item")
  | .stale
)

// json.encode<Status>(.pr_merged) is "pr-merged"
```

1. Encode writes the JSON name; decode reads it, and only it: the
   case's own name, `"pr_merged"`, is `out_of_range` like any other
   string the type lacks, and `expected` lists the JSON names, ``one of
   `open`, `pr-merged`, `closed` ``. A case with no `@wire` is its own
   name, as before. This holds wherever a case travels (a field, a
   `List`, a `Map`'s values, `T | null`, the top, a union of types of
   cases, whose names must differ by their JSON names) and in
   `json.Codec<T>`, on native and node, and `lsc schema` lists the JSON
   names in the `enum`. `x.text()` still gives the case's own name, and
   `T.parse(s)` likewise matches only the declared case name (`x.text()`),
   never `@wire`, while `json.decode<T>` reads `@wire`.
2. The annotation goes after the case, on its line, in the one-line
   form and after any `|` of the multi-line one. It is `@wire` with one
   string: any other annotation or argument is a compile error, as are
   two cases with one JSON name and a JSON name that is another case's
   own name, which would read as either.
3. The parser keeps the name on the case's node (`Parser.caseWire`,
   `caseWiresDistinct`); `declareCases` (cases.lsc) puts the cases' JSON
   names, where any case gives one, on the holder's field, which the
   codecs read as `CodecStruct.case_wires` (`holderWires`). A type with
   no `@wire` has none, so its codecs are the same code as before.
   Tests: `tests/json_typed.rs`, `a_case_wire_name_is_its_json_name`
   and `a_case_wire_name_of_another_module_is_its_json_name`; node in
   `tests/node_json_typed.rs`, `case_wire_names_on_node`; the schema in
   `tests/json_schema.rs`, `a_case_wire_name_is_in_the_schema_enum`;
   the errors in `tests/errors/case-wire-*.lsc`.

## JSON Schema: `lsc schema` (Nov 5 2026)

The typed-decode-errors design, "What
lands", step 5: `lsc schema` writes the JSON Schema (2020-12) of each
type that a program passes to `json.decode<T>` or `json.encode<T>`, as a
LightScript module of functions, the form lib/web's `web.Op` takes for
its `input_schema` and `output_schema`.

```sh
lsc schema app/ -o app/schemas.lsc   # write the module beside the program
lsc schema app/                      # print it
lsc schema notes/ --type Note --type "List<models.Tag>"   # a library's types
```

```lsc
# Generated by `lsc schema` (docs/l1-json.md, "JSON Schema"); do not edit.
...
# `NewNote`
pub fn newNoteSchema() -> str:
  "{\"type\":\"object\",\"properties\":{\"title\":{\"type\":\"string\"},...},\"required\":[\"title\",\"body\"]}"
```

1. Which types. Each type that the program's own
   code, any module of the root package, passes to `json.decode<T>` or
   `json.encode<T>`, once, in the order the program first names it. A
   dependency's calls are its own business and are left out. So the
   module follows the code with no list to keep: a handler that decodes a
   new type gets its schema at the next `lsc schema`.
   1. `--type <T>`, given once or more, names the
      types instead, in that order, for a library that decodes none
      itself or a type the program does not decode. With it the module
      holds those types only. `T` is written as the root module writes
      it: `Note`, `List<models.Tag>`, `"int in 0..10"`,
      `"Secret<str> | null"`; a module by the name its import binds
      (`router.Request` for `http/router`) or its path as messages show
      it, and a dependency by the name the program gives it. A type that
      is not one, a module the program does not have, and a type with no
      JSON form are errors that name the `--type`.
2. The module. One `pub fn <name>Schema() -> str` per type, with
   a `#` comment that names the type as written. The name is the type's
   words as the program writes it, in lowerCamel: `Note` is
   `noteSchema`, `List<Note>` `listNoteSchema`, `Note | null`
   `noteOrNullSchema`, `int in 0..10` `intIn0To10Schema`, and
   `models.Item` `modelsItemSchema`, with its module's path. A struct is
   named by its own type, whatever alias the program wrote (`type A =
   Note` is `noteSchema`), and its name in `$defs` is the same words
   (`ModelsItem`); a tagged union and any other type are named as written
   (`type Payment = Card | Cash` is `paymentSchema` and `Payment` in
   `$defs`, `Card | Cash` written out `cardOrCashSchema` and
   `CardOrCash`; `type Ids = List<int>` is `idsSchema`, and `List<int>`
   written out is `listIntSchema` too). One name of one type is one
   function, however often the program names it. So a name means one
   type and does not rest on the order of the code: adding a type never
   moves a name to another. Two types that would take one name, as
   `List<Item>` and a struct `ListItem`, or `Card | Cash` and a struct
   `CardOrCash`, are an error that says to rename one.
3. Where it goes. `-o <file.lsc>` writes the module; without it,
   `lsc schema` prints it. Beside the program's sources, its functions
   are the root module's own; in a directory of its own, `import` it. `-o`
   writes over a file only when its first line is the module's, so it
   never replaces a file of yours; it writes the whole module beside the
   file and renames it over it, and leaves a file that already holds the
   same text alone. `lsc schema` links the program and checks its
   annotations, as `lsc catalog --serve` does, but does not type-check
   it, so a module beside the program's sources can be written after the
   program first calls its functions. A module in a directory of its own
   must exist before `import` finds it: write it first. A program built
   with `--target node --main` exports nothing, so its schemas go in a
   directory of their own, as examples/web-notes/schemas/ does: beside
   its sources, their `pub fn`s would be exports.
4. What a schema says, from the shapes the decoder is written from
   (src/json_codec/schema.rs). The checks that lib/json/typed.lsc makes
   at run time (padded base64, the `float32` edge, lengths in bytes) are
   followed by hand there, and `tests/json_schema.rs` holds the two to
   each other:
   1. A struct is an `object` with a property per field, by its JSON name
      (`@wire`), and `required` for each field that is not `T | null` and
      has no default. A field's default is its `default`, as the JSON
      that `json.encode` writes of it: a number, a string, a bool,
      `null`, `[]` or `{}`, a constant's value too.
      `additionalProperties: false` only under `@wire(unknown: reject)`:
      decode ignores an unknown member otherwise, so the schema must not
      refuse one.
   2. The type a function names is written in place; each struct and
      each tagged union it holds is a `$ref` to `$defs`, as
      `#/$defs/Item`, which a recursive type needs. A name in `$defs` is
      the same in every function of the module.
   3. Integers: `integer`, with the type's bounds, narrowed by a range
      type's: `uint8` is `minimum` 0 and `maximum` 255, `int in 0..100`
      0 and 100, and `int in 0..` 0 and `int`'s largest. A `float32` is a `number` with `exclusiveMinimum` and
      `exclusiveMaximum` ±3.4028235677973366e38, where a number starts to
      round past the largest `float32`; a `float64` a `number`.
   4. `T | null` adds `"null"` to the type, as `{"type":["integer",
      "null"]}`, or is `anyOf` a `$ref` and `{"type":"null"}`.
      `List<T>` is an `array` with `items`, then `minItems` a where a is
      above 0 and `maxItems` b for `List<T> in a..b` (no `maxItems` for
      `List<T> in a..`), and `Map<str, V>` an
      `object` with `additionalProperties` (and `propertyNames` for a key
      of `str in a..b`). `Bytes` is a `string` with `contentEncoding`
      `base64` and the `pattern` of padded base64.
   5. A tagged union ("Tagged unions" above) is `oneOf`
      its members, in order. Each is an `object` whose first property is
      the tag, `{"const":"<tag value>"}`, and required, then the member
      struct's own properties, as the struct has them; a member's
      `@wire(unknown: reject)` does not count the tag, as decode's does
      not. The tags differ, so at most one member matches. `| null` adds
      `{"type":"null"}` as one more member.
   6. A `Secret<T>` ("Secrets on the wire" below) is
      `T`'s schema. A field that holds one, where `json.encode` leaves it
      out (`Secret<T>`, or a `List`, `Map` or `| null` of one), says
      `"writeOnly": true`, unless its struct says `@wire(secrets: send)`,
      and so does a type that holds one at the top, which `encode`
      refuses. `writeOnly` checks nothing: such a field is still
      `required` where it is not `T | null`, as decode has it. So a
      value that `encode` writes, with the secret left out, matches only
      for a reader that takes `required` of a `writeOnly` property as the
      request's alone, as OpenAPI 3.0 did. OpenAPI 3.1 and JSON Schema
      2020-12 leave `writeOnly` a note, so a strict validator of a
      response refuses it (decided: the schema is what decode takes; a
      schema of what encode writes is a follow-up).
   7. A `///` doc comment is a `description`: a
      struct's on its object, a field's on its property, a member
      struct's on its member of a union, and a type alias's on a union
      or on a function's type that it names, unless it names a struct or
      union, or a `| null` or secret of one, that has its own
      (`type MaybeNote = Note | null` takes
      `Note`'s): an object has one `description`. An alias of a struct
      alone is the struct's function (`noteSchema` for `type A = Note`),
      so the alias's comment is not used. The text is the comment's
      lines, joined by newlines, without the blank lines around them.
5. Where JSON Schema has no word for a rule, the schema takes every text
   that decode takes, and a few that decode refuses, never the other
   way, so a client that checks a request first never refuses one the
   server takes. Two exceptions are run-time schemas, `json.schema<T>()`
   written in place (next section): `inline: true` and `strict:` write a
   struct that is read leniently in its strict form, and `strict: ...`,
   for a model's structured outputs, also requires every member,
   defaulted ones too. Both are by design: the provider is the checker in
   front, and what it makes the model write decodes, apart from an enum
   value's capitalization, which Anthropic does not guarantee. A tool
   input's mode (`input:`, not built yet) will be another.
   `tests/json_schema.rs` has an example of each:
   1. `1.0` and `1e1` are integers to JSON Schema; decode takes only an
      integer token.
   2. `str in a..b` counts bytes, while `minLength` and `maxLength`
      count characters, one to four bytes each in UTF-8: the schema says
      `maxLength` b and `minLength` a/4 rounded up, which is a for 0 and
      1. So `str in 4..8` has `minLength` 1, and takes `"abc"`, which
      decode refuses; the upper bound holds text in ASCII exactly. An
      open range, `str in a..`, has `minLength` alone: no
      `maxLength`, as a plain `str` has none.
   3. Base64 whose unused bits are not zero, which `Bytes.fromBase64`
      refuses.
   4. A repeated key, which decode refuses in a strict struct, a map, a
      raw value and, for a field it names, a tolerant struct (item 4 of
      "Problems"), and a JSON Schema validator never sees.
   5. A number past the `float64` range, as `1e400`, which I-JSON rules
      out of interoperable JSON: a bound there would read as infinity.
   6. Arrays and objects nested deeper than 512, which lib/json's parser
      refuses, as a long chain of a recursive struct.
   7. A lone surrogate escape, as `"\ud800"`, which the parser refuses
      and a validator, like the repeated key, never sees.
   8. A `@wire(bad: absent)` member whose value is of another JSON type,
      or a `@wire(bad: null)` member written
      as `null`, which decode reads as absent with a warning: its
      schema keeps the field's type, so a validator refuses what decode
      sets aside, as it does an item `@wire(items: lenient)` drops.
6. Not yet:
   1. A field whose default is a struct's literal, as `tls: Tls =
      Tls()`, gets no `default` keyword yet: its JSON is the whole
      struct that the literal builds. A field that holds a `Secret`
      never gets one, since anyone may read a schema. Either is still
      left out of `required`, since decode fills it when it is absent
      (B6).
   2. A `title`: a struct's name in `$defs` names it already, and a doc
      comment's first line is its `description`'s.
   3. OpenAPI 3.1: lib/web writes it from its routes and these
      functions, as the serialization doc has it ("the routes are its
      job"), so `lsc schema` takes no `--openapi`. A `$ref` to `#/$defs`
      inside an OpenAPI document resolves against the document, so
      lib/web moves each schema's `$defs` to `components/schemas` and
      rewrites each `$ref` (docs/l10-web.md, "Schemas");
      the names are the same across the module, so the entries merge.
7. `lsc catalog --serve` writes each `Field`'s schema with the same
   writer (src/json_schema.rs), with the same text as before, except that
   an argument or a result of an enum that may be null lists `null` in
   its `enum`, as its decoder takes, and a control character other than
   `\n`, `\t` and `\r` in a string it writes into its module is a
   `\u{..}` escape rather than a space.
8. Tests: `tests/json_schema.rs`. `tests/json_schema/mixed/` is a
   program with a mix of shapes, and `tests/json_schema/tagged/` one with
   tagged unions (a recursive one among them), secrets sent and not, and
   doc comments; the `schemas.lsc` of each is the module `lsc schema`
   writes for it, checked as a golden file (`LSC_WRITE_SCHEMA_GOLDEN=1`
   rewrites it). Each program prints each schema, which must be JSON;
   decodes its examples (70 and 40) and prints each verdict, which a
   small validator of the keywords lsc writes holds to the schema's; and
   encodes a few values, which the schema must take, with a missing
   `writeOnly` property allowed, as OpenAPI 3.0 had it (item 4.6).
   Others: `-o` and the file it will not replace, the refusals, a
   dependency's calls left out, `--type`, and
   examples/web-notes/schemas/schemas.lsc, which must be what `lsc
   schema` writes for the example now.
9. lsc has the command too (compiler/lsc/schema.lsc): a
   port of src/json_codec/schema.rs over the shapes lsc's codec writer
   (compiler/lsc/json_codec.lsc) interns, with `--type`, the doc
   comments' descriptions, tagged unions' `oneOf` and secrets'
   `writeOnly`, and the same output, refusals and exit
   statuses. `tests/compiler_lsc_schema.rs` holds it, and `lsc
   sources`, to the Rust lsc for every program and package directory, each other
   file that passes a type to `json.decode` or `json.encode`, `-o`,
   `--type`, and each refusal. lsc stands aside where its checker or
   codec writer does, at a spread it does not copy, and at a field
   default whose `default` it does not write as the Rust lsc does yet, as a float
   the Rust lsc writes in another form (`schemaDefaultAside`). It also
   stands aside at `--test-gpu-max-length`. `schema` loads the
   program for the native target, so a source whose name marks another
   target, as `main.dom.lsc`, is no stand-aside but the Rust lsc's error on
   standard error, `` error: `main.dom.lsc` builds for target `dom` only,
   and this build is for target `native`: build it with `--target dom` ``,
   status 1, as the Rust lsc gave. `sources` takes `--target`
   and `--callable` and lists such a file's build.
   A stand-aside of `schema` writes its reason on standard error and
   nothing on standard output, as one of `sources` does (below).
   `sources` in more than one folder is no stand-aside any more: the
   sources are one program, as `lsc check` loads them (the root is their
   common folder, whose deps.lsc counts; a deps.lsc in another source folder
   is refused, as `check` refuses it), and the list is what
   a combined build reads. A stand-aside of `sources` writes its reason on
   standard error and nothing on standard output, which is only the list.

## An explicit field-coverage relationship (Dec 14 2026)

Prefer importing the producer's type (or an alias) over copying its declaration.
When two JSON object structs really must be declared separately, bind their
**direct field names** explicitly:

```lsc
fn checkProtocolCoverage():
  json.assertFieldsCovered<SendAttribution, RequestAttribution>()
```

Compilation refuses if `RequestAttribution` is missing any declared JSON field
of `SendAttribution`, including nullable and defaulted fields. It checks even
when `checkProtocolCoverage` is never called. The call takes two concrete types,
no values, returns `null`, and does no runtime scanning. Aliases, instantiated
generic structs, imported types, `@wire("name")` and `@wire(case: camel)` use the
same resolved field names as typed JSON. Extra named projection fields are fine;
order does not matter. Array-shaped structs, nonstructs and an `@extra` bag on
either side are refused: a dynamic bag is not proof of declared field coverage.

This is **not schema equality, type compatibility or value preservation**. A
same-named field of another type passes. Omit/default/check/group/read policies
are not compared. Only the root's declared names count (including fields holding
secrets, whether or not an encoder sends them). Nested projections need their
own assertion; recursive models get no recursive compatibility claim, and union
exhaustiveness remains the ordinary union check. An intentional subset must not
assert full coverage. There is no automatic relationship between unrelated
structs and no claim that conversion code uses the projection you named.

## A type's JSON Schema at run time: `json.schema<T>()` (Dec 3 2026)

A program that sends a model the schema of the reply it
decodes gets it from the reply's type, so the two can't drift:

```lsc
import lsc/json

type Verdict = .approve | .block

struct Finding:
  path: str
  line: int
  problem: str

struct Review:
  verdict: Verdict
  summary: str
  findings: List<Finding>

schema = json.schema<Review>(strict: anthropic)   // a json.Raw
```

1. What it gives. A `json.Raw` that carries its proof (it encodes with no
   scan), made when the program is linked, as `json.fields<T>()` is: no
   reflection at run time. `.text()` gives the `str`. In a request struct,
   a `json.Raw` member goes as it is. A type with no call compiles to the
   same code as before.
2. No option: `lsc schema`'s text for `T`, byte for byte ("JSON Schema"
   above), `$defs` and all.
3. `inline: true`: in place. Every struct and tagged union is written
   where it is used, with no `$defs` and no `$ref`; members come in
   declared order; each object's keywords come as `type`,
   `additionalProperties`, `required`, `properties` (then `description`
   and the field's own keywords such as `default`), the order of the
   hand-written schema trees the programs moving onto this wrote.
   `additionalProperties: false` only under `@wire(unknown: reject)`, as
   `lsc schema` writes it, and an `@extra` `Map<str, T>` field is
   `additionalProperties: <T's schema>`. An integer has `minimum` and
   `maximum` only where a range type states them (`int in 0..100`; `int in
   0..` has `minimum` alone) or a sized integer has its width (`uint8`):
   a plain `int`'s ±2^63 tells a model nothing. A field's default is its
   `default`, its `///` comment its `description`. A `| null` struct is
   `"type":["object","null"]`. A struct read leniently is written in its
   strict form, the form a model should write. A type that holds itself
   is a compile error at the call naming the type: in place, it would read
   "any object" where it recurses. So is a schema of more than 50,000
   schemas written in place (each schema object, such as a struct, a
   field's type, a list's items or a map's values; a union counts once,
   its members by their fields), here and under
   `strict:`: a type is written again at each place
   it is used, so a few types that each use the next in several fields
   multiply (six structs of ten fields of the next are 211,111). The count
   is checked as the schema is written, so the build stops at the bound
   rather than writing the whole text first; `lsc schema`'s text, with no
   option, writes each type once in `$defs` and has no such bound.
4. `strict: anthropic` or `strict: openai`: in place, as `inline: true`
   writes (so `inline: true` beside it changes nothing), for that
   provider's structured outputs (the Claude API's
   `output_config.format`, OpenAI's Responses API with `strict: true`).
   Every object says `additionalProperties: false`; every member is in
   `required` (a `T | null` member keeps `null` in its type); no
   `default` is written. So the schema is stricter than decode, which
   still reads what the model writes (item 5 of "JSON Schema" names this
   exception). Anthropic's structured outputs do not promise an enum
   value's capitalization, while decode of a case type is exact, so under
   `strict: anthropic` a reply may write `"Approve"` for `.approve` and
   fail decode as `out_of_range` at that path; the caller may retry.
   1. A narrowing keyword the provider doesn't take goes in the field's
      `description`, after a `///` comment it has, in parentheses, and
      decode still enforces the full type. Anthropic takes none of
      `minimum`, `maximum`, `minLength` and `maxLength`, and `minItems`
      only as 0 or 1; OpenAI takes `minimum`, `maximum`, `minItems` and
      `maxItems` but not `minLength` and `maxLength`. So under `strict:
      anthropic`, `score: int in 0..100` with `/// From 0 to 100.` is
      `{"type":"integer","description":"From 0 to 100. (an integer from
      0 to 100)"}`, `List<str> in 1..` keeps `"minItems":1`, and `List<str>
      in 2..4` is `"description":"a list of 2 to 4 items"`; under either,
      `str in 1..280` is `"description":"a string of 1 to 280 bytes of
      UTF-8"` (decode counts bytes). A reply that breaks a carried bound
      is taken by the provider and refused by decode as `out_of_range` at
      its path, after the request was paid for; a re-ask is the caller's
      choice.
   2. A compile error at the call, naming the shape: a root that is not a
      struct (both take only an object at the root), a `Map`, an `@extra`
      field, a `json.Raw`, a tagged union (`oneOf`), `Bytes`, a
      `float32`'s bounds, a `shape: array` struct, a `Secret` (neither
      documents `writeOnly`) and a type that holds itself.
   3. The provider's caps, checked at the call so a schema past one fails
      the build, not the request. Anthropic: at most 16 members whose type
      is a list such as `["string","null"]` (its limit is per request, so
      this checks the one schema). OpenAI: at most 5000 object
      properties, objects nested 10 deep (the root is 1), 1000 enum values,
      15,000 characters across one enum of more than 250 values, and
      120,000 characters of property names and enum and const values.
   The keyword tables and caps were read from each provider's structured
   outputs page on Dec 3 2026 (Anthropic's "JSON Schema limitations" and
   "Schema complexity limits"; OpenAI's "Supported schemas"). A provider
   that loosens a rule is a one-line change here and a release.
5. The options are literals: `inline: true` or `false`, `strict:
   anthropic` or `openai` as written, since the call becomes a constant
   at link time. Anything else is a compile error, as is `inline: false`
   beside `strict:`, and a type parameter (`json.schema<T>()` inside
   generic code: call it where the type is known and pass the `Raw` in;
   a `json.Codec<T>` carries no schema). `input:`, a tool input's schema,
   is the next step.
6. Tests: tests/json_typed.rs `json_schema_writes_a_types_schema_in_place`
   (tests/json_typed/schema_call.lsc and its golden `.out`, native; node
   in tests/node_json_typed.rs `json_schema_on_node`), with the notedb
   gate's model review schema byte for byte, and
   `json_schema_refuses_at_the_call`; tests/json_schema.rs
   `json_schema_without_options_is_lsc_schemas_text`, which prints the
   mixed and tagged programs' schemas through the call and through `lsc
   schema`'s module and compares them.

## Secrets on the wire (Nov 5 2026)

Step 3 of the typed-decode-errors design,
designed in the secret-type design (S8).
`Secret<T>` is in docs/reference.md, "Secrets" (`lsc doc secrets`).

1. `json.decode<T>` reads a `Secret<T>` as a `T` and wraps it, so
   `password: Secret<str in 12..256>` takes a JSON string of 12 to 256
   bytes. A problem's `got` is the JSON kind, as everywhere. A problem
   inside a secret is told at the secret: its `path` and `at` are the
   secret's, and its message names what the type takes and the JSON kind
   found, never a length, a key, a member name, an index or an offset
   inside it. A length out of range is "found a string out of range", bad
   base64 "found a string in another form", and a problem deeper in, as
   in a secret map or struct, starts "inside it,", as in
   `$.card: inside it, a member names no field`. A repeated key in a
   secret's object is told so too. Only the first problem inside a
   secret, in the order of the text, is told, and the rest are not
   counted, not in `more` either, since how many there are would tell its
   shape. Text that is not JSON, for a type that holds a secret anywhere,
   is one `invalid_json` problem with no path, offset or detail, since the
   error could be inside a secret, which the parser cannot know. For such
   a type, a repeated key in an object that the decode did not read
   itself, such as one inside a `json.Raw` value, could be inside a
   secret too, so it is one `duplicate_key` problem with no place: `$: an
   object repeats a key (its type holds a secret, so no place in it is
   told)`, and the rest are not counted. Only a `json.Raw` value's objects
   are looked at without being read (item 4 of "Problems", rule 3); the
   members of a union whose tag is missing are not looked at. A model's rules ("Model rules"
   below) keep to this too (a reported issue): for such a type, a
   `@wire(max_depth:)` cap's `too_deep` has no place either (`$: nests
   deeper than 8 (its type holds a secret, so no place in it is told)`),
   and `too_large` is always at `""`, naming only the whole text's length
   and the cap; a `@check` refusal inside a secret, a field's or a
   struct's, or a struct check's refusal whose path points into one of
   the struct's own secret fields (`/creds/root`), is told at the secret
   as any other problem there is: `$.pin: inside it, its check refused a
   value`, with `expected` "a value its check accepts". Inside a secret
   the check's own `expected` text is not repeated: a struct check makes
   its `Refusal.expected` as it runs, so it could hold the secret's value,
   and a field check's literal text is told the same way, so one form
   holds for both (a review finding). `json.encode<T>` keeps the
   same rule: a check that fails, or a value that can't be written, while
   a secret is written is a `JsonError` at the secret, with no inner
   path, offset, key or value (`check_failed: $.pin: inside it, its check
   refused a value`), and a struct check whose refusal points into one of
   the struct's own secret fields is told at that field
   (`TypedOut.outEnterSecret`, `outRefusalIn`). (`TypedSink.enterSecret` records each secret's span,
   `addProblem`, which `add` and a struct check's refusal call, tells a
   problem in one at it, and `repeat` tells each repeated key once the
   decode is done, in lib/json/typed.lsc; `typedParse` and `typedLimits`
   take whether the type holds a secret.)
2. `json.encode<T>` leaves out each field whose type holds a secret
   outside a struct (`Secret<T>`, or a `List`, `Map` or `| null` of one),
   so a request decoded and encoded again does not echo its password. A
   struct that must send one, as a client's login, says
   `@wire(secrets: send)`; `@wire(secrets: omit)`, the default, may be
   written. A nested struct follows its own `@wire`, and so does each
   member of a tagged union.
3. `json.encode<T>` of a `T` that holds a secret outside any struct, as
   `json.encode<Secret<str>>(s)`, is a compile error: no struct says to
   send it. Encode `s.reveal()` instead.
4. The Rust lsc (src/catalog.rs, `check_wire`) and lsc (compiler/lsc/catalog.lsc,
   `checkWire`) check `secrets:` with the same messages:
   `tests/errors/wire-secrets-word.lsc`.
5. `lsc schema` (step 5) writes `T`'s schema for a secret, and marks a
   field that holds one `writeOnly` unless its struct says
   `@wire(secrets: send)` ("JSON Schema" above, item 4.6). Catalog
   `--serve` does not serve a secret yet.
6. Tests: `tests/json_typed/secret.lsc` decodes, encodes with and without
   `secrets: send`, round-trips, and prints the problems inside a secret,
   on native (`tests/json_typed.rs`) and node (`tests/node_json_typed.rs`).

## Model rules (Nov 24 2026)

Slice 1a of the model-declaration design: the rules a program like a cloud controller's
controller/core/schema.lsc wrote by hand around `json.decode<T>` and
`json.encode<T>` (a member required even when it may be null, an empty
optional field left out and refused written out, a group of fields
written all or none, a size and depth cap, and checks beyond types) are
labels on the struct, and `decode` and `encode` apply them. Each comes
from a label no program used before, so a struct with none gets the same
codec source as before, byte for byte
(`tests/compiler_lsc_codecs.rs`,
`a_struct_with_no_model_label_gets_the_codecs_it_had`, against
tests/json_typed/codecs/).

1. `@wire(absent: reject)` on a struct: on decode, every field must be
   a member, `T | null` and defaulted fields included, except a field
   with `omit:`. A missing one is `missing_field`, with the message
   every missing field has. It holds for that struct's objects, not for
   the structs it holds, as `unknown: reject` does.
2. `@wire(omit: default)` on a field with a default, and `@wire(omit:
   null)` on a `T | null` field (whose default, if it has one, is
   `null`): encode leaves the member out when the value equals the
   default, or is null; decode takes the default when it is absent and
   refuses the member written out at that value, `written_default` at
   the member, so each value has one byte form. A field's JSON name
   goes first: `@wire("lowest", omit: default)`. The default is a
   literal int (negative too), string or bool, `null`, `[]`, an empty
   `Map<K, V>()`, or a constant whose value is one of these, which the
   codec compares with (`omitValueOf` in compiler/lsc/catalog.lsc);
   any other default, `omit: default` with no default, `omit: null` on a
   field that is not `T | null`, and any other word are compile errors
   at the label.
3. `@wire(group: "<name>")` on fields that have `omit:`: encode leaves
   the group's members out together only when every one is at its omit
   value, and else writes all of them; decode refuses a group partly
   there, `partial_group` at each missing member (`expected`: "every
   member of group `bake` or none"), and a group written whole at its
   omit values, `written_default` at its first member. A member with no
   `omit:` is a compile error. A cloud controller's `ServiceStatus`, whose
   `forward_bake`, `serving_release`, `serving_generation` and
   `bake_pending` are written all or none, is the case.
4. `@wire(max_bytes: N, max_depth: D)` on the type a `json.decode<T>`
   call reads, a struct or a tagged union (beside its `tag:`): before
   the text is parsed, a text over `N` bytes is one `too_large` problem
   at `""`, and a container opened deeper than `D` (1 to 512) one `too_deep`
   problem where it opens (with no place where the type holds a secret:
   "Secrets on the wire", item 1), so a huge or deep body is never decoded
   (`typedLimits` in lib/json/typed.lsc, which counts brackets outside
   strings). They apply only at the root, and only on decode: a cap on a type
   the program decodes only inside another type, a tagged union's member
   included, is a compile error at the cap, and `encode` does not read
   caps.
5. `@check` (in the closed annotation set, docs/c0-catalog.md), on a
   field or a struct. `@check(isSha256, "a sha256")` on a field names a
   function of the struct's module that takes the field's type and gives
   `bool`, and a noun phrase for what it accepts, the problem's
   `expected`. `@check(checkRelease)` on a struct names one that takes
   the struct and gives `null | json.Refusal`, where `pub struct
   Refusal { path: str, expected: str }` (lib/json/typed.lsc) has a JSON
   Pointer relative to the struct (`""` for the struct itself) and the
   `expected` text. A struct check builds its refusal when it runs, so
   both members could hold a value it computed, a revealed secret's
   included; slice 3 closes both. `expected:`
   is a string literal or a constant whose value is one: any other, an
   `f'...'` or a `+` included, is a compile error at the argument, with
   help to name the rule, not the value, and no `lsc fix`
   (`checkRefusalTexts` in compiler/lsc/catalog.lsc, and for `now
   r.expected = x`, `mutateField` in typer_fields.lsc). The path is told
   only as far as it names a declared field or a place in the text read
   (`typedRefusal` and `TypedOut.outRefusal` in lib/json/typed.lsc): its
   first step where it names one of the struct's fields (a JSON name, or
   in a `shape: array` struct a position), whether or not the text holds
   that member, so a refusal at an absent `end` is still told at `/end`;
   on decode each later step while the text holds it, the problem placed
   at the deepest place reached (`/items/9/qty` in a three-item list is
   told at `/items`); on encode, with no text yet, the first step only. A
   first step that names no field is told at the struct, and so is a path
   that is not empty and does not start with `/`, as `end_ms`, the
   check's own bug, with a note that it is no JSON Pointer that quotes
   nothing of it. A check takes no capability, so it is pure, and a
   missing function, another signature or a capability is a compile
   error at the `@check`. `decode` runs the field checks, then the
   struct's, on the value it built (only once its fields read well), each
   refusal a `check_failed` problem at its path, every one kept, its
   message ``$.id: expected lowercase hex, which its check refused``.
   `encode` runs the same checks before it writes the struct, and the
   first refusal is a `JsonError` whose `path` is the failing JSONPath
   (or, for a refusal inside a secret or into a struct's own secret
   field, that secret or field: "Secrets on the wire", item 1) and whose
   message starts `check_failed: `, as `check_failed: $.id:
   expected lowercase hex`. The codecs call the function by a name
   `link` gives them (`GeneratedCodecs.calls`), as a struct's literal
   is named.
6. `lsc schema`: a field with `omit:` is not `required`, and under
   `absent: reject` every other field is (`tests/json_schema.rs`,
   `absent_reject_requires_every_member_but_an_omit_field`). A struct's
   own `$defs` entry is its stored form, strict. Where a decode reads it
   leniently, under a holder's `@wire(nested: lenient)` (item 9) or a
   `@wire(read: lenient)` (item 12), and that read differs from the
   strict one, it has a second entry, `<Name>@lenient`, whose `required`
   is the members with neither an initializer nor `T | null`, and the
   lenient read's `$ref` points to it: the schema of `Derived`
   says its `health` takes what `json.decode<Derived>` takes, so a tool
   that checks hand-written contracts against it accepts them, while
   `Health`'s own entry still describes what is stored. The name holds
   `@`, which no type's name does. A `read: lenient` root's schema is its
   lenient form, with its strict entry beside it in `$defs`. The schema
   says nothing of `omit:` and `group:`, so only `required` differs
   (`tests/json_schema.rs`, `a_lenient_read_has_a_lenient_defs_entry`).
   `@wire(items: lenient)` (item 11) does not loosen it: the schema
   describes the items decode keeps, and a bad item is dropped, not
   accepted. The lock (wire.lock) is the stored form too, so the
   fingerprint is unchanged.
7. `@sync(...)` is designed and not
   built: an error says so.
8. `json.codec<T>()` ("Generic code" below) applies `T`'s rules as
   `json.decode<T>` and `json.encode<T>` do, caps at the root included:
   its methods call the same entries. tests/programs/json-codec-generic.lsc
   holds the two to each other for a capped struct with `omit:` and
   `@check`.
9. `@wire(nested: lenient)` (slice 2), on a
   field whose type is a struct, or a list, map or `T | null` of one:
   decode reads that value, and every struct it reaches, with items 1
   to 3's refusals off. An absent member that has an initializer or is
   `T | null` takes it, one with neither is still `missing_field`; a
   member written at its omit value is accepted; a group partly there
   fills its absent members with their defaults. `unknown:`, `@check`s
   and encode, which writes the one byte form, are unchanged, and the
   label says nothing of the field itself, whose own rules are its
   holder's. The compiler writes a lenient decoder,
   `typedDecodeLenient{id}`, for each type in the field's subtree that
   reads differently (`codecLenientTypes` in
   compiler/lsc/json_codec.lsc), which `lsc expand` shows beside the
   strict one under its model, and the label is in the holder's
   fingerprint (`member "health": Health | null = null, nested:
   lenient`). A label whose field holds no struct with `absent: reject`,
   `omit:` or `group:` would do nothing, and is a compile error at it;
   so is any value but `lenient`. That controller's `Health`, stored
   strictly and read leniently inside a contract's `Derived`, is the
   case. A tagged union's member is read inside the union's decoder, so
   a lenient field on a member works wherever the union is decoded, and a
   member gets no lenient decoder of its own. `lsc schema` gives the
   lenient read a lenient `$defs` entry, and the struct's own stays
   strict (item 6). Tests: tests/json_typed/model_nested.lsc and
   model_nested_deep.lsc (a struct with rules under the lenient one, a
   map, a ranged-key map, a secret, a tagged union, a type that holds
   itself, a union member's lenient field, an encode-only holder) on
   native and node,
   tests/errors/model-nested-*.lsc (with a rule-free type that holds
   itself, which ends in the error, not a search without end), `tests/compiler_lsc_codecs.rs`
   (`expand_shows_a_lenient_decoder`) and `tests/json_schema.rs`
   (`fingerprint_holds_a_nested_lenient_label`).

   ```lsc
   @wire(absent: reject)
   struct Health:
     path: str
     @wire(omit: default)
     interval_s: int = 10
     args: List<str> | null

   struct Derived:
     @wire(nested: lenient)
     health: Health | null = null
   ```

   `{"health":{"path":"/h"}}` decodes as a `Derived`, while `{"path":
   "/h"}` alone is refused as a `Health` (`/args missing_field`).

10. `@wire(shape: array)` (slice 3) on a struct:
    encode writes it as a JSON array, one item per field in the order
    declared, every position but a trailing run left out by `omit:`
    (below), so a value has one byte form; decode reads
    it the same way, by the object rules applied to positions. A trailing
    position the list lacks takes the field's initializer or `null`, else
    is `missing_field` at its index (`/marks/3/3`), and `absent: reject`
    makes every position without `omit:` required; an item past the last field is
    ignored, as an unknown member is, and under `unknown: reject` the
    first is `unknown_field` (`/5`). A problem's path names the index,
    and its message adds the field's name, ``$.marks[3][2] (`value`):
    expected an int, found a string`` (`TypedSink.labelled`). Field and
    struct checks work as for an object, at positions. `@wire(omit:
    default)` and `@wire(omit: null)` leave out trailing positions: only a
    trailing run of fields may say `omit:` (a field without it after one
    with it is a compile error, at the first `omit:`), encode leaves out
    the longest trailing run of them that is at its omit values, and
    writes one at its omit value before a written one, so a later
    position stays put (`[a, b?, c?]` with `b` at its default and `c` not
    writes `b`). Decode reads a short list by the trailing-position rule
    above (`absent: reject` exempts `omit:` fields), and outside a
    lenient read (`read: lenient`, `nested: lenient`) a list whose last
    item is an `omit:` field at its omit value is `written_default` at
    that item, so `[a, def_b, c]` reads and `[a, def_b]` does not, and
    each value keeps one byte form. `group:`, a field's `@wire("name")`
    and `case:` are compile errors, and so is a field that holds a secret
    unless the struct says `secrets: send`, since leaving it out would
    shift every later position; such a struct
    can't be a member of a tagged union, whose tag has nowhere to go
    (`json.decode` of the union is refused). `lsc schema` writes `{"type":
    "array", "prefixItems": [...], "minItems": r, "maxItems": n}`, each
    prefix item the member's schema titled by its field's name, `r` the
    positions up to the last the decoder requires (never an `omit:`
    one, `absent: reject` or not), `n` every field, and `"items": false`
    only under `unknown: reject`. Declaration order is now the format, and
    two `str` members swapped would compile, so the fingerprint records
    `shape: array` and each member's position (`member "kind": str,
    position: 1`), with any `omit:` beside it (`member "walk": int = 0,
    omit: default, position: 2`), so adding or removing one fails the
    lock's check, and `lsc test` fails a program it compiles (each
    test's program whose sources declare such a struct, and each source a
    lock names) that decodes or encodes one no `wire.lock` of its own package (the lock's
    rule: beside package.lsc, or beside the source) records, a lock or
    none, with help to write it
    (`wireArrayFailure` in compiler/lsc/fingerprint.lsc); a reorder then
    fails the lock's check, naming the moved members. A downstream watcher's
    `Mark` is the case. Tests: tests/json_typed/model_array.lsc and
    model_array_omit.lsc (a chat source's cursor rows among them) on
    native and node, tests/errors/model-array-*.lsc and
    model-shape-not-array.lsc, and `tests/json_schema.rs`
    (`a_shape_array_struct_has_a_prefix_items_schema`,
    `a_shape_array_struct_with_trailing_omits_has_its_schema_and_fingerprint`,
    `lsc_test_fails_on_a_shape_array_model_no_lock_records`).

    ```lsc
    @wire(shape: array)
    struct Mark:
      at_ms: int
      kind: str
      value: int
    ```

    `Mark(at_ms: 1, kind: "error", value: 3)` is written
    `[1,"error",3]`.
11. `@wire(items: lenient)` (slice 3) on a `List` or `Map` field,
    or one `| null`: decode drops an item, or a map's entry, that has any
    problem and keeps the rest, through a dropping decoder for the field,
    `typedDecodeItems{id}` (`codecDropDecoder`), which holds an item's
    problems while it reads (`TypedSink.itemStart`, `itemEnd`). Each
    dropped item is a warning, a `json.Problem` at the item (`/marks/3`,
    `/fails/x`) with code `item_dropped`, `expected` the item type's
    description and the first problem inside it as its message. Warnings
    travel apart from errors: `json.decode<State>(text, warnings: mut
    dropped)`, with `mut dropped: List<json.Problem> = []`, adds each
    warning to the list, with no cap, a failed decode's too; a call
    without it keeps none. `Problem`, `DecodeError` and 4xx bodies are
    unchanged: a `DecodeError` holds errors only. The label is shallow,
    and composes with `nested: lenient` on the same field, which reads a
    kept item leniently. Encode writes every item. Any other value, and
    the label on a field that is no `List` or `Map`, are compile errors.
    Tests: tests/json_typed/model_items.lsc on native and node,
    tests/errors/model-items-*.lsc and model-warnings-unlabeled.lsc,
    and `expand_shows_an_array_codec_and_a_dropping_decoder`.
12. `@wire(read: lenient)` (slice 3) on a struct: its own decode,
    and its subtree's, reads with items 1 to 3's refusals off, as item
    9's `nested: lenient` reads a held value, wherever the struct is
    read, the root of a `json.decode<T>` call included, where no holder
    can say it. Encode is unchanged, so the struct is strict to write and
    lenient to read. `lsc schema` writes the root's lenient form and a
    lenient `$defs` entry for what it reaches, each struct's own entry
    staying strict (item 6); a tagged union's member that says it is
    read leniently there too. A struct whose subtree has no `absent:
    reject`, `omit:` or `group:` is a compile error at the label.
    A downstream watcher's `State`, which a rollback reads in a newer
    build's shape, is the case. Tests: tests/json_typed/model_read.lsc
    on native and node, and tests/errors/model-read-does-nothing.lsc.
13. Each of items 10 to 12's labels is in the fingerprint where it is
    said, and only there, so a lock written before them reads the same:
    `shape: array` and `read: lenient` as label lines, `items: lenient`
    on the member's line (`fingerprint_holds_the_slice_3_labels`). Group
    riders need no label: a group's members that ride with it take
    `omit: default` and `group:` as item 3 has them, and the program
    resets them before encode where the group is left out.
14. `json.fields<T>()` (slice 4) gives struct `T`'s members as a
    `List<json.Field>`, one per field in the order declared: `name`
    (the JSON name; in a `shape: array` struct the position as decimal
    text, `"0"`), `field` (the LightScript name), `omit` (`"default"`,
    `"null"` or `""`), `group` (`""` for none), `required` (whether the
    struct's own strict read, as a root, refuses the member absent: no
    initializer and not `T | null`, or `absent: reject` without `omit:`;
    a lenient read is not in it, so a `@wire(read: lenient)` struct, which
    every decode reads leniently, still gives what it requires as
    written) and `secret` (the field holds a
    `Secret`, which `encode` leaves out unless the struct says
    `@wire(secrets: send)`). It is a typed call of the `decode` family:
    `link` writes `typedFields{n}`, a constant list from the shape the
    codecs are written from (`codecFieldsSource`), so it can't drift from
    them, and `lsc expand` shows it. A type that is no struct, a type
    parameter and an argument are compile errors. The call makes no
    codec and no model of the lock. A cloud controller's optional-keys guard
    reads it in place of parsing the `unknown_field` refusal's text.
    Tests: tests/json_typed/model_fields.lsc on native and node,
    tests/errors/model-fields-*.lsc.

    ```lsc
    optional = [for f in json.fields<Release>(): if f.omit != "": f.name]
    ```
15. `json.Raw` (slice 4) holds one JSON value's exact bytes, for a
    field the program carries and never reads. `json.Raw.of(text)`
    makes one: it takes the text without the JSON
    whitespace around it, and refuses one that is not one JSON value or
    holds an object that repeats a key, with a `JsonError` that gives a
    byte offset and quotes none of the text. `json.Raw.verbatim(text)`
    keeps every byte instead, the whitespace around and inside the value
    and any repeated key, and refuses only a text that is not one JSON
    value or nests past 512, with the same kind of `JsonError` (one
    `jsonRawFits` pass; `parse` only to say where a refused text fails).
    It carries no proof and is marked (`Raw.exact`): encode checks it
    only to be one value within the depth left, with no second scan while
    `source` is still the text its pass found and the depth that pass
    found fits (`Raw.scanned`, `jsonRawFitsDepth`), writes it unchanged, and
    sets `TypedOut.raw_deepest` past 512, so a `json.encodeRaw<T>` result
    that holds one carries no proof (`typedRawProven`), since a proof
    promises unique keys, and is itself verbatim, so it encodes as a
    member of another struct the same way, whatever the type holds: a
    type that holds itself or can nest past 512 has no static bound, so
    its `encodeRaw<T>` result proves the depth its own encode reached
    (`TypedOut.deepest_reached`), and is itself verbatim, no proof, when
    the encode wrote a `Raw.verbatim` member, encoding as a member
    the same way; `outRaw` runs no `parse` on a
    verbatim member. An `@extra` field still refuses a repeated key and is
    written member by member (`typedExtraRaw`): only the bytes of each
    member's value are kept, not the whitespace or key spelling around
    them. `JsonWriter.rawValue` writes it as `raw` does;
    `JsonRawWriter.rawValue` still refuses its repeated keys. Its bytes
    are exact in compact output, and in indented output with
    `keep_verbatim: true` ("Verbatim members kept under `indent:`",
    below); otherwise `spaced:` and `indent:` lay out its whitespace as
    any `Raw`'s. A decode of the output into a `Raw` field still refuses
    a repeated key. `Raw`'s `fn new` takes a type only
    lsc/json makes, so no literal builds one. A program can still write a
    `mut` binding's `source`, since fields are not read-only, so encode
    checks in full unless `source` is still the text `Raw.of` proved
    (below). `.text()` gives the bytes. As a field: decode keeps the
    member's value's bytes as the text has them, whitespace inside it
    included, any JSON kind (`typedRaw`); a repeated key inside it is
    decode's `duplicate_key`, as anywhere. Encode writes them unchanged
    (`TypedOut.outRaw`) after checking they are one value that fits in the
    nesting depth left at their place, which `Raw.of` can't know, and that
    no object in them repeats a key, so encode never writes what decode
    refuses, apart from a `Raw.verbatim` member (above), whose repeated
    keys it writes as they are; a failure is told at the field and quotes
    no bytes.
    Both checks, and `Raw.of`'s, are one pass that builds no document:
    `jsonRawFitsUnique`, `jsonRawFits`'s scan with each open object's keys
    in a `JsonKeySet`, which compares them by an FNV-1a hash taken as the
    scan reads them, by text only where two hashes match (so two keys are
    a repeat only where their texts are), and through a map from an
    object's 32nd key; it decodes no key but an escaped one, so builds no
    per-key string. `jsonRawFits` itself, `JsonWriter.raw`'s, is as it
    was. Only a refused text is scanned or parsed again, to say why. The check on
    encode stays because a program can write a `mut` binding's `source`:
    a field is not read-only. But `Raw.of` keeps what it proved, a
    `RawProof` (a type only lsc/json makes) holding the text it took, the
    same `str` as `source`, and its nesting depth, so encode writes a
    `Raw` whose `source` still equals that text with one compare of the
    bytes and no scan, where the depth fits the depth left (Nov 26
    2026, bench/json-encode's `reply` on a CI host: encoding a made `Raw`
    in an op reply went from about 107 to about 48 ms per 100,000, against
    37 to 47 for the hand splice). A `source` written since, or a
    proof copied from another `Raw`, gets the full check. The proof is a
    correctness aid, not a security boundary: a struct only lsc/json can
    build is still copied out and its fields written by another package
    (read-only fields would close that), so a program that rewrites a proof's own text on
    purpose can make encode write that text unchecked. That takes
    deliberate code in the same program, inside its own trust boundary.
    A `Raw` a decode made carries no proof yet, and encode checks it in
    full, as before. `json.encodeRaw<T>(value)` gives encode's text as a
    `Raw` with the encoder's own proof when `T` can't fail to encode: its
    depth is the type's static bound (json_codec.lsc, `codecEmitSure`),
    never below the value's, so the check stays sound, and near 512 a value
    shallower than its type's bound falls back to the full check. A `T`
    that can fail only by a float, a `Raw` or a `@check`, and holds no
    cycle within 512 levels, gives `Raw | JsonError` with a proof of its
    own too, and no scan of its text: an encode that did not fail wrote
    one value whose objects repeat no key, each `Raw` member checked as
    it was written, unless it holds a `Raw.verbatim` member, when it
    gets no proof (`typedRawProven`); and its depth is the larger of
    the type's bound, with `Raw`s and floats as 0,
    and the deepest `Raw` member as written (`codecRawBound`,
    `TypedOut.raw_deepest`), so a proved `Raw` member's proof carries
    through. A recursive `T`, one that holds itself, can nest past 512, or
    holds an `@extra` field, among them, proves the depth its own encode
    reached (`TypedOut.deepest_reached`, `typedExtraRaw` recording an
    `@extra` field's members' depth), and gets a
    verbatim `Raw` when the encode wrote a `Raw.verbatim` member. Tests:
    tests/json_typed/encode_raw.lsc, native and node.
    `json.jcsRaw(doc, i)` gives `json.jcs(doc, i)`'s canonical text
    (RFC 8785, integers only) as a `Raw` with a proof of its own: the text
    is one value whose objects repeat no key by construction, since `jcs`
    refuses a key named twice, and its depth is the node's real container
    depth (0 for a scalar), counted in the same walk as the text, with no
    second pass. So a program that canonicalizes a parsed value and answers
    with it holds it as a `Raw` member, written with no scan, where it
    spliced the text in by hand, or paid for `Raw.of(text)`'s scan and an
    error path it had no use for. Near 512 the exact depth decides: written
    where it fits, refused by the full check where it does not. Its
    refusals are `jcs`'s, and `jcs` is unchanged. Tests:
    tests/json_typed/jcs_raw.lsc, native and node, and lib/json/tests'
    `jcsRawCases`. `json.jsonRawWriter()` is a `JsonWriter` that proves
    what it writes, its own type (`JsonRawWriter`), so a plain writer's
    code is as it was and asking a plain writer for a proven `Raw` is a
    compile error rather than a scan hidden in a call (`json.Raw.of(w.text()!)`
    names that scan where it is paid). It refuses a key already written in
    the same open object (`duplicate object key: "k"`, sticky, as the
    writer's other failures are), keeping each open object's keys in a
    `JsonKeySet` over its own output, as `Raw.of`'s scan does, so a key is
    compared by hash and by text only where two hashes match; checks a
    `raw(text)` value's objects for a repeated key too
    (`jsonRawFitsUniqueWith`, one pass); and keeps the deepest its
    containers nested. `w.finishRaw()` → `json.Raw | JsonError` then gives
    `text()`'s bytes with a proof of its own, its depth exact unless a
    `rawValue` placed an `encodeRaw` result, whose bound it carries. Where one
    object's keys clash past the key set's limit, `text()` decides by
    `parseStrict`'s walk instead. Its text is byte for byte a plain
    writer's for the same calls. So a program that builds a row with a
    writer and answers with it inside a larger value holds the row as a
    `Raw` member, written with no scan, where it spliced `w.text()` in by
    hand, or paid for `Raw.of`'s scan. `w.rawValue(r)`, on both writers,
    writes a `Raw` whose proof still covers its `source` and fits the
    depth left with one compare of the bytes and no scan, as encode does,
    and any other through `raw(text)`'s checks; in a proving writer the
    proof's depth counts toward its own. Tests: lib/json/tests'
    `rawWriterCases` (native and node: every writer case gives the plain
    writer's text or failure, with a proof whose depth is what `Raw.of`
    finds), lib/json/rawwriter.test.lsc (which path a `Raw` takes, with
    proofs made untrue on purpose) and tests/json_typed/writer_raw.lsc,
    native and node. Two `Raw`s are equal when their bytes are, proof or
    not. `json.Raw | null` reads a member that is `null` as `null`;
    `omit: null` works on it, and `omit: default` is a compile error,
    since two byte forms of one value differ. The root's `max_bytes` and
    `max_depth` count its bytes and nesting, as every member's. A
    `Secret<json.Raw>` is a secret like any other. `lsc schema` gives it
    `{}`, any value, and the fingerprint names it `json.Raw`. To read
    into one, `json.parse(raw.text())`. A trigger journal,
    whose snapshot must read back to the same bytes, is the case. Tests:
    tests/json_typed/model_raw.lsc on native and node,
    tests/errors/model-raw-omit-default.lsc.
16. `@wire(bad: absent)` (slice 4) on a field with an initializer
    or `T | null`: a member whose own value raises `wrong_type` (another
    JSON kind, or a fraction or exponent where the field is an integer)
    reads as absent, taking the initializer or `null`. The read holds
    the member's problems as `items: lenient` holds an item's
    (`TypedSink.itemStart`, `badEnd`), except where the result could not
    differ: a call without `warnings:` sets aside a member its reader
    refuses by tag alone, and a member of a tag-only type is read unheld
    (json_codec.lsc, `codecStructBody`); only `wrong_type` at the member
    itself is set aside, as one `member_ignored` warning at it through
    `decode`'s `warnings:` list, whose message is the problem's with
    ", read as absent". Any other problem refuses as without the label: a
    value of the right type that fails its `@check`, a problem inside a
    value of the right type, and one inside a `Secret` that holds the
    member. A caller with no `warnings:` list sees nothing: that is the
    label's cost to principle 3, paid only on the members that say it.
    Compile errors: a field with no initializer that is not `T | null`,
    a field without `omit:` in a struct that says `absent: reject`, and a
    field in a `group:`. Encode is unchanged; `lsc schema` keeps the
    field's type (item 5.8 of "JSON Schema"); the fingerprint adds `, bad:
    absent` to the member's line. The designed `@lenient` is this label,
    and its error says so. A model router, which reads its own
    log across a rollback, is the case: its six `Attempt` members take
    the label and its second decode goes. Tests:
    tests/json_typed/model_bad.lsc on native and node,
    tests/errors/model-bad-*.lsc and model-lenient-annotation.lsc.
17. `schema_and_fingerprint_hold_the_slice_4_labels` and
    `expand_shows_the_slice_4_codecs` hold items 14 to 16's schema,
    fingerprint and `lsc expand` forms.
18. `@wire(bad: null)`, item 16's narrow form, on a field with an
    initializer: a member written as `null` reads as absent, taking the
    initializer, with the `member_ignored` warning item 16 gives
    (`TypedSink.badNullEnd`). A value of any other JSON kind (a number, a
    bool, a list, an object) refuses as without the label, as does every
    problem item 16 keeps. On a `T | null` field, which reads `null` as
    `null` already, it is a compile error, and so are item 16's other
    three: no initializer, no `omit:` in an `absent: reject` struct, and
    a field in a `group:`. Encode is unchanged; `lsc schema` keeps the
    field's type, as for `bad: absent` (item 5.8 of "JSON Schema"); the
    fingerprint adds `, bad: null`. A session manifest is the
    case: its `creator: str = ""` reads a `null` creator as `""`, as
    its hand reader did, and still refuses a manifest whose creator is of
    another type. Tests: tests/json_typed/model_bad_null.lsc on native and
    node, tests/errors/model-bad-null-*.lsc, and
    `schema_and_fingerprint_hold_bad_null` and
    `expand_shows_the_slice_4_codecs` for its schema, fingerprint and
    `lsc expand` forms.

A worked example: a span that refuses a missing member, leaves its empty
tags and its unsampled pair out, caps its size, and checks its id and its
times.

```lsc
import lsc/json

fn isHex(s: str) -> bool:
  if s == "": return false
  for c in s.bytes():
    if not ((c >= 48 and c <= 57) or (c >= 97 and c <= 102)): return false
  true

fn checkSpan(s: Span) -> null | json.Refusal:
  if s.end_ms < s.start_ms:
    return json.Refusal(path: "/end_ms", expected: "an end at or after the start")
  null

@wire(absent: reject, unknown: reject, max_bytes: 4096, max_depth: 8)
@check(checkSpan)
struct Span:
  @check(isHex, "lowercase hex")
  id: str
  start_ms: int
  end_ms: int
  parent: str | null
  @wire(omit: default)
  tags: List<str> = []
  @wire(omit: default, group: "sample")
  sampled: bool = false
  @wire(omit: null, group: "sample")
  rate: int | null = null
```

1. `{"id":"ab","start_ms":1,"end_ms":2,"parent":null}` decodes, and
   encodes to the same bytes: `tags` is empty and the `sample` group is
   at its values, so each is left out.
2. With `sampled: true`, encode writes the whole group:
   `{"id":"ab","start_ms":1,"end_ms":2,"parent":null,"sampled":true,"rate":null}`.
3. `{"id":"ab","start_ms":1,"end_ms":2,"tags":[],"sampled":true}` gives
   three problems: `/parent missing_field` (`absent: reject`), `/rate
   partial_group` and `/tags written_default`.
4. `{"id":"AB","start_ms":3,"end_ms":2,"parent":null}` gives `/id
   check_failed` (`expected`: "lowercase hex") and `/end_ms
   check_failed` ("an end at or after the start").
5. `json.encode<Span>` of a span whose id is `"X"` is a `JsonError`:
   `check_failed: $.id: expected lowercase hex`.

docs/reference.md (item 11 of "Typed decode and encode") runs this
example. Tests: tests/json_typed/model_omit.lsc and model_check.lsc on
native (`tests/json_typed.rs`) and node (`tests/node_json_typed.rs`),
and the compile errors in tests/errors/model-*.lsc.

## The fingerprint, `lsc expand` and derived code's errors (Nov 24 2026)

Slice 1b of the model-declaration design. A program's models are each type its own code
passes to `json.decode<T>` or `json.encode<T>`, and each struct and
tagged union those reach.

1. **The fingerprint.** `lsc schema --fingerprint <source>...` prints
   each model's canonical text, everything that decides the bytes it
   writes or accepts, then a line `<type> <sha256>` of that text, the
   models sorted by name, the same bytes for the same program
   (compiler/lsc/fingerprint.lsc). A struct's text is its `@wire`
   labels (`absent`, `unknown`, `case`, `secrets`, `max_bytes`,
   `max_depth`, each with its default where not given) and one line per
   member in the order written: its JSON name as a string literal, so a
   name that holds `:` or a line break keeps to one line, its type as the codecs
   read it (ranges, a cases type's names, a struct or union by its
   model's name), its initializer, which an absent or left-out member
   reads as, and its `omit:` and `group:`. A tagged union's is its tag
   member, its caps and each member's tag value; another type a call
   names, as `List<Item>`, is a model whose text is that type. Docs,
   examples and `@check`s are not in it: a check that newly refuses old
   objects is a behaviour change its PR names.

   ```
   struct Release
     absent: reject
     unknown: ignore
     case: snake
     secrets: omit
     max_bytes: 400
     max_depth: none
     member "id": str
     member "attempt": int in 1..100 = 1, omit: default
   Release 0d3c…
   ```

2. **wire.lock.** `lsc schema --fingerprint --write <source>` writes that
   text to wire.lock beside the package's package.lsc, or beside the
   source where there is none, with a `source` line naming the program
   it was read from. A package opts in by checking it in, so a review
   sees a changed member as a one-line diff. Where `lsc test` reaches a
   wire.lock (in a folder it is given, or a test's folder or one above
   it, up to the folder given), it reads the program again and fails,
   one failed test, on:
   1. a changed member, naming the type, the member and both texts:
      ``the wire shape of `Release` changed at `attempt`: was `int in
      1..100 = 1, omit: default`, now `int in 1..10 = 1, omit: default`;
      if objects in the old shape exist, keep the old shape as a member
      of a tagged union and convert it; if none exist, run `lsc schema
      --fingerprint --write main.lsc` ``;
   2. a model the program decodes or encodes that the lock lacks;
   3. a lock entry for a type the program no longer decodes or encodes;
      and
   4. a lock it cannot check: one it cannot read, one whose `source` is
      not there, or a program lsc stands aside at, naming the lock and
      why.

   With no wire.lock there is no check. A run that `--filter`, `--name`
   or a shard past the first narrows leaves it to the whole run. Tests:
   `tests/json_schema.rs`, `fingerprint_is_stable_and_holds_what_decides_the_bytes`,
   `lsc_test_fails_on_a_changed_member_of_a_locked_model`,
   `lsc_test_fails_on_a_missing_model_and_a_stale_entry`,
   `lsc_test_fails_on_a_model_that_changes_kind`,
   `lsc_test_fails_on_a_lock_whose_source_is_gone`,
   `lsc_test_fails_on_a_lock_it_cannot_read`,
   `lsc_test_fails_on_a_lock_whose_source_lsc_stands_aside_at`,
   `a_name_with_a_colon_or_a_line_break_keeps_its_own_member_line`,
   `fingerprint_write_takes_one_source`,
   `a_packages_lock_at_its_root_is_checked_from_a_test_below` and
   `a_lock_below_the_folder_named_is_found_from_a_test_beside_it`.
3. **`lsc expand <file> [--type T] [--target wire|check]`** prints the code
   lsc derives from the program's models, the codecs `link` writes, the
   same bytes for the same input (compiler/lsc/expand_tool.lsc). It
   opens with the aliases the code names
   (`type TypedJsonH0123456789abcdef = Release`: a codec body or alias is
   named by a hash of its type, `typedDecode3` and `TypedJson3` under
   `LSC_CODEC_NAMES=count`)
   and the `@check` functions it calls by another name, then each target:
   `wire`, each model's entry, decoder and encoder, then the readers and
   writers of member types that are no model, which models share; and
   `check`, each struct's `@check` calls on decode and encode. `--type T`
   prints model `T` and the shared functions it calls, and names each other model whose code it calls; a model the
   program has not is an error that lists the ones it has. It prints what
   a prod build derives. It replaces `lsc ast --codecs`, which now exits
   1 naming it (docs/upgrading/next/lsc-ast-codecs-is-lsc-expand.md).
   Tests: `tests/compiler_lsc_codecs.rs`, `expand_prints_one_model_by_target`
   (golden tests/json_typed/codecs/expand-span.txt) and
   `ast_codecs_names_lsc_expand`.
4. **Errors in derived code.** Each line a model's rule derives, a
   `@check` call or an `omit:` test, carries an origin mark (the
   attribute's line and column, which `codecMarked` takes out of the
   codecs' text and `linkCodecs` keeps in `Program.codec_origins`). An
   error the checker finds on such a line is reported at the attribute,
   with a help line that quotes the derived line and names `lsc expand`
   (typer.lsc, `codecOriginPlaced`); the derived line needs no position
   of its own, so this is `helped`'s help line, with no new `Diagnostic`
   field. A check function that takes its value `mut` has the signature
   `@check` asks for, and only the derived call can't take it:

   ```
   model-check-derived-code.lsc:12:3: error: a changing call cannot appear inside a condition or an `and`/`or` operand, in the code `@check(short)` on field `ids` of `Batch` derives
     help: that code is `if not short(value.ids):`; run `lsc expand model-check-derived-code.lsc --type Batch` to see it
   ```

   Any other error in a codec is still the compiler's, at the call
   (`codecFailurePlaced`). Tests: tests/errors/model-check-derived-code.lsc
   and `an_error_in_derived_code_is_at_its_attribute`.
5. **`json.DecodeError.object`**: the type the `json.decode<T>` call
   reads, as the program writes it (`Release`, `models.Item`, `Root` for
   an alias, `List<Trace>`), set by every decode, a cap's refusal too,
   so a program maps a refusal to its own error in one line. A program
   that builds a `DecodeError` itself now writes `object:`
   (docs/upgrading/next/json-decode-error-names-its-model.md). Tests:
   tests/json_typed/model_check.lsc on native and node.
6. **`--dev` locations.** A `--dev` or test build adds the attribute and where it
   is written to a model rule's problem message: `$.attempt: is written
   out at the value it is left out at (@wire(omit: default) at
   main.lsc:10)`, and the same for `absent: reject`'s missing members,
   groups, checks and caps. A prod build adds nothing, so a response names
   no source (`typedRuleNote` in lib/json/typed.lsc; the codecs pass the
   note, "" in a prod build). Test: `tests/json_typed.rs`,
   `a_dev_build_names_each_rules_attribute`.

## Generic code: `json.Codec<T>` (Nov 24 2026)

`json.decode<T>` and
`json.encode<T>` need a type whose fields lsc can see when it links, so a
type parameter is refused. Generic code takes a codec value instead.

1. lsc/json declares `pub interface Codec<T>` (lib/json/typed.lsc), with
   `decode(self, text: str) -> T | DecodeError`,
   `decodeDoc(self, doc: Doc, i: int) -> T | DecodeError`,
   `encode(self, value: T) -> str | JsonError`,
   `encodeSpaced(self, value: T) -> str | JsonError` (below, "Spaced
   output"; a method of its own, since an interface method's parameter
   takes no default),
   `encodeIndented(self, value: T, indent: int) -> str | JsonError`
   (below, "Indented output"),
   `encodeInlineLeaves(self, value: T, indent: int) -> str | JsonError`
   (below, "Scalar lists and objects on one line"),
   `encodeCompactItems(self, value: T, indent: int) -> str | JsonError`
   (below, "One list item a line"),
   `encodeKeepVerbatim(self, value: T, indent: int) -> str | JsonError`,
   `encodeInlineLeavesKeepVerbatim(self, value: T, indent: int) -> str | JsonError` and
   `encodeCompactItemsKeepVerbatim(self, value: T, indent: int) -> str | JsonError`
   (below, "Verbatim members kept under `indent:`"), and, since Dec 3 2026, `tagKey(self) ->
   str | null` and `tagValues(self) -> List<(str, str)>` (item 7).
2. `json.codec<Config>()` links as `json.decode<Config>` does
   (`Linker.typedCall`): it requests `Config`'s decode and encode entries,
   then a request with `value` set (`codecValueRequest`). json_codec.lsc
   (`codecValueSource`) writes, beside the entries, a struct of no fields,
   `TypedCodec<n>`, that implements `Codec<Config>` with methods that
   call those entries (and, for the three `keep_verbatim` methods of a
   type that can fail, as any that can hold a `Raw` can, its full encoder
   against `TypedOut` with `keep_verbatim` set), and a function `typedCodec<n>()` that gives it as a
   `Codec<Config>`; the call becomes a call of that function. So a codec
   decodes and encodes exactly as the concrete calls do, by construction,
   and both back ends dispatch it as any interface value. A codec's
   encode entry is now its own (`CodecRequest.for_codec`) and keeps `str | JsonError`, where a
   concrete call of a type that can't fail gives `str` ("Which encodes
   can fail", below); both write the same bytes from the same shape walk.
3. A program that writes no `json.codec` gets no new code: the interface
   is the only addition to lsc/json.
4. `json.codec<T>()` inside a generic function, `T` a type parameter, is
   refused with a help line that says to take a `json.Codec<T>`
   parameter; the same refusal of `json.decode<T>` and `json.encode<T>`
   now names it too.
5. One way for each case: a concrete type calls `json.decode<T>` and
   `json.encode<T>`; `json.codec<T>()` only hands a codec to generic code;
   generic code calls `codec.decode(text)` and `codec.encode(value)`.
   Since Nov 24 2026, `json.codec<T>().decode(x)` or `.encode(v)` written
   as one chain is a warning at the module's name, and `lsc fix` (rule
   `codec-direct`) rewrites it to `json.decode<T>(x)` or
   `json.encode<T>(v)`. compiler/lsc/codec_direct.lsc reads the chain
   from each file's tokens, as `allowedLints` reads its `// allow:`
   lines, since the linker turns `json.codec<T>()` into a call and a
   kept link runs no walk; a chain inside an `f'...'` string's `${...}`
   is read too, from the expression's source in the string's token. A
   codec bound to a name or handed on is left alone, and a chain split
   across lines after `()` keeps its warning but is left for a hand edit. Tests: `tests/json_typed.rs`,
   `a_codec_called_at_once_warns_of_the_direct_call`, and
   `tests/lsc_tune_fix_rules.rs`, `a_codec_called_at_once_is_the_direct_call`
   and `a_codec_chain_split_across_lines_is_left_with_its_warning`.
6. Tests: `tests/programs/json-codec-generic.lsc` compares a generic
   function's reads and writes through a codec with the concrete calls,
   range checks, `fn new` checks and `@wire(unknown: reject)` included,
   on native (`tests/golden.rs`) and node (`tests/golden_node.rs`); the
   refusals are in `tests/json_typed.rs`.
7. The tags (Dec 3 2026). Generic code that dispatches on a tagged
   union, as lsc/flags' `chosen` does, needs the tag member's name and
   each member's tag value, which `@wire` may change from the defaults.
   A codec reports both: `tagKey() -> str | null`, the union's tag
   member (its `@wire(tag: "...")`, else `type`), null for any other
   type; and `tagValues() -> List<(str, str)>`, each member's source name
   and its tag value, in the order declared: for a tagged union of
   structs, each struct's name (without its module or type arguments)
   and its `@wire("...")`, else its name in snake_case ("Tagged unions",
   item 1); for a type of cases or a union of them, each case's own name
   and its JSON name ("A case's JSON name"); none for any other type,
   `T | null` of a union included, whose codec also writes `null`.
   `tagKey` gives `str | null`, not `""` for none, as the codec's other
   methods give a union where there may be no answer, so generic code
   writes `if key := codec.tagKey():`. json_codec.lsc
   (`codecTagsSource`, `codecTagPairs`) writes both as constants into
   `TypedCodec<n>`, from the shape the encoder is written from (the
   union's `CodecShape.name` and `wire`, `codecWireNames` for cases), so
   the report is what `encode` writes; a route's either codec reports
   neither. Only the codec structs gain the two methods (`json.codec<T>()`'s
   and lsc/web's reply and either codecs): a program with none gets no new
   code, and a codec's `decode` and `encode` are as before. Tests:
   `tests/json_typed/codec_tags.lsc` (`tests/json_typed.rs`,
   `a_codec_reports_its_tag_key_and_tag_values`; node in
   `tests/node_json_typed.rs`, `codec_tags_on_node`), which checks for
   each type that `encode` writes each member's reported tag value.

## Spaced output: `json.encode<T>(value, spaced: true)` (Nov 24 2026)

`json.encode<T>` writes compact JSON. `spaced: true` writes the same JSON
with a space after each `,` and `:` outside a string, the form hand-written
writers and Python's `json.dumps` use, so a tool that built its JSON by
hand with `json.quote` can move to `json.encode` and keep its bytes, and
a person reading the text gets the spaces. Nothing else changes: no
indentation, numbers as `encode` writes them, and a string's contents,
its `,`, `:` and escaped quotes included, as they were. A `json.Raw`
member's separators get the same treatment as the rest: one that its
bytes already follow with whitespace (a Raw decoded from spaced or
indented text) gets no second space, and a compact one gets its space,
so a Raw of `{"a": 1}` or `{"a":1}` is written `{"a": 1}`.

1. The API is the parameter (language team, Nov 24 2026), default false.
   The linker (modules.lsc, `typedCall`) takes a second argument only as
   `spaced:` and requests an entry that takes the bool
   (`typedEncodeSpacedText<n>`, `CodecRequest.spaced`), which json_codec.lsc
   writes as the plain entry and, when the bool is true, lib/json's
   `typedSpaced` over its text: one pass after the encoder, not a second
   emit; these are tool and reading paths, not hot ones, and the API stays
   if the emit ever needs to be faster.
2. A `json.Codec<T>` gives the same through `encodeSpaced(value)`.
3. tests/json_typed.rs, `encode_spaced_writes_the_hand_written_separators`:
   strings holding `,`, `:` and escaped quotes are untouched, and the text
   equals a service's events.jsonl line and a backup tool's state.json as
   their hand writers wrote them, byte for byte.



## Indented output: `json.encode<T>(value, indent: n)` (Nov 25 2026)

`indent: n` lays the JSON out as Python's `json.dumps(value, indent=n)`
does, for a file a person reads (ci-use's summary.json, provenance
files): a newline and `n` more spaces
after each `{` or `[`, a newline at the level before each `}` or `]`, `,`
at a line's end, `: ` between a key and its value, and an empty `{}` or
`[]` on one line. A string's contents, its braces, commas, colons and
escaped quotes included, are as they were. Whitespace outside strings is
dropped first, so a `json.Raw` member, spaced or indented as it came, is
laid out like the rest. `indent: 0` puts each value on its own line,
unindented, as json.dumps does; a negative `n` counts as 0. Numbers are
`encode`'s (shortest round trip), not Python's repr.

1. The API is a label beside `spaced:` (language and standard-library teams,
   Nov 25 2026: one way to ask for layout), done the same way: the linker
   (modules.lsc, `typedCall`) requests an entry that takes the int
   (`typedEncodeIndentText<n>`, `CodecRequest.indent`), which json_codec.lsc
   writes as the plain entry and then lib/json's `typedIndented`, one pass
   after the encoder. `spaced:` and `indent:` together are a compile error,
   not a pick: `indent:` already writes `, ` and `: `.
2. A `json.Codec<T>` gives the same through `encodeIndented(value, n)`.
3. tests/json_typed.rs, `encode_indent_writes_json_dumps_layout` (native)
   and tests/node_json_typed.rs, `encode_indent_on_node`: the text equals
   json.dumps's own output for the same values (tests/json_typed/
   encode_indent.out); `encode_takes_spaced_or_indent_not_both`: the
   compile error.

## Scalar lists and objects on one line: `inline_leaves: true` (Dec 2 2026)

`json.encode<T>(value, indent: n, inline_leaves: true)` lays the text out
as `indent: n` does, except that each list or object whose items are all
scalars (strings, numbers, bools and nulls) stays on one line, spaced:

```json
{
  "name": "disk",
  "tags": ["ops", "disk"],
  "limits": {"critical": 3, "warn": 1},
  "points": [
    {"critical": 1, "warn": 0},
    {"critical": 2, "warn": -1}
  ],
  "holder": {
    "xs": []
  }
}
```

Files that people read and edit, such as registries and release
manifests, keep small lists and objects of scalars on one line, so a
program that wrote one had to lay its text out by hand.

1. A list or object that holds a list or an object, an empty one
   included, is laid out as `indent:` lays it out; an empty one stays
   `{}` or `[]`. A string's contents are left as they are, and a
   `json.Raw` member, compact or spaced, comes out the same.
2. `inline_leaves:` goes only after `indent:`: alone, after `spaced:` or
   before `indent:` it is a compile error that shows the call to write.
   It takes a `bool`, and `inline_leaves: false` gives `indent:`'s bytes.
3. The linker (modules.lsc, `typedCall`) requests an entry that takes the
   int and the bool (`typedEncodeLeavesText<n>`, `CodecRequest.leaves`),
   which json_codec.lsc writes as the plain entry and then lib/json's
   `typedIndentedLeaves`: one pass (`typedLeafOpens`) marks each `{` and
   `[` that holds no `{` or `[`, and a second lays the text out.
4. A `json.Codec<T>` gives the same through `encodeInlineLeaves(value, n)`
   (and `encodeInlineLeavesKeepVerbatim(value, n)` with `keep_verbatim:
   true`); `encodeIndented(value, n)` keeps `indent:`'s layout.
5. tests/json_typed.rs, `encode_inline_leaves_keeps_scalar_containers_on_one_line`
   (native) and tests/node_json_typed.rs, `encode_inline_leaves_on_node`:
   the text equals a reference writer's for the same values
   (tests/json_typed/encode_leaves.out); `encode_inline_leaves_goes_after_indent`:
   the compile error.

## Verbatim members kept under `indent:`: `keep_verbatim: true` (Dec 11 2026)

`json.encode<T>(value, indent: n, keep_verbatim: true)` lays the text out
as `indent: n` does, except that each `json.Raw.verbatim` member is
written byte for byte, its own whitespace (around it and inside it) and
any repeated key included, so a program can pretty-print a document that
holds verbatim values and get those bytes back exactly. With
`Registry(version: 1, targets: [Raw.verbatim(a), Raw.verbatim(b)])`:

```json
{
  "version": 1,
  "targets": [
    {"name":"a","host":"h"},
    {"name":"b","host":"h2"}
  ]
}
```

Without it, `indent:` lays a verbatim member out as any `Raw`'s, as
before (the `json.Raw.verbatim` item above).

1. Only `Raw.verbatim` members, and a `json.encodeRaw<T>` result that
   holds one (itself verbatim), keep their bytes. A `Raw.of` member, a
   decoded `Raw` and an `@extra` field's members are laid out as before.
   The rest of the text, strings included, is `indent:`'s, and a list
   or object that holds a verbatim list or object is laid out over lines,
   as any that holds one. A decode of the output into a `Raw` field gives
   the member's bytes back (its value's bytes; decode still refuses a
   repeated key in it).
2. `keep_verbatim:` goes last: after `indent:`, or after `indent:` and
   `inline_leaves:` or `compact_items:` (`json.encode<T>(value, indent: 2,
   inline_leaves: true, keep_verbatim: true)`, which keeps lists and
   objects of scalars on one line too, and a verbatim scalar inside one as
   it is). Alone, after `spaced:`, or before `indent:`, `inline_leaves:` or
   `compact_items:` it is a compile error that shows the call to write; a
   fourth label after `indent:` and `inline_leaves:` that is not
   `keep_verbatim:` (a typo of it) is an unexpected argument label, and so
   is one after `indent:` and `compact_items:` (`compact_items:` beside
   `inline_leaves:` gets `compact_items:`'s own error, "One list item a
   line", item 3). It takes a `bool`, and `keep_verbatim: false` gives the
   text the call gives without it, byte for byte. A struct or field that
   says `@wire(layout:)` keeps its layout, and a verbatim member inside it
   is written as it is.
3. The linker (modules.lsc, `typedCall`) requests an entry that takes the
   bool last (`typedEncodeKeptText<n>`, `typedEncodeLeavesKeptText<n>`
   with `inline_leaves:`, or `typedEncodeItemsKeptText<n>` with
   `compact_items:`; `CodecRequest.verbatim`). json_codec.lsc writes
   it as the plain entry with its `TypedOut.keep_verbatim` set, so
   `outRaw` records where each verbatim member's bytes start and end
   (`TypedOut.verbatim_spans`, as `str.length()` counts), and then lib/json's
   `typedIndentedKept` (or `typedLaidKept`, for a type with a layout
   plan, or `typedLaidItems` under `compact_items:`) copies those bytes and lays out the rest. A type that can't hold
   a `Raw` (a sure encode, `str`) gives `indent:`'s text.
4. `spaced:` and `json.Codec<T>`'s `encodeIndented(value, n)`,
   `encodeInlineLeaves(value, n)` and `encodeCompactItems(value, n)` still
   lay a verbatim member out; a `json.Codec<T>` keeps each `Raw.verbatim`
   member through `encodeKeepVerbatim(value, n)`,
   `encodeInlineLeavesKeepVerbatim(value, n)` and
   `encodeCompactItemsKeepVerbatim(value, n)` (tests/json_typed.rs,
   `codec_layout_methods_match_encode_calls`; node in
   tests/node_json_typed.rs, `codec_layout_on_node`).
5. lib/json/keepverbatim.test.lsc pins the spans and the layout's bytes
   (text before the member that is not ASCII included);
   tests/json_typed.rs, `encode_keep_verbatim_keeps_raw_verbatim_bytes`
   (native) and tests/node_json_typed.rs, `encode_keep_verbatim_on_node`
   pin `json.encode<T>`'s bytes (tests/json_typed/encode_keep_verbatim.out);
   `encode_keep_verbatim_goes_last_after_indent`: the compile error. The
   existing pins (raw_verbatim.out, encode_indent.out, encode_leaves.out,
   encode_layout.out) are unchanged.
6. One element a line for a list of plain values (not `Raw`) under
   `indent:` is not part of this option; a list of verbatim lists or
   objects gives that layout, as above, and `compact_items: true` ("One
   list item a line", below) gives it for any list.

## One list item a line: `compact_items: true` (Dec 11 2026)

`json.encode<T>(value, indent: n, compact_items: true)` lays the text out
as `indent: n` does, except that each list has its items one a line, each
item written compact. With `Registry(version: 1, targets: [a, b])`, each
target a struct:

```json
{
  "version": 1,
  "targets": [
    {"name":"a","host":"h","tags":["x","y"]},
    {"name":"b","host":"h2","tags":[]}
  ]
}
```

1. Why this shape: a file of records shows one record a line, so a diff
   shows each change as one line (a registry file written by hand in
   that shape is what this option replaces). `inline_leaves:`
   already keeps a list of scalars on one line; what no option gave was
   one record a line. So every list's items go one a line, a list of
   scalars too (`"names": [\n    "a",\n    "b"\n  ]`, as `indent:` has
   it), and the item is compact, not spaced: the bytes `json.encode<T>`
   writes for it alone.
2. Each item is written compact: `,` and `:` with no space, a list or
   object inside it on the same line, the whitespace a `json.Raw` item
   brought dropped, strings as they are. An empty list stays `[]`.
   Objects (structs and maps) are laid out as `indent:` lays them out,
   and a list that is an object's member has its items one a line at
   that depth. A value whose struct or field says `@wire(layout: compact
   | spaced)` keeps that layout, on its line.
3. It goes after `indent:`, in place of `inline_leaves:` (the two choose
   different layouts for a list of scalars, so not both), and before
   `keep_verbatim:`: `json.encode<T>(value, indent: 2, compact_items:
   true, keep_verbatim: true)` writes a `Raw.verbatim` item as it is.
   Alone, after `spaced:`, before `indent:` or beside `inline_leaves:` it
   is a compile error that shows the call to write. It takes a `bool`,
   and `compact_items: false` gives `indent:`'s text, byte for byte.
4. The linker (modules.lsc, `typedCall`) requests an entry that takes the
   bool third (`typedEncodeItemsText<n>`, or `typedEncodeItemsKeptText<n>`
   with `keep_verbatim:`; `CodecRequest.items`); json_codec.lsc gives its
   text through lib/json's `typedLaidItems`, which walks it as
   `typedLaidKept` does (with the type's layout plan, or none) and writes
   each item of a list it lays out over lines in the walk's one-line
   compact mode.
5. A `json.Codec<T>` gives the same through `encodeCompactItems(value, n)`
   and `encodeCompactItemsKeepVerbatim(value, n)`.
6. lib/json/compactitems.test.lsc pins `typedLaidItems`'s bytes;
   tests/json_typed.rs, `encode_compact_items_puts_each_list_item_on_its_own_line`
   (native) and tests/node_json_typed.rs, `encode_compact_items_on_node`
   pin `json.encode<T>`'s bytes (tests/json_typed/encode_compact_items.out);
   `encode_compact_items_goes_after_indent`: the compile errors. The
   existing pins are unchanged.

## One member's layout: `@wire(layout: compact | spaced)` (Dec 2 2026)

A call's options choose the layout of the whole document. A struct, or
one field, may say how its own value is laid out instead, whatever the
call's mode:

- `@wire(layout: compact)`: on one line, with `,` and `:`;
- `@wire(layout: spaced)`: on one line, with `, ` and `: `.

Under an `indent:` call, that is how a member stays on its key's line;
under a compact call, `spaced` spaces that member alone. So a byte-pinned
format that mixes layouts is said by its types, and no hand pass over the
encoder's text is needed. A release manifest, `indent: 2` with a few
members on one line:

```lsc
// run: lsc run --dev main.lsc
import lsc/json

struct AssetOf:
  asset: str
  bytes: int

struct Target:
  target: str
  @wire(layout: spaced)
  installer: AssetOf

fn main[log]():
  t = Target(target: "x86_64-unknown-linux-gnu", installer: AssetOf(asset: "lsc-install", bytes: 5))
  log(json.encode<Target>(t, indent: 2))
```

prints

```json
{
  "target": "x86_64-unknown-linux-gnu",
  "installer": {"asset": "lsc-install", "bytes": 5}
}
```

1. Everything inside a laid value that says nothing itself is laid the
   same way; a nested struct or field that says its own layout takes it
   (a `compact` member inside a `spaced` one is compact). A field's
   layout wins over its type's for that value. Both values write one
   line: only the call's `indent:` opens lines, so there is no value that
   opens them inside a one-line member.
2. Under `inline_leaves: true`, a value with a layout keeps it: a
   `spaced` member is what `inline_leaves` would write for one of
   scalars, and a `compact` member stays compact.
3. A layout binds every use of the type: a struct laid `compact` is
   compact in every document that holds it. A program that writes one
   type in two formats keeps a wrapper type for the second, or puts the
   layout on the field rather than the struct.
4. Decode ignores layout. All of `json.Codec<T>`'s encode methods
   (`encode`, `encodeSpaced`, `encodeIndented`, `encodeInlineLeaves`,
   `encodeCompactItems`, `encodeKeepVerbatim`,
   `encodeInlineLeavesKeepVerbatim`, `encodeCompactItemsKeepVerbatim`)
   apply it too, in their own modes. `json.encodeRaw<T>`
   gives the compact text: a `json.Raw` is a value, laid out by the
   document it goes into. A `json.Raw` inside a laid member is written in
   that member's form, its own whitespace dropped.
5. How it is built: json_codec.lsc gives a type that holds a struct or
   field with a layout a plan (`codecLaidPlan`: a node per struct, union,
   list and map type, each member's node and mode by its quoted JSON
   name), and its encode entries pass the encoder's compact text through
   lib/json's `typedLaid` with the plan and the call's mode, one pass that
   switches mode as it enters and leaves a member. A type with no layout
   anywhere in it gets no plan, and its entries are the code they were,
   so its speed and output are unchanged.
6. The values are `compact` and `spaced` only; any other is a compile
   error. A value that opens lines inside a one-line document, or that
   writes a `json.Raw` member's bytes unchanged under any mode, is added
   with the first format that needs it.
7. A pair or a tuple on the wire is a `@wire(shape: array)` struct
   ("Model rules" above, item 10), as `["pr-1", 3]` for `pr: str` and
   `count: int`; `@wire(layout: spaced)` on it writes `["pr-1", 3]` in
   a compact document.
8. Tests: tests/json_typed.rs, `layout_lays_a_member_out_on_one_line_over_the_calls_mode`
   (native) and tests/node_json_typed.rs, `encode_layout_on_node`
   (tests/json_typed/encode_layout.lsc); and
   `layout_writes_every_recorded_release_manifest_byte_for_byte`, which
   decodes each recorded release manifest with a copy of the release
   tool's manifest structs, `layout: spaced` on the four members
   its hand pass keeps on one line, and encodes it with `indent: 2`, byte
   for byte (tests/json_typed/manifests.lsc).

## Which encodes can fail: `str` for a type that can't (Nov 25 2026)

The encode-sure design, phase 1.

1. The encoder (lib/json/typed.lsc, `TypedOut`) fails in five cases and
   nowhere else: a float that is NaN or infinite (`outFloat`,
   `outFloat32`); a `json.Raw` checked again (`outRaw`); a model's
   `@check` that refuses (`outCheck`, `outCheckAt`, `outRefusal`,
   `outRefusalIn`); more than 512 open containers (`outTooDeep`); and a
   struct's `@extra` field holding a key its struct names, or a
   `json.Raw` that is no object (`typedExtraKey`, `typedExtraRaw`).
   Inside a `Secret`, any of these is told at it.
2. So `json.encode<T>(value)`, with `spaced:` and `indent:`, gives `str`
   when `T` holds no float, no `Raw`, no `@check` and no `@extra`, nests at most 512
   containers and does not hold itself (json_codec.lsc,
   `codecEncodeSure`). Any other `T`, and every `json.Codec<T>` method,
   gives `str | JsonError`, as before. A `T` that gains such a field turns
   its encode calls fallible again, and a caller that dropped its fallback
   gets a type error at the call.
3. A sure encode has no failure path. Its encoders,
   `typedEncodeSure<n>`, are written from the same shape walk as the
   fallible `typedEncode<n>` (`codecEncoder` with `sure`), never shared
   with them, and write to a `TypedSureOut`, which has no failing writer
   and no `failure`: a float, `Raw` or `@check` writer emitted against it
   does not compile. They keep no depth; `codecEmitSure` walks the type
   as it writes them and refuses the link, an internal error, at a type
   it meets again or a depth past 512. The entry returns the text in a
   block of its own length, as `outFinish` does.
4. The dead checks (phase 4 of the encode-sure design). On a sure encode's
   value, a `!`, a `catch`, an `is json.JsonError`, an `is not
   json.JsonError` and a `| is json.JsonError:` case are the check's errors,
   as on any other value that can't fail ("nothing to bubble", "`catch`
   replaces an error, and this value is never one", "this test is never
   true"). The value is the call, or a name a plain `x = ...` or a `let`
   binds when its type holds no error and its initializer's result is a
   sure encode on every path: the call, or an `if` or `if v:` whose arms
   are sure encodes or string literals (typer_errors.lsc,
   `sureEncodeResult`). A value computed from one, such as
   `json.encode<P>(p).length()`, is not one. `lsc fix` takes each out
   where it can place it (`needless-bang`, `needless-catch`,
   `dead-type-test`); a branch that reads the error checks with the value
   a `JsonError` there, so its body adds no second error. An `is str`
   / `is str` test of such a value, always true (`is not`: always false),
   stays legal: `lsc check` warns of it (redundant_coalesce.lsc,
   `encodeBridgeWarnings`), a build or run prints none (run.lsc,
   `withoutBridgeWarnings`), and a plain `lsc fix` settles it where it is
   an `if`'s whole condition. From phases 1 to 3 the dead checks
   built with a warning, a bridge for hosts on an older lsc; phase 4
   ended it once every repo's sweep had landed.
5. Tests: tests/json_typed.rs,
   `a_sure_encode_gives_str_and_the_fallible_encoders_bytes`,
   `each_kind_that_can_fail_keeps_its_error` and
   `a_dead_check_on_a_sure_encode_is_an_error_and_lsc_fix_takes_it_out`;
   tests/fix_encode_bridge.rs; tests/fix_left_counts.rs;
   tests/node_json_typed.rs, `a_sure_encode_on_node`; and
   compiler/lsc/codec_sure.test.lsc, the emitter's own check.

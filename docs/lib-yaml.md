# The `lsc/yaml` package

YAML for LightScript, written in LightScript in `lib/yaml/`, with no
capability. It reads one YAML 1.2 document strictly, and every refusal of
a text names its line and column and carries a stable `code` (`toJson`,
which takes a `Value`, has no positions and gives line and col 0). It writes YAML in
serde_yaml 0.9's layout. Its scope, set by the package's scope decision,
is one reader for every program of ours that reads YAML, in place of the
hand parsers our survey of them found.
The package's doc comments and its row in docs/reference.md's package
table are the reference; this page has the design.

## The package

1. `lib/yaml/package.lsc`: name `lsc/yaml`, version `0.3.0`, no
   capabilities, one dependency (`lsc/json`, by path).
2. Files:
   - `reader.lsc`: the reader, our OpenAPI importer's YAML reader
     (`yamlToJson`) moved here (Q1). One pass
     over the bytes feeds a `Sink`, which either writes JSON straight into
     a `json.JsonWriter` or keeps the events.
   - `parse.lsc`: `parse`, `toJsonText` and `events` on top of the reader,
     YAML 1.2 core resolution (`coreToken`), the JSON token for a plain
     scalar (`jsonToken`) and the canonical key duplicates are judged by
     (`canonKey`).
   - `options.lsc`: `ParseOptions`, `Resolve` and the `Event` types.
   - `serde.lsc`: serde_yaml 0.9's reading of a plain scalar, which
     `resolve: .serde_yaml` and `write`'s quoting use.
   - `value.lsc` (`Value`, `Mapping`, `Sequence`, `Missing`, `YamlError`),
     `write.lsc`, `front.lsc` (front matter), `convert.lsc` (`fromJson`,
     `decode`, `encode`) and `tojson.*.lsc` (`toJson`).

## Three ways to read

| call | gives | for |
|---|---|---|
| `parse(text, options)` | `Value \| YamlError` | config and front matter a program reads as data |
| `toJsonText(text, options)` | `str \| YamlError` | a large document handed on as JSON (an OpenAPI spec), with no tree built |
| `events(text, options)` | `List<Event> \| YamlError` | a caller with its own reading of scalars (aws-guard's over-hold policy, Q3) |

1. `events` gives `MapStart`, `SeqStart`, `CollectionEnd` and `Scalar`,
   each with its line and column. Keys and values alternate inside a
   mapping. A scalar's text has quoting, escapes, folding and chomping
   applied and is otherwise as written (`010` stays `010`), with its
   style and tag. An empty node is the plain scalar "".
2. `toJsonText` writes JSON with no spaces, mappings in key order. Under
   `.core`, a plain integer keeps every digit, however long (JSON has no
   limit); `.serde_yaml` and `parse` refuse one past 64 bits
   (`integer_out_of_range`), since a `Value` can't hold it. Two of the six
   pinned OpenAPI specs hold such an integer, so OpenAPI readers use
   `toJsonText`, as our OpenAPI importer's reader did. Likewise a float
   past `float64`'s range (`1e999`): `toJsonText` writes it as written,
   `parse` refuses it under `.core` (`float_out_of_range`) rather than
   read it as infinity, and `.serde_yaml` reads it as a string. A float
   too small for `float64` (`1e-999`) is read as 0, or -0, under both.
   `.inf`, `-.inf` and `.nan`, written so, are floats in a `Value`, which
   `toJson`, `toJsonText` and `decode` refuse (`unsupported_yaml_float`).
3. `parse` builds its `Value` from the events. An empty document is
   `null` (`toJsonText` refuses it, `empty_document`; `events` gives no
   events).

## What it reads and refuses (Q2)

1. Reads: block and flow collections (a flow collection may span lines),
   plain, single- and double-quoted scalars on one line or several,
   literal `|` and folded `>` block scalars with chomping and indentation
   indicators, comments, a leading byte-order mark, and `---` and `...`
   around the one document. A plain scalar loses only the spaces and tabs
   at its end, YAML's white space; a no-break space there stays.
2. Refuses, with line, column and `code`: anchors and aliases
   (`unsupported_anchor`, `unsupported_alias`), a tag not in
   `options.tags` (`unsupported_tag`), directives, explicit `?` keys, a
   plain `<<` key (`unsupported_merge_key`), a second document, a tab in
   indentation, a collection as a key (`trailing_content` in block
   style, where the line reads as a flow collection with more after it;
   `non_scalar_key` in a flow mapping), and a duplicate key at any depth,
   flow included (`duplicate_key`).
3. Caps (Q3): nesting past `max_depth` (128, `max_depth_exceeded`),
   where the outermost node is depth 0, so a scalar can sit inside at
   most 128 nested collections and a 129th collection reads only when
   empty (our OpenAPI importer's reader also read a 129th flow mapping
   whose values were all empty, such as `{c}` or `{c: }`); and a text
   past `max_bytes` (64 MiB, `too_large`, refused before any of it is
   read; `splitFront` counts the front matter alone). Both are raisable
   in `ParseOptions`.
4. Tags are opt-in: `options.tags` maps each tag allowed to the JSON key
   `toJsonText` wraps its node in (`"!Ref": "Ref"` writes `!Ref x` as
   `{"Ref":"x"}`; a tagged scalar is a string). `events` gives the tag as
   written. `parse` refuses any tag, since a `Value` has no place for one.

## Resolution (Q3b)

`resolve: .core`, the default, is YAML 1.2's core schema, as
our OpenAPI importer's reader resolved it. `resolve: .serde_yaml` is 0.2's reading, which the
assort port was built on and opts into. They differ on three
forms of plain scalar: zero-led digits (`007`: 7 under core, a string
under serde_yaml), `0b` integers (a string under core, an int under
serde_yaml) and signed `0x`/`0o`/`0b` integers (likewise). Under core a
plain mapping key is written as its value's JSON token, so `200` and
`0200` collide; under serde_yaml a key keeps its text. Neither reading
takes YAML 1.1's `yes`/`no`/`on`/`off` as booleans; a caller that must
agree with a YAML 1.1 reader (CloudFormation) applies its own policy to
`events`.

`.inf` and `.nan` are floats in a `Value`, and refused by `toJsonText`,
`decode` and `toJson` (`unsupported_yaml_float`), since JSON has no number
for them (the language lead's call, Dec 6, 2026). `toJsonText` and `decode` name
the line and column where the float is written; `toJson(v)` gives
`str | YamlError` with line and col 0, since a `Value` keeps no
positions.

## Writing

`write(v)` lays a `Value` out as serde_yaml 0.9.34's `to_string` does,
with one exception: a key of more than 128 bytes, or one with a line
break, is written on one line (double quoted when it holds a line break),
where serde_yaml writes an explicit `? key`, which this reader refuses.
`write` quotes a string that either reading would take as anything but a
string, so its text reads back the same under both.

## How it is checked

1. `lsc test lib/yaml`: the 0.2 cases (scalars and structure read with
   `resolve: .serde_yaml`; round trips of `write`, the serde_yaml goldens
   read back, front matter and typed `decode` under both readings), and
   0.3's own in `tests/core.lsc`: core scalars and JSON tokens, the
   structure refusals, the caps, events with positions, a CloudFormation
   template with short tags, and an OpenAPI-shaped spec; and
   `tests/matrix.lsc`, each refused construct at the top level, nested
   and in flow style where YAML allows it, and each cap at its limit and
   one past it. Each row goes through `toJsonText` and `toJson(parse(...))`
   under both readings, which must agree, and through `events`, which must
   read what they read and refuse what they refuse at the same line,
   column and code, but may read a row refused only for a value's
   resolution (`integer_out_of_range`, `float_out_of_range`,
   `unsupported_yaml_float`). When its text is empty or ends in a line
   break and holds no `---`, it also goes through `splitFront`, which must refuse it with
   the same code and column one line down, read it when it is a mapping,
   and refuse a sequence with `front_not_mapping`.
2. Parity, `lib/yaml/parity/tests`: each text goes through four readers.
   Our OpenAPI importer's reader (`p1.lsc`, a copy of its source) against
   `toJsonText`, and lsc/yaml 0.2 (`v02/`, frozen) against `.serde_yaml`,
   each pair giving the same JSON or the same refusal, but for the
   differences the 0.3.0 design chose, each named in `main.lsc`: against
   P1, a `<<` key and the codes now named at their own token
   (`movedCodes`; for these, line and column are not compared); against
   0.2, the refusals the decision added (`decided`), a structural refusal
   that the P1 comparison holds to P1 (`as_p1`), the line break 0.2 added
   at the end of a text (`eof_break`), lines of only spaces and tabs,
   which 0.2 read as empty in a block scalar (`space_line`), and any text
   0.2 refused, whatever 0.3 gives (refusal codes are not compared then);
   against both, white space past ASCII at the end of a plain scalar,
   which both old readers trimmed. The texts are the old reader's own
   test cases, a few of the harness's, and cases drawn from a seed. `lsc test lib/yaml` runs it with
   2,000 drawn cases; `lsc run lib/yaml/parity/tests -- <seed> <cases> --
   <file.yaml>...` runs more, and the specs. On the six YAML specs our
   pinned API catalog reads (18 MB in all), `toJsonText` gives JSON
   byte-identical to the old reader's.

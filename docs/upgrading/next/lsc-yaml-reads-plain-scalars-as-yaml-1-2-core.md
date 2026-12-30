---
kind: behaviour
fix: none
pr: 39689
---

# lsc/yaml 0.3 reads plain scalars as YAML 1.2 core by default, reads full YAML 1.2 data syntax, and refuses `? ` keys, `<<` and duplicate flow keys

lsc/yaml 0.3.0 reads YAML through the reader our OpenAPI importer used, under the package's scope decision of Dec 6, 2026.

1. What changed.
   1. **The default reading.** A plain scalar resolves by YAML 1.2's core schema unless `ParseOptions(resolve: .serde_yaml)` asks for 0.2's reading. Three forms read differently:
      - zero-led digits (`007`, `-012`) are the ints 7 and -12, not strings;
      - `0b101` is the string "0b101", not 5;
      - a signed `0x`, `0o` or `0b` integer (`-0x1f`, `+0o7`) is a string, not an int.
      - Under core, a plain mapping key is written as its value's JSON token, so `200` and `0200` are both the key "200" and collide; under `.serde_yaml` a plain key keeps its text, as in 0.2.
   2. **What it reads now.** Folded `>` scalars, quoted and plain scalars over several lines, multi-line flow collections, `---` and `...` around the one document, a leading byte-order mark (which no longer ends up in the first key), and tags listed in `options.tags` (in `events` and `toJsonText` only). A plain scalar loses only the spaces and tabs at its end, YAML's white space: a no-break space or other white space past ASCII there stays in the text, where 0.2 trimmed it (`a: x\u{a0}` is "x\u{a0}", not "x").
   3. **What it refuses now.** An explicit `? ` key (0.2 read one); a plain `<<` key (YAML 1.1's merge key); a duplicate key inside a flow mapping (`{b: 1, b: 2}`, which 0.2 read); nesting past `max_depth` (128) and a text past `max_bytes` (64 MiB), both raisable. Under core, `parse` refuses a float past `float64`'s range (`1e999`, `float_out_of_range`), which 0.2 read as a string; `.serde_yaml` still reads it as one. `decode` and `toJson` refuse `.inf` and `.nan`, which they wrote as JSON `null` (`unsupported_yaml_float`; `decode` names the line and column where the float is written). A `decode` refusal's one `invalid_yaml` problem now carries the YAML refusal's code in `got` (`unsupported_yaml_float`, `duplicate_key`, ...), where it was empty.
   4. **`write`.** A key of more than 128 bytes, or one holding a line break, is written on one line, double quoted when it holds a line break, where 0.2 wrote serde_yaml's `? key` layout, which 0.3 refuses to read. A string that core reads as a number (`1e999`) is quoted.
   5. **New.** `toJsonText(text, options)`, `events(text, options)`, `ParseOptions`, the `Event` types, and `YamlError.code`. `parse`, `splitFront` and `decode` take `options` as an optional last argument. `splitFront`'s own refusals carry the codes `no_front_matter`, `unclosed_front_matter` and `front_not_mapping`.
   6. **`toJson(v)` returns `str | YamlError`**, where it returned `str`: a caller that used its result as a `str` no longer compiles. Pass the error up with `yaml.toJson(v)!`, or handle it.
   7. **Messages.** Most `YamlError` messages and some columns changed; match on `code` (`duplicate_key`, `unsupported_anchor`, `tab_indentation`, ...), not on the message.
2. What they see. A value that was a string is an int (`version: 010` is 10), or the other way round (`mask: 0b11` is "0b11"); a text with `? key` or `<<:` that loaded no longer does, with a `YamlError` naming its line; a text that 0.2 refused with "folded scalars (`>`) are not supported" now loads.
3. Who it hits. A program that reads YAML through `lsc/yaml` and relies on 0.2's reading of zero-led, `0b` or signed-radix plain scalars: the assort port, whose lsc pin moves to a release with this only through its own pin bump. At that bump it passes `resolve: .serde_yaml` and handles `toJson`'s error (its `json.decode<Row>(yaml.toJson(front))` becomes `json.decode<Row>(yaml.toJson(front)!)` or the like).
4. What to do. To keep 0.2's reading, pass `yaml.ParseOptions(resolve: .serde_yaml)` to `parse`, `splitFront`, `toJsonText` or `decode`. Where `toJson(v)`'s result is used as a `str`, pass its error up with `!` or handle it. Quote a key or value whose reading must not depend on the schema. Replace a `? key` with a plain or quoted key, and a merge key with the merged entries written out.

## Behaviour change

lsc/yaml's `parse` reads plain scalars by YAML 1.2 core by default (next release): `007` is 7, `0b101` and `-0x1f` are strings; `resolve: .serde_yaml` keeps 0.2's reading. It refuses `? ` keys, `<<` keys and duplicate flow keys that 0.2 read, and reads folded and multi-line scalars that 0.2 refused.

Not loud: ☑️ the language lead's call on the package's scope decision (Q3b, Dec 6, 2026: "`.core` by default; `assort` opts into `resolve: .serde_yaml` … note the default flip in `docs/upgrading/`"); how a scalar in a data file resolves is a run-time answer about that file's text, which no compile error can see.

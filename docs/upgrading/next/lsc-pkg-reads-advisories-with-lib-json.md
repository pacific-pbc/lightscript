---
kind: behaviour
fix: none
pr: 8120
---

# `lsc pkg` reads advisories with lib/json's strict parse, and says so in lib/json's words

1. What changed. The OSV advisories that `lsc pkg` reads (`pkg_osv.lsc`)
   are parsed with `json.parseStrict` instead of the hand-written strict
   parser in compiler/lsc2's `pkg_json.lsc`, which is gone; the file
   keeps the limits and turns lib/json's document into its values. Input
   over 1 MiB, nesting deeper than 64 and a member name given twice are
   refused as before.
2. What they see. The same texts are refused. A text over 1 MiB gets
   the same words as before. A text whose only fault is nesting deeper
   than 64, and no deeper than 512, gets the same words and byte as
   before (`invalid JSON at byte <n>: nested too deeply`); one nested
   past 512 is refused by lib/json's own limit instead, as `nesting
   depth exceeds 512` at the byte of the 513th open bracket. Faults are
   now found in a fixed order rather than in text order: lib/json's
   parse first, which stops at the first syntax fault or at that
   512-deep limit, whichever comes first in the text; then a member name
   given twice; then nesting past 64. So a text with more than one fault
   may name another one than before. Every other refusal now reads as
   lib/json words it, after the same `invalid JSON at byte <n>: `, and
   some name another byte: `expected a value` is `expected a JSON
   value`, `the member `a` appears twice` is `duplicate object key: "a"`
   at the name's first byte (byte 7, not 10, in `{"a":1,"a":2}`), `a
   lone surrogate` is `high surrogate needs a low surrogate`, `lone low
   surrogate` or `expected a low surrogate`, and so on
   (compiler/lsc2/pkg_json.test.lsc lists each).
3. Who it hits. A script that matches the words of `lsc pkg`'s refusal
   of a broken advisory. None is known in this repo or its consumers.
4. What to do. Match the new words, or only `invalid JSON at byte`.

## Behaviour change

`lsc pkg`'s refusal of a broken advisory names the fault in lib/json's
words, for some faults at another byte, and for a text with more than
one fault, perhaps another fault (next release; point 2 above).

Not loud: ☑️ the words of a refusal of input `lsc pkg` already refused
are no program's code, so no compile error can see them; a changed
message gets an entry here.

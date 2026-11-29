---
kind: break
fix: none
pr: 21084
---

# `json.DecodeError` gains `object`, the model the decode read

1. What changed. `json.DecodeError` has a new first field,
   `object: str`: the type the `json.decode<T>` call reads, as the
   program writes it (`BuildResult`, `models.Item`, `List<Item>`), set
   by every typed decode, so a program that decodes several models can
   map a refusal to its own error in one line, as
   `if e.object == "BuildResult": ...`.
2. What they see. A program that builds a `json.DecodeError` itself, as
   a test double does, gets a compile error naming the missing field
   `object` at the literal. Reading a decode's error, its `message`,
   `at`, `problems` and `more`, is unchanged, apart from the `--dev` and
   test builds' notes (docs/upgrading/next/dev-builds-name-a-model-rules-attribute.md). The report
   that `main` prints for a `DecodeError` it passes up gains an
   `object: <type>` line after the message.
3. Who it hits. Only code that writes a `json.DecodeError(...)` literal;
   a search of this repo found none outside lib/json/typed.lsc and the error fixture tests/errors/json-decode-error-object.lsc.
4. What to do. Add `object:` to the literal, the name of the model it
   stands for, as `json.DecodeError(object: "Config", message: ..., at:
   0, problems: [], more: 0)`.

---
kind: new
fix: none
pr: 38375
---

# A type's JSON Schema at run time: `json.schema<T>()`

`json.schema<T>()` gives `T`'s JSON Schema as a `json.Raw`, made when
the program is linked from the shapes the codecs come from, so the
struct a model's reply decodes into is the schema the model is sent.
With no option it is `lsc schema`'s text for `T`. `inline: true` writes
every struct in place, with no `$defs`, members in declared order and
each object's keywords as `type`, `additionalProperties`, `required`,
`properties`. `strict: anthropic` and `strict: openai` write it for
that provider's structured outputs: every object closed, every member
required, no `default`, a bound the provider doesn't take carried into
the field's `description` (decode still enforces it), and a shape or
size the provider can't take a compile error at the call. Written in
place (`inline: true` or `strict:`), a schema of more than 50,000
schemas, which types used in several places and nested deep reach fast,
is a compile error at the call naming the type, checked as it is
written. A program that makes no such call compiles as before
(docs/l1-json.md, "A type's JSON Schema at run time").

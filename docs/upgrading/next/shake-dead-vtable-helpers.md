---
kind: behaviour
fix: none
pr: 40002
---

# JS builds omit unused compiler-generated interface tables and cache declarations

1. Node, script and DOM builds now omit an unused compiler-generated
   `$hN` interface table together with the methods and runtime reached only
   through it. A live interface conversion still keeps its table, getters
   and methods. Bare uninitialized compiler-generated literal-byte and
   computed-constant cache declarations are also omitted when unused.
2. No source changes are needed. Exports and LightScript program behaviour
   are unchanged. Arbitrary initializers remain roots; this is not general
   JavaScript dead-code elimination.

## Behaviour change

JavaScript appended after a build can no longer rely on unused internal
`$hN` tables or cache variables being present. Use the module's exports,
not generated internal names. A direct read of a removed internal name
throws a ReferenceError; a `typeof` probe sees `undefined`.

Not loud: ☑️ lsl-compfix, Dec 7 2026: the compiler cannot check JavaScript
appended to its output after the build. Unused generated declarations are
internal names, not module exports; source programs keep the same behaviour.

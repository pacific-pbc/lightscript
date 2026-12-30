# Complete original source units

`lsc source-ranges file.lsc --kind fn --name main --json` reports metadata and
half-open **original UTF-8 byte offsets**, never reconstructed source. The
short form is `--select fn:main`; it splits at the first colon only. Use
`--kind` and `--name` as separate argument values for arbitrary names,
including quotes, colons and newlines in test names. No shell interpretation
is part of this API.

## Plural exact-name query

`lsc source-ranges file.lsc --name main --json` (without `--kind` or
`--select`) returns **all supported top-level exact-name matches** in source
order. Actual kinds and `owner: []` are retained, including identical kind/name
duplicates at distinct byte positions. No supported top-level match is a
successful `ranges: []`, including a name found only nested or as a member.
Imports and scopes are never selected. An empty query name is exact, never a
wildcard (current grammar refuses empty test names). Matching is literal, not a glob,
prefix, case fold or normalization.

This is a plural bounded-domain query, not unique identity resolution. Zero,
one or multiple entries make no statement about nested/member/global
uniqueness. There is no container promotion. The complete strict parse and
byte validation still precede every result, including an empty list.

The existing `--kind`/`--name` and `--select` forms remain unique exact-identity
operations, with their original absent/ambiguous/unsupported errors below.
Explicit `--kind ""` and `--select :name` are invalid, not name-only mode.
Repeated/conflicting selector options are usage errors. Values consume the
next argument literally (even `--debug`); all forms require `--json`.
Nonempty `--owner` remains unsupported in both modes.

Schema 1 contains `schema_version`, `compiler_version`, `source_sha256`, `source_bytes` and
`ranges`. Each range contains `kind`, `name`, `owner` (empty in v1), `start`
and `end`. Consumers must bind offsets to the exact source hash and byte
length, and record the compiler version. The helper does no dependency
closure, reference following, import loading or semantic type checking.

## Supported identities

Top-level `fn`, `const`, `type`, `unit`, `struct`, `error struct`, `interface`,
`error interface`, `service`, `describe` and `it` are exact identities.
Containers include all original methods, setup and nested tests. The parser
records identities at successful original top-level parse boundaries, before
synthetic test functions or other finishing transformations. Formatter item
spans and generated AST items are never zipped together.

Methods and nested tests are not selectable in schema 1. The library's
`UnitSelector.owner`, and the CLI's repeatable `--owner` argument, explicitly
refuse nonempty owner paths as `unsupported-selector`; they never silently
promote a member to a container. A caller may explicitly select the whole
outer container instead. In the unique exact-identity forms, a missing top-level
function found only as a method gives `owner-required`; a missing top-level test
found only nested gives `nested-unsupported`. Other zero exact matches give
`absent`, and multiple exact matches give `ambiguous`.

Kind strings are exact: `error struct` is not `struct`, and `error interface` is not `interface`. Visibility, `gpu` and `@extern` modifiers do not change a function's kind/name. Test names are decoded native string values, not their quoted spelling.

## Original-byte ownership

Cuts are found by scanning original bytes between validated real tokens, using native trivia terminators, not relocated lexer comment records. Native `~` group openers retain their real spelling; their inserted empty closing token is accepted only at the preceding real token end with a matching group opener. It supplies no fabricated bytes.

All catalog entries, including unselectable imports and scopes, form an
ordered, nonoverlapping byte partition of a nonempty parsed file. The first
entry starts at byte zero; the last ends at EOF. An empty/comment-only file
has no entries: unique identity selection is absent, and a name query returns
`ranges: []`.

1. Every byte between the first and last parsed tokens of an item stays in
   that item, including modifiers, annotations, documentation and comments.
2. A gap before the next item belongs to the previous item up to the first
   standalone comment no more indented than that next item's first token,
   or the start of that item's first-token line if no such comment exists.
   The rest leads the next item. Blank lines preceding that cut stay with
   the previous item. Header trivia belongs to the first entry.
3. Same-line trailing comments stay with the preceding item. Indented
   end-of-body comments stay with it too, even when the lexer attaches them
   to the next token. An indented comment after a new outer gap comment is
   an ambiguous interleaving: the helper refuses `ownership` instead of
   trimming or guessing. EOF trivia belongs to the last entry.
4. Token character columns are converted to byte offsets with checked
   UTF-8 stepping. Every token's original spelling is compared with the raw
   input bytes; normalized comment text is never used to reconstruct bytes.
   All item bounds and attached documentation lines are checked.

## Full parse, bounded domain, failures

The complete source must lex and parse with the strict current grammar,
including test-block finishing, group errors and stray-docstring checks,
before selection. There is no historical-grammar fallback, fixer, migration,
prefix parse, silent clipping or partial-success result. Invalid UTF-8 is
refused by the CLI before parsing.

This helper, not ordinary compilation, applies nesting limits of 128 to
active recursive parser/rewriter and literal entries, structural brackets and
expression AST depth. One nested expression can consume several active parser
entries: this is not a promise of 128 semantic nesting levels. The AST check
is iterative so a long flat additive/postfix chain cannot overflow the native
finishing traversal. Test setup is checked before its first-pass nodes are
dropped, and generated test functions are checked again before finishing. Large shallow files have no
file-byte or total-token cap. These limits conservatively refuse unusually
deep otherwise-valid code as `resource-limit`; they never return a shortened
range. Native lexer protection applies before nested literal/interpolation
recursion. Syntax-help paths which would re-lex without that protection are
not used by this bounded entry. The ordinary compiler keeps its existing
unbounded behavior.

CLI errors are stable categories only (`usage`, `read`, `encoding`, `parse`,
`mapping`, `ownership`, `resource-limit`, `unsupported-selector`, `owner-required`, `nested-unsupported`, `absent`,
`ambiguous`, `version`); parser excerpts, source text, selector names and
paths are not forwarded. A successful result is metadata only. No output
from an error is a source-unit catalog.

Synthetic qualification lives in `compiler/lsc/source_units.test.lsc`.
This document describes the contract, not a claim of consumer rollout.

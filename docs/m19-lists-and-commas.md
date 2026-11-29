# M19: newlines separate items, collection `for` and `if`, null-skipping items, and `await f()`

The design is the gavels of Sep 28 2026 on collections and task lists
("lists newline", "collection for" with collection `if`), and on
the syntax batch of 01:45 UTC
(commas optional wherever a newline separates items; `subtitle?`; `await f()`
for a bare wait).

## Newlines separate items

1. Inside `[` and `]`, `(` and `)` of a call or a parameter list, and a
   struct literal's parentheses, a line break separates two items as a comma
   does. A struct definition's fields are already one per line.
2. Commas stay valid. A trailing comma is allowed.
3. An item that spans lines continues when its line ends with an operator,
   an opening bracket, or a comma, or when the next line is indented further
   than the item's first line.
4. `lsc fmt` writes a multi-line list without commas, one item per line, and
   a one-line list with `, `.

## Collection `for` and `if`

1. Inside a list literal, `for x in xs: e` adds one item per `x`, and
   `if c: e` adds `e` only when `c` holds. They nest, and an `else` is not
   allowed in the literal form.
2. The items are computed in order, once. A `for` over a list is a pure loop;
   `for u in urls: task fetch(u)` makes a list of tasks, which M18's rules
   then govern.
3. The literal's element type is the union of its items' types.

## Null-skipping items

1. `e?` as a list item adds `e` only when it is not `null`; the item's type
   loses `null`.
2. `?` after an item is valid only directly in a list literal (map literals
   come with map literal syntax, later).

## `await f()`

1. `await e` as a statement waits for `e` and discards its value.
2. `lsc fmt` writes a statement `<= e` or `e.await` as `await e`. `x <= e`
   stays; `.await` inside an expression stays.
3. `await e!` bubbles the waited result's error, as `<= e!` does.

## Tests

1. Programs in tests/programs print their `// expect:` lines, covering each
   rule, including nested `for` and `if`, `for` making tasks, `e?`, and
   multi-line calls, parameters and struct literals without commas.
2. Programs in tests/errors fail with their `// error:` text: `else` in a
   collection `if`; `e?` outside a list literal; an item whose type is not
   nullable with `?`.
3. `lsc fmt` tests cover each formatting rule, and the AST comparison of M17
   holds across every fixture.

## Implementation choices

1. Newline separators apply to square-bracket item lists, including capability
   lists and binding patterns, and to call, struct, and closure/function
   parameter lists. Angle-bracket type lists keep their commas.
2. A continuation compares indentation with the item's first source line.
   Nested delimiters establish their own item boundaries. The formatter keeps
   its 100-column layout: short lists become one line; multiline output uses
   newline separators. Comments can keep a short list multiline.
3. Collection clauses take one item expression, which can itself be a clause.
   A collection `for` accepts a list and visits it sequentially. Explicit calls
   and task starts keep their ordinary capability checks and evaluation order.
   Ordinary `if` expressions remain available inside parentheses or with brace
   bodies; the formatter adds parentheses when converting their braces.
4. A null-only skipped item contributes `never`, so `[null?]` is empty and
   accepts an annotated element type. Without an annotation, it infers
   `List<never>`. An entirely empty `[]` still needs its existing type context.
5. Bare `await` uses the existing wait-statement AST. Ordinary statement
   positions discard the result; existing implicit tail-result behavior stays.
   This preserves the M17 AST comparison when the formatter rewrites `<=`.

## Ambiguous lines (review of Sep 28 2026)

Before M19, a line inside brackets that started with an operator, `(`, `[`
or `.` continued the item above it. M19 makes a newline a separator, so the
same source could change meaning silently. These rules keep every old
program's meaning or reject it:

1. Inside a list literal, a call's arguments or a parameter list, a line
   that starts with a binary operator that is also a prefix (`-`, `+`), or
   with `(` or `[`, after an item that could take it as an operator, a call
   or an index, is a compile error:
   ``this line could continue the item above or start a new one: add a comma to start a new item, or parentheses to continue it``.
   Changed on Nov 15 2026 (154 hits of this error in 48
   hours of agents' transcripts, most of them `[`, `(` and `+` lines):
   a line that starts with `+` continues the item, and in a list literal
   or a call's arguments one that starts with `(` or `[` starts the next
   item. No program that has built since M19 changes meaning, since each
   was this error; a `(` or `[` line written before M19, which called or
   indexed the item above, now starts an item. `-` keeps the error, as do
   `(` and `[` under a collection `for` or `if` item (in its body or at
   the list's indentation after it) and in other bracket lists (a struct
   literal's fields, a parameter's default, `Map(...)`'s pairs), and all
   four after a parameter's type; the error has a help line that names
   the line's first token. The older exceptions stay: a line that starts
   with a tuple, and one after an item that a `?` skips when null.
2. A line that starts with `.` continues the item above, as before M19.
3. At statement level, a line that starts with `(` after a complete
   expression is a compile error with the same kind of message, in place of
   an unknown-name error. Changed on Oct 13 2026 (d85759): a line that starts with a tuple, a `(` with a comma at its
   top level, starts a new statement. `(5)` keeps the error.
   Changed on Nov 4 2026: the error stays only
   after an expression statement, a bare value or call such as `show` or
   `f(x)`, whose value the `(` could call, and its message names the rule
   ("this line could call the value that ends the line above: a line that
   starts with `(` after an expression statement is refused"). After a
   binding, an assignment, a `return`, a wait or an `if`, `for` or
   `while`, the line starts a new statement: nothing after a newline at
   statement level ever continued the line above, so no program changes
   meaning. The statement that the line follows is the one at its
   indentation (src/parser.rs, `paren_line_could_call`), so `v = if c: 1
   else: f(2)` or a block whose last line is `print(v)` ends before it.
4. Inside a collection `for` or `if` body, the same rules apply, measured
   against the body's own first line.
5. `lsc fmt` never writes a line that rule 1 rejects: it puts a long
   operator expression inside parentheses, as it already does.

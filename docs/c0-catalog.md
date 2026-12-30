# C0: doc comments and annotations for Catalog

Milestone C0 of the Catalog API standard
(the Catalog API standard design decision, section
12). The compiler keeps `///` doc comments and `@` annotations in the
syntax tree, checks them, applies the build refusals of the standard, and
prints them as JSON with `lsc catalog --dump`. Nothing reaches codegen: a
program builds to the same LLVM IR and the same node module with or
without them.

## Takeaways

1. A `///` comment attaches to the next fn, struct, error struct, field,
   interface, interface method or type. Its first line is the summary;
   `when:`, `why:` and `how:` start the guide sections.
2. The closed annotation set: `@op`, `@status`, `@cost`, `@deprecated`,
   `@hint`, `@log`, `@open`, `@sensitive`, `@verbatim`, `@wire` and
   `@check` of typed JSON, `@route` of lsc/web's typed client
   (docs/l10-web.md, "Typed client"), and, experimental, `@declares` and
   `@reads`. The form is `@name(...)` on the line before the item, or before
   it on the item's line. Any other name is an error.
3. An operation is a `pub fn` with `@op`. Its effects come from its
   capabilities: any capability that can change something, `net`
   included, makes it `write`.
4. A `net` operation may be `read` or `sensitive` only with
   `@op(effects: read, reviewed: "<why>")` and an entry in
   `catalog-read-overrides.toml` at the package root.
5. `lsc catalog --dump <source>...` prints the published `///` docs, and
   every annotation, scope and operation, as one JSON object, for the
   hand-written registry now and `lsc catalog` (C1) later. `'''`
   docstrings are held back until a reviewed opt-in.

## Doc comments

```
/// Place an order for items in stock.
/// when: The customer has confirmed the cart. For a cart that is not
///   confirmed, use `orders.draft`.
/// why: It reserves stock at once.
/// how: Send the cart's lines. Keep the returned `id`.
@op(scope: "orders:write", cost: 5)
pub fn create[fs.write](input: CreateOrder) -> Order | OutOfStock:
```

1. A doc comment is a run of lines that start with `///` and one optional
   space. `////` is an ordinary comment.
2. It belongs to the item whose first token follows it, at the same
   column. A `///` line at another column, or before a statement, stays an
   ordinary comment.
3. Doc lines may come before the annotations or between them and the item.
4. The parts (standard, section 2.1):
   1. `summary`: the first line that is not blank, if it comes before any
      section. At most 120 bytes.
   2. `when:`, `why:`, `how:`: a line that starts with the heading, with no
      indentation, starts a section. Indented lines that follow continue
      it, joined with one space. A blank `///` line ends it. Each section
      is at most 400 bytes, and a section may appear once.
   3. `details`: any other lines after the summary, kept as written.
5. The lexer already kept comments for the formatter (`Comment` in
   `src/lexer.rs`); the parser now copies each doc comment into `Meta` on
   the item (`src/ast.rs`), and the formatter prints it as before.

## Annotations

| Annotation | Goes on | Arguments |
|---|---|---|
| `@op(...)` | a `pub fn` (not a method) | labeled; see below |
| `@cost(n, per_item: x)` | an operation | a number of units, 0 or more; optional `per_item` |
| `@status(n)` | an error struct | an HTTP status from 400 to 599 |
| `@deprecated("why", use: "path", sunset: "YYYY-MM-DD")` | an operation or a field | all optional; `sunset` is a real date |
| `@hint("text")` | a field | one non-empty string |
| `@log` | a field | none |
| `@open` | a union type, `type Reply = Sent \| Queued` | none |
| `@sensitive` | a field | none |
| `@verbatim` | a `str` or `str \| null` field of a `sensitive` operation's result | none |
| `@route(post: "/v1/ack", reply: T, name: "n", auth: "any", max_limit: 200, paged: web.Page<T>)` | a struct, its route's request; it may repeat | one of `get`, `post`, `put` and `delete` with a path pattern; `reply`, a type; `name`, required on a struct with more than one; `auth`, the route's auth word (lowercase letters, digits, `_`, `-`), required once `web.routeTable<U>()` reads it; `max_limit`, 1 to 10000, required on a route that pages and refused on one that doesn't; `paged`, a `web.Page<T>` beside a `reply` that is not one |

`@op` takes only labeled arguments:

| Label | Value | Default |
|---|---|---|
| `scope` | a scope name, or a list of them | required |
| `cost`, `per_item` | a number, 0 or more | 1, none |
| `effects` | `read`, `sensitive`, `write` or `destructive` | from the capabilities |
| `reviewed` | text: why a `net` handler may be `read` | none |
| `idempotent` | `true` or `false` | `false` |
| `visibility` | `listed` or `hidden` (standard, section 4.5 item 3) | `listed` |
| `get` | `true` or `false` (standard, section 4.3 item 1.2) | `false` |
| `confirm` | `required` (standard, section 3.3 item 8.4) | none |
| `pagination` | `none`, `cursor` or `page` | `none` |
| `page_max`, `page_default` | an integer from 1 to 10000; only with `pagination: cursor` (see "Serve") | 100, 10 |
| `proc` | the one absolute program path a `proc` operation runs, or the word `host` for the host to name at start-up (see "Serve") | none |

1. An argument is a string, an integer, a decimal, `true`, `false`, a bare
   word such as `read`, a type such as `List<Item>` (a name with `.`,
   `<...>` or `|` after it), or a list of those. A string cannot hold `${...}`.
2. Each misuse has its own message: an unknown annotation, an annotation
   given twice, the wrong target, an unknown label, a label given twice, an
   unlabeled argument where a label is needed, a missing argument, and a
   value of the wrong type or out of range.
3. `@example`, `@lenient`, `@since` and `@extra` are designed for the
   serialization milestone S1. Until S1 builds them, each is an error
   that says so. `@tag` is reserved, and its error points at
   `@wire(tag:)`. `@wire` is built but for `unknown: keep`, an
   error that says it is not built yet (docs/l1-json.md, "Every problem,
   and unknown members ignored" and "Tagged unions"):
   1. On a struct, `@wire(unknown: reject)` makes `json.decode<T>` refuse
      a member that names no field, `@wire(case: camel)` names each
      member in camelCase, and `@wire("visa")` is its tag value in a
      union. On a field, `@wire("displayName")` gives its JSON name.
   2. On a union type, `@wire(tag: "kind")` names its tag member, and
      the union is checked where it is declared: each member is a struct,
      `null` or another union whose tag is the same; no two members have
      one tag value; no member has a field whose JSON name is the tag;
      and there are two members or more besides `null`, each counted
      once through aliases. A `Secret<T>` is no member. A union's tag is
      its own, else the tag of the first union it holds that gives one,
      else `type`, so a union with no `@wire` that holds a tagged union
      is checked too: each union it holds has that tag. `@wire(tag:)` on
      anything else is an error.
   3. `--serve` refuses a struct with JSON names. It serves an enum as
      its member's name. An enum whose union (or an alias of it) has
      `@wire(tag:)`, or whose member has a tag value, it serves as
      `json.encode` writes it: an object that holds the tag, as
      `{"state": "draft"}`. It refuses such an enum when a member says
      `@wire(unknown: reject)`.
   4. A model's rules (docs/l1-json.md,
      "Model rules"): on a struct, `@wire(absent: reject)`,
      `@wire(max_bytes: N)` and `@wire(max_depth: D)` (also on a tagged
      union, beside `tag:`); on a field, `@wire(omit: default)` or
      `@wire(omit: null)` and `@wire(group: "<name>")`, after the JSON
      name if it gives one; and `@check(fn, "what it accepts")` on a
      field or `@check(fn)` on a struct. Each is checked against the
      struct where it is declared: an `omit:` against the field's type
      and default, a group's members for `omit:`, and a `@check`'s
      function for its signature and for no capability. `@sync` is
      designed there and not built: an error says so.
   5. A library's names (experimental: the form may change;
      compiler/lsc/declared_names.lsc).
      `@declares(kind: "<label>")` on a function marks its parameter
      `name` as a declaration of that kind, and `@reads(kinds: ["<label>",
      ...])` marks a function whose `name` reads one. Any code may mark
      its own functions. Both go on a function that has a parameter
      `name`, and each `@reads` kind needs a `@declares` of that kind in
      the same module, even under `--lib`. In a whole program, never
      under `--lib`, a call of a `@reads` function whose `name` is a
      string literal is an error when no `@declares` call of its module
      and one of its kinds has that literal. The check is off for a kind
      when any `@declares` call of it has a `name` that isn't a literal.
      The check needs a whole program. Under `--reached-only` it reads the
      calls of the program's own sources and of the library bodies the
      build reaches, so a declaration in a library body the build never
      reaches is not counted. An annotation on an interface method is an error,
      since a call through an interface names no callee to match.
      lsc/flags marks its constructors and getters (docs/l8-flags.md).
   6. The struct form of `@reads` (experimental):
      `@reads(fields_of: "codec", types: {bool: "bool", "List<str>":
      "list"})` marks a function, as `fn values<T>(read: Parsed, codec:
      json.Codec<T>)`, whose parameter `fields_of` names takes one of its
      type parameters. At a call, each field of the struct that type
      parameter is, other than a field with a default, reads the name `n`
      for which `n.replace("-", "_")` is the field's name, of the kind
      `types:` maps the field's type to (written as lsc writes types,
      `str` and `List<str>`; `T | null` maps as `T`). A field nothing
      declares, or declares with another kind, is an error at the call,
      and so is a field of a type the map lacks. A field of a type of
      cases only (`type Level = .info | .debug`), or a union of such
      types, reads as the map's `str` entry, and a `List` of one as its
      `List<str>`: the hook assumes the reader decodes a case from its
      name, as lsc/json does, so a library whose reader can't leaves
      `str` out of its map. A type that mixes cases with another type
      is an error that names that type. The hook knows no reader, so it
      says why a default doesn't help such a field only when the
      annotation gives a reason as `mixed_cases: "<reason>"`, an optional
      third argument. When that type parameter is a
      union of structs, as `type Cmd = Open | Close`, each struct member's fields
      are read the same way, and a message names the member. Each kind in the map
      needs a `@declares` of it in the same module, as `kinds:` does. A
      map, `{key: value, ...}`, is an annotation argument for this: each
      key is a word, a string or a type, and each value a string.

## Scopes

```
scopes:
  Scope("orders:read", class: read)
  Scope("orders:write", class: write)
  Scope("customers:read", class: sensitive)
```

1. A top-level `scopes:` block declares the API's scopes (standard, section
   4.5 item 1). `scopes` is a keyword only there; elsewhere it is a name.
2. A class is `read`, `sensitive` or `write`. A scope is declared once,
   across every module of the program.

## Effects and the build refusals

1. Effects from capabilities (standard, section 8.4 item 3):
   1. `fs.read`, `clock`, `random`, `task`, `args`, `env`, `log`,
      `log.stdout` and `log.stderr` cannot change anything: an operation
      that holds only these is `read`.
   2. Every other capability is `write`: `fs`, `fs.write`, `proc`, `net`,
      `listen`, `stdio` and `signals`.
2. `@op(effects: write)` or `@op(effects: destructive)` may raise the
   class. `@op(effects: sensitive)` or `read` on a `read` handler needs
   nothing more.
3. The read override: `@op(effects: read, reviewed: "<why>")`, or
   `effects: sensitive`, on a handler whose only write-class capability is
   `net`.
4. The build refuses, each with its own message:
   1. an operation with no summary, or no `when:` section;
   2. an operation with no scope, or a scope that no `scopes:` block
      declares;
   3. a `write` or `destructive` operation whose scopes are all of class
      `read` or `sensitive`;
   4. a `sensitive` operation whose scopes are all of class `read`;
   5. a `net` handler with a read override and no `reviewed` text;
   6. a read override on a handler that holds a write capability other
      than `net`;
   7. `reviewed` on an operation that has no read override;
   8. a read override that `catalog-read-overrides.toml` does not list, or
      lists with other effects, and an entry that names no read override;
   9. a `write` or `destructive` operation that is not `idempotent` and
      takes no `IdempotencyKey`: a parameter of that type, or a struct
      parameter with a field of that type;
   10. `@op(get: true)` on an operation that is not `read`, and
       `@op(confirm: required)` on one that is not `destructive`;
   11. a cost given both in `@cost` and in `@op`;
   12. `@log` on a field whose type is not an enum, a `bool` or an integer
       range of at most 16 values; on a `Secret<T>`; on a `@sensitive`
       field; and on any field of a struct parameter of a `sensitive`
       operation;
   13. `@verbatim` on a field whose type is not `str` or
       `str | null`, and on any field of an error struct. An error
       struct that reaches a `@verbatim` field through another struct is
       refused when the dispatch is generated ("Serve", item 5.9).
5. An enum is a union whose members are all structs with no fields, as a
   type alias (`type Stage = Pending | Shipped`) or written in place.
6. The checker runs these on every `check`, `build`, `run`, `ir` and
   `caps`, before type checking. The overrides list is a file, so `lsc`
   checks it (item 4.8) after the other checks pass.

## The read-overrides list

`reviewed:` is text that the operation's own author writes, so it records
a claim, not a review (a reviewer's nit). The list
is the record of the review.

```toml
# Change this file only in a reviewed pull request.
[[override]]
op = "orders.rate"
effects = "read"
review = "https://forge.example/your-project/pulls/210"
```

1. The file is `catalog-read-overrides.toml` in the package root: the
   directory of the sources, or the directory `lsc` is given.
2. The build requires each read override to appear there with the same
   `effects`, and each entry to name a read override in the program.
3. The format is a subset of TOML: `#` comments, and one `[[override]]`
   table per operation with the string keys `op`, `effects` and `review`,
   all required.
4. A package with no read override needs no file.
5. The list changes only by a reviewed pull request. The build cannot see
   a review, so this is the repository's rule; a CODEOWNERS entry for the
   file can enforce it.

## `lsc catalog --dump`

`lsc catalog --dump <source>...` checks the program as a library (`main`
is optional), checks the overrides list, and prints one JSON object. The
example in `tests/catalog/shop` prints `tests/catalog/shop.json`.

```json
{
  "v": 2,
  "scopes": [{"name": "orders:read", "class": "read"}],
  "operations": [
    {"path": "orders.create", "file": "orders/orders.lsc", "line": 46,
     "doc": {"summary": "...", "when": "...", "why": "...", "how": "..."},
     "effects": "write", "effects_from_capabilities": "write",
     "capabilities": ["fs.write"], "scopes": ["orders:write"], "cost": 5,
     "idempotent": false, "visibility": "listed", "get": false,
     "pagination": "none", "open_world": false,
     "params": [{"name": "input", "type": "orders.CreateOrder",
                 "shape": {"ref": "orders.CreateOrder"}}],
     "returns": "int | orders.OutOfStock",
     "returns_shape": {"union": [{"int": {"type": "int"}}, {"ref": "orders.OutOfStock"}]},
     "annotations": [{"name": "op", "args": {"scope": "orders:write", "cost": 5}}]}
  ],
  "items": [
    {"path": "orders.Line", "kind": "struct", "file": "orders/orders.lsc", "line": 13,
     "doc": {"summary": "One line of an order."},
     "fields": [{"name": "quantity", "type": "int in 1..1000",
                 "shape": {"int": {"type": "int", "min": 1, "max": 1000}},
                 "annotations": [{"name": "hint", "args": {"_0": "Split a larger order."}}]}]}
  ],
  "overrides": [
    {"path": "orders.rate", "effects": "read", "reviewed": "...", "review": "..."}
  ]
}
```

1. `v` is the format version, 2. "Dump v2" below lists what version 2
   added to version 1.
2. A path is the Catalog path: the module path and the name, joined with
   `.`, such as `orders.create`. Types in `type` and `returns` use the same
   form.
3. `operations` holds each `@op` function with its computed effects,
   scopes and options, and, for a read override, `override` with the
   `reviewed` text and the list's `review`. `deprecated` holds the
   `@deprecated` arguments.
4. `items` holds every other fn, struct, error struct, interface or type
   that has a doc comment or an annotation, or a field that has one, and
   every struct, interface or type that an operation reaches. A struct
   lists all its fields.
5. `kind` is `fn`, `struct`, `error struct`, `interface` or `type`.
6. `args` holds labeled arguments by label, and unlabeled ones as `_0`,
   `_1` and so on.
7. `overrides` lists every read override, so a review of a pull request
   sees each one (standard, section 8.4 item 4.2).
8. Absent values are left out. Order is declaration order within each
   kind. `file` is as `lsc` names the file in messages.

## Dump v2

Version 2 (C1a, the dump-driven server) lets a generator read every type an operation
uses without parsing type text. It only adds to version 1: every version 1
field keeps its name, place and value.

1. `items` also holds every struct, error struct, interface and type alias
   that an operation's parameters or result reach, through fields, alias
   targets and type arguments, with or without a doc comment. In the shop
   example, `orders.Pending` and `orders.Shipped` now appear. Each `ref`
   in any shape names an entry of `items`.
2. A generic struct's entry has `type_params`, such as `["T"]`.
3. A `shape` follows each `type`: on each parameter, each field and each
   type alias. `returns_shape` follows `returns`.
4. A shape is a JSON object with exactly one key, the form:

| Form | Shape | Type text |
|---|---|---|
| integer | `{"int": {"type": "int"}}` | `int`, also `int8` to `int128`, `uint8` to `uint128` |
| integer range | `{"int": {"type": "int", "min": 1, "max": 1000}}` | `int in 1..1000` (bounds inclusive) |
| float | `{"float": {"type": "float64"}}` | `float32`, `float64` |
| string | `{"string": {}}` | `str` |
| string length | `{"string": {"min_bytes": 1, "max_bytes": 80}}` | `str in 1..80` |
| open range | `{"int": {"type": "int", "min": 0}}`, `{"string": {"min_bytes": 1}}` | `int in 0..`, `str in 1..` (no upper bound of its own) |
| bool | `{"bool": {}}` | `bool` |
| null | `{"null": {}}` | `null` |
| optional | `{"optional": <shape>}` | `T \| null` |
| union | `{"union": [<shape>, ...]}` | `A \| B` |
| list | `{"list": <shape>}` | `List<T>`, and `List<T> in 1..3`, whose length range is in its type text alone |
| map | `{"map": {"key": <shape>, "value": <shape>}}` | `Map<K, V>` |
| tuple | `{"tuple": [<shape>, ...]}` | `(A, B)` |
| declared type | `{"ref": "orders.Line"}` | a struct, error struct, interface or alias |
| declared generic | `{"apply": {"ref": "Page", "args": [<shape>, ...]}}` | `Page<Note>` |
| type parameter | `{"param": "T"}` | `T` inside a generic struct |
| other builtin | `{"builtin": {"name": "GpuBuffer", "args": [<shape>]}}` | `GpuBuffer<float32>`, `Bytes` (no `args`) |

5. A union is flattened, as `type_text` prints it. If it has a `null`
   member, its shape is `optional` around the other members: one member's
   shape, or a `union` of two or more.
6. An alias stays a `ref` where it is used; its own entry in `items`
   carries the target's shape.

Example, the field `quantity: int in 1..1000` of `orders.Line`, and the
alias `type Stage = Pending | Shipped`:

```json
{"name": "quantity", "type": "int in 1..1000",
 "shape": {"int": {"type": "int", "min": 1, "max": 1000}}}
{"path": "orders.Stage", "kind": "type", "file": "orders/orders.lsc", "line": 10,
 "type": "orders.Pending | orders.Shipped",
 "shape": {"union": [{"ref": "orders.Pending"}, {"ref": "orders.Shipped"}]}}
```

`tests/catalog/shapes` reaches each form; `tests/catalog.rs` checks that
each shape prints back to its `type` text.

## Serve

`lsc catalog --serve <out dir> --data <package dir>` (C1a) writes
`<out dir>/dispatch.lsc`: one LightScript module that serves the
package's `@op` functions with `lib/catalog_server`. The package then
imports it. compiler/lsc/catalog_serve.lsc is the generator.

The module imports `lsc/catalog_server`, and `lsc/json` where it decodes
or encodes JSON: the packages lsc carries, so a package needs no copy of
either. Where the package's
manifest names a `catalog_server` dependency (a copy, as a path
dependency), it imports `json` and `catalog_server` by those bare names
instead, as it did before lsc carried them, and an operation's `Page`
and `PageRequest` are that copy's. Both imports follow the
`catalog_server` dependency together, since the decoders take the
`json.Doc` that catalog_server's `Call` holds.

```
lsc catalog --serve tests/catalog/diagnostics-api/dispatch --data tests/catalog/diagnostics-api
```

1. The module holds:
   1. `ops()`: the `Op` list for `buildCatalog` and `Server.ops`, from the
      doc comments, the annotations and the types;
   2. a decoder for each struct, enum and list that an input names, and an
      encoder for each that a result names;
   3. one `callX` per operation: it decodes `args` into problems or values,
      checks them and the cursor with `checkArgs`, calls the operation,
      and encodes its result with `okResult`, `pageResult` or
      `errorMember`;
   4. `dispatch(server, call, data)`, which picks the `callX` by the
      operation's path, and answers any other path with
      `UnknownOperation`. A package with an operation `@op(proc: host)`
      adds one more argument, `program`: `dispatch(server, call, data,
      program)`, and `callX` of that operation takes it too.
2. Arguments:
   1. A parameter `data: str` is not an argument: it gets the host's
      `data` string, such as a log path.
   2. If the one other parameter is a struct of the package, its fields
      are the arguments; otherwise each parameter is one.
   3. A field's `///` summary, its `when:` section and its `@hint` are the
      field's texts in the Catalog. `expected` comes from the type, such
      as "an integer from 1 to 50" or "a string, or null".
   4. An optional (`T | null`) argument may be left out; every other
      argument is required.
   5. The served types are `int` (with a range or not), `str`, `bool`,
      an enum of unit structs, a struct of the package, `List<T>` and
      `T | null`. A struct may hold itself, as `Node` with `children:
      List<Node>` does; its schema is `{"type":"object"}` where it repeats.
   6. With a range, a JSON number that is not a 64-bit integer, such as
      `1e30`, is `out_of_range`; without one, it is `wrong_type`.
3. Pages: `pagination: cursor` adds `page_size` and `cursor`.
   `page_max` and `page_default` set the page size (100 and 10 when left
   out). The dispatch signs the cursor over the arguments and a position.
   1. An operation that returns `List<T>` returns its whole list. The
      dispatch cuts the page, and the position is the next row's index.
   2. An operation that cuts its own pages takes a `PageRequest` and
      returns `Page<T>`, both from lib/catalog_server (standard, section
      8.5 item 7):
      1. `PageRequest.after` is the position from the incoming cursor,
         or null on the first page; `size` is the caller's `page_size`.
      2. The operation returns at most `size` items, and in `Page.after`
         the position the next page starts after, or null at the end.
      3. A position is an `int` or a `str`, such as the last item's
         row id `msg_9f8e7d6c5b4a3921_3`. It is a surrogate, never a sort
         key that holds personal data. The cursor is signed, not
         encrypted, and A2's redaction does not apply to it (standard,
         section 8.5 item 3.5): a caller can read the position, so it
         holds only an id that the caller already has.
      4. The operation never parses a cursor. A forged or altered cursor
         is `invalid_cursor`, and the operation does not run.
      5. More items than `page_size` is an `InternalError`. A position
         whose cursor would be over 1,024 characters is `CursorRefused`:
         for a `str`, that is over 679 bytes less the operation
         path's length in bytes.
4. Results: an error struct in the result is an error member, listed in
   the operation's `errors` after `invalid_request` (and the cursor errors
   on a paged operation). Every string goes through `jq`, so it is
   redacted, except a `@verbatim` field. A null optional field is left
   out.
   1. `@verbatim` sends one `str` or `str | null` field with
      `jqRaw`, as stored: A2's redaction does not apply. It is allowed only
      in a `sensitive` operation's result, which goes only through
      `call_sensitive`, which a host gates (decided Oct 8 2026).
   2. Error members stay redacted, in every operation:
      1. `@verbatim` on a field of an error struct is a build error
         ("Effects and the build refusals", item 4.13).
      2. An error struct that reaches a `@verbatim` field, through a
         struct, a list or `T | null`, is refused (item 5.9). An error
         member shares the struct encoders, so it would send the field
         as stored.
   3. The call log is unchanged. It holds the input's shape and never a
      value, so a `@verbatim` value never reaches it.
   4. The rendered field's `when:` says the value is sent with no
      redaction.
   5. A server built to serve one principal's data to another needs its
      own security review before it uses `@verbatim`.
5. The generator refuses, with a message that names the operation:
   1. an operation in the root module; move it to a module the
      generated module can import;
   2. type parameters, a fractional cost, `pagination: page`, no result
      type, a type outside the served set, `page_default` more than
      `page_max`, or an argument of a paged operation that is not a
      scalar; and, for an operation that cuts its own pages (item 3.2), a
      `PageRequest` or a `Page<T>` without `pagination: cursor`, a
      `Page<T>` result without a `PageRequest`, a `PageRequest` without
      a `Page<T>` result, or two `PageRequest` arguments;
   3. a capability of `env` or `stdio`, or `log` or `log.stdout`:
      standard output carries the protocol, so an operation that prints
      would break it. `log.stderr` is served. Since `print` needs no
      capability, the generator also refuses a `print` call
      in any function the operation can reach, as item 4 follows
      `proc.start`: "it calls `print` in `f`, which writes to standard
      output, the protocol's channel; write with `log.error`". A printed
      value would also reach the client without the redaction a result
      gets;
   4. bare `proc`: an operation that holds `proc` must name its program
      with `@op(proc: "/absolute/path")`, and the dispatch calls it with
      `proc.only("/absolute/path")`. A relative literal path is refused
      when the annotation is checked.
      1. `@op(proc: host)` instead names it from the host: the one
         program is `dispatch`'s own `program: str` argument (item
         1.4 above), fixed once when the host starts, and the generated
         `callX` calls the operation with `proc.only(program)`. A host
         `program` that is not absolute is refused at the call, as
         `errorResult(call, "InternalError", ...)`, before the operation
         runs.
         Every `proc: host` operation of a package gets the same one
         `program`. A package whose operations need two programs names
         them with literals, or splits into two packages.
      2. `@op(proc:)` on an operation that does not hold `proc` is
         refused, and so is any value after `proc:` other than an
         absolute string or the word `host`;
   5. a `proc.start` that the operation can reach with no `env:` list;
   6. a `proc.start` with `inherit:` other than `false`;
   7. two operations or two types whose generated names are the same,
      such as `diag.fix_pairs` and `diag_fix.pairs` (both `callDiagFixPairs`);
      the message names both;
   8. a `read`, `write` or `destructive` operation whose result reaches a
      `@verbatim` field, through a struct, a list or `T | null`
      (item 4.1);
   9. an operation of any effects with an error struct that reaches a
      `@verbatim` field, through a struct, a list or `T | null`
      (item 4.2.2).

   Items 5.5 and 5.6 follow calls, method calls and functions named as
   values. They are advisory: the checker and the runtime are the
   guarantee. A `proc.start` with no `env:` list starts with an empty
   environment, `inherit:` other than `false` needs `env`, which a served
   operation cannot hold, and `proc.only` fixes the program.
6. The module is generated text: do not edit it. A test that runs the
   generator and compares its output with the checked-in module keeps it
   current (`tests/catalog/serve/test_serve.lsc`).
7. The generator loads the whole package, so the checked-in module must
   type-check before it is regenerated. To start a package, check in a
   placeholder `dispatch.lsc` that imports the operations' module.

## CLI

`cliLine(ops, argv, id)` in `lib/catalog_server/cli.lsc` turns one
command line into one `tools/call` line. A host gives that line to `begin`
and `dispatch`, as it does a line from a client, and prints the response.
No code is generated: each `Op` already holds its path and its effects.

1. The forms:
   1. `list [path]` reads the catalog at `path`, the root by default,
      with a budget of 20000.
   2. `<operation> --field value ...` calls the operation through the tool
      its effects pick (`toolFor`). `--field=value` works too.
   3. `--json '{...}'` adds the members of one JSON object to the args,
      next to any flags.
2. A flag for a `string` field always sends its value as a string:
   `--slug 2026` sends `"2026"`, and a `string?` field takes the bare word
   `null` as JSON null. So a `string?` field gets the text `"null"` only
   through `--json`: `--json '{"cursor":"null"}'`. For any other field, a
   value that parses as JSON (a number, `true`, `false`, `null`, an
   object, an array or a quoted string) is sent as JSON, and any other
   value is a string.
3. `help`, or no arguments, gives `CliUsage` with `asked: true` and the
   usage text: the forms, then each operation with its summary. A wrong
   command line gives `CliUsage` with `asked: false`, and what is wrong
   first: an unknown operation (with `Did you mean`), a word that is not a
   flag, a flag with no value (a flag right after a flag counts), a field
   given twice (by flags, or by a flag and a `--json` member), or `--json`
   that is not a JSON object.
4. The server checks the args as for any client: a wrong or missing field
   comes back as the same typed problem.
5. `tests/catalog_cli.rs` runs a CLI host for the shop example.

## Context packs

`lib/catalog_server/pack.lsc` fills a context pack: one call's answer
within a token budget (the standard, section 2.3). It holds the fill and
the measure that catalog's two pack apps each had a copy
of. An app keeps its own matching, ranking, facts and pointers.

1. `fillPack(frame, candidates, budget)` takes the candidates in rank
   order. A `PackCandidate` is the JSON of its fact, or null when it could
   not be read in full, and the JSON of its pointer, each as the app's
   generated encoder writes it: `jq` for a field, `jqRaw` for a
   `@verbatim` one.
2. The fill:
   1. Facts in full, while each fits. A candidate with no fact is a
      pointer, and the facts stay open after it.
   2. From the first fact that does not fit, pointers, while each fits.
      No lower-ranked fact comes in after it.
   3. The first pointer that does not fit ends both. The rest are left
      out.
   4. `cut` counts them: `facts_as_pointers` (every pointer) and
      `pointers_left_out`.
3. `tokens` is `ceil(UTF-8 bytes / 4)` of the pack's own JSON
   (`tokensOf`), this field included. The fill measures each size with
   the pack's numbers at their widest: both counts at the number of
   candidates, and `tokens` at `budget`. So `tokens` is never over
   `budget`.
4. The JSON is the frame's `before` members, then `facts`, `pointers`,
   `cut`, `tokens` and `budget`, then its `after` members (`packJson`).
   The generator serves only the structs of the app's own package, so the
   app declares its own `Pack`, with its fields in that order.
5. `PackFill` names the facts and the pointers by their index in the
   candidates; the app builds its typed pack from them. `json` is the
   module's copy of that pack's JSON.
6. A budget that cannot hold the empty pack, at its widest, is
   `PackRefused`, with `needed`, the least budget that can. Check
   `emptyPackRefusal(frame, budget)` before reading any candidate: a
   budget it refuses, `fillPack` refuses too. `fillPack` can also refuse
   a budget that `emptyPackRefusal` passes, because it measures the cut's
   counts as wide as the number of candidates, so a caller handles a
   refusal from both. `PackRefused` has no code; the app gives it as its
   own error.
7. The budget's range and default are the app's. Both pack apps take 1,000 to 100,000 tokens, 10,000 by default.
8. `tests/catalog_pack.rs` runs `lib/catalog_server/tests`: every budget
   from 0 to 700 and seven larger ones, over three frames and five
   candidate lists; one pack byte for byte; the order rules; and a
   non-ASCII fact measured by its bytes. The same program checks the
   signed cursors of "Serve", item 3.

## The formatter

1. An annotation keeps its place: on its own line, or before its item on
   the item's line. The formatter normalizes the spacing inside it, as for
   a call.
2. An argument list that does not fit in 100 columns breaks one argument
   per line, as a call's list does.
3. Doc comments are comments: the formatter keeps each one where it was.

## Choices this milestone made

The standard leaves these open; C0 chose as follows.

1. `@cost(n)` is a second place for the cost that `@op(cost:)` also takes,
   because section 4.1 item 3 names `@cost` in the annotation set. An
   operation may use one of the two.
2. The standard names `idempotent`, `visibility`, `pagination` and a
   scope block without a syntax. C0 uses `@op(idempotent: true)`,
   `@op(visibility: hidden)`, `@op(pagination: cursor)` and the
   `scopes:` block above.
3. `@deprecated` takes both forms: the serialization doc's
   `@deprecated("use x")` and the standard's
   `@deprecated(use: "orders.place", sunset: "2027-03-31")`. The 90-day
   sunset rule needs the release date, so it waits for C5.
4. The summary and section size limits are checked in C0 for every doc
   comment, not only in C1.
5. `log` counts as a read capability: it writes the server's own output,
   not the API's data.

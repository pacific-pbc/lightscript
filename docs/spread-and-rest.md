# Spread and rest: `...`

It was ruled on Oct 11 2026 that `...` means spread and rest, as in
TypeScript, and that `pass` is the empty statement in its place.
`…`, one character, is not a spread: it is
still the old empty statement, which `lsc fix` rewrites to `pass`.

## List spread

1. `[a, ...xs, b]` is a list of `a`, then each element of `xs` in order,
   then `b`. A literal may spread any number of lists, anywhere.
2. `...xs` is the collection `for v in xs: v` (M19), so it works wherever
   a collection item does: `[if ready: ...xs]`, `[for row in rows: ...row]`.
3. The spread value is computed once.
4. Only a list spreads. Anything else is an error:
   ``` `...` spreads a list, found `String` ```.

## Rest parameters and call spread

1. `fn f(a: int, ...xs: List<int>)`: a rest parameter comes last and is a
   `List`. The call `f(1, 2, 3)` passes `[2, 3]` as `xs`, and `f(1)`
   passes `[]`.
2. `...ys` in a call fills the rest parameter. It may sit among other
   arguments: `f(1, 2, ...ys, 9)` passes `[2, ...ys, 9]`.
3. Method syntax works: `"m".tagged(7, 8)` calls `tagged("m", 7, 8)`.
   When the rest is a function's only parameter, call it as `f(...)`.
4. A call through a module works: `tally.count(1, ...xs)`, and so does a
   function imported by name.
5. A local closure of the same name hides the function, so its call gets
   no list.
6. `modules::link`, which every program goes through, builds the list. It
   finds the callee by its linked name, so the checker and both back ends
   see an ordinary call with a list argument.
7. Refused, each with its own message:
   1. A rest parameter that is not last, is not a `List`, or is `mut`.
   2. A rest parameter on a method, in a struct, interface or service,
      or on a `gpu` function.
   3. Too few arguments: ``` `pair` takes at least 2 arguments, found 1 ```.
   4. A `...` in a call of something with no rest parameter: a builtin, a
      method, a closure (``` `...` fills a rest parameter, and `push` has none ```).
   5. A `...` before the rest:
      ``` `...` fills only a rest parameter: `first` takes 1 argument before its rest ```.

## Struct spread

1. `Point(...p, x: 9)` is `p` with `x` changed. Each field the literal
   does not name is read from `p`, which is unchanged.
2. The spread comes first, and a literal takes one. Its fields are read
   first too, before the named fields run, as TypeScript reads
   `{...p, x: f(p)}`. So in `Point(...p, x: bump(mut p))`, `y` is `p.y` as
   it was before `bump` changed it.
3. A name or a field path, `...p`, `...line.to`, `...self.at`, is read
   once per field. Any other source, as `...load()`, is read once, before
   the named fields run (friction log, compiler 5): a closure that lsc
   calls at once reads the fields the literal copies from it, as a tuple,
   and a helper, `$spread<tag>_<hex>(fields, ...)`, takes that tuple and the named
   fields' values and builds the struct. The named fields run where the
   literal is, so `return`, `!` and `mut` arguments in them work as in any
   literal. A source that waits for I/O is an error that says to bind it
   first: `q <= load(path)`, then `P(...q, x: 1)`. So is any source but a
   path in a `gpu` function, which has no closures. The literal is still a
   literal: `task P(...load(), x: 1)` is the error `task P(x: 1, y: 2)` is,
   ``` `task` needs a function call ```. No message names the closure or
   the helper: one that would names the struct, as
   ``` cannot infer `T` for `Tag` ``` does.
4. The source, a path or any other value, may be another struct type
   that has the fields: `P(...q, x: 2)` and `P(...makeQ(), x: 2)` read
   `y` from a `Q`. So may an interface value, whose fields are read
   through it. A missing field is the usual error,
   ``` `Q` has no field `y` ```, and a field of another type names it:
   ``` `...` copies field `y` into `P`: expected `int`, found `String` ```.
   A field's range carries over: a `Rect`'s `w: int in 0..100` fills
   another `Rect`'s, and an `int` with no range is the usual error, here
   named: ``` `...` copies field `w` into `Rect`: cannot prove that the
   value fits in `int in 0..100` ```.
   For a generic struct the result's type comes from its fields, as in
   TypeScript: with `b` a `Box<int>`, `Box(...b, value: "s")` and
   `Box(...boxInt(), value: "s")` are `Box<String>`s.
5. Every field the literal does not name comes from the source, even one
   with a default (friction log, compiler 14), so the source must have
   each of them: `Opts(...small)` with no `tags` in `Small` is an error
   though `tags` has a default. Name the field to take its default's
   value: `Opts(...small, tags: [])`.
6. A struct of an imported module works, written either way:
   `tally.Pair(...p, b: 5)` or `Pair(...q, a: 0)`.
7. A type alias of a struct works, as it does for a literal with no
   spread: with `type Pt = Point`, `Pt(...p, x: 5)` copies `Point`'s
   fields. So does an alias of an alias, an alias of a generic struct's
   instance, such as `type IntBox = Box<int>`, and an alias from or of
   another module.
8. The name must be PascalCase, as a type's name is: `Point(...` is a
   struct literal and `point(...` is a call.
9. Refused: a spread after a field, or a second one; a spread that
   copies no field, because the literal names them all; and a spread of
   something that is not a struct, such as a service, or an alias that
   does not end at one: a union alias, or a cycle of aliases.

## List rest binding

1. `[first, ...rest] := xs` binds the first element and a list of the
   others. It holds when `xs` has at least as many elements as the names
   before the rest, so `[...all] := xs` always holds for a list.
2. `rest` is a new list, as `xs.slice(1)` would give.
3. It works where `:=` does: an `if`, `while` or pipe-case head. A
   nullable list fails on `null`.
4. The rest comes last. A struct binding, `{a, b} := p`, takes no rest.

## Tests

- tests/programs: list-spread.lsc, rest-params.lsc, struct-spread.lsc,
  struct-spread-order.lsc, struct-spread-alias.lsc and
  list-rest-pattern.lsc, on native and node.
- tests/errors: spread-*, rest-* and struct-spread-* give each refusal.
- tests/fmt: list-spread and rest-params. `lsc fmt` writes `...xs` as one
  word.
- tests/modules.rs: rest calls and struct spread across modules, with
  and through type aliases.
- tests/spread_rest.rs: spreads, rest calls, rest bindings and a struct
  spread, 2,000 times under a 2 KiB heap budget. With one rest copy
  leaked on purpose, it runs out of memory.

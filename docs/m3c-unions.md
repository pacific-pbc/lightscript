# M3c: unions, `null`, errors, the pipe-case `if`, and angle-bracket generics

The decisions are in the design "LightScript: null, errors, and control flow"
and the design "LightScript v2: how capabilities reach the code that uses them"
(angle brackets for type parameters). M3c reworks what M3b built. The
rules of M2 (no traps; every integer operation proven), M3a (structs and
`mut`), M4 (strings, lists, budget) and M6 (`lsc fmt`) keep working in the
new syntax.

## Removed

1. `Option`, `Result`, `Some`, `None` as a variant, `Ok`, `Err`, and the
   prelude that defined them.
2. `enum` declarations.
3. `match`.
4. Square brackets for type parameters and type arguments.

## Union types

1. `A | B | C` is a type whose value is one of its members. Members are
   types: integer types, `bool`, `String`, structs, lists, and `null`.
2. A union flattens and drops duplicates: `(A | B) | A` is `A | B`.
3. A value of type `A` fits where `A | B` is expected. The reverse needs
   narrowing.
4. `type Shape = Circle | Square | Empty` names a union. A struct may have
   no fields: `struct Empty {}` (this lifts the M3a rule). Its literal is
   `Empty()`.
5. Code generation: a union value is `{ i8 tag, [N x i64] payload }`, as
   M3b laid out enums. `null` has no payload.

## `null`

1. `null` is a value, and the type of that value. `None` is an alias for
   `null`, in values and types.
2. `T | null` is the optional type. A type without `| null` never holds
   `null`.

## Narrowing with `is`

1. `x is T` is a `bool`. In the true branch, `x` has type `T`; in the
   false branch, the union without `T`. `x is not T` is the negation.
2. `x == null` and `x != null` narrow the same way.
3. Narrowing applies to names (locals and parameters), as M2's range
   narrowing does, and ends when the name is reassigned.
4. Where paths join, after an `if`, a pipe-case `if`, `or`, or a loop, a
   name narrowed on every path that reaches the join has the union of its
   narrowed types. A path that leaves with `return`, `break` or `continue`
   does not count. If the union holds every declared member, the name has
   its declared type again.

## Error types

1. `error struct NetworkError:` declares a struct that is an error type.
   A union member that is an error type is an error member.
2. `x!`: if `x` holds an error member, the function returns that value;
   otherwise `x!` is the rest of the union. The function's return type
   must include each error member of `x`, else:
   ``the function cannot return `ParseError` from `x!`; add it to the return type``.
3. `!` on a type with no error member is an error: ``nothing to bubble: `x` has no error type``.

## Null operators

1. `x ?: y`: `x` if it is not `null`, else `y`. The type is `x`'s type
   without `null`, joined with `y`'s type.
2. `x?.f` and `x?.m(args)`: `null` if `x` is `null`, else the field or
   call, with `| null` added to its type.
3. `now x ?= e`: assigns `e` to the `let` binding `x` only when `x` is
   `null`.
4. `return`, `break` and `continue` are expressions of type `never`, so
   `x ?: return NotFound(id: id)` works.

## The pipe-case `if`

```
label = if status:
  | is NetworkError: "offline"
  | > 5: "busy"
  | else: "ok"

tier = if:
  | cents > 100_000: "gold"
  | else: "basic"
```

1. `if subject:` followed by case lines. Each case is `| <partial>:
   block`, where `<partial>` is `is T`, `is not T`, a comparison operator
   and an operand (`> 5`, `== 0`, `!= null`), or `else`.
2. `if:` with no subject: each case is `| <condition>: block`, or
   `| else: block`.
3. A case with a subject narrows the subject inside its block, and the
   cases after it see the subject without the members already handled.
4. If the subject's type is a union and no `| else` exists, the cases must
   handle every member: ```if` does not handle `Empty` ``.
5. A case after `| else`, or a case whose member is already handled, is
   an error: ``unreachable case: `Square` is already handled``.
6. The value of the `if` is the value of the chosen case's block, typed
   like `if`/`else` (M1). `return` inside a case leaves the function.
7. The colon `if cond:` with a block on the next lines and no `|` keeps
   meaning an ordinary `if`. A line that starts with `|` right after the
   head makes it a pipe-case `if`.

## The walrus

1. In an `if`, `while`, or pipe-case head, `name := e` binds `name`.
2. If `e`'s type includes `null`, the head is true when the value is not
   `null`, and `name` has the type without `null` inside the block.
   `while line := input.next(): pass` ends at `null`.
3. A binding must be the whole head or the left side of `and`, including
   a chain of `and` operands: `if (n := next()) and n > 5:`. The right
   operand runs only when the binding's test succeeds. Other positions
   report: ``a `:=` binding must be the whole head or the left side of `and` ``.
   A non-nullable name binding must hold a `bool` when used as a condition.
4. Destructuring: `{a, b} := e` takes the fields `a` and `b` of a struct;
   `[x, y] := e` takes the first two items of a list, and the head is
   false when the list is shorter.

## `pass`

1. `pass` is the empty statement, of type `unit`: `fn later(): pass`,
   `| is Pong: pass`, `xs.map(x => pass)`. It stands wherever `...` and
   `…` stood before it. This was ruled on Oct 11 2026, with `...` to mean
   spread and rest, as in TypeScript
   (the null, errors, and control flow design). Spread and rest are not built yet.
2. `...` and `…` in that place are a compile error,
   ``write `pass` in place of `...`: run `lsc fix` to rewrite it``, and
   `lsc fix` rewrites them to `pass`.
3. `pass` is a keyword. It cannot name a binding, a parameter or a
   function, but a field or a method may take it as a name, as with any
   other keyword.

## Angle brackets

1. Type parameters: `fn first<T>(xs: List<T>) -> T | null`,
   `struct Pair<A, B>:`.
2. Type arguments: `List<int>`, `Pair<int, bool>`, `List<int in 0..9>`.
3. Type arguments appear only in types. A call never writes them; they are
   inferred, as M3b infers them. Later milestones add two exceptions:
   the empty map `Map<K, V>()` ([M15](m15-maps.md)) and
   `Channel<T>(capacity: n)` ([M7](m7-tasks.md)).
4. `a < b > c` in an expression stays a (chained, so rejected) comparison:
   `<` after a name opens type arguments only in a type position.

## Checked arithmetic

`a.add(b, checked)` and the other checked forms return `T | null`, `null`
on overflow.

## Tests

1. Every program in tests/programs/ prints its `// expect:` lines. The
   programs that used the removed syntax are rewritten in the new syntax.
2. Every program in tests/errors/ fails with its `// error:` text.
3. `lsc fmt` keeps its guarantees (tests/fmt.rs) on the new syntax.

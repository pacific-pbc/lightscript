> [M3c](m3c-unions.md) replaces this milestone's enums, `match`, `Option`,
> `Result`, and square-bracket generics with unions, `null`, error structs,
> pipe-case `if`, and angle-bracket generics. This document records M3b's
> historical design; M3c defines the current syntax and behavior.

# M3b: enums, `match`, generic types, `Option` and `Result`

The plan is
the design decision "LightScript v2: the state, the plan, and the stage 1 choices",
milestone M3 item 3 and 4. M3a (structs, the `mut` rules) is in
[m3-structs.md](m3-structs.md). The language rules of M2 (no traps; every
integer operation proven) hold for everything here.

## Enums

```
enum Shape:
  Circle(radius: int in 0..1000)
  Square(side: int in 0..1000)
  Empty
```

1. An enum is a nominal type with one or more variants, one per line, in
   a colon block or in braces.
2. A variant has no payload, or named payload fields like a struct's.
   Payload fields are immutable.
3. Variant names are global: two variants in one program, or a variant
   and a struct, function, or type, cannot share a name. So `Circle`
   needs no qualifier. A local binding cannot shadow a variant.
4. Construction: `Circle(radius: 5)` names every field, as a struct
   literal does. A variant with no payload is written by its name:
   `Empty`.
5. A value stored in a payload field must fit the field's declared range.
6. Enums are values, like structs.

## `match`

```
fn area(s: Shape) -> int:
  match s:
    Circle(r): 3 * r * r
    Square(side): side * side
    Empty: 0
```

1. `match e:` then arms, one per line, in a colon block or in braces.
2. An arm is `Pattern: block`. The block follows the usual rules: one
   statement on the same line, or an indented block below.
3. Patterns:
   1. `Variant` for a variant with no payload;
   2. `Variant(a, b)`: binds the payload fields in declaration order to
      new constants `a`, `b`. `_` in a position ignores that field. The
      count must match the variant's field count;
   3. `_` matches anything.
4. A bound payload value has the payload field's declared range.
5. `match` is an expression. Its type follows the rules of `if`/`else`:
   all arms of one type (or `never`), or `unit` if any arm is `unit`.
6. Exhaustive: every variant must have an arm, unless a `_` arm exists.
   A missing variant is an error:
   ``` `match` does not cover `Empty` ```.
7. An arm after `_`, or a second arm for one variant, is an error:
   ``` unreachable arm: `Square` is already covered ```.
8. Only enum values can be matched in M3b.

## Generic types

```
enum Option[T]:
  Some(value: T)
  None

enum Result[T, E]:
  Ok(value: T)
  Err(error: E)

struct Pair[A, B]:
  first: A
  second: B

fn orElse[T](o: Option[T], fallback: T) -> T:
  match o:
    Some(v): v
    None: fallback
```

1. A struct, an enum, or a function can take type parameters in square
   brackets after its name. A type parameter cannot use a builtin type's
   name.
2. A type argument is any type, including a range type:
   `Option[int in 0..10]`.
3. Type arguments are inferred at each use:
   1. of a function: from the argument types, then from the expected type;
   2. of a variant or struct literal: from the payload values, then from
      the expected type (`x: Option[int] = None`).
   3. A type argument that nothing determines is an error:
      ``cannot infer `T` for `None`; write the type, e.g. `x: Option[int] = None` ``.
   4. A constructor's integer type argument inferred only from values
      widens to the plain integer type. An annotation or expected type
      preserves its range constraint; a struct alias supplies its own
      type arguments as that context.
4. Code generation monomorphizes: one LLVM type and one function per set
   of type arguments.
5. There are no trait bounds in M3b. A generic function may only move,
   store, match, and return values of a type parameter; arithmetic on
   them is an error.
6. Recursive calls that grow type arguments are rejected, including
   cycles through other generic functions. Unchanged arguments,
   permutations, and changes that settle on concrete types are finite
   and allowed.

## The prelude

`Option[T]` (variants `Some(value: T)`, `None`) and `Result[T, E]`
(variants `Ok(value: T)`, `Err(error: E)`) are defined in a prelude that
every program sees. A program cannot redefine their names.

## Checked arithmetic

`a.add(b, checked)`, `a.sub(b, checked)`, `a.mul(b, checked)` and
`x.to(T, checked)` return `Option` of the operand's type (of `T` for
`to`): `Some(result)` if the exact result fits, else `None`. Their
payload range is the exact result range clamped to the type. Code
generation uses the `llvm.*.with.overflow` intrinsics and a range
comparison for `to`. No trap, as always.

## Code generation

1. An enum value is an LLVM struct `{ i8 tag, [N x i64] payload }`, where
   the payload area is large enough for the largest variant, aligned to
   8 bytes. Variant `k` has tag `k` in declaration order.
2. Constructing a variant stores the tag and the fields into a stack
   slot, then loads the whole value.
3. `match` switches on the tag (LLVM `switch`), and each arm reads its
   fields from a slot holding the value.
4. The generated code contains no trap. A `switch` default for a
   non-exhaustive match cannot occur, because the checker proves
   exhaustiveness; emit the last arm as the default.
5. Instance symbols drop ranges from type arguments, including nested
   arguments. Instances with the same base types share generated code.
   This is sound only while the checker checks a generic body once,
   without specializing it for argument ranges, and rejects arithmetic
   on a type parameter. If either rule changes, symbol generation must
   preserve any ranges that affect generated code.

## Tests

1. Every program in `tests/programs/` prints its `// expect:` lines.
2. Every program in `tests/errors/` fails with its `// error:` text.
3. No generated IR contains a trap (the existing golden test).

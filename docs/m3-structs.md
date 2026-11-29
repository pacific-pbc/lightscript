# M3a: structs, mutation, methods, and type aliases

The decisions are the stage 1 choices of the LightScript v2 plan: the
mutation design and one dot.
M3b adds enums, `match`, and generic types. (M3c then removed enums and
`match` for unions and the pipe-case `if`, and moved generics to angle
brackets: see [M3c](m3c-unions.md).)

## Structs

```
struct Point:
  x: int in -1000..1000
  mut y: int in -1000..1000

  fn manhattan(self) -> int:
    self.x.abs() + self.y.abs()
```

1. A struct is a nominal type. Fields go one per line, in a colon block
   or in braces.
2. A field is immutable unless it is marked `mut`.
3. A literal names every field: `Point(x: 3, y: -4)`. A missing, unknown,
   or repeated field is a compile error.
4. `p.x` reads a field. Its range is the field's declared range.
5. A struct cannot contain itself, directly or through other structs.
   Since [M26](m26-recursive-types.md) it can through a `List` or a
   `Map`: `children: List<Node>`.
6. Structs are values: `q = p` copies. Nothing else can see a change to
   `q`.

## Bindings and mutation (the mutation design)

```
a = 1                // constant
let count = 1        // reassignable
c = Counter(...)     // constant binding; a `mut` field of c can change
mut m = Point(...)   // the direct fields of m can change; m cannot be reassigned
let mut n = ...      // both
now count = 2        // reassignment
now m.x = 2          // mutation
```

1. `now x.f = e` compiles when field `f` is `mut`, or when `x` is a
   `mut` binding and `f` is its direct field.
2. `mut` is shallow: `now o.inner.v = e` needs `v` to be a
   `mut` field, whatever `o` is. A discouraged thing takes more typing.
3. `mut` applies to struct values only. A reassignable `int` is `let`.
   Later milestones extend `mut` bindings to `List`, `Bytes`, `Map`, `Set`,
   an interface, a type parameter, `Seq` and `Iterator`. Today `mut` is for
   a value changed in place, such as a struct, List, Map, Set or Bytes,
   as the compiler's message says.
4. A `mut` binding cannot be reassigned; `let mut` allows both.
5. Every stored value must fit the field's declared range (M2).
6. A field carries only its declared range, never a narrowed one. So
   `if c.count < 100: now c.count = c.count + 1` does not compile. Copy
   the field to a local, which the condition narrows:

   ```
   n = c.count
   if n < 100:
     now c.count = n + 1
   ```

## Departure from the original example

The original example puts `mut` on a member of a value literal:
`foo = {mut a: 1}`. M3a puts `mut` on a field of a named struct instead,
and has no anonymous `{...}` literal, so a field's mutability belongs to
the type, not to one value. The reason: the memo asks for nominal structs,
and one type with one rule per field is easier to read. Anonymous records
can come later if wanted; the question goes with the mutation design.

## `mut` parameters

```
fn grow(mut p: Point):
  now p.x = 1

mut here = Point(x: 0, y: 0)
grow(mut here)
```

1. A `mut` parameter is a struct passed by reference; the callee changes
   the caller's value.
2. The call marks it: `grow(mut here)`. `here` must be a `mut` binding.
3. One call cannot pass the same binding as `mut` twice.
4. A `mut` mark on a plain parameter, or a missing mark, is a compile
   error.
5. The types that a `mut` parameter accepts:
   1. a struct;
   2. `List`, `Map`, an interface, a type parameter, `Hasher`, `Seq` and
      `Iterator` (M25);
   3. `Bytes` (Sep 30 2026), because N3 gave `Bytes` `mut`
      bindings and `now` edits
      ([docs/n3-byte-buffers.md](n3-byte-buffers.md));
   4. `Set`.
   Any other type gives "a `mut` parameter must be a struct, not `T`".
   `String` stays out: a `String` has no `mut` binding, so
   it changes only by reassignment with `let`.
6. The aliasing rules are the same for every accepted type:
   1. the argument is a `mut` binding, never a field: `put(mut f.body)`
      gives "`mut` takes a binding, not a field; pass `mut f`";
   2. one call cannot pass the same binding as `mut` twice;
   3. a task cannot take `mut` arguments;
   4. a closure cannot pass an enclosing binding as `mut`, and cannot
      capture a `mut` parameter;
   5. a `mut` parameter can be passed on as `mut` to another call;
   6. a copy that the caller took before the call does not change: the
      first write copies a shared buffer.
7. A generator takes no parameter `mut`, `self` included:
   it runs on its own copy of each argument, so the caller would never
   see its writes. Both compilers refuse one; the generator takes the
   value without `mut` and binds `mut x_copy = x` to change its copy,
   which `lsc fix` writes.

## Methods

1. A `fn` inside a struct body is a method. A first parameter `self`
   needs no type.
2. `p.manhattan()` calls the method. If none exists, `p.f(y)` calls a
   free function `f(p, y)`.
3. If a method and a free function whose first parameter has the same
   struct type share a name, the call is a compile error.
4. `mut self` came in M4: `fn reset(mut self)` is called as
   `now c.reset()`, as `now xs.push(x)` changes its receiver.

## Type aliases

`type Small = int in 0..10` names a type. An alias cannot take a range of
its own.

## Code generation

1. A struct is an LLVM named struct, `%"struct.Point"`, of its fields'
   types in declaration order.
2. A field read is `extractvalue`; a literal is a chain of `insertvalue`;
   a field write is a `getelementptr` into the binding's slot.
3. A `mut` parameter is a `ptr` to the caller's slot, for every type it
   accepts. The callee does not retain or release it. On the node target,
   it arrives in a box `{ v }` and is written back when the call exits.

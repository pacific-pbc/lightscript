---
kind: break
fix: lsc fix
pr: 41408
---

# A type parameter may say `T: Key` or `T: Affine`, and `lsc fix --generic-bounds` writes them; `Affine` is a built-in name

1. What is new (release 1 of generic bounds; docs/reference.md, "Generics and interfaces", item 7, sub-items 1
   and 6, and "lsc fix", item 23). A generic function may bound a type parameter
   by `Key`, as `fn count<T: Key>(xs: List<T>) -> int`, or by the new
   built-in bound `Affine`, as `fn first<T: Affine>(x: T) -> T`.
   1. `T: Key` is checked at each call, as before: a `float64` key is
      "floats are not map keys". New: it is checked by a map key's own
      rule, so a struct with `hash` and `equals` methods and no
      `impl Key` fits it, as it fits a map key, and `T fits Key` meets
      it. An `is Key` test is unchanged: it still asks for `impl Key`. A
      map key or set element that
      only `T: Key` parameters, and `int`, `String`, `bool` and `Bytes`
      in a tuple, make up is checked in the body and asked of no caller,
      and a caller whose own `: Key` bounds make the key fit stops the
      whole-program check there.
   2. `T: Affine` takes every type. In the body, a value of `T` is read
      at most once and never stored or captured, as a `Seq` is, so
      `(x, x)`, `[x]` and a closure that captures `x` are errors even
      when no call passes a `Seq`. No value, field or element may have
      the type `Affine` itself.
   3. A type parameter without a bound checks as before: every
      specialization of the program is still checked for map keys and
      for `Seq`s read twice, so no program that built before changes.
   4. `lsc fix --generic-bounds` adds the bounds the checker found a
      program needs (`: Key`, `: Affine`, or `+ Key` after a bound
      already written) to each generic function's own `<...>`, and
      `--check` lists them and exits 3. It is opt-in: a plain `lsc fix`
      adds none. A parameter with `fits` bounds gains ` + Key` or
      ` + Affine` after them. It checks the program with every bound
      written in before it writes any, and writes nothing where that
      fails. It does not place a bound on a type parameter of a struct
      or an interface, nor a `Key` bound that a call would refuse because
      its caller passes it such a parameter; it names each, writes the
      rest and exits 1.
2. What breaks: `Affine` is now a built-in name. A program with a
   top-level type or function of its own named `Affine` gets a compile
   error; `lsc fix` renames it, with its uses. A type parameter named
   `Affine` is an error too: rename it.
3. Who it hits: programs with their own `Affine`; none in this
   repository.

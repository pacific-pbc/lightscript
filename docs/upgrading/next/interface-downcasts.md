---
kind: behaviour
fix: none
pr: 1040
---

# `x is State` on an interface value tests what the value holds

`x is State`, where `x` holds an interface value, tests what the value
holds. It was always `false` before, with
no error. Now:
1. Where `State` conforms to the interface, the test is `true` when `x`
  holds a `State`, and `x` is a `State` where it holds. Such a test
  that once guarded dead code now runs it. No consumer project has
  one: among them, only one project's vendored lib/ot declares interfaces,
  and none of its interface values is tested with `is`.
2. No warning names the change: there is no warning phase (AGENTS.md,
  principle 4), and no compile error can tell a test that meant the
  old answer from one written for the new, since both are spelled the
  same. Its item in "Behaviour changes that compile unchanged" lists it.
  The same holds for a test of a type parameter, `fn isDog<T>(x: T)
  -> bool: x is Dog`, that a call gives an interface type, for a
  test for one, `s is Box<T>`, and for a test in a generic struct's
  method that runs through a vtable or a bound. `is not` is now
  `false` where it was always `true`. To keep the old answer where
  every value the test sees is an interface value, delete the test
  and the block it guards, or, for `is not`, delete the test and keep
  its block. Where `x` is a union with the struct itself as a member,
  `Sq | Named`, or a generic function also gets the struct itself,
  the test was already true for that value: test the value before it
  goes into the interface value instead.
3. Where `State` does not conform, the test is a compile error, ``this
  test is never true: `x` is a `Session`, and `State` does not conform
  to `Session` ``: delete the test, or add the missing fields and
  methods to `State`.
4. `x as State` gives the `State` it holds, or `null`, as a
  `State | null`. A binding narrowed to a `State` this way cannot
  change in place: `mut copy = x`, then change the copy.
5. A generic struct's instance is told apart by its type arguments on
  both targets: `s is Box<int>` is false when `s` holds a
  `Box<String>`.
6. A value inside an interface keeps its type arguments but not their
  ranges, so a `Box<int in 0..200>` inside a `Shape` is a `Box<int>`
  to a test. A test or `as` that names a range among the type
  arguments, at any depth, and would look inside an interface value
  is an error, ``s is Box<int in 0..5>` cannot look inside the
  `Shape` value `s`: a value inside an interface keeps its type
  arguments but not their ranges, such as `int in 0..5``, with the
  help to test for `Box<int>` and check the value. Such a test was
  always `false` before; a program that has one no longer builds
  until it deletes the test, or tests for `Box<int>` and checks the
  field. `lsc fix` does not rewrite it: which of the two is meant is
  the program's choice. No consumer project has one (point 1). A
  test of a value whose type is a type parameter, `x is Box<int in
  0..5>` with `x: T`, is the same error at the test, whatever a call
  gives `T`: a generic struct's method may run through a vtable or a
  bound, with no call the checker sees. So is one of `x: Shape |
  Box<T>`, whose `Shape` member is looked inside at the test. A test
  for a type parameter,
  `s is Box<T>`, never narrows and ignores ranges: it is true for a
  `Box<int in 0..200>` where a call gives `T` a ranged `int`.
7. A test or `as` that looks inside an interface value, or may (a
  value whose type is a type parameter), cannot name a generic
  struct's instance that holds a `Channel`, a closure or a
  `GpuBuffer` of its type arguments, as `Pipe<int>` with `ch:
  Channel<T>`, or one whose type arguments hold one, as
  `Box<Channel<int>>`: ``s is Pipe<int>` cannot look inside the
  `Shape` value `s`: a value inside an interface keeps its type
  arguments but not their ranges, and `Pipe<int>` holds a
  `Channel<int>`, which takes values of exactly its own type``. The
  value inside may be a `Pipe<int in 0..5>`, whose channel takes no
  other `int`. Test for a struct with no type arguments, as `struct
  IntPipe impl Shape` with a `ch: Channel<int>` field, or give the
  interface a method that does the work. On an interface value such a
  test was always `false` before. On a value whose type is a type
  parameter, `x is Pipe<int>` with `x: T`, it was true where a call
  gives `T` a `Pipe<int>`, and is now this error too: test the value
  before it becomes generic, or give it an interface method. No
  consumer project has either.

## Behaviour change

`x is State`, where `x` holds an interface value, is true when the
value holds a `State` (next release). It was
always `false`, so a block it guarded never ran, and now runs. So
does a test in a generic function or a generic struct's method,
whether a call, a vtable or a bounded type parameter (`fn total<S:
Shape>(x: S)` calling `x.area()`) reaches it, and `s is T` for a
type parameter `T`. A test for one, `s is Box<T>`, never narrows and
ignores ranges: it is true for a `Box<int in 0..200>` where `T` is a
ranged `int`. Where the old answer was meant and every value the test
sees is an interface value, so that it was always `false`, delete the
test and the block it guards; for `is not`, which was always `true`,
delete the test and keep its block. Where it also sees the struct
itself, as a generic function called with a `Dog` or a `Sq | Named`
union does, the test was already true there: test the value before it
goes into the interface value instead. No consumer project tests an
interface value with `is`.
Not loud: ☑️ the new test is spelled as the old one, so no compile
error can tell code that meant the old answer from code written for
the new, and AGENTS.md has no warning phase
(the interface downcasts design;
Nov 5).

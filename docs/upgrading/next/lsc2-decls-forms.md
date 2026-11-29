---
kind: new
fix: none
pr: 1040
---

# lsc2 parses the forms of constants, field defaults, spreads, tuple loops and downcasts, and stands aside where it does not check them

lsc2 parses each form of docs/upgrading/next/interface-downcasts.md,
docs/upgrading/next/const-items.md, docs/upgrading/next/field-defaults.md,
docs/upgrading/next/struct-spread-any-value.md and
docs/upgrading/next/for-over-tuples.md as lsc does (N6), and gives
lsc's ``is a function, not a type`` error and its error for a `const`
in a service. It checks and builds `const` items as lsc does: its link
works out each constant, with lsc's errors, and writes each use as its
value, a range type's bound and a channel's capacity among them, so a
`const` builds the same program on lsc2, natively and on node. It
checks and builds field defaults as lsc does too: its link makes each
default a literal, a struct's literal such as `Tls()` filled with the
defaults of the fields it leaves out, with lsc's errors, and its
checker checks each against its field's type; its typed JSON codecs fill
a field the JSON leaves out from its default, as lsc's do. lsc2's node
target writes each vtable's concrete type name (`$c`) as lsc does, so
its modules stay byte for byte the same as lsc's. N13's
library build now lets a program its list names stand aside, as its
`--main` build did; a library that differs from lsc's still fails.
lsc2 gives lsc's errors of points 3, 6 and 7 of
docs/upgrading/next/interface-downcasts.md, and of an `as` that takes
an interface value to a union or to a struct it never holds
(compiler/lsc2/typer.lsc, `neverInside`, `lookInside` and
`downcastAs`). It checks a test or `as` that lsc takes as lsc does,
narrowing to the struct inside and refusing a change of it in place
(point 4), and builds it natively and on node as lsc does: in a program
that looks inside an interface value (`looks_inside`), each interface
value's table gives the marker and the address of the value inside it
(compiler/lsc2/lower_interfaces.lsc), and the node target writes lsc's
`$ifaceType` tests and `$ifaceInnerOf` reads. A struct test of a type
parameter, which a call may make an interface type, it checks against
each call's types as lsc does (`genericDowncastChanges`), with lsc's
error where a call makes the test look inside an interface value for a
struct that holds a channel, closure or GPU buffer, and it builds each
instance's look inside natively and on node. It
gives the `mut` message of docs/upgrading/next/binding-messages.md as
lsc does. It checks and builds `...` of any value, natively and on node,
as lsc does: a source that is not a name or a field path is read once,
by a helper that lsc2 writes as lsc writes it (compiler/lsc2/typer.lsc,
`spreadHelperCall`).

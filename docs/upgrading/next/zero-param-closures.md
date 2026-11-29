---
kind: new
fix: lsc fix
pr: 3841
---

# A closure with no parameters is `=> e`

A closure with no parameters is `=> e`, as `lazy = => load()`;
`=> => x` returns one and `(=> x)` is one in parentheses. A block
whose one statement is a closure writes it in `( )`: `f(): (=> x)`.
`() => e` still compiles, with a note (a `warning:` line no
`// allow:` turns off), and so do a block call's `f(): () =>`,
`f(): =>` and `f() { => x }`, which are `f():` and `f() { x }`.
`lsc fix` (rule `zero-param-arrows`) rewrites each one, and writes
`(=> e)` where a line-leading `=> e` would read the name on the line
above as its parameter, and `f(): (x => x)` for `f(): () => x => x`, so
every statement keeps its parse. `lsc fmt` keeps the old tokens as
written.

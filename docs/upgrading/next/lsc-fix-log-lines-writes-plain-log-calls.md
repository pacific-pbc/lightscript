---
kind: new
fix: lsc fix
pr: 36288
---

# `lsc fix --log-lines` writes each log line that drops its result as the plain call

1. What's new. `lsc fix --log-lines <file or folder>...` makes one
   opt-in rewrite, for step A of the move to log lines that never fail or
   wait: `_ <= log.out(x)`, a statement `await log.out(x)` or
   `log.out(x).await`, and `_ = log.out(x).await` become `log(x)`; the
   same forms of `log.err(x)` become `log.error(x)`, and of
   `log.debug(x)` become `log.debug(x)`. Through an optional `log?`
   the same forms become `log?.info(x)`, `log?.error(x)` and
   `log?.debug(x)`: an optional capability stays optional, and there
   is no bare `log?(x)`. It takes `--check` and
   `--exit-changed` as `lsc fix --str` does, and mixes with no other
   mode. docs/reference.md, `lsc fix`, item 18, has the whole rule.
2. What it reads. Each file's syntax and scopes, not its types, so it
   needs no check of the program. Where a file of the folder has a
   top-level item named `log`, an info line becomes `log.info(x)`, since
   `log(x)` there calls that item. A top-level item where a local or
   parameter is named `log` is left as written.
3. What stays. A form that acts on the result: `w <= log.out(x)`,
   `x = log.out(x).await`, a `!` or a `catch`, a log line inside another
   expression, and a statement `await log.out(x)` whose value is its
   function's result. `log.outBytes`, `log.errBytes` and `log.outSecret`
   stay until the `stdio.output` and `stdio.error` pieces are in, and an
   `await f()` on a function that only logged stays until the typer's wait
   entry for `log` is in; each sweep reads what is left by hand.
4. What to do. Nothing yet: the plain calls build once your builders run
   the release with step A's `log(x)`. Then run
   `lsc fix --log-lines <folder>` on your sources, as each repo's sweep
   does.

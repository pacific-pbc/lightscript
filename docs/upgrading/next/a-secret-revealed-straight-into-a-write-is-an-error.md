---
kind: break
fix: lsc fix
pr: 8359
---

# A secret revealed straight into a log or print is an error; `log.outSecret` writes one on purpose

This is scrub-on-write's compile-time rule.

1. What changed. `x.reveal()` of a `Secret` `x`, passed straight as the
   argument of `log.out`, `log.err`, `log.debug`, `log.outBytes`,
   `log.errBytes`, `print`, `stdio.output.write` or `stdio.error.write`,
   is a compile error, and so is an f-string with `${x.reveal()}` as one
   of its parts passed straight to one of them. Two new calls write a
   secret to standard output on purpose: `log.outSecret(s)` takes a
   `Secret<String>` and writes its value and a line feed, as `log.out`
   writes a String, and `stdio.output.writeSecret(s)` takes a
   `Secret<Bytes>` and writes its bytes. A search for the names
   `outSecret` and `writeSecret` finds each place a program writes a
   secret on purpose, a call with a capability list
   (`log.outSecret[log.stdout](s)`) included, but not each place one is
   printed. A value revealed into a
   binding first, or changed on the way, as `x.reveal().bytes()`, is not
   refused and still prints through `log.out` and the other writes, as
   is a revealed value passed to `stdio.prompt`, `stdio.readSecret`, a
   Writer or `lsc/log`'s Logger: the runtime's scan, a later unit of the
   same doc, is for those.
2. What they see:

   ```
   main.lsc:3:19: error: `log.out` is given `key.reveal()`, which writes the secret where logs and terminals keep it
     help: to write the secret on purpose, write `log.outSecret(key)`, which a search for `outSecret` finds (`lsc fix` writes it); to show only that a secret is there, drop the reveal: `log.out(f'${key}')` writes `(secret)`
   ```
3. What to do. For a `Secret<String>` `x`, `lsc fix` (rule
   `reveal-out-secret`) writes `log.out(x.reveal())` as
   `log.outSecret(x)`, which writes the same line. For the rest, a
   secret of another type among them, the error's help says what to write: drop the
   reveal, so the line shows `(secret)` (`print(x)`, `log.err(f'${x}')`,
   `${x}` in an f-string), or write the secret to standard output on
   purpose with `stdio.output.writeSecret(x)` for bytes, or build a line
   that holds a secret as one `Secret`:
   `log.outSecret(Secret(f'password=${x.reveal()}'))`. Standard error has
   no such call: no secret goes there on purpose. `log.outSecret` and
   `writeSecret` write through the runtime scan's permit, so a registered
   value goes out as it is
   (docs/upgrading/next/a-registered-secret-on-standard-output-is-refused.md).
   tests/help/secret-reveal-*.lsc hold each error and its fix.
4. Since then, `log.outSecret` and the `reveal-out-secret` rule are gone
   (docs/upgrading/next/old-log-writes-and-waited-log-lines-are-errors.md,
   item 1.3): the help names `_ <= stdio.output.writeSecret(...)` with the
   line's bytes as one `Secret`, and `lsc fix` makes no edit for it.

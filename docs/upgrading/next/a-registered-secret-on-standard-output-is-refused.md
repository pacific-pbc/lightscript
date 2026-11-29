---
kind: behaviour
fix: none
pr: 12164
---

# A registered secret written to standard output is refused with `SecretInOutputError`; standard error writes `(secret)` in its place

Part of scrub-on-write: this unit turns the runtime's scan on.

1. What changed. The runtime scans this process's LightScript writes to
   standard output and standard error, subject to the permit and
   documented fatal-path exceptions, natively and on node; a child
   writing directly to inherited descriptors bypasses the parent's
   scrub. A value is registered when
   `stdio.readSecret` reads it at a terminal and it passes the strength
   floor. On standard output, a write that
   holds a registered value, in any of its forms, writes nothing of its
   line and fails with `SecretInOutputError`, a new member of the
   `IoError` family, whose message is `a secret reached standard output:
   refused`; it never names the value or where it was. This holds for
   `print`, `log.out`, `log.outBytes`, a Stream's write and a Writer's
   flush. A released unit containing a registered value is refused;
   bytes released earlier from the same write or line cannot be
   withdrawn. As for any failed write of standard output, the exit status
   becomes 1 when `main` gives none of its own, after
   `a write to standard output failed: IoError: a secret reached standard
   output: refused` on standard error; a refused Stream write or Writer
   flush is also recorded as a refusal, so its exit first writes
   `a write to standard output failed: SecretInOutputError: the line held
   a registered secret`. A partial line held from a raw
   write (`log.outBytes`, a Stream's or a Writer's write; see
   docs/upgrading/next/standard-error-buffers-raw-writes-by-line.md) is
   checked when it goes out: refused then by the write that ends its
   line, a Writer's `flush()` or the 8 KiB cut, each of which gets the
   error. A refusal at a release without a returning call (`main`'s end
   or an exit, a read of standard input, a child's start) is recorded
   for normal exit: the status is 1, after `a write to standard output
   failed: SecretInOutputError: the line held a registered secret` on
   standard error; on the signal exit path, the signal still terminates
   the process. A write the scan could not make (its buffer refused, fail
   closed) is plain "I/O failed", never `SecretInOutputError`; at a
   release its line reads `... failed: the line could not be scanned`.
   Standard output runs no patterns,
   so a token-shaped value that was never registered is written as it
   was. On standard error each registered value becomes `(secret)`, and
   each token, key or other fixed-shape match `(secret: <kind>)`, such as
   `(secret: github-token)`, whatever is registered; the line keeps its
   other bytes. Files, sockets, pipes the program opened and a child's
   stdin are never touched. Once any write to standard output has been
   refused, even one whose error the program handled, every later
   `proc.exec` in the run fails with that refusal's error and does not
   replace the program.
2. What to do. To write a secret to standard output on purpose, wrap it
   and write it with `log.outSecret(s)` (a `Secret<String>`, then a line
   feed) or `stdio.output.writeSecret(s)` (a `Secret<Bytes>`): they go
   through the scan's permit and are written as they are. A line that
   holds a secret is one `Secret`:
   `log.outSecret(Secret(f'password=${token.reveal()}'))`. Today only a
   value typed at a terminal registers, so a program that never calls
   `stdio.readSecret` sees no refusal; its standard error still has its
   patterns redacted.
3. The switch. It is one constant in the runtime (runtime/scrub.lsc's
   `scrubOn`, and jsgen-runtime-bytes.js's `$scrubOn` for node), never an
   environment variable or a flag: turning it off is a change to that
   constant and a release, and a program keeps the behaviour it was
   built with until it is rebuilt.

## Behaviour change

A write to standard output that holds a registered secret, a value
`stdio.readSecret` read at a terminal that passes the strength floor,
is refused (next release):
nothing of the released unit is written (bytes released earlier from
the same write or line cannot be withdrawn), the call gets `SecretInOutputError` (a
new `IoError` member, message `a secret reached standard output:
refused`), and the exit status becomes 1 when `main` gives none, with
that failure's line on standard error (a refused Stream write or Writer
flush writes the refusal's own line before it). This covers `print`, `log.out`,
`log.outBytes`, a Stream's write and a Writer's flush. A refusal at a
release without a returning call (at `main`'s end, an exit, a read of
standard input or a child's start) is recorded for normal exit, which
sets the status 1 after `a write to standard output failed:
SecretInOutputError: the line held a registered secret`; on the signal
exit path, the signal still terminates the process. Standard error
writes `(secret)` in place of a registered value and `(secret:
<kind>)` in place of a token, key or other fixed-shape match, whatever
is registered. `log.outSecret(s)` and `stdio.output.writeSecret(s)`
write a secret to standard output on purpose. Before, both streams
wrote every byte as given. Once any write to standard output has been
refused, even one whose error the program handled, every later
`proc.exec` in the run fails with that refusal's error and does not
replace the program.

Not loud: ☑️ whether a write is refused or redacted depends on the
bytes written and on what the program registered while it ran, which no
compile error can see; the direct form, `log.out(x.reveal())`, is
already a compile error (docs/upgrading/next/a-secret-revealed-straight-into-a-write-is-an-error.md,
tests/help/secret-reveal-*.lsc), and the design accepts the rest as a
loud run-time refusal with this entry (two-model review, Nov 13).

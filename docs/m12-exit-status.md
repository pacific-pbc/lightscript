# M12: the exit status

steady needs one: ssh reports a failed `ProxyCommand` by its status, and
`steady attach` must fail visibly on a bad session ID. Until M12, `main`
returns nothing and every program exits 0, or dies by SIGKILL (M4).

Tentatively decided Sep 26 2026; it can be overruled
(sent to a Mac as a decision).

## Rules

1. `main` may declare a return type made of:
   1. `int in 0..255`: the value is the exit status;
   2. `null`: status 0;
   3. error structs: the program writes the error to standard error and
      exits with status 1. The first line is `Name: message` when the error
      has a `message: String` field, and `Name` otherwise. Each other field
      follows, in declaration order, on a line of its own: two spaces, its
      name, `: ` and its value as `log.debug` writes it, as
      `  at: test_sum.lsc:7` (stdlib S1-27; until then only the first line
      was written), or `  name:` alone when that text is empty. A field
      that `print` cannot show (a channel, a handle, an `Ed25519Key`, or
      a value that holds one) is left out: it holds no data to show, and
      may hold a secret. Control bytes in the message and in each value are
      escaped (`\n`, `\t`, `\xHH`), so each stays one line and carries no
      terminal control sequence. The report of an error whose fields are
      Strings, integers and bools takes nothing from the heap: a String is
      written as it is, and an integer's or a bool's text is made on the
      stack. Another field's text is a new String. The error's trace comes
      last (docs/reference.md, "Error traces"): one line per place,
      `  at function (file:line)`, escaped in the same way. When the trace
      dropped some places, the line `  ... N more` follows the 16th. An
      error with no trace, such as the `CancelledError` the runtime makes when
      `main` stops, writes no `  at` lines. The trace lines take nothing
      from the heap either.
2. Any union of these is allowed: `-> null | IoError`,
   `-> int in 0..255 | ParseError`. So `!` bubbles an error out of `main`:
   `info = fs.info(path)!` (after `<=` for I/O).
3. Without a return type, `main` exits 0, as before.
4. Any other type is a compile error:
   `` `main` returns an exit status (`int in 0..255`), `null`, or error structs ``.
5. A value that the range checker cannot prove in `0..255` is the ordinary
   range error, as for any return type.
6. Standard output and standard error are flushed before the exit, and the
   standard streams' modes are restored (M9), as on a normal return.
7. Writing the error line needs no capability: it is the runtime's, not
   the program's, like the SIGKILL message of M9.
8. SIGPIPE is ignored from the start of every program, so a closed
   standard error loses the line but the status is still 1.

## Why this shape

1. `int in 0..255` says exactly what the operating system accepts, and the
   range checker enforces it, so no status is silently truncated.
2. Returning an error reuses the error unions and `!` of M3c, so a small
   tool reads straight through, and an unhandled error is still visible.

## Tests

1. tests/m12.rs: status values, the error line and its field lines, the
   trace lines, `!` out of `main`, flushed output, and a `null` return.
   tests/error_traces.rs checks traces on native, node and lsc2. tests/l9_testing.rs
   checks the field lines on node too, the fields left out and an empty
   one, and tests/m12_shutdown.rs that an integer's and a bool's lines need
   no heap.
2. tests/errors/main-return-string.lsc, main-status-range.lsc.

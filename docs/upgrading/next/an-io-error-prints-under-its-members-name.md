---
kind: behaviour
fix: none
pr: lsc/errors-families-std
note: io-error-names
callsites: call print(IoError), call debugText(IoError), call log.debug(IoError)
---

# An I/O error prints under its member's name

From `lsc/errors-families-std`
(the error-families design), with
docs/upgrading/next/ioerror-is-a-family-of-members-timedout-and.md.

1. What changed. `print`, `debugText`, `log.debug` and `main` show an
   `IoError` as its member, such as
   `NotFoundError(message: "not found", path: "/p")` or
   `NotFoundError: not found`, where they wrote `IoError(...)` with a
   `kind:` field, or `IoError: not found` and a `kind:` line. A
   Writer's held bytes at exit are reported with the member's name and
   no `kind:` line. `TimedOut` and `Cancelled` print as `TimedOutError`
   and `CancelledError`. `main`'s report of an I/O error ends with the
   `  at` lines that errors-carry-a-trace adds, as any error's does.
2. What to do. Nothing in code. Where a test or a tool reads that
   output, take the new text. Two of one project's node tests quote
   `IoError: ...` text (`servers.test.mjs` and `epochs.test.mjs`).
   `lsc migrate` of lsc's last Rust release, lsc-89a37e35 (this lsc's
   refuses while the note is still due by `--from` and
   `lightscript.migrated`, and names it), writes a
   `// lsc upgrade (io-error-names): ...`
   comment above each `print`, `debugText` or `log.debug` of a value
   that holds an I/O error, in code older than this change
   (docs/upgrading/README.md, "Upgrade notes"): check what reads each
   one's output, then delete the comment. It does not mark `main`,
   whose report changes too: on Nov 7, 103 of one project's 183 `main`s
   could return an `IoError`, so the comments would be on most
   programs. Nor does it mark a generic function that prints its
   argument, a Writer's report at exit, or a `CancelledError`, which is
   not an `IoError`. What reads the old text is mostly in other files,
   such as a node test or a snapshot; find it with
   `grep -rnE 'IoError[(:]' --exclude='*.lsc' .`.

## Behaviour change

An I/O error prints under its member's name (next release; error
families). `print`, `debugText`, `log.debug` and `main` write
`NotFoundError(message: "not found", path: "/p")` or
`NotFoundError: not found` where they wrote `IoError(...)` with a
`kind:` field, or `IoError: not found` and a `kind:` line. `TimedOut`
and `Cancelled` print as `TimedOutError` and `CancelledError`. This is
the one place where the code that `lsc fix` writes for that break shows
a value differently from the code it replaced. Where a test or a tool
reads that output, take the new text.

Not loud: ☑️ printing shows a member's name, and no compile error can
catch what a `print` writes (the error-families design).

---
kind: behaviour
fix: none
pr: 8990
---

# `lsc fmt --check` adds an indented line: the first difference and the fix

From the transcripts: in one agent box's 48 hours of transcripts to Nov 16, the bare
`<file>: not formatted` line cost 1260 turns in 56 sessions, as agents
looked for the command and for what differed.

1. What changed. Under each `<file>: not formatted` line, `lsc fmt
   --check` writes one more line, indented two spaces: the first line
   that differs, as written and as `lsc fmt` writes it (or, for
   nonempty formatted output, when the texts match after removing their
   trailing LF and CR characters and the final line endings are missing
   or multiple, that the file must end in exactly one newline, or that it
   holds only white space; a single final LF changing to CRLF is shown as
   a line difference), then the
   command that fixes the file, its path quoted for the shell and with
   `./` before a name that starts with `-` (compiler/lsc2/fmt_tool.lsc,
   `notFormattedReport`). The first line and
   the exit status are unchanged.
2. What they see. Standard error of `lsc fmt --check` for a file that is
   not formatted:

   ```text
   main.lsc: not formatted
     line 3 is `  print(x+1)` where lsc fmt writes `  print(x + 1)`; to format it in place: lsc fmt --write main.lsc
   ```

3. Who it hits. A tool that compares `--check`'s standard error whole, or
   reads every line of it as `<file>: not formatted` or a refusal. In this
   repo, CI's fmt step, its fmt check and tests/fmt_repo.rs
   match the first line and pass. A downstream project's tools/fmtcheck/fmt.lsc
   (`readBatch`) and tools/check-format.lsc (`checkOne`) compare it whole,
   and call each unformatted file, baselined ones too, a problem once
   their pin reaches this release; a change in progress there makes them skip
   the indented lines.
4. What to do. Match the `<file>: not formatted` line, and skip the
   lines that start with white space under it (the hint quotes the
   file's own text, so don't read a file name from it).

## Behaviour change

`lsc fmt --check` writes an indented line, the first difference and
`lsc fmt --write <file>`, under each `<file>: not formatted` line on
standard error (next release).

Not loud: ☑️ the report is a tool's text on standard error, not a
program's behaviour, so no compile error can carry it; its first line
and its exit status are unchanged, and a tool that compares the whole
text fails loudly on the new line rather than passing a file it should
not.

---
kind: behaviour
fix: none
pr: 7260
---

# `jsonpath.jqRun` and `JqOptions.slurpFile`: bad input that `inputs` reaches fails once, without `-n` too; only JSON's whitespace is no input

1. What changed. Three things; the first two follow jq 1.7, except where
   item 1.2 says:
   1. Without `null_input`, when the program's `input` or `inputs`
      reaches input that is not JSON, `jqRun` gives the runtime error
      line `jq: error (at <stdin>:N): <parse message>` and status 5, with
      no parse error after it. Before, it gave status 2 and the parse
      error after the runs. Under `null_input` it already did.
   2. That error comes once: a later `input` finds no more input ("No
      more inputs") and `inputs` gives nothing, so a program that
      catches it, as `(try input catch "x"), inputs`, succeeds when the
      error is at the input's end (an unfinished value), as in jq.
      Before, every later call failed with it again. Not as jq: when
      the error is anywhere else, text is left that jq may read on past
      (from the next line, read or file); `jqRun` does not read it, and
      the run ends with status 2 and the line `jq: error: the input after
      the bad JSON at byte N is not read (jq may read on past it)`.
   3. Input that holds only JSON's whitespace (space, tab, line feed,
      carriage return) is no input; any other text, such as a vertical
      tab, a form feed or a no-break space alone, is bad JSON. In
      `jqRun` that is status 2 where it was 0, and in
      `JqOptions.slurpFile` a `json.JsonError` where it gave an empty
      array.

   `JqResult` also gains `runs`, `last_status` and `last_output`, which
   change nothing that was there.
2. What they see. For `jqRun("1 {", "., inputs", options)` with `-c`:

   ```
   status 5, outputs ["1"], errors ["jq: error (at <stdin>:1): ..."]
   ```

   where it gave status 2 and the error `jq: error (at <stdin>:3): ...`;
   for input `"\u{b}"`, status 2 where it gave 0; and
   `now options.slurpFile("x", "\u{b}")` gives a `json.JsonError`.
3. Who it hits. Callers of `jsonpath.jqRun` or `JqOptions.slurpFile` on
   input that may be bad JSON: in this repository only `lsc json`
   (compiler/lsc2/json_tool.lsc), which wants the new behaviour.
   Consumers were not searched; one that calls them this way sees the
   new status or error.
4. What to do. Nothing in code. A caller that checked for status 2 when
   `inputs` reached bad input now sees: 2 when the error is not at the
   input's end; at the end, 5 when the program does not catch the error
   and 0 when it does, as jq gives.

## Behaviour change

`jsonpath.jqRun`: bad JSON that the program's `input` or `inputs`
reaches is their runtime error (status 5, no parse error after it),
without `null_input` too, where it was status 2 with the parse error; it
fails them once and a later read finds no more input, where every later
call failed again; unless the error is at the input's end, the run ends
with status 2 saying the rest, which jq may read on past, was not read. Input of
only Unicode whitespace other than JSON's four bytes is bad JSON (status
2), where it was no input (0), and `JqOptions.slurpFile` of such text
gives a `json.JsonError`, where it gave an empty array. Find the places
by searching for `jqRun(` and `slurpFile(`.

Not loud: ☑️ whether input is bad JSON, and whether the program reaches
it, is known only at run time from the data, which no source names; the
new statuses follow jq 1.7 where it can be followed and fail loudly
(status 2, with a message) where `jqRun` does not read on as jq does
(the process library team's call, Nov 14).

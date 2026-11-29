---
kind: behaviour
fix: none
pr: 4416
---

# Where lsc does not support a construct yet, it says so as an error on standard error, with status 1

1. What changed. Where lsc2 has no code for a construct yet, it "stands
   aside". With the Rust lsc installed beside it as `lsc-rust`, as on the
   team's machines, the Rust lsc ran the command instead, until the Rust
   lsc was gone (docs/upgrading/next/the-rust-lsc-is-gone.md).
   Where lsc is lsc2 alone, as every install is after the switch to lsc2,
   the stand-aside used to be one line on standard output,
   `<path>: stands aside: <what>`, with status 2 and nothing on standard
   error. Now it is an error on standard error,
   `error: <path>: lsc does not support <what> yet`, with status 1 and
   nothing on standard output, under `check`, `build`, `run`, `test`,
   `fmt`, `fix`, `doc`, `migrate`, `catalog`, `caps` and the other
   compile commands. `run` and `test` also fail at a check that stood
   aside, where they used to skip it and build on. A native build's
   stand-aside, which was already an error,
   `<path>: error: lsc2 stands aside: <what>`, now reads the same way.
   Nothing is written that was not written before: `fmt --write` and
   `fix` still leave the file as it was. lsc runs these commands in a
   child of its own to see the stand-aside, with its output held in a
   scratch folder in `TMPDIR` (or `/tmp`); where it cannot make one, or
   cannot start the child, it says so as an error with status 1 rather
   than run the command without that check.
2. What they see.

   ```
   $ lsc check app/; echo $?
   error: app: lsc does not support a source that is not UTF-8 yet
   1
   ```

   `lsc test` lists such a test as one that does not build, with the
   same error in its report and on standard error.
3. Who it hits. A script that ran lsc2 as `lsc` with no `lsc-rust`
   beside it and read the `stands aside` line on standard output, or took
   status 2 for one. `LSC_COMPILER=lsc2`, a binary started under another
   name (`lsc2`, a build stage) and the test suites'
   `LSC_TEST_COMPILER` keep the old line and status 2 until the cut-over,
   for the compare and probe tests that read it.
   (`lsc sources` writes its line on standard error in this release too:
   docs/upgrading/next/lsc-sources-lists-sources-in-several-folders.md;
   `lsc2 schema` does too, with status 2 as before.)
4. What to do. Read the error on standard error and status 1, as for any
   other refusal. To get lsc2's own line, set `LSC_COMPILER=lsc2`.

## Behaviour change

`lsc` that is lsc2 with no Rust lsc at hand reports a construct it does
not support yet as `error: <path>: lsc does not support <what> yet` on
standard error with status 1, where it printed
`<path>: stands aside: <what>` on standard output with status 2; `run`
and `test` fail at a check that stood aside, where they skipped it. Run
the command and read standard error to see it;
tests/compiler_lsc2_front.rs,
`a_stand_aside_is_an_error_where_no_rust_lsc_takes_it` and
`a_run_or_test_that_stands_aside_is_an_error_where_no_rust_lsc_takes_it`,
hold it.

Not loud: ☑️ the change is in how lsc reports a construct it cannot
handle yet, not in what any program means, so no source can show it;
the new report is itself the loud form, an error on standard error with
status 1 where status 2 and an empty standard error read as a quiet
failure (ship-driver/standaside, Nov 9).

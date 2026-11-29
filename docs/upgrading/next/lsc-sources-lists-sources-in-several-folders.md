---
kind: behaviour
fix: none
pr: 31507
---

# `lsc sources` lists sources in several folders, and its stand-aside line goes to standard error

From `fu-sources-multifolder`.

1. What changed. `lsc sources a/x.lsc b/y.lsc`, with sources in more than
   one folder, stood aside. It now lists what a combined build of them
   reads, which is what `lsc check` (without `--each`) loads for them: the
   program's root is their common folder, a folder's `deps.lsc` counts
   where `check` reads it, and a source that `check` refuses is refused
   the same way. And where lsc2 itself stands aside in `sources`, it writes
   `<path>: stands aside: <what>` on standard error, not standard output
   (status 2 as before), so standard output of `sources` is only the list.
2. What they see.

   ```
   $ lsc sources a/x.lsc b/y.lsc
   <sha256>  a/x.lsc
   <sha256>  b/y.lsc
   <sha256>  util/util.lsc
   ```

   where it printed `error: a/x.lsc: lsc does not support sources in more
   than one folder yet`.
3. Who it hits. A dependency-bump tool, which split its `sources` calls
   by folder. A script that read the stand-aside line from lsc2's own
   standard output in `sources` (a binary started as `lsc2`,
   `LSC_COMPILER=lsc2` or `LSC_TEST_COMPILER`; item 3 of
   docs/upgrading/next/a-stand-aside-is-an-error-on-standard-error.md) now finds it on standard
   error. The `lsc` front door is unchanged: its error comes from the same
   line, read on either stream (tests/compiler_lsc2_front.rs,
   `a_stand_aside_is_an_error_where_no_rust_lsc_takes_it`).
4. What to do. Nothing; read the line on standard error where you read
   lsc2's own.

## Behaviour change

`lsc sources` over sources in several folders lists the files where it
refused them, and its raw stand-aside line moves to standard error. Run
`lsc sources` over the folders and read the list; tests/sources_folders.rs
holds both.

Not loud: ☑️ the list is a new output where there was an error, and the
moved line is read by the front door as before, so no existing program
changes what it means.

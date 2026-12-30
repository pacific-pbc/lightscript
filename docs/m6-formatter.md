# M6: `lsc fmt`, the prescriptive formatter

The plan is the LightScript v2 stage 1 plan, milestone M6. The design memo (paraphrased): the parser accepts familiar
input forms, and a prescriptive formatter in the style of Prettier and
Wadler's pretty printer normalizes them.

## Open choice, built on the marked default

1. Nonempty blocks print in colon-and-indent style. Empty blocks
   retain braces. The parser keeps accepting braces. The memo's
   alternative, braces for long or deeply nested blocks, needs a length
   or depth threshold that has not been set; it can be added later
   without changing the parser.

## Commands

Today's usage is `lsc fmt [--write | --check] <source>...`: a source is a
file or a directory, and `--write` and `--check` take several, each file
on its own (friction log, toolchain 12): `lsc fmt` reads no import,
compiles no program and takes no `--dep`. With neither flag, one file
named alone prints to standard output; several paths, or a folder, are checked as
`--check` checks them, and when one is not formatted and at least one
can safely be rewritten, a last line names the `--write` command. `lsc fix [--check]` (M21)
fixes deprecated syntax, changing only the text it rewrites; `lsc fix
--fmt` also formats.

1. `lsc fmt <file.lsc>` prints the formatted source to standard output.
2. `lsc fmt --write <file.lsc>` replaces the file after validation:
   1. Parse the input and the formatted output, and require the same
      syntax tree, with positions, node ids, the names `$then` gives and
      the old spellings `lsc fmt` rewrites set aside
      (`fmt::same_syntax`). The file alone is checked, not a program, so
      a module file that uses a sibling's types, a library with no `main`
      and a test that builds only with `--dep` format alike, and so does
      a file with a type error. Until November 2026 it compiled the
      program before and after and required identical LLVM IR. In
      October a library compiled as one, and a file that did not compile
      alone compiled with its directory's module;
      the file's own syntax tree replaced both (friction log, toolchain
      12).
   2. Write a temporary file in the same directory, preserve the original
      file mode, then rename it over the original. An unchanged file is
      not written.
   3. If validation or replacement fails, leave the original unchanged,
      report the file, go on with the others, and exit 1. A formatted
      text with another syntax tree is a bug in `lsc fmt`, and the
      message says so.
3. `lsc fmt --check <file.lsc>` exits 1 if the file is not formatted,
   and prints `<file>: not formatted` to standard error, then an indented
   line with the first line that differs, as written and as `lsc fmt`
   writes it, and the command that fixes it, its path quoted for the
   shell and with `./` before a name that starts with `-`. When the
   formatted text would have another syntax tree, it prints the refusal
   `--write` gives instead, with no command to fix it. With neither flag,
   the closing `lsc fmt --write` line (above) appears only when at least
   one file can safely be rewritten. For nonempty formatted output, when the texts match after
   removing their trailing LF and CR characters, missing or multiple final
   line endings produce
   'the file must end in exactly one newline'; a single final LF changing
   to CRLF is shown as a line difference. A file of only
   white space gets `the file holds only white space, which lsc fmt
   writes as an empty file`. A backslash, a tab and a CR in the quoted
   lines show as their escapes:

   ```text
   main.lsc: not formatted
     line 3 is `  print(x+1)` where lsc fmt writes `  print(x + 1)`; to format it in place: lsc fmt --write main.lsc
   ```

   When the file differs in more than one place, each other place has an
   indented line of its own after that one, in the same style, so that one
   push fixes them all: a place of several lines says so, as "line 7 is `x
   = [1,` where lsc fmt writes `x = [1, 2]` (lines 7-8 become 1 line)". The
   places are those of a shortest line diff, so a join of two lines into
   one is one place, not one for each later line, and a file that does not
   end in exactly one newline has it as its last place (past the diff's
   bounds, just before the line saying there are more). After 20 places,
   in all, a last line says `and N more places; lsc fmt --write <file>
   fixes them all`. A file so far from formatted that the diff goes over
   its bounds (500 lines inserted and removed, or 5 million line
   comparisons) has the first place, a missing final newline if there is
   one, then `and more places past this one; lsc fmt --write <file> fixes
   them all`.

   With several files, it prints these lines for each one that is not
   formatted. Tools that read the report match the first line
   (the repository's CI fmt step and fmt check; tests/fmt_repo.rs also
   requires every later line to be indented), so the others are indented.
4. A file that does not parse is an error, and the file is left alone.

## Guarantees

1. Idempotent: formatting formatted source changes nothing.
2. Meaning-preserving: the formatted file has the same syntax tree as the
   original, so the program compiles to the same LLVM IR (compare `lsc ir`
   output). `lsc fix --fmt` still compares the IR.
3. Every comment is kept. A whole-line comment normally stays above the
   next item. A trailing comment normally follows its code, separated
   by two spaces. The exceptions appear below.
4. Line endings follow the input: any CRLF line ending selects CRLF for
   the whole output; otherwise the output uses LF. This applies to
   standard output, `--write`, and `--check`.

## Layout rules

1. Indentation: two spaces per level. No tabs.
2. Line width: 100 columns. A construct that does not fit breaks in the
   Wadler style: a call or literal puts one argument per line, indented
   one level, and the closing parenthesis on its own line. Since
   [M19](m19-lists-and-commas.md), the broken items are separated by new
   lines with no commas, except before an item that starts with `-`,
   `+`, `(`, `[` or `.`, or with a chain that a `[` list protects or
   that ends before its item does, and before an operator item that
   itself breaks, and so starts with an inserted `(` (that comma goes at
   the end of the line before, which keeps a column for it). Tuples
   keep their commas.
   1. A `fn` signature breaks in its parameter list first. Its type
      parameter and capability lists break only if the signature still
      does not fit:
      `fn open[net, log](` / `  host: str` / `  port: int` / `) -> int:`.
3. One blank line between top-level items (functions, structs, aliases).
   Consecutive imports stay together. Inside a block, runs of blank
   lines collapse to one, and no blank line follows a block header or
   ends a block.
4. Blocks (M3c removed `enum` and `match`; a pipe-case `if` takes their
   place):
   1. The body of a function, a `while` loop, a `for` loop and a struct
      always print below their header, indented.
   2. An `if`/`elif`/`else` branch or a pipe case whose block has one
      statement that fits on the header's line prints inline:
      `if a > b: a else: b`, `| is null: print(0)`.
   3. Otherwise the block prints below its header, indented.
   4. An `if`/`elif`/`else` chain prints all its branches inline or all
      below, never mixed.
   5. Empty blocks retain braces. An empty colon block before an ordinary
      statement or declaration is forbidden because it resembles a
      forgotten indent. Empty colon blocks parse only before a closing
      delimiter, `else`/`elif`, or end of file.
5. Spacing: one space around binary operators and after commas; none
   inside parentheses or brackets; `x: T` in parameters and fields; `->`
   with a space on each side.
6. Literals: integers and floats print as written (digit separators `_`
   are kept). A `"..."` string prints each visible character as itself,
   even one written as `\u{...}`; an invisible one prints as `\u{...}`,
   and `${` prints as `\${`.
   1. `char'x'` and `raw'...'` print byte for byte as written; `f'...'`
      prints with the escapes of `"..."` and `\'` for its quote.
   2. The old spellings print as the new ones, with the same value:
      `c'x'` as `char'x'`, `r'...'` as `raw'...'`, `r#'...'#` as
      `raw#'...'#`, and a `"..."` that
      interpolates as `f'...'`. `lsc fmt` is the only reader that accepts
      them; everywhere else they are compile errors that say to run it
      (docs/m23-strings.md, items 15 and 16 of the string operations).
   3. A multiline string keeps its text as written, and stays multiline;
      it is never rebuilt from its value with `\n` escapes
      (docs/m23-strings.md, item 17 of the string operations).
      1. Its later lines move as far as the line it opens on moves, such
         as from four-space to two-space indentation. The value stays the
         same, since the lexer strips the smallest indentation. A line
         moves left only as far as every line with text has spaces to
         lose.
      2. A line of only spaces is written empty: it is an empty line of
         the value either way.
      3. Its embedded `${...}` expressions are formatted, and an old
         spelling gets its new one, as in a one-line string.
      4. Only the line it opens on counts toward the width, so a long
         line inside it does not break the call around it open.
      5. The fixture is `tests/fmt/multiline-strings.in.lsc`.
7. Structs print one field per line.
8. An empty capability list goes from a declaration: `fn helper[]()`
   prints as `fn helper()` (Sep 27 2026). A call keeps it, because
   `f[]()` passes no capabilities while `f()` passes what `f` asks for.
9. Limits: an identifier or literal longer than the width stays on one
   line and can pass column 100, and so can a comment the rewrap leaves as
   written (item 10). A comment after a closing brace that the formatter
   removes becomes a whole-line comment at the end of that block.
10. Comment rewrap. A run of whole-line `//` comments is rewrapped. A run
    is what is printed together: consecutive lines whatever their source
    column (each is printed at the code's indent), and, where the printer
    puts no blank line between comments (before a closing `}`, `]` or `)`,
    at the end of a block, in a chain), lines a blank source line separates
    too; a line of only `//` ends a paragraph and stays, and so does a
    directive line: one whose text opens with `bazel reads:`,
    `bazel-guard:`, `lsc runs:` or a generator's marker (`generated by`,
    `Generated by`, `GENERATED BY`, `@generated`, `Code generated` or
    `DO NOT EDIT`), which tools read a
    line at a time. It is never joined to the prose before it or refilled,
    even past the width. A file whose first line (after a `#!` line) is
    such a generator's marker, as `// generated by tools/x.lsc ...`, is
    its generator's bytes: none of its comments is refilled, though its
    code is still formatted. A run is
    rewrapped where a paragraph of it has a line past column 100, counting
    the indent it is printed at and the `// `. The paragraph is refilled
    greedily to the width; a paragraph whose lines all fit is never joined
    or moved, and a word longer than the room stays on its own line, so a
    second pass changes nothing. The result depends on the file's text
    alone, so `lsc fmt --check` stays a pure function of it. A paragraph
    is left as written when any of its lines:
    1. has a word of more than 60 characters (a URL, a path);
    2. starts a list item (`-`, `*`, `+`, `1.`, `1)`, `a.`, `a)`), which
       takes its continuation lines with it;
    3. is indented past the `// ` (code or alignment), holds a tab or a
       double space inside its text, or is a table line (a `|` line); a
       run that holds a fence (```) anywhere is left as written whole;
    4. is a rule or bar (`// ----`, `// ====`, a line with no word in it);
    5. opens with a mark that tools or readers key on: `allow:` (which
       must stay at column 1), `expect:`, `error:`, `help:`, `lsc:`,
       `TODO`, `FIXME`, `XXX`, `NOTE:`, `SAFETY`, `prevents:`, `harm:`,
       `targets:`, `fuzz:`, `shared:`, `shape:`, `shake:`, `keeps:` or
       `oss-export:`;
    6. is a shorter line before the paragraph's last (hand-aligned text).
    The refill also keeps a paragraph as written when it would start a
    line with a list item, a rule, one of those marks or a directive, so a
    mid-line `allow:` or `bazel reads:` never becomes a directive at the
    start of a line.
    `///` and `//!` comments, `#` and `###` comments, and a comment after
    code are never touched. A comment before a closing bracket and one in a
    method chain are rewrapped like any other run. Fixtures:
    `tests/fmt/comment-rewrap.in.lsc`, `tests/fmt/comment-rewrap-keep.in.lsc`,
    `tests/fmt/comment-rewrap-deep.in.lsc`,
    `tests/fmt/comment-rewrap-directive.in.lsc`,
    `tests/fmt/comment-rewrap-generated.in.lsc`,
    `tests/fmt/comment-rewrap-generated-script.in.lsc` and
    `tests/fmt/comment-rewrap-generator-marks.in.lsc`.

## Parser and comment placement limits

1. A multi-line colon `if` inside call arguments does not parse when
   `if` follows `(` on the same line and `else` uses argument indentation.
   The parser matches `else` to the indentation of the line containing
   `if`, not the column of `if`. Use braced branches, or put `if` on its
   own line. For example, this input fails at `else`:

   ```lsc
   fn main():
     print(if true:
         1
       else:
         2
     )
   ```
2. A leading comment on the first operand of an expression can move
   inside parentheses that the formatter adds around the expression.
3. A long trailing comment can force its expression to wrap, even when
   the expression alone fits within 100 columns. The comment itself
   remains on one line.
4. A trailing comment on a function signature can move to a lower line
   when the signature breaks across lines.

## Tests

1. Each `tests/fmt/<name>.in.lsc` formats to exactly
   `tests/fmt/<name>.out.lsc`.
2. Each `.out.lsc` file is already formatted: `lsc fmt --check` passes.
3. Every program in `tests/programs/` keeps its IR through `lsc fmt`, and
   formatting it twice equals formatting it once.
4. Every `.in.lsc` fixture is formatted twice, with identical bytes after
   the first pass.
5. File replacement tests cover invalid output, changed IR, unchanged
   originals after failure, preserved modes, atomic replacement, and CRLF.
6. Every committed `.lsc` file in this repository is formatted
   (tests/fmt_repo.rs, Nov 6). The test formats each one as `lsc fmt
   --check` does and fails on any that changes, naming the files and the
   command that formats them. It leaves out `package.lsc` and `deps.lsc`
   (data, which `lsc fmt` can't read as source yet), the
   `tests/fmt/<name>.in.lsc` inputs, files under `tests/` that `lsc fmt`
   refuses (error fixtures that don't parse), and the files
   `tests/fmt_repo/unformatted` lists, each with the test that needs its
   layout or its spelling. CI runs it for any change to a `.lsc`
   file, with the merge's own stage 2.

## Formatting this repository

Format changed files before you commit them: `lsc fmt --write <file>...`,
using the newest lsc release on main. When main has formatter changes since
that release, format with the stage 2 compiler that `cargo test --test fmt_repo`
builds from your checkout (it prints its path).
CI's fmt step checks with the release the bootstrap pin
names when the formatter's sources match that release's, and with the
merge's stage 2 otherwise; fmt_repo always checks with the merge's stage
2. `cargo test --test fmt_repo` names every file left to format, with the
command that formats them. Where your change moves the layout, read
"Changing the layout" below.

A branch that predates a change to the layout, such as the commit that
formatted the repository, conflicts with main in most `.lsc` files it
changes. Merge main with `lsc fmt` as git's merge driver for `.lsc`
files: it formats the three sides, the merge base, yours and main's,
then merges them as git would, so only real conflicts are left.

```sh
printf '*.lsc merge=lscfmt\n' > ~/.lsc-merge.attributes   # once
git -c core.attributesFile=$HOME/.lsc-merge.attributes \
  -c merge.lscfmt.driver='grep -qxF %P tests/fmt_repo/unformatted 2>/dev/null || for f in %O %A %B; do lsc fmt "$f" > "$f.fmt" 2>/dev/null && mv "$f.fmt" "$f"; rm -f "$f.fmt"; done; git merge-file -L yours -L base -L main %A %O %B' \
  merge forge/main
```

The driver runs the `lsc` on your `PATH`; use one built from main, or
it may lay a few forms out otherwise, which leaves those for you to
format. It prints each side formatted rather than using `--write`, so it
works with an older lsc, whose `--write` compiled the program.
A side that `lsc fmt` can't read, and a file `tests/fmt_repo/unformatted`
lists, is merged as it is. Resolve what is left, then format what your
branch changed with main's lsc and check it with `cargo test --test
fmt_repo`. If it says a listed file is formatted now, restore main's text
of it (`git checkout forge/main -- <file>`) unless you meant to format
it. Don't resolve a conflict by taking your whole file: that drops main's
changes to it since your last merge. On Nov 6 the driver left 1 of 19, 0
of 5 and 1 of 14 conflicting `.lsc` files in three open branches, with
each branch's changes kept. compiler/lsc/carried.lsc and its per-package
shards under compiler/lsc/carried_shards/, holding the sha256 of each
file lsc carries, can be regenerated after a conflict with
`LSC_WRITE_CARRIED=1 cargo test --release --test compiler_lsc_n7 carried_table`.

## Changing the layout

A change that moves `lsc fmt`'s layout is a migration, like a database
migration: it formats every file it moves in the same change, so main
never disagrees with the lsc that checks it. Two kinds of change
move the layout:

1. A change to the formatter's sources (`fmtSourcePaths` in
   the CI fmt step's source list, with the helpers its first-pass list adds). fmt_repo checks every file with
   the merge's own stage 2 and names each file it would change. On a
   build host, `cargo test --test fmt_repo` with `LSC_TEST_COMPILER`
   unset builds stage 2 from your checkout, prints its path, and names
   the files with the command that formats them. Run that command with
   the stage 2 it built, and commit what it writes in the same change.
2. A change to the bootstrap pin, which names the lsc release
   CI's fmt step checks a pull's files with when the formatter's
   sources match that release's. The release bot makes nearly all of
   these (1,035 of the 1,036 to Nov 21 2026), and moves the pin only to
   a release whose `lsc fmt --check` passes every file fmt_repo checks
   (the release bot's promote check; a check that could not run holds
   nothing, and the bot's journal says so). A pull that moves the pin by hand
   runs the full suite (CI's affected-tests rules),
   so fmt_repo checks the tree with the merge's stage 2, but no CI step
   checks it with the new release: before you push one, run
   `LSC_TEST_COMPILER=<that release's lsc> cargo test --test fmt_repo` on
   a build host. Commit no reformat it names: main is formatted as its own
   stage 2 writes, and fmt_repo checks this pull with that. Where the
   formatter's sources differ between that release's commit and main, the
   files it names are main's formatter changes since that release, and
   CI's fmt step checks pulls with the merge's stage 2 while they
   differ. Where they match, fmt_repo has already checked main with a
   stage 2 built from them, so a file it names means a formatter
   dependency that the first-pass source list misses, or a layout that differs
   from one build to the next: move the pin to another release, and tell
   the owner of CI's fmt step.

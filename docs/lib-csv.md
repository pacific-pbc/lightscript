# The `lsc/csv` package

CSV for LightScript, written in LightScript in `lib/csv/`, the same on
native and on node, with no capability. It reads and writes CSV as
RFC 4180 defines it, strictly, and every error names the row and column.
Before it, programs split lines on `,` by hand, which breaks on the first
quoted field with a comma or a line break in it (stdlib roadmap S2-12).
`lsc doc csv` is the reference; this page has the design.

## The package

1. `lib/csv/package.lsc`: name `lsc/csv`, version `0.2.0`, no
   capabilities and no dependencies. Code imports it as `lsc/csv` from the
   packages lsc embeds (docs/script-mode.md), or as `csv` with
   `Dep(name: "csv", path: ...)`.
2. Files: `csv.lsc` (`Options`, `options`, `parse`, `parseWith`,
   `parseMaps`, `parseMapsWith`, `parser`, `write`, `writeWith`),
   `parser.lsc` (`Parser`, the byte-wise state machine every reader
   shares, and the error messages) and `stream.lsc` (`readRows`,
   `readRowsWith`, `readMaps`, `readMapsWith`, `RowReader`, `MapReader`).

## Reading

One engine reads for every call: `Parser`, a state machine over bytes
with five states (the start of a field, an unquoted field, a quoted
field, a quote seen inside a quoted field, a carriage return seen). It
copies runs of plain bytes as slices, so it touches each byte once.

1. It takes `\r\n` or `\n` after each row, and none after the last; a
   quoted field anywhere in a row, with delimiters, doubled quotes and line
   breaks of either kind in it, kept as they are; and a blank line between
   rows, which is no row. It drops a UTF-8 byte-order mark at the very
   start (Excel writes one). Spaces are part of a field, as RFC 4180 says.
2. It refuses, as a `ParseError`:
   1. a quote in a field that does not start with one (`a"b`), which
      lenient readers keep as text; the message shows how to quote it;
   2. anything but a delimiter or a line end after the quote that ends a
      field (`"a"b`), named as the byte it is (`` `b` ``, "a space",
      "the byte 0x00");
   3. a quoted field with no closing quote, at the opening quote;
   4. a carriage return outside quotes with no line feed after it, which
      old Mac files have and which RFC 4180 does not allow;
   5. a field that is not UTF-8, with the byte where it stops being UTF-8
      (`ParseError` is the error, not `Utf8Error`, so that the row and
      column come with it);
   6. a row whose number of fields is not the first row's, unless
      `flexible` is set ("row 2 has 1 field, and row 1 has 2 fields:
      give every row the same number of fields, or read rows of any length
      with `flexible: true` in `csv.Options`"). The first row sets the
      width, as Python's `csv` module and Rust's `csv` crate do.
3. The message starts with the place: `row R, column C`, counted from 1
   as a spreadsheet counts them, the header too, then ` (line L)` when a
   quoted line break earlier puts the row on another line. `at` is the
   byte offset into the text (or into all the bytes a `Parser` or a
   Stream has given), and is where the bad byte is, or where the field or
   row starts for an error about all of it. Offsets past 2^31 - 1 are
   clamped to it.
4. A header (`parseMaps`, `readMaps`, `readMapsWith`) is the first row.
   No two of its columns may share a name (the error is at the second
   column with the name, and names the first), and every row needs one
   field for each column, whatever `flexible` says, so that no Map is
   missing a key. A text with no row, or only the header, gives no Map.
5. `parse` gives no row of a text with an error. A `Parser`, `readRows`
   and `readMaps` give every row before it first, then the error, then
   nothing more.

## Streams and pieces

1. `readRows(s)` and `readMaps(s)` take a `Stream` (`stdio.input`, a
   child's `p.stdout`, a socket) and are Iterators: `for item in
   csv.readRows(s):`, each item a row or the error that ends it. They read
   64 KiB at a time and hold one read and the rows it completes. They
   wait, so a function that uses them waits; with no capability of their
   own they need no `<=` in a library.
2. They read the Stream, not a `Reader` (S1-16): when lib/csv was
   written, lsc, the self-hosted front end, stood aside at the type
   `Reader`, and a library that every lsc build carries must not make it
   stand aside. lsc links the hidden `stream` module now. A
   Stream with a Reader's bytes already buffered has no CSV
   reader yet; read the rest with `r.readAll` and `parse` it.
3. `parser(options)` is the same engine for text that is no Stream, such
   as a file read with `f.readAt` (docs/reference.md has the example):
   `now p.push(bytes)` and `now p.finish()` each give the rows their bytes
   complete. A piece may end anywhere, inside a field, a `\r\n`, a UTF-8
   character or the byte-order mark. After `finish`, `push` gives the
   error "the parser has finished: make a new one with
   `csv.parser(options)` for more text"; `finish` again gives no rows.
4. `max_bytes` (1 MiB by default, as a Reader's line) caps one row that
   a `Parser`, `RowReader` or `MapReader` holds, its quoted line breaks
   included, and the `\r` of a `\r\n` that ends it (not the `\n`), so a
   stray quote cannot read a whole stream into memory: a longer row is
   `TooLargeError`, as `readLine`'s is. `parse` reads a text that is already in memory and takes no limit.
5. `read_timeout_ms` bounds each read of the Stream, as `s.read`'s
   `timeout_ms:` does, and a read that waits longer ends the rows with the
   Stream's `TimedOutError`. A deadline for the whole text
   needs a clock, which a pure package does not have; a caller with
   `clock` can stop the loop.

## Writing

1. `write(rows)` writes `,` between fields and `\r\n` after every row,
   the last too, as RFC 4180 writes it. `writeWith(rows, options)` takes
   another delimiter, and `line_end: "\n"`.
2. A field is quoted only when it must be: when it holds the delimiter, a
   quote, `\r` or `\n`; when it is its row's only field and empty, which
   would otherwise be a blank line and read as no row; and when it starts
   the text with U+FEFF, which a reader would take for a byte-order mark.
   A row with no field is written as a blank line, which reads as no row.
3. So every table whose rows each have at least one field reads back as
   it was written, with the same options and, where its rows differ in
   length, `flexible: true`: with `flexible: false` a ragged table is
   written, but reading it back is a `ParseError`. The property tests
   check it.

## Options

`options()` gives the defaults, and a program changes a field of them:
`mut o = csv.options()`, `now o.delimiter = ";"`. Other packages take
named arguments on each call; `Options` is a struct because a reader and
a writer share it and a program keeps one for a file format.

Build `Options` with `csv.options()`, not as a literal
`csv.Options(...)`: a later release may add a field, which a literal
would then lack. Likewise, a `Parser`'s fields are its state, not API:
the language has no private fields yet, so they show, but a program
reads a Parser only through `push` and `finish`.

1. `delimiter`: one ASCII character other than a quote, `\r` and `\n`;
   `","` by default, `";"` and `"\t"` (TSV) are common, and a space works.
   A multi-byte delimiter, or a non-ASCII one, is refused: ASCII keeps
   the byte loop simple and covers the formats in use.
2. `line_end`: `"\r\n"` (the default) or `"\n"`, for writing; reading
   takes either, mixed.
3. `flexible`: false by default.
4. `max_bytes` and `read_timeout_ms`, above, with the labels the rest of
   the standard library uses.

An option that is not valid is an error from the call that takes it,
which says what to write: a `ParseError` at 0 for `delimiter` and
`line_end` (`the delimiter ";;" is not one ASCII character other than a
quote, "\r" and "\n": write one, as ",", ";" or "\t"`), and
`InvalidError` for a `max_bytes` or `read_timeout_ms` below
0, as the Stream calls give.

## Help for names from other languages

A failed check names the `lsc/csv` call to write, and `lsc doc csv`:

1. An item `lsc/csv` does not have, from Python's `csv`, Go's
   `encoding/csv` or Rust's `csv` (src/modules.rs, `ITEM_GUESSES`):
   `csv.reader`, `readAll` and `parseCsv` are `parse`, `DictReader` is
   `parseMaps`, `NewReader` is `readRows`, `writer`, `writerow`,
   `writerows`, `DictWriter`, `stringify` and `unparse` are `write`, and
   `Dialect`, `ReaderBuilder` and `WriterBuilder` are `Options`.
2. A function from JavaScript, Python or Go libraries, as `parseCSV(text)`
   or `to_csv(rows)` (src/foreign.rs).
3. A method on text or rows, as `s.parseCsv()` or `rows.toCsv()`
   (src/check/menus.rs).
4. A field `csv.Options` does not have, as `separator`, `lineterminator`
   or `has_headers`: the help lists its fields and names the one to write
   (src/check/menus.rs, `csv_options_help`).

lsc names the same `lsc doc` topic for each (compiler/lsc/doc_topics.lsc);
its help lines are the Rust lsc's alone, as for every other package.

## Decisions

1. Rows are `List<str>`, and a header row gives `Map<str, str>`.
   Typed rows, read into a struct as `json.decode<T>` reads JSON, need
   the compiler to generate a decoder per type (src/json_codec.rs, and its
   lsc twin), which is not cheap; a field is read with `int.parse` and
   the like, which give their own `ParseError`.
2. Strict, not lenient: a reader that guesses keeps bad data silently,
   and every refusal says what to write instead. `flexible` is the one
   leniency, because ragged rows are common and harmless.
3. The functions that read a Stream are `readRows` and `readMaps`, not
   `read`: a function in scope may not share a name with a method the
   module calls (`s.read`).
4. `\r\n` is the default line end because RFC 4180 and Excel write it;
   `"\n"` is one option away.

## Speed

A 7 MB file of 100,000 rows of five fields, one of them quoted with a
doubled quote and a line break (release build, Apple M5 Pro, measured on
Nov 4 2026 with a load average over 30, so a rough guide):

| | native | node 24 |
| --- | --- | --- |
| `parse` | 164 ms | 1,615 ms |
| `write` | 99 ms | 560 ms |
| a `Parser` given 64 KiB pieces | 105 to 113 ms | |
| `readRows(stdio.input)` | 130 to 1,800 ms | 2,611 ms |

`readRows` varied most from run to run under that load, and was slowest
when the loop kept each row; the Parser under it is as fast as `parse`.

## Tests

1. `lib/csv/tests/main.lsc`: hand-written cases (RFC 4180's examples,
   empty and quoted fields, line breaks of both kinds, blank lines, the
   byte-order mark, other delimiters, `flexible`), every refusal with its
   message and offset, the header rules, writing, a `Parser` given each
   text split at every byte and a byte at a time, and two property tests
   from a seeded xorshift generator: 3,000 random tables (random
   delimiters, line ends and fields full of quotes, delimiters, line
   breaks, spaces and non-ASCII text) written and read back, and 3,000
   random texts that, when they read, write back to text that reads to
   the same rows. Given a mode and a file, it reads the file as a Stream
   with `readRows` or `readMaps`; it also checks `read_timeout_ms`
   against a child that stops writing.
2. `tests/lib_csv.rs` copies the test package out of `lib/csv`, locks it
   and runs it natively and on node, plain and under
   `tests/golden_node.rs`'s poisoned prelude and `PROC_GATES`; node's
   output must be native's, byte for byte. Through stdin on both targets,
   it streams a generated file of 3,000 rows (over 256 KiB, one quoted
   field of 80 KB), whose quoted line breaks cross from one read to the
   next, an empty file, and a file with an error after 1,000 rows, whose
   row, column, line and offset it checks. It also runs a script that
   imports the embedded `lsc/csv` with no manifest.
3. `tests/help/csv-*.lsc`: the help that a CSV name from another language
   gets (`parseCSV(text)`, `csv.reader`, `rows.toCsv()`, `s.parseCsv()`,
   `o.separator` on `csv.Options`), each with a fixed twin that runs.
4. `tests/compiler_lsc_n13_tools.rs` checked that lsc gave the Rust lsc's
   answers for `lib/csv` and its test package; that test is gone, and no
   test in compiler/lsc compares them today.

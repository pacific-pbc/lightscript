---
kind: break
fix: lsc fix
pr: 2189
---

# Source text refuses a raw control character, U+2028 and U+2029

1. What changed. A `.lsc` file may not hold a control character but a
   tab and a line end (`\n`, or `\r\n`), nor U+2028 or U+2029, anywhere:
   in code, a string, a raw string, a character literal, a comment or the
   `#!` line. That is NUL to U+001F but tab and line feed, a `\r` with no
   `\n` after it, DEL, and U+0080 to U+009F. Some tools end a line at
   `\r`, U+2028, U+2029, NEL, a vertical tab or a form feed and lsc does
   not, so their line numbers, and a source map's, differed from lsc's;
   the rest cannot be seen. lsc and lsc2, every command that reads a
   file.
2. What they see, at the character's line and column:

   ```
   main.lsc:3:12: error: a line separator (U+2028) in source text: tools disagree on whether it ends a line, so write it as `\u{2028}`
     help: `lsc fix` rewrites it
   ```

   or, for one a reader cannot see, "an escape character (U+001B) in
   source text: a reader cannot see it, so write it as `\u{1b}`".
3. Who it hits. At the checkouts of Nov 7, no `.lsc` file in three
   downstream projects (351, 491 and 103 files) holds one. In this repo,
   a comment in compiler/lsc/js.lsc, three test programs and the
   programs a few tests write did.
4. What to do. Run `lsc fix` (rule `source-control-characters`). It
   writes each one's escape, as `lsc fmt` writes it, so every value
   stays: `\u{1b}` in a string, an `f'...'` string or a character
   literal, and `\r` for a lone carriage return. A raw string that holds
   one becomes the same string, not raw, with its `\`, `"` and `${`
   escaped. In a comment the escape is text. A lone `\r` between tokens,
   which read as a space, becomes a space. By hand, rewrite one in a `#!`
   line, and any other one between tokens (an escape byte, a form feed,
   U+2028 and so on outside a string or comment): `lsc fix` leaves those,
   and in a file that holds one between tokens it rewrites none of the
   file's others either, so rewrite that one by hand and run `lsc fix`
   again. Errors it would not fix carry no `lsc fix` help.

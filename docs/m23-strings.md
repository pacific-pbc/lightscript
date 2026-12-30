# M23: strings

The design is the team-tentative version of the strings design. Its three questions ("length bytes",
"string ranges", "interpolation dollar") were decided on the team's
recommendations on Oct 1 2026, by the maintainers; they can be overruled. The remarks of Oct 10 2026 already changed the surface:
`f'...'` and multiline strings (items 15 to 17 of the string operations).

## Scope

1. `s.slice(a, b)` by byte offsets, returning `str | null` when an
   offset is out of range or not on a UTF-8 boundary.
2. Searches: `contains`, `startsWith`, `endsWith`, `indexOf` (byte offset
   or null), `split`, `trim` and its variants, `replace`.
3. `s.chars()` (code points) and `s.graphemes()` (extended grapheme
   clusters per Unicode UAX 29), as lists. They stay lists after M25's
   generators.
4. Case (`lower`, `upper`, full Unicode mapping) and normalization (`nfc`,
   `nfd`), with the Unicode data version stated in docs.
5. Interpolation `f'hello ${name}'` (first built as `"hello ${name}"`;
   the spelling changed on Oct 10 2026, see item 15 of the string
   operations below), where the value's type implements the
   `Text` interface (M22); built-in types implement it; `Secret<T>` does not
   exist yet, so no secrecy rule is needed now.
6. `str in LO..HI` length refinements in bytes, checked like M2 ranges.
7. `length()` stays bytes. No `s[i]`.
8. Names in "names zig" style.

## Tests

1. Each rule as tests/programs and tests/errors fixtures, including
   non-ASCII text (combining marks, emoji with ZWJ sequences, a CJK string)
   and every out-of-range or off-boundary case returning null.
2. Grapheme segmentation checked against a sample of the Unicode
   GraphemeBreakTest data (vendored, with its licence and version).

## Interpolation and Text choices

1. `Text` is a reserved builtin interface with the pure method
   `fn text(self) -> str`. All integer types, `bool`, and `str`
   implement it, and since M24 the float types do too. `Bytes`, containers, `null`, and unions do not have an
   implicit textual representation. Narrow a union before interpolation.
2. Custom structs must declare `impl Text`; a matching method alone does
   not opt in. Interpolation accepts `T: Text` and boxed `Text` values.
   A structural `T fits Text` bound does not establish nominal membership.
3. The interpolating literal is `f'...'` (Oct 10 2026: "my gut is
   actually just `f`"). It takes the escapes of `"..."`, and `\'` escapes
   its quote; a `"` needs no escape: `f'it\'s "${name}"'`. Embedded
   expressions use ordinary expression syntax, including nested strings,
   calls, closures, and inline conditional expressions. An embedded
   expression stays on one line, in a multiline `f'...'` too (item 17 of
   the string operations). `\$` writes a literal dollar sign; `\${name}`
   writes `${name}` literally.
4. Expressions run once, from left to right. Interpolation then allocates
   one output buffer of the exact byte length. Integer conversion uses
   stack storage; boolean and literal chunks use static bytes. Custom
   `text` methods may allocate their own result strings. The existing
   maximum string length, 2,147,483,647 bytes, still applies.
5. `lsc fmt` formats embedded expressions and preserves literal dollar
   escapes. `lsc fix` resolves calls inside interpolation with the same
   renaming and semantic checks as other expressions.
6. A plain `"..."` does not interpolate. A `${` in it is a compile error,
   so a missing `f` cannot print `${name}` silently: ``a plain `"..."` does
   not interpolate: write `f'...'` to interpolate `${...}`, or `\${` to
   keep the text``. `"\${name}"` is the text `${name}`; `\$` is an escape
   in both forms. `lsc fmt` refuses plain `"..."` containing `${` rather
   than silently turning literal text into `f'...'`.

## String operations and Unicode choices

1. Scope names take precedence over the older examples in the design:
   `indexOf`, `lower`, `upper`, `nfc`, and `nfd`. There are no `find`,
   `findLast`, `toLower`, `toUpper`, or `normalized` aliases. Methods use
   the M21 camelCase rule. Stdlib S2-07 relaxed the no-alias rule for
   `lines()`, `cut(sep)` and `stripPrefix(p)`, as a roadmap decision
   allowed, and the roadmap's S2-07 batch added `fields()`,
   `stripSuffix(p)`, one-argument `slice(from)`, `indexOf(t, from: n)`,
   `split(sep, limit: n)` and `codePoints()` (docs/reference.md,
   "Strings").
2. `slice(from, to)` includes `from` and excludes `to`. Negative, reversed,
   out-of-bounds, and off-boundary offsets return `null`. Equal valid offsets
   return an empty string. Slices copy their bytes; buffer sharing awaits its
   separate design decision.
3. Searches compare exact bytes. `indexOf` returns the first match's byte
   offset, or `null`; the empty pattern matches at zero. `lastIndexOf`
   returns the last match's byte offset, or `null`; the empty pattern
   matches at `length()`. Matches may overlap: `"aaa".lastIndexOf("aa")` is
   1. `contains`,
   `startsWith`, and `endsWith` return `bool` and accept the empty pattern.
4. `split(separator)` returns `List<str>` and preserves empty fields for
   a nonempty separator. The empty separator returns individual code points,
   without extra empty fields; splitting an empty string this way returns `[]`.
5. `replace(old, new)` replaces every non-overlapping match, from left to
   right. An empty `old` inserts `new` at every code-point boundary, including
   both ends. An empty input therefore produces `new` once.
6. `trim()`, `trimStart()`, and `trimEnd()` remove Unicode `White_Space`
   characters from both ends, the start, or the end. They take no arguments.
7. `chars()` returns `List<str>`, with one Unicode scalar value per string.
   There is no separate `Char` type. `graphemes()` returns `List<str>` with
   Unicode extended grapheme clusters. Both use linear passes over the input;
   the first pass measures the list and the second fills it.
8. Unicode behavior is pinned to **17.0.0**. Graphemes follow
   [UAX #29 revision 47](https://www.unicode.org/reports/tr29/tr29-47.html),
   including Indic conjuncts, regional indicators, and emoji ZWJ sequences.
   The test suite checks all 766 rows of the vendored GraphemeBreakTest file.
9. `lower()` and `upper()` apply full, locale-independent default mappings,
   including expansions and contextual Greek final sigma. On all-ASCII text
   they fold `A`-`Z` or `a`-`z` byte by byte, with one allocation and no
   table lookup, and give the same bytes. `nfc()` and
   `nfd()` apply canonical normalization, including combining-mark order and
   Hangul. Equality, search, and replacement do not normalize implicitly.
10. The Unicode tables are `runtime/unicode-tables.lsc`, part of the
    strings runtime unit, and their licence is in `vendor/unicode/`. A
    maintainer tool, `tools/generate-unicode.lsc`, extracts the pinned data
    from the Unicode 17.0.0 UCD files (until Oct 2026 a C tool took it from
    ICU 78.3). Normal builds and compiled programs use the tables compiled
    into the runtime and need neither ICU nor a network.
    Strings, result lists, and normalization scratch use the process budget.
11. String literals accept `\r` (U+000D) and `\u{...}`: one to six hex
    digits in braces, naming one Unicode scalar value, such as `\u{e9}` or
    `\u{1F600}`. The escape writes that character's UTF-8 bytes.
    1. A surrogate (`\u{d800}` to `\u{dfff}`) is a compile error:
       `` `\u{d800}` is a surrogate, not a Unicode scalar value ``.
    2. A value above `\u{10FFFF}` is a compile error:
       `` `\u{110000}` is above U+10FFFF, not a Unicode scalar value ``.
    3. No braces, no digits, a non-hex digit, or more than six digits is a
       compile error: `` `\u` needs one to six hex digits in braces ``.
    4. `lsc fmt` writes `\r`, and writes these characters as `\u{...}`, in
       lowercase hex, so a formatted literal never hides one:
       1. controls (Cc);
       2. every format character (Cf), such as U+200B, U+FEFF, U+0600 and
          the tag characters U+E0001 and U+E0020 to U+E007F;
       3. every space separator (Zs) other than U+0020, such as U+00A0
          (NBSP), and U+2028 and U+2029;
       4. the variation selectors U+FE00 to U+FE0F and U+E0100 to U+E01EF,
          and the other default-ignorable fillers: U+034F, U+115F, U+1160,
          U+17B4, U+17B5, U+180B to U+180F, U+3164 and U+FFA0;
       5. private-use characters (Co) and noncharacters.
    5. `lsc fmt` writes every other character as itself: `"\u{e9}"` formats
       to `"é"`. The fixture is `tests/fmt/string-escapes.in.lsc`.
    6. An escape error points at the escape's backslash.
12. `raw'...'` is a raw string, of type `str`: no escapes and no
    `${...}` interpolation. `raw'\${name}'` is the text `\${name}`, as
    written.
    1. `raw#'...'#` allows a `'` inside: `raw#'.items[] | select(.name ==
       'x')'#`. More `#` signs allow more: `raw##'x'#y'##` is `x'#y`.
    2. A raw string ends at the first `'` followed by the same number of
       `#` signs it opened with. Nothing nests, as in Rust.
    3. A raw string whose text starts on its opening line ends on that
       line. A missing end is a compile error: ``unterminated raw string:
       it ends at `'#`, on the same line``. A raw string may also be
       multiline (item 17).
    4. `lsc fmt` keeps a raw string byte for byte, including a tab or other
       invisible character inside it.
    5. There is no `raw"..."` form.
13. A plain `'...'` with no prefix is reserved for a later use. It is a
    compile error: ``a plain `'...'` is reserved: use `"..."` for a string,
    `f'...'` to interpolate, `char'x'` for a code point, or `raw'...'` for a
    raw string``. `char'x'` is an integer literal (docs/m2-integers.md).
    Its help shows each line of the file that holds one as it reads
    written right, the first five of them, and names the rest by line:
    1. A longer `'abc'` reads `"abc"`, as `lsc fix` writes it (`\'`
       becomes `'` and a bare `"` becomes `\"`), and one that holds `${`
       reads `f'...'`, with a note that `\${` keeps the text (on both of
       item 2's lines too, where the line also holds a one-character
       `'x'`).
    2. A one-character `'x'`, an escape such as `'\n'` included, may be
       a one-character `str` or a code point, so its line is shown both
       ways: `if c == "."` where `c` is a `str` (as `s.chars()` gives),
       and `if c == char'.'` where it is an `int` (as `s.bytes()` or
       `s.codePoints()` gives).
    3. Its last line names `lsc fix <file>`: "`lsc fix <file>` rewrites
       them" where every quote is longer, and otherwise "`lsc fix <file>`
       rewrites them as `"..."`, and then a one-character one as `char'x'`
       where it is compared with an integer or subtracted from a byte or a
       code point". `lsc fix` writes each plain quote as `"..."`, and an
       escape such as `'\n'` as `"\n"`. `char-literals` then writes a
       one-character one as `char'x'` where the check finds an integer
       there: the whole operand of a comparison, or the right operand of a
       `-` whose left is a byte or a code point
       (compiler/lsc/fix_char_literal.lsc).
14. `<`, `<=`, `>` and `>=` order two `str`s by code point, the same
    order as `a.compare(b)`. No locale is involved: `"B" < "a"`, and
    `"z" < "é"`. A prefix sorts first: `"" < "a"` and `"ab" < "abc"`.
    1. Native code compares the UTF-8 bytes, as `compare` does; byte order
       is code-point order for valid UTF-8.
    2. The node target uses `compare`'s `$strCmp`, which walks code points.
       JavaScript's own `<` compares UTF-16 units and would put
       `"\u{10000}"` before `"\u{FFFF}"`.
    3. A `str` compared with another type stays a type error:
       ``expected `str`, found `int` ``.
15. The literal spellings changed on Oct 10 2026 (ruling: "for stuff that
    isn't super-super common, I think better to be more explicit. here,
    `char'x'` or `raw'…'` would be more readable"). `char'x'` replaced
    `c'x'`, `raw'...'` replaced `r'...'`, and `f'...'` replaced the
    interpolating `"..."`. The old spellings are compile errors that name
    the new spelling:
    1. `c'x'`: `` `c'x'` is the old spelling of `char'x'`: run `lsc fmt
       --write <file>` to rewrite it ``.
    2. `r'...'` and its `#` forms, with the source's `#` signs:
       `` `r#'...'#` is the old spelling of `raw#'...'#`: run `lsc fmt
       --write <file>` to rewrite it ``.
    3. A plain `"..."` that holds `${`: the error of item 6 of the
       interpolation choices.
    4. A prefix is the whole word right before the quote. With a word
       character before it, it is part of a name, so `f`, `raw` and `char`
       stay ordinary names, inside an interpolated expression too.
16. `lsc fmt` reads the unambiguous old spellings (`c'x'`, `r'...'`) with
    their old meaning, and writes the new ones with the same value:
    1. `c'x'` as `char'x'`, and `r#'...'#` as `raw#'...'#`, byte for byte
       after the prefix.
    2. A plain `"..."` containing `${` is refused by `lsc fmt` (and
       `lsc fmt --write`) with the lexer's error, leaving the file
       untouched, because it is ambiguous between an old interpolating
       string (`f'...'`) and literal text (`\${`). `lsc fix` still rewrites
       an old interpolating `"..."` to `f'...'` where every `${...}`
       expression is comment-free, parses, and names only what the file
       writes elsewhere; it leaves any other with the lexer's error.
    3. `lsc fmt --write` parses the old source with those unambiguous old
       spellings and the new source without them, and writes only when the
       syntax tree is the same (friction log, toolchain 12). Until then it
       compiled the program before and after and required the same LLVM IR.
    4. The formatter keeps the source text of an interpolated expression
       that it would break over lines, such as an `if` in the last `else`
       branch; the literals in that text still get their new spellings.
       If the output still held an old spelling, `lsc fmt` would stop with
       `` `lsc fmt` left an old spelling unrewritten; rewrite it by hand ``,
       and write nothing.
    5. The fixture is `tests/fmt/old-literals.in.lsc`; the value check is
       `tests/literal_spellings.rs`.
17. Strings are multiline, and strip their indentation (Oct 10 2026: "our strings are multiline-friendly, and indent-stripping by
    default"). The rules apply to `"..."`, `f'...'`,
    `raw'...'` and `raw#'...'#`. The example, which was written with a
    plain `'...'` (still reserved, item 13):

    ```lsc
    my_string = "
      hello world
        this is my text
      i hope you like it!
    "
    ```

    `my_string` is `"hello world\n  this is my text\ni hope you like it!"`.
    1. A string is multiline when its opening quote is the last character
       on its line. It runs to a line that holds only indentation and the
       closing quote; code may follow that quote, as in `")`.
       1. A quote, then text, then a line break stays an error:
          `unterminated string literal`.
       2. Spaces after the opening quote are an error at the first one:
          `a multiline string's opening quote must end its line: remove the
          spaces after it`.
       3. A closing quote after text on its line is an error at the quote:
          ``the closing `"` of a multiline string must be alone on its
          line, after only indentation; write `\"` for a `"` in its text``.
          In `f'...'` the hold is ``write `\'` for a `'` in its text``. In
          `raw'...'` it is ``open it with `raw#'` to hold a `'` in its
          text``, so `raw#'...'#` holds a `'` anywhere in its lines.
       4. No closing line is an error at the opening quote:
          ``unterminated multiline string: it ends at a line that holds
          only indentation and its closing `"` ``.
    2. Each line loses the smallest indentation of the lines that hold
       text. The closing quote's column plays no part, unlike Swift's.
       The least indented line need not be the first.
    3. The lines join with `\n`, and no line break follows the last line.
       An empty last line gives a final `\n`. An opening quote with the
       closing quote on the next line is `""`.
    4. A blank line, or a line of only spaces, is an empty line. It does
       not count toward the smallest indentation.
    5. Indentation is spaces. A tab in the stripped part of a line, in a
       line of only whitespace, or before the closing quote is an error at
       the tab: ``a tab in a multiline string's indentation: indent its
       lines with spaces, and write `\t` for a tab in its text``. A raw
       string's message ends ``a raw string keeps a tab only after its
       indentation``. A tab after the stripped indentation is text.
    6. Stripping applies to the source text only, never to an interpolated
       value: `f'\n  [${x}]\n'` with `x = "  a\n  b"` is `"[  a\n  b]"`. A
       `${...}` must close on the line it opens on: ``unterminated string
       interpolation: a `${...}` must close on the line it opens on``. A
       string nested in a `${...}` stays on one line.
    7. Escapes are read after stripping: `\n` adds a line, and a `\t` or
       `\u{20}` at the start of a line is text, not indentation. A raw
       string reads no escapes. A `\` before a line break is an error:
       ``a `\` before a line break escapes nothing: write `\\` for a
       backslash, or `\n` for a line break``.
    8. A `\r\n` line end reads as `\n`, so the value holds `\n` only. A
       carriage return elsewhere in a multiline string is an error at it:
       ``a carriage return in a multiline string must end its line, as
       `\r\n`; write `\r` for one in its text``.
    9. The value is decided in the lexer, so the native and node targets
       give the same bytes (`tests/multiline_strings.rs`). A later quoted
       form gets these rules from its quote character alone.
    10. `lsc fmt` keeps a multiline string's text and moves its lines with
        the line it opens on (docs/m6-formatter.md, layout rule 6.3).

## Byte-length refinement choices

1. `str in LO..HI` uses inclusive byte-length bounds. The M2 exclusive
   spelling `LO..<HI` also works. Bounds must fit `0..2147483647`, the
   existing `length()` result range. Aliases and nested generic arguments
   preserve the bounds.
2. Literals, concatenation, locals, fields, function results, and comparisons
   against a named string's `length()` carry length proofs. Reassignment
   replaces the proof. Lists, struct fields, arguments, returns, and union
   members enforce the declared bounds like integer refinements.
3. `input.to(str in 1..64)` returns `(str in 1..64) | null`. It checks
   both bounds at runtime without copying the string. `input.to(Title)` also
   accepts a string alias, including an imported alias such as `titles.Title`.
4. Refinements constrain values, not runtime type identities. A refined
   string target in `is` or a pipe type case is rejected with a conversion
   suggestion. Check the length with `.to(...)` or a `length()` guard.
5. Interpolation and Unicode transformations return an unrestricted `str`;
   this milestone does not evaluate them at compile time to infer lengths.
   `length()` still counts bytes, and strings still reject direct indexing.

## Implementation coverage

All eight scope items fit in this change; no M23b split is needed. The
fixtures cover UTF-8 boundaries, non-ASCII text, null conversion results,
interface conformance, and formatter semantics. The dedicated M23 tests
also check imported aliases, imported interpolation expressions, all pinned
grapheme cases, and repeated allocations under a small process budget.

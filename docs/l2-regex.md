# L2: the `lsc/regex` package

A regular-expression package, written in LightScript, in `lib/regex/`. It
is the first package for the ask of Oct 4 2026: rewrite the fleet's
bash scripts in LightScript, with first-class regex, JSONPath/jq and
rg-style search packages. The later packages (`lsc/jsonpath`, glob,
directory walk, rg-style search) build on it.

The package has two engines.

1. `regex.compile` builds a Pike VM, as in RE2: no backtracking. A search
   takes time proportional to the text length times the program size, for
   every pattern. No pattern can hang a script. It takes lookaround up to
   8 code points wide (`(?<!<)`, `(?=\s|$|[;&|)])`) and refuses
   backreferences and wider lookaround with an error.
2. `regex.compileBacktracking` builds a backtracking engine with
   backreferences and lookaround of any width. Each search has a step
   budget, 1,000,000 by default; a search that runs out returns a
   `RegexError` instead of hanging.

Use `compile` unless the pattern needs a backreference or a wide
lookaround. Lookaround and backreferences were added on October 5 2026
so that the efficiency team's Jev judge shadow can drop its own
backtracking matcher for Bash patterns such as
`(?<!<)<<(?!<)(-?)[ \t]*(['"]?)([A-Za-z_][A-Za-z0-9_]*)\2`.

## Scope

1. The package: `lib/regex/package.lsc`, name `lsc/regex`, version
   `0.2.0`, no capabilities. Code imports it as `regex`.
2. Compiling.
   1. `regex.compile(pattern: String) -> Regex | RegexError`.
   2. `RegexError` is an error struct with `at: int` (the byte offset in
      the pattern) and `message: String`, such as
      ``missing `)` `` at the offset of the open parenthesis.
   3. `regex.escape(s: String) -> String` escapes each of
      `\ . + * ? ( ) | [ ] { } ^ $`, so `compile(escape(s))` matches `s`
      literally.
   4. `regex.compileBacktracking(pattern: String) -> BacktrackRegex |
      RegexError`: see "The backtracking engine".
3. Searching with a `Regex`. Every offset is a byte offset into the text.
   1. `r.matches(text) -> bool`: the pattern matches somewhere in `text`.
      It is a search; write `^...$` to test the whole text.
   2. `r.find(text) -> Match | null`: the leftmost match.
   3. `r.findAt(text, start) -> Match | null`: the leftmost match that
      starts at `start` or later. The assertions (`^`, `\b`, and the others)
      still see the text before `start`. It returns `null` when `start` is
      negative, past the end, or inside a UTF-8 sequence.
   4. `r.findStartingIn(text, start, last) -> Match | null`: as `findAt`,
      but only a match that starts at `last` or before; the match itself
      may end after `last`. The run stops once no match can start, so
      `lsc/search` reads one line at a time with it. It returns `null`
      as `findAt` does, and when `last` is before `start`.
   5. `r.findAll(text) -> List<Match>`: successive non-overlapping matches.
   6. `r.replaceAll(text, replacement) -> String | RegexError`.
   7. `r.split(text) -> List<String>`.
   8. `r.groupCount() -> int`: the capture groups, not counting group 0.
   9. `r.captures(text) -> List<String | null> | null`: the text of each
      group of the leftmost match, group 0 first, `null` for a group that
      took no part; `null` when nothing matches.
4. A `Match`:
   1. `m.start()`, `m.end()`: the offsets of the whole match;
   2. `m.text()`: the matched text;
   3. `m.group(i) -> String | null`: group `i`'s text; group 0 is the whole
      match. `null` when the group took no part in the match, or does not
      exist;
   4. `m.named(name) -> String | null`: the same, by group name;
   5. `m.span(i) -> (int, int) | null`: group `i`'s start and end.
5. A `Regex` is a value. One `compile` serves any number of searches.

## Syntax

1. Literals. Any character other than the metacharacters
   `\ . + * ? ( ) | [ ] { } ^ $` matches itself. A non-ASCII character is
   one code point, whatever its UTF-8 length.
2. `.` matches one code point other than `\n`. Under `(?s)` it also
   matches `\n`.
3. Classes.
   1. `[abc]`, `[a-z]`, `[^a-z]`. Each member and each range bound is one
      code point: `[é-ê]` and `[😀-😂]` work, and `[^a]` matches a whole
      `é`.
   2. `]` first in the class is a literal (`[]a]`, `[^]a]`). `-` first or
      last is a literal (`[-a]`, `[a-]`).
   3. Inside a class: `\d \w \s \D \W \S`, the escapes of item 4.2, and
      `\` before any ASCII punctuation (`[\]\[]`).
   4. ASCII POSIX classes inside a class: `[[:alpha:]]`, and negated
      `[[:^digit:]]`. The names are `alnum alpha ascii blank cntrl digit
      graph lower print punct space upper word xdigit`.
4. Escapes.
   1. `\d` is `[0-9]`, `\w` is `[0-9A-Za-z_]`, and `\s` is `[\t\n\f\r ]`.
      `\D \W \S` are their complements. These are ASCII, as in RE2.
   2. `\n \t \r \f \v \a`; `\xHH`; `\x{H...}` with one to six hex digits,
      naming a Unicode scalar value.
   3. `\` before any ASCII punctuation is that character: `\.`, `\$`,
      `\\`.
5. Assertions.
   1. `^` and `$` are the start and end of the text. Under `(?m)`, `^`
      also matches after each `\n`, and `$` before each `\n`.
   2. `$` without `(?m)` does not match before a final `\n`, as in RE2 and
      Go (Perl and Python differ).
   3. `\A` and `\z`: the start and end of the text, in any mode.
   4. `\b` and `\B`: an ASCII word boundary, and its complement.
6. Groups.
   1. `( )` captures, numbered by the position of the open parenthesis,
      from 1.
   2. `(?: )` groups without capturing.
   3. `(?P<name> )` and `(?<name> )` capture with a name. A name is
      `[A-Za-z_][A-Za-z0-9_]*`, and two groups cannot share one.
7. Alternation: `a|b`.
8. Repetition.
   1. `*`, `+`, `?`, `{n}`, `{n,}`, `{n,m}`, each greedy.
   2. Each followed by `?` is lazy: `*?`, `+?`, `??`, `{n,m}?`.
   3. A count above 1000 is an error, as in RE2.
   4. A `{` that does not start a valid count is a literal: `a{`,
      `a{x}`, `a{,2}`.
   5. Two operators in a row (`a**`, `a+*`, `a{2}{3}`) are an error.
9. Flags.
   1. `(?i)` case-insensitive, `(?m)` multi-line, `(?s)` dot matches
      `\n`, and combinations such as `(?ims)`.
   2. `(?i)` sets the flag to the end of the enclosing group, through
      later alternatives, as in Go. `(?-i)` clears it.
   3. `(?i:...)` sets flags for one group only.
10. Lookaround: `(?=...)` and `(?!...)` look ahead, `(?<=...)` and
    `(?<!...)` look behind. Each tests the text at the current offset and
    consumes nothing.
    1. In `compile`, the body can match at most 8 code points, and its
       width may vary: `(?=\s|$|[;&|)])` (0 or 1), `(?<=a|bc)`,
       `(?<=a{1,8})`. A body with `*`, `+` or `{n,}`, or wider than 8, is
       an error. The body cannot capture (write `(?:...)`) and cannot hold
       another lookaround.
    2. A lookbehind steps back whole code points: `(?<=é)x` matches the
       `x` of `éx`. Its body must end exactly at the current offset.
    3. A lookbehind sees the text before `findAt`'s start offset, as `^`
       and `\b` do. At the start of the text, `(?<=a)` fails and `(?<!a)`
       holds; at the end, `(?=a)` fails and `(?!a)` holds.
    4. In `compileBacktracking`, the body has no width limit, may capture,
       and may hold lookaround and backreferences.
11. Backreferences, in `compileBacktracking` only: `\1` to `\9`,
    `\k<name>`, and `(?P=name)`.
    1. A backreference matches the text its group last matched. A group
       that took no part makes it fail, as in Perl: `(a)?b\1` does not
       match `b`.
    2. A reference may come before its group (`\2(a)(b)`); a reference to
       a group that does not exist is an error.
    3. Under `(?i)`, the repeat compares with the simple case folding of
       "Matching rules" item 2: `(?i)(a)\1` matches `aA`.
    4. Inside a repeated group, a backreference to that group sees the
       last whole pass: `(a|b\1)+` matches all of `aba`, with group 1
       `ba`.
    5. `\10` is `\1` followed by `0`; only one digit is read.

## Matching rules

1. Leftmost-first, as in Perl, RE2 and Go, not POSIX leftmost-longest:
   `cat|category` finds `cat` in `category`, and `(a|ab)(c|bcd)(d*)` on
   `abcd` gives the groups `a`, `bcd`, and `""`.
2. Case-insensitive matching is simple case folding. A text code point
   matches when it, its lowercase, or its uppercase mapping is in the
   set, using only mappings that are one code point long. The set also
   gets the same variants of its members at compile time.
   1. Examples: `(?i)k` matches U+212A KELVIN SIGN; `(?i)σ` matches `Σ`
      and `ς`; `(?i)[^a]` refuses `A`.
   2. `(?i)ß` does not match `SS`: that mapping is two code points.
   3. A class range of more than 20,000 code points gets no compile-time
      variants; the match-time test still applies.
3. Empty matches follow RE2 and Go.
   1. `findAll` skips an empty match that starts where the previous match
      ended. `a*` on `baaac` gives `0-0, 1-4, 5-5`.
   2. `replaceAll` replaces exactly the matches of `findAll`: `a*` on
      `baaac` with `-` gives `-b-c-`.
   3. `split` is Go's `Regexp.Split` with `n = -1`. A text of `""`
      splits to `[""]` for a non-empty pattern. An empty match at offset
      0 adds no empty first field. `,` on `a,b,` gives `a`, `b`, `""`.
      `x*` on `axbc` gives `a`, `b`, `c`.
4. Replacement text.
   1. `$1` (all the digits that follow), `${1}`, and `${name}` insert a
      group's text; `$0` is the whole match; `$$` is one `$`.
   2. `$1a` is group 1, then `a`. Go reads it as a group named `1a`.
   3. A group that took no part inserts `""`.
   4. A reference to a group that does not exist, `${` without `}`, or a
      `$` followed by anything else is a `RegexError` at the `$`. The
      replacement is checked before the search, so the error does not
      depend on the text.
   5. In a plain LightScript string, `${` is a compile error, because it
      looks like an `f'...'` interpolation: write `"\${name}"`, or
      `raw'${name}'`.
5. Lookaround in `compile` keeps the linear bound.
   1. The VM checks a lookaround when a thread reaches it, at most once
      per instruction and text offset, with a separate Pike run of the
      body. A lookahead's run starts at the offset. A lookbehind's run
      starts threads at each offset from `max` to `min` code points back,
      and needs a match that ends at the offset.
   2. That run covers at most 8 code points, so one check costs at most
      the body's program size times 9. Summed over the program, a search
      costs at most program size x text length x 9 steps: still linear in
      the text, with a constant factor of 9 at worst.
   3. Why 8: the factor grows with the bound, and the Bash patterns that
      motivated lookaround need 1. Eight covers a word such as `function`
      or `export`, a short operator, or `\d{3}`. A wider body needs
      `compileBacktracking`.
   4. A body of one character test (`(?<!<)`, `(?![;&|])`) skips the
      sub-run and tests the one code point directly.
   5. No captures and no nested lookaround inside a body. A capture would
      need the sub-run to carry capture slots; nesting would multiply the
      factor by 9 per level.

## The backtracking engine

1. `regex.compileBacktracking(pattern) -> BacktrackRegex | RegexError`
   takes all the syntax of `compile`, plus backreferences and lookaround
   of any width (Syntax items 10.4 and 11).
2. A `BacktrackRegex` has the methods of `Regex`, but each search can also
   fail with a `RegexError`:
   1. `matches(text) -> bool | RegexError`;
   2. `find(text)`, `findAt(text, start) -> Match | null | RegexError`;
   3. `findAll(text) -> List<Match> | RegexError`;
   4. `replaceAll(text, replacement) -> String | RegexError`;
   5. `split(text) -> List<String> | RegexError`;
   6. `captures(text) -> List<String | null> | null | RegexError`;
   7. `groupCount()`, `maxSteps()`, and `withMaxSteps(steps) ->
      BacktrackRegex`, a copy with another budget (at least 1).
3. The budget.
   1. A search counts one step per instruction run and per stack entry it
      pops while backtracking, plus
      one per byte a backreference compares and per code point a
      lookbehind steps back. The default budget is 1,000,000 steps for
      each search: each `find`, `findAt` and `matches`, and each match
      that `findAll`, `replaceAll` and `split` look for. One search shares
      its budget across every start offset it tries.
   2. When a search runs out, it returns `RegexError(at: <the text offset
      of the attempt that ran out>, message: "backtracking step budget
      exhausted: the search took more than 1000000 steps")`.
   3. A million steps take about 3 to 8 ms on the Mac mini (see
      "Measurements"), so the default bounds one search at a few
      milliseconds. `withMaxSteps` raises it for a long text with a costly
      pattern.
   4. The engine keeps its choices on an explicit stack, not the host
      stack. The stack grows by at most one entry per step, so the budget
      also bounds memory.
4. Matching rules. The same as `compile`, leftmost-first, with these
   additions:
   1. The engine returns the same match and groups as `compile` for every
      pattern `compile` accepts: the tests run every `compile` case on
      both engines.
   2. A loop pass that matches the empty text ends the loop, which is what
      the Pike VM does. `(a|)*b` on `aab` gives group 1 `a`, as `compile`
      and Rust's `regex` crate do; Perl and PCRE2 give `""`.
   3. A positive lookaround keeps its captures, and a later failure does
      not retry the body's other ways to match, as in Perl. A negative
      lookaround leaves its groups unset, as in PCRE2: `(?!(a)b)(\w)` on
      `ac` gives group 1 unset (Perl 5.34 keeps `a`).
   4. A lookbehind tries its body from `min` code points back, then one
      code point further each time, up to `max` or the start of the text.
      An unbounded lookbehind such as `(?<=^\s*)x` works; Perl and PCRE2
      refuse it.
5. When to use it: a backreference (a heredoc's closing word, a repeated
   quote), or a lookaround wider than 8 code points. For a pattern that
   `compile` takes, prefer `compile`: its worst case is linear and it
   needs no budget.

## Limits and errors

1. Limits.
   1. Repetition counts: at most 1000.
   2. Group nesting: at most 1000 levels.
   3. The program: at most 50,000 instructions. `(?:(?:a{1000}){1000}){1000}`
      is an error, not a memory exhaustion.
   4. Character tests times capture slots: at most 1,000,000. A thread
      list holds at most one thread per character test, and each thread
      holds one offset per capture slot. The VM's other lists hold a few
      ints per instruction and one thread's offsets. So this limit and the
      program limit bound the memory of a run: at most 2,000,000 offsets in
      the two thread lists, and a few hundred thousand ints besides. 1000
      groups `(a)` give 1001 tests and 2002 slots, an error. `compile`
      only.
   5. The program size counts the lookaround bodies too.
   6. Lookaround in `compile`: at most 8 code points wide, no captures
      inside, no lookaround inside.
   7. `compileBacktracking`: 1,000,000 steps per search by default
      ("The backtracking engine", item 3).
2. Syntax `compile` refuses, each with its message, at the offending
   construct:
   1. `\1` to `\9`, `\k<name>` and `(?P=name)`: backreferences are not
      supported: compile runs in linear time; use compileBacktracking;
   2. a lookaround body with `*`, `+`, `{n,}`, or more than 8 code points:
      lookaround wider than 8 code points is not supported: compile runs
      in linear time; use compileBacktracking;
   3. a capture inside a lookaround: capturing groups inside lookaround
      are not supported by compile; use `(?:...)` or compileBacktracking;
   4. a lookaround inside a lookaround: lookaround inside lookaround is
      not supported by compile; use compileBacktracking.
3. Syntax both engines refuse:
   1. `(?>`: atomic groups are not supported;
   2. `\p` and `\P`: Unicode property classes are not supported (see
      "Language gaps");
   3. `\1` to `\9` inside a class: backreferences are not supported
      inside a class;
   4. any other letter or digit after `\`: unknown escape.
4. `compileBacktracking` errors for backreferences: backreference to
   group N, but the pattern has M; backreference names unknown group
   `name`; and the group-name errors below.
5. Other errors: missing `)`, unmatched `)`, missing `]`, missing argument
   to repetition operator, trailing backslash, invalid character class
   range, unknown POSIX class, invalid or empty or duplicate group name,
   unknown flag, and a `\x` value that is not a Unicode scalar value.
   Each points at the offending construct's first byte; the tables in
   `lib/regex/tests/main.lsc`, `refusedCases` and
   `backtrackingRefusals`, list each offset.
6. Input size. A `compile` search costs up to the program size times the
   input length (times 9 with lookaround), so a caller that matches
   untrusted patterns against very large inputs should bound the input
   size. A `compileBacktracking` search stops at its step budget.

## Tests

1. `lib/regex/tests/main.lsc`, run by `tests/l2_regex.rs` through `lsc run`
   in the same way as `lib/json` (the harness copies the test package out
   of `lib/regex` and locks it there; see L1, "Language gaps" item 9).
   332 cases:
   1. `find`, 115 cases, each also checked with `matches`, and each run
      on `compileBacktracking` too, which must give the same match and
      groups: every syntax item, UTF-8 text and classes, anchors with and
      without `(?m)`, lazy and greedy forms, flags and their scopes, case
      folding, and named groups;
   2. `findAll`, 14 cases, with empty matches next to non-empty ones, also
      on both engines;
   3. `split`, 11 cases;
   4. `replaceAll`, 11 cases and 6 refused replacements;
   5. refused patterns, 50 cases, each with its message and byte offset,
      including both size limits, nesting at 1001, and the lookaround and
      backreference refusals of `compile`;
   6. the API, 24 checks: `findAt` at, before and inside characters,
      `findStartingIn` (a last offset before, at and after the match, a
      match that ends past it, `\b` before the start, the end of the
      text, a last offset before the start, inside a character), `named`,
      `span`, `escape`, and 1000 nested groups;
   7. lookaround within `compile`'s limit, 37 checks on both engines: 33
      `find` cases (start and end of text, UTF-8, widths 0 to 8, variable
      widths, `\b`, `^` and `$` inside a body, `(?i)`, and the Bash word
      and assignment patterns), 3 `findAll` cases, and a lookbehind
      before `findAt`'s start;
   8. `compileBacktracking`, 37 checks: the heredoc opener on here-strings
      (`<<<`), matching and mismatched quotes, and the end of the text;
      a heredoc through its closing line, with a matching and a
      non-matching delimiter; backreferences by number and name, under
      `(?i)`, in UTF-8, to groups that took no part, forward and inside
      their own group; captures inside lookaround; unbounded and nested
      lookbehind; and `findAll`, `replaceAll` and `split`;
   9. `compileBacktracking` refusals, 10 cases;
   10. its API, 17 checks: `captures` on both types, `maxSteps`,
       `withMaxSteps`, and the budget error from each method, with its
       message and offset.
2. Each expected result of items 1.7 and 1.8 is Perl 5.34's (`perl -e`)
   or PCRE2 10.45's (`rg --pcre2`), except where a comment in the test
   says why not:
   1. variable-width lookbehind follows PCRE2: Perl 5.34's experimental
      variable-length lookbehind matched `(?<=^\s{0,20})x` in ` a x` and
      found an extra empty match of `(?<=^|,)[^,]*` in `a,,b`;
   2. a negative lookaround leaves its groups unset, as PCRE2 does;
   3. an empty loop pass ends the loop, as `compile` and Rust's `regex`
      crate do (`(a|)*b`);
   4. Perl and PCRE2 refuse an unbounded lookbehind and a lookbehind
      with a backreference, so those two cases have no reference.
3. Patterns that take a backtracking engine exponential time, each timed
   with `clock.nowMs()`:
   1. on `compile`, `(a*)*b`, `(a|aa)*b`, `(a+)+b`, `(a+a+)+b` and
      `(?<=a{1,8})(?=a{0,7}b)a` over 10,000 `a`s, each with no match, and
      `(?:a?){1000}a{1000}` over 1000 `a`s, which matches all 1000;
   2. on `compileBacktracking`, `(a+)+b`, `(a|aa)*b`, `(a*)*b`,
      `(?:a?){40}a{40}` and `(\w+\w+)+\1b` over 40 `a`s, each of which
      must end with the budget error.
   The times are printed, not bounded one by one: on a loaded CI host
   the clock ran 10 to 20 times slow. Each run of the built
   program must end within 20 seconds of CPU time instead (`CASES_LIMIT`),
   which a pattern that took exponential time, or a budget that did not
   stop, never does.
4. Reproduce: `cargo test --test l2_regex -- --nocapture`.
5. Verification on October 4 2026: `cargo fmt --check`, Clippy on the new
   test with `-D warnings`, and `lsc fmt --check` on every `.lsc` file
   passed. The package tests (`packages`, `node_packages`, `l1_json`,
   `l2_regex`, `modules`, `registry`, `multi_file`) passed. A full
   `cargo test --no-fail-fast` failed in two targets, neither of which
   touches this package:
   1. `node_net`, two tests: `Cross-device link` (OS error 18) from the
      temporary directory, a known machine limit;
   2. `ot_vectors`, `oversized_values_and_paths_are_refused_fast`, a
      timing assertion (1.54 s) under the load of the full run. It passed
      alone.
6. Verification on October 5 2026 (lookaround and backtracking):
   `cargo fmt --check` on the Mac mini; Clippy on `tests/l2_regex.rs`
   with `-D warnings` on build-box-1; `lsc fmt --check` on every changed
   `.lsc` file. build-box-1 (aarch64 Linux) cannot compile LightScript
   programs, so the test package ran with `lsc run` on the Mac mini, in a
   workspace built as `tests/l2_regex.rs` builds it, and printed exactly
   the five lines that test asserts. The `lib/jsonpath` test package
   printed the lines `tests/l3_jsonpath.rs` asserts; the `lib/search` test
   package built. The cargo suites run in CI.
7. The node target (October 9 2026):
   `the_same_cases_pass_on_node` in `tests/l2_regex.rs` builds the same
   test package with `lsc build --target node --main` and runs it with
   `node`, plain and with `tests/golden_node.rs`'s poisoned prelude.
   1. Each run must print the native run's first two lines: all 332 cases
      passed, and each table's count.
   2. Each run prints the times of the 11 patterns of item 3 and the
      `findAll` throughput line, and must end within the same CPU limit.
8. Memory (review 1074):
   `memory_grows_with_the_program_not_with_saves_times_slots` in
   `tests/l2_regex.rs` matches two patterns of 48,001 instructions against
   the empty text, natively with `--memory 64_mib` and on node with
   `--max-old-space-size=64`:
   1. `(?:` + 1000 x `()` + `){24}`: 48,000 saves in a row, 2,002 slots;
   2. 8000 x `()` + `(?:(?:()|){1000}){8}`: 8000 splits, each followed by
      a save, 16,004 slots.

   A VM that copies the slots at each save, or keeps a copy for each split
   that waits, needs hundreds of megabytes for either. Before the fix the
   native run was killed with SIGKILL and node stopped with a fatal heap
   error.

## Implementation notes

1. Six files.
   1. `chars.lsc`: UTF-8 decoding, case variants, and classes. A class is
      a sorted list of disjoint code-point ranges, searched by binary
      search, and a table of its answer for each code point below 128
      (four `uint32` words, case variants and negation included), which
      `reClass` works out once when the class is made.
   2. `syntax.lsc`: a parser to a flat list of syntax nodes, which refer
      to their children by index. One parser serves both engines; a flag
      says whether backreferences and wide lookaround are allowed.
      `reWidth` gives a node's fewest and most code points. The parser
      keeps its open groups on an explicit stack, and `reWidth` walks the
      nodes with one, so neither recurses per nesting level (see item 4).
   3. `program.lsc`: the compiler to instructions (match, char, any,
      class, split, jump, save, assertion). It works through a list of
      tasks, not by recursion. `x{n,m}` repeats the body's
      code `m` times, so the size limits apply after expansion. For
      `compile`, each lookaround body becomes a separate program behind
      one lookaround instruction. For `compileBacktracking`, the body
      stays inline between a start and an end instruction, a capture
      group saves its start in a register and sets both its slots when
      it closes, and a loop whose body can match empty gets a mark and a
      check instruction.
   4. `vm.lsc`: the Pike VM. Threads advance one code point at a time in
      priority order. An instruction holds at most one thread per text
      offset; a generation counter per instruction marks that. A
      lookaround runs its body with a smaller Pike run over at most 8
      code points.
      1. A thread is an entry in lists of `int32`s: its instruction, its
         start, and the slots of groups 1 and up. The current and the next
         thread list share those lists, interleaved, and swap roles at
         each step, so no list is copied.
      2. One call (`reAdd`) steps every thread over a code point and
         follows the jumps, splits, saves and assertions after it. It also
         adds the next offset's new thread, unless the run can skip ahead.
      3. A save writes its slot in place, in the offsets of the thread being
         followed. When a split's other branch waits on the stack, the save
         also pushes the old value, which goes back before that branch
         runs. So the stack holds at most one entry per instruction. Before
         review 1074, each save copied all the slots, and
         `(?:` + 1000 x `()` + `){24}` needed about 96 million offsets for
         one search.
   5. `backtrack.lsc`: the backtracking engine. One explicit stack holds
      the choices to resume, the slot values to restore, the lookarounds
      in progress, and the next start of each lookbehind. When a positive
      lookaround's body matches, the engine removes the body's choices
      and keeps its restore entries.
   6. `regex.lsc`: the public API. `Regex` and `BacktrackRegex` share the
      search loop for `findAll`, `replaceAll` and `split`.
2. Two speed-ups that keep the linear bound:
   1. A thread records where its match started. Group 0 is filled at the
      match, so a thread copies only the slots of groups 1 and up.
   2. The program's possible first code points form a class. When no
      thread is alive, the search skips text that the class refuses. A
      pattern that can match empty, or starts with `.` or a negated
      class, has no such class. The skip (`reSkip`) tests an ASCII byte
      against the class's table without decoding it.
3. `matches` stops at the first thread that reaches a match.
4. The node target. The package runs on node, and these
   choices keep it there:
   1. No code recurses once per nesting level of the pattern. Node's stack
      is smaller than native's (docs/j1-js-backend.md). The test package's
      1000 nested groups overflowed it while the parser, `reWidth` and the
      emitter recursed.
   2. The VM writes its lists in place and never pops them. On node, a
      `pop`, and a `push` to a list with fewer than 4 elements under the
      poisoned prelude, each cost far more than a write in place.
   3. The VM makes one call per step, not one per thread. A probe on the
      build box measured about 600 ns for a node call with four `mut`
      lists, and 12 ns natively.
   4. Threads are `int`s, not structs. The same probe measured 26 to
      57 ns natively to read or write a struct that holds a list (an
      atomic reference count update each time), against 1.4 to 2 ns for
      an `int`.
   5. On the JS targets an `int` is a BigInt and an `int32` a number. The
      skip walks its offsets as `int32` and converts at its ends, and a
      class's ASCII table is `uint32` words.
   6. The Pike VM runs on `int32`s throughout: an instruction's fields,
      the thread lists, the marks, offsets, counts and the generation
      (`reInst` makes an instruction from `int` operands). `reRun` and
      `reSpans` keep their `int` signatures and convert at their ends, and
      the backtracking engine stays on `int`, converting each field it
      reads. No result changes, because no value a search reads reaches
      `int32`'s limits where an `int` would not stop the search too:
      1. A text and a list hold at most 2147483647 bytes or elements, so
         an offset never saturates, and an index that saturates is past
         the end of every list, as the `int` it stands for is.
      2. An instruction's operands fit: a code point is at most 1114111,
         an index is below the pattern's length and a jump below the
         program's. A slot that does not fit means more thread slots than
         `compile` allows, or a list longer than 2147483647 elements,
         which stops the program in either width.
      3. The generation goes up once for each code point a run steps over
         and each skip, so on a text over about 1 GiB it can reach
         2147483647. Then the run sets every mark back to -1 and counts
         again from 0 (`reRestartMarks`), which leaves every old mark
         stale, as a new generation does.

## Language gaps

1. A `mut self` method that returns `T | E` could not bubble in the same
   expression: `x = now p.parseAlt()!` was refused with "`now` must mark
   a method that changes its receiver" (it checks since a later fix).
   The parser writes `r = now p.parseAlt()` and then `x = r!`, 14 times.
2. `List` has no `clear` or `truncate` (`Bytes` has both). The VM keeps a
   count beside each list it reuses and writes over the stale entries.
3. Tuple destructuring drops range facts. After
   `(code, width) = reDecode(bytes, pos)`, `pos + width` cannot be proven
   and is written `pos.add(width, saturate)`.
4. No code-point type and no character literals. The parser compares
   bytes with numbers (`c == 40` for `(`). Encoding a code point builds
   UTF-8 with `Bytes.withCapacity(4)` and `push`, as `lib/json` does.
5. No per-code-point case mapping. Case variants come from
   `reEncode(code).lower()` and `.upper()`, kept only when the result is
   one code point. The match-time test allocates strings for non-ASCII
   text under `(?i)`; ASCII is answered from the class's table.
6. No Unicode property lookup for a code point. The runtime holds the
   Unicode 17.0.0 data (`vendor/unicode/`) for `lower`, `upper` and
   `graphemes`, but no API gives a code point's general category or
   script. `\p{L}` and similar classes wait for one, such as
   `"é".category()` or a `unicode` module.
7. A line that starts with `(` after a statement could continue it, so a
   tuple as a function's last expression is written `return (a, b)`.
8. A local cannot share a name with an item of its module: a local
   `escape` clashes with `pub fn escape`.
9. Fields of a `pub struct` cannot be private, as in L1. `Regex.program`,
   `Regex.classes` and `Match.spans` are visible; use the methods. The
   same holds for `Regex.looks` and the fields of `BacktrackRegex`.
10. `fits` is a keyword, so it cannot name a local; the backtracking
    engine's lookbehind uses `room`.
11. In a call with one argument per line, a line that starts with `-`
    after an argument is a compile error (docs/m19-lists-and-commas.md,
    "Ambiguous lines"). The VM's calls write `0,` before `-1`.

## Measurements

1. October 4 2026, the Mac mini (Apple M5 Pro, 18 CPU cores, 64 GB
   memory, arm64 macOS 27), `cargo test --test l2_regex`:
   1. `(a*)*b` over 10,000 `a`: 4 ms; `(a|aa)*b`: 5 ms; `(a+)+b`: 3 ms;
      `(a+a+)+b`: 4 ms;
   2. `(?:a?){1000}a{1000}` over 1000 `a`: 103 ms;
   3. `findAll` of `[a-z]+(\d+)` over 88,890 bytes, 10,000 matches: 30 ms.
2. A scratch program over 988,890 bytes (`word0 word1 ...`), `findAll`,
   with the machine otherwise idle:
   1. `[a-z]+(\d+)`, 100,000 matches: 214 ms;
   2. `\d+`, 100,000 matches: 112 ms;
   3. `zzz`, no match, skipped by the first-character class: 8 ms;
   4. `[^a-y]q`, no match and no first-character class: 77 ms, about
      80 nanoseconds per byte;
   5. `word99999`, one match, with a first-character class that admits
      every word: 41 ms.
3. The same runs took four to nine times as long while a full
   `cargo test` ran on the machine. Timings here are reported, not
   asserted; the tests bound each run's CPU time ("Tests", item 3).
4. The VM is linear but not yet fast. An rg-style search over large trees
   will want a literal prefilter (`String.indexOf` on a required literal)
   and a DFA, as RE2 has; both fit behind the same API.
5. October 5 2026, the same Mac mini, with the 1-minute load average
   between 6 and 11, `lsc run` of the test package built by the debug
   `lsc`:
   1. `(?<=a{1,8})(?=a{0,7}b)a` over 10,000 `a` on `compile`: 18 to
      27 ms;
   2. the budget error on `compileBacktracking`, 1,000,000 steps: 2 to
      8 ms for each of the five patterns of "Tests" item 3.2;
   3. `(a+)+b` over 40 `a` with budgets of 1, 10 and 100 million steps:
      3, 29 and 287 ms (a scratch program);
   4. over 133,890 bytes of Bash-like lines (`cat <<EOF12 x; echo
      <<<y`), the heredoc opener on `compileBacktracking`, `findAll`,
      5000 matches: 10 ms; the word pattern `(?<![^\s;&|(=])...`,
      15,000 matches: 20 ms on `compile`, 33 ms on
      `compileBacktracking`.
6. October 9 2026, the Linux build box (a CI host),
   `cargo test --test l2_regex` with its two tests running at once:

   | Pattern | Native | Node | Node, poisoned |
   |---|---|---|---|
   | `(a*)*b` over 10,000 `a` | 5 ms | 97 ms | 97 ms |
   | `(a\|aa)*b` | 5 ms | 80 ms | 85 ms |
   | `(a+)+b` | 4 ms | 59 ms | 62 ms |
   | `(a+a+)+b` | 8 ms | 72 ms | 76 ms |
   | `(?<=a{1,8})(?=a{0,7}b)a` | 53 ms | 711 ms | 1078 ms |
   | `(?:a?){1000}a{1000}` over 1000 `a` | 83 ms | 1501 ms | 1604 ms |
   | `findAll` throughput, 88,890 bytes | 62 ms | 583 ms | 1026 ms |

   1. With the Pike VM as it was before the node target, the poisoned node
      run of `(?:a?){1000}a{1000}` took 10,697 ms, over the 10-second
      bound the test had then.
   2. Natively, a probe on the same box timed that VM and this one, each
      case alone and five times: `(?:a?){1000}a{1000}`
      went from 221 to 59 ms, the `findAll` case from 67 to 61 ms, and
      `(a|aa)*b` from 9 to 10 ms down to 4 to 5 ms.

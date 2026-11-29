# L3: the `lsc/jsonpath` package

A JSON query package, written in LightScript, in `lib/jsonpath/`. It is the
second package for the ask of Oct 4 2026: rewrite the fleet's bash
scripts in LightScript, with first-class regex, JSONPath/jq and rg-style
search packages. Fleet scripts use `jq` heavily; this package replaces
those lines. It has two query languages over `lsc/json` documents:

1. JSONPath, as RFC 9535 defines it, complete except for the I-Regexp
   differences in "JSONPath", item 7.
2. jq, the part the fleet's scripts use: the subset covers 452 of their 457
   `jq` calls (98.9%), and 99.99% of the calls weighted by runs a day
   ("Coverage of the fleet's jq"). `jsonpath.jqRun` takes jq's flags, so a
   port replaces a `jq` line one for one.

Results refer to nodes of the parsed `lsc/json` tape where they can, so a
query copies no part of the document; a jq program builds new values for
what it constructs (`{...}`, `[...]`, arithmetic, strings).

## Takeaways

1. Coverage. On origin/main the subset compiled 213 of the 457 fleet
   calls, and 167 (36.5%) also had their flags; weighted by runs a day,
   49.7%. With variables, flags and the builtins ([#341](https://github.com/pacific-pbc/lightscript/issues/341)), 436 calls (95.4%),
   99.8% weighted. With `def` too, 452 calls (98.9%), 99.99% weighted. What
   is still out is `include` with `-L` (5 calls, 4 weighted).
2. Semantics follow jq 1.7.1 as it runs on the Mac mini (`jq-1.7.1-apple`).
   Every case in `jqRunCases`, 1,200 runs of the fleet's filters without
   `def`, and 170 runs of the 16 calls with `def` were compared with that
   `jq`: standard output and exit status agree, except for 2 runs that
   reach a `\p{..}` regex class, which `lsc/regex` refuses. Two behaviours
   differ from what jq's manual suggests, and the package follows the
   binary: `a // b` does not hide an error on its left, and `from_entries`
   reads only `key`, `Key`, `name`, `Name` and `value`, `Value`.
3. Bounds. Generators (`range`, `recurse`, `..`, `paths`, `until`,
   `while`, `repeat`) and calls of defined functions share a step budget,
   10,000,000 a run by default; built values nest at most 512 deep above
   the document; paths are at most 1,024 keys. Evaluation is eager, so
   `first(f)` and `limit(n; f)` run `f` to the end, inside the budget.
4. Recursion. Calls of defined functions nest at most 1,024 deep, and
   evaluation, which they nest, at most 2,048 levels. The cap keeps the
   host stack inside the default 16 MiB `--stack` with room to spare
   ("Limits and errors", item 1.5). A plain recursion such as
   `if . > 0 then . - 1 | f else 0 end` reaches about 680 calls; jq 1.7.1
   itself has no such bound.

## Scope

1. The package: `lib/jsonpath/package.lsc`, name `lsc/jsonpath`, version
   `0.2.0`, no capabilities, depending on `lsc/json` and `lsc/regex`. Code
   imports it as `jsonpath`.
2. Errors. `QueryError` is an error struct with `at: int` (a byte offset in
   the query or program) and `message: String`, as `RegexError` is;
   `JsonError` has those two and, since S1-21, a `path`. A query that does not parse, or is not well-typed, is a
   `QueryError` from `compile` or `jq`. A jq runtime error is a
   `QueryError` at the offset of the failing expression.
3. JSONPath.
   1. `jsonpath.compile(query: String) -> Path | QueryError`.
   2. `path.select(doc: json.Doc) -> List<int>`: the nodelist, as node
      indices of `doc`, in RFC order. A node can appear more than once
      (`$[0,0]`).
   3. `path.locate(doc) -> List<String>`: the Normalized Path of each
      selected node, in the same order, such as `$['store']['book'][0]`.
   4. `jsonpath.query(doc, query) -> List<int> | QueryError`: compile and
      select in one call.
   5. One `Path` serves any number of documents.
4. jq programs.
   1. `jsonpath.jq(program: String) -> Jq | QueryError`. An empty program
      is `.`, as in jq.
   2. `program.run(doc) -> List<Value> | QueryError`: the outputs, with the
      document's root as input.
   3. `program.runAt(doc, node: int)`: the same with any node as input.
   4. `program.runWith(doc, input: Value, options: JqOptions)`: any input
      value, with the globals, clock and step budget of `options`.
5. jq command lines. `jsonpath.jqRun(input: String, program: String,
   options: JqOptions) -> JqResult | QueryError` runs `program` as `jq`
   with those flags would, on `input` as standard input.
   1. `jsonpath.jqOptions()` gives jq's defaults; set fields or call the
      setters on a `mut` copy:

      | jq flag | `JqOptions` |
      |---|---|
      | `-r` | `raw = true` |
      | `-j` | `join = true` |
      | `-c` | `compact = true` |
      | `--indent n`, `--tab` | `indent = n`, `tab = true` |
      | `-S` | `sort_keys = true` |
      | `-n` | `null_input = true` |
      | `-s` | `slurp = true` |
      | `-R` | `raw_input = true` |
      | `-e` | `exit_status = true` |
      | `--arg name v` | `now options.arg(name, v)` |
      | `--argjson name text` | `now options.argJson(name, text)` |
      | `--slurpfile name f` | `now options.slurpFile(name, text of f)` |
      | `--rawfile name f` | `now options.rawFile(name, text of f)` |
      | `-f file` | pass the file's text as `program` |
      | `$ENV`, `env` | `now options.env(map)` |
      | (the clock for `now`) | `now options.setNow(seconds)` |
      | (the step budget) | `max_steps = n` |

   2. `JqResult` has `outputs` (each output as jq prints it, without the
      newline), `text` (standard output), `errors` (one line per runtime
      error, `jq: error (at <stdin>:N): message`, N counting inputs from 1)
      and `status`, jq's exit status: 0; under `-e` 1 when the last output
      is false or null and 4 when there is none; 2 when the input is not
      JSON (only space, tab, line feed and carriage return are no input);
      5 after a runtime error, including bad JSON that `input` or
      `inputs` reaches, with or without `-n`, as in jq. They fail with it
      once, and a later read finds no more input. jq may read on past the
      bad text (from the next line, read or file); `jqRun` does not, so
      unless the error is at the input's end, the run ends with status 2
      and says the rest was not read. A program that
      does not compile is a `QueryError`, where `jq` exits 3; that
      includes a `$name` that no binding or argument defines. For a
      caller that runs a stream in pieces, as `lsc json` does, it also has
      `runs` (the values run; 1 under `-n`), `last_status` (the last
      run's: 0 when its last output was neither false nor null, 1 when it
      was, 4 with no output, 5 when it failed) and `last_output` (the
      last run that printed and did not fail: 0, 1, or 4 for none),
      which add up across pieces as jq 1.7's main loop adds its runs.
   3. Input is a stream of JSON values separated by whitespace, such as
      JSON lines; each value is one run, and `input`/`inputs` read the
      rest. `-s` gives one array, `-R` one string per line (`-R -s` the
      whole text), `-n` one run on null.
   4. `jsonpath.jqLines(input, program, raw)`: one document, each output
      as a line, compact or raw; kept from the first version.
6. Values and output.
   1. `Value` is a node of the document (`v.node >= 0`, `v.isNode()`), or
      a value the jq program built: null, bool, number, string, list or
      object. A built object keeps its members in insertion order, as jq
      does.
   2. `jsonpath.ref(node: int) -> Value` wraps a node index, such as a
      JSONPath result.
   3. `v.kind(doc) -> String`: `"null"`, `"bool"`, `"number"`, `"string"`,
      `"list"` or `"object"`, as `json.Doc.kind` names them.
   4. `jsonpath.jqText(doc, v) -> String`: the value as `jq -c` prints it.
      1. Strings use jq's escapes: `\"`, `\\`, `\b \f \n \r \t`, other
         control characters and DEL as `\u00xx` in lower-case hex.
      2. A number jq has not changed keeps its text in decNumber's form, as
         jq 1.7.1 prints it: `1.50` stays `1.50`, `1e2` prints `1E+2`, a
         literal `3.0` stays `3.0`. A computed number prints in the
         shortest form that reads back, plain unless its decimal exponent
         is below -4 or above the digit count plus 15: `1e+17`, `1e-05`.
         NaN prints `null`; the infinities print the largest double.
      3. An object prints one member per distinct key, in the order of the
         key's first appearance, with the last value, as jq parses it.
   5. `jsonpath.toJson(doc, v) -> String | json.JsonError`: compact JSON
      for JSONPath results. Strings are quoted by `json.quote`, numbers from
      the document keep their source text, and object nodes keep document
      order with repeated keys, as before.
   6. `jsonpath.rawText(doc, v) -> String | json.JsonError`: a string's
      decoded text, unquoted, as `jq -r` prints it; any other value as
      `toJson` gives it.

## JSONPath

1. The whole RFC 9535 grammar: `$`, `@`, `.name`, `.*`, `..name`, `..*`,
   `..[...]`, and bracketed selections with names (`'a'` or `"a"`, with
   the RFC's escapes), `*`, indices (negative from the end), slices
   `[start:end:step]`, filters `?<expr>`, and unions `[a, b, ...]`.
2. Whitespace (space, tab, LF, CR) goes where the RFC allows it: around
   selectors and operators, after `?` and `!`, inside function parentheses,
   and before each segment (`$ .a ['b']`). Leading and trailing whitespace
   is an error.
3. Filter expressions: `||`, `&&`, `!`, parentheses, comparisons `==`,
   `!=`, `<`, `<=`, `>`, `>=`, existence tests (`?@.isbn`), relative `@`
   and absolute `$` queries, and the literals `true`, `false`, `null`,
   numbers and strings.
4. Comparison follows section 2.3.5.2.2. Numbers compare by value (`1 ==
   1.0`); strings by code point; lists element by element; objects by
   their member sets. Nothing (an empty singular query) equals only
   Nothing. `<` holds only between two numbers or two strings.
5. Well-typedness (section 2.4.3) is checked at compile time:
   1. a comparison side is a literal, a singular query (each segment one
      name or index, no `..`) or a function returning a value;
   2. a test is a query or `match`/`search`; `length`, `count` and `value`
      must be compared;
   3. a bare literal is not a test;
   4. each function argument has the declared type.
6. The functions of section 2.4: `length`, `count`, `match`, `search`,
   `value`. `length` counts code points of a string and members of a list
   or object, and is Nothing otherwise.
7. `match` and `search` use `lsc/regex`. RFC 9535 asks for I-Regexp (RFC
   9485). The pattern is translated first:
   1. `.` becomes `[^\n\r]`, as RFC 9485 section 5 maps it;
   2. `^` and `$` outside a class are literal characters, as in I-Regexp;
   3. `match` anchors the pattern with `\A(?:...)\z`.
   A pattern that is not valid gives false, as the RFC requires. The
   translation refuses what I-Regexp lacks and `lsc/regex` would accept: a
   group that starts with `(?`, a lazy quantifier (`a+?`), an unbalanced
   `)`, an open class, an unescaped `[` inside a class (`[[:alpha:]]`),
   and a `{` that does not start a count (`a{,2}`). Where `lsc/regex`
   still differs from I-Regexp:
   1. `\p{..}` and `\P{..}` are refused (L2, "Language gaps" item 6, [#325](https://github.com/pacific-pbc/lightscript/issues/325)),
      so a pattern with them is false;
   2. `\d`, `\w`, `\s` and their complements are accepted, with ASCII
      meanings; I-Regexp has no multi-character escapes;
   3. `lsc/regex` escapes beyond I-Regexp's (`\x41`, `\b`, `\A`) are
      accepted;
   4. `]` first in a class (`[]a]`) is a literal; I-Regexp needs it
      escaped.
   A literal pattern compiles once, with the query; a pattern from the
   document compiles on each test.
8. Order. Results follow the RFC: a segment applies to each input node in
   order, and a descendant segment visits a node before its descendants,
   in document order. Where the RFC leaves object member order open
   (`$.store..price`), members come in document order.
9. Duplicate object keys are outside I-JSON, so the RFC does not define
   them. A name selector takes the last one, as `json.Doc.get` does; a
   wildcard takes every member.
10. Normalized Paths use section 2.7's escapes: `\'`, `\\`, `\b`, `\f`,
    `\n`, `\r`, `\t`, and `\u00xx` in lowercase hex for other control
    characters. Other characters, non-ASCII included, are written as
    themselves.

## The jq subset

1. Paths and terms: `.`, `.a`, `."a b"`, `.["a"]`, `.[0]`, `.[-1]`, `.[e]`,
   `.[]`, slices `.[i:j]` on lists and strings (by code point; null bounds,
   negative bounds, a fractional start floored and end rounded up), `..`,
   suffix chains (`.a[0].b`, `.a.[0]`), `?` after any term, parentheses,
   and literals: strings with JSON's escapes, numbers, `true`, `false`,
   `null`.
   1. `?` after `.a`, `[e]`, `[]` or a slice covers that step only, as in
      jq: in `.a[]?` an error from `.a` still stops the program. After any
      other term it is `try` without `catch`.
2. Operators, by jq's precedence from lowest: `|`; `,`; `//`; `=`, `|=`,
   `+=`, `-=`, `*=`, `/=`, `%=`, `//=` (they do not chain); `or`; `and`;
   `==`, `!=`, `<`, `<=`, `>`, `>=` (they do not chain); `+`, `-`; `*`,
   `/`, `%`; unary `-`.
   1. With several outputs on each side, the right side is the outer loop,
      as jq does: `[(1,2) + (10,20)]` is `[11,12,21,22]`.
   2. `+` adds numbers, joins strings and lists, merges objects (right
      wins), and takes null as the identity. `-` subtracts numbers and
      removes elements from a list. `*` multiplies, repeats a string
      (`"x" * 0` is `""`, a negative count null) and merges objects
      recursively. `/` divides (a zero divisor is an error) and splits a
      string. `%` truncates both sides to integers, as jq does. Other pairs
      are jq's `... cannot be added` errors.
   3. Comparison uses jq's total order: null < false < true < numbers <
      strings < lists < objects; lists by element; objects by sorted keys,
      then values.
   4. `a // b` gives the outputs of `a` that are not false or null, or else
      the outputs of `b`. An error on the left is not hidden: jq 1.7.1 on
      the Mac mini reports it after the true outputs before it.
   5. The assignments follow jq 1.7.1's definitions over paths: `p = v`
      sets every path of `p` to each output of `v`; `p |= f` replaces each
      path's value with the first output of `f`, and deletes the paths
      where `f` is empty, after all updates; `p op= v` is `p |= . op $v` for
      each output of `v`; `p //= v` keeps true values.
3. Forms.
   1. `term as $x | body`, with `$x` in scope to the end of the body;
      `$name` for a binding, or for a global from the options.
   2. `if c then a elif c2 then b else d end`; `else` is optional.
   3. `reduce s as $x (init; update)` and `foreach s as $x (init; update;
      extract)`. An empty update in `reduce` gives null, as in jq 1.7.
   4. `try body`, `try body catch handler`; the handler gets the message,
      or the value given to `error(v)`. `error`, `error(v)`.
   5. Object construction: `{a: e}`, `{"a b": e}`, `{(e): v}`, `{"k\(e)":
      v}`, and the shorthands `{a}`, `{"a"}`, `{$x}`. Several outputs give
      every combination, the first member outermost, as jq orders them.
   6. Array construction `[e]`, `[]`.
   7. String interpolation `"a\(e)b"`, and formats: `@text`, `@json`,
      `@html`, `@uri`, `@csv`, `@tsv`, `@sh`, `@base64`, `@base64d`, alone
      or before a string (`@sh "echo \(.)"`), with jq's escapes and errors.
   8. Function definitions, `def name: body; rest` and `def name(p1; p2):
      body; rest`, as jq 1.7.1 scopes them:
      1. A definition can start any expression (`1, def f: 2; f`), and is
         in scope in `rest`, to the end of the enclosing pipe or
         parentheses, and in its own body, so it can recurse. Definitions
         nest, and a nested one is local to its body; mutual recursion
         goes through nesting, as in jq.
      2. A call resolves at compile time to the innermost definition or
         parameter with that name and arity, then to the builtins. So
         `f/0` and `f/1` are two functions, and a definition shadows a
         builtin of the same name and arity (`def length: 7; length`) in
         its scope only: the builtins do not call user definitions.
      3. A parameter `g` is a filter: each use of `g` runs the argument
         expression on the current input, in the caller's scope, with the
         caller's variables and functions (a closure).
      4. A parameter `$a` is a value: `def f($a): body` is jq's `def f(a):
         a as $a | body`, so the body runs once for each output of the
         argument, the first parameter outermost, and `a` is also usable
         as a filter.
      5. A function body sees the variables and functions of its
         definition site, not of its call site (`1 as $x | def f: $x; 2 as
         $x | f` is 1).
      6. Path expressions go through functions: `path(f)`, `f |= ...` and
         `del(f)` work when the body is a path expression.
      7. jq drops a function the program never calls before it resolves
         names, so an undefined name or `$variable` inside one is no
         error (`def f: nosuch; 1` is 1). The package does the same: such
         errors count only in the top level and in functions it calls,
         directly or through other functions.
      8. A name that matches no definition, parameter or builtin is a
         compile error with its offset: ``unknown function `f` ``, or the
         arities that exist (`` `f` takes one argument ``, `` `sub` is
         defined as sub/1, sub/2, sub/3 ``).
4. Builtins, by name and arity:
   1. Types and selection: `length`, `utf8bytelength`, `type`, `not`,
      `empty`, `select/1`, `values`, `nulls`, `booleans`, `numbers`,
      `strings`, `arrays`, `objects`, `iterables`, `scalars`, `error/0,1`,
      `isempty/1`, `IN/1`, `has/1`, `in/1`, `contains/1`, `inside/1`.
   2. Lists and objects: `keys`, `keys_unsorted`, `map/1`, `map_values/1`,
      `add`, `any/0,1,2`, `all/0,1,2`, `first/0,1`, `last/0,1`, `nth/1,2`,
      `limit/2`, `range/1,2,3`, `reverse`, `flatten/0,1`, `sort`,
      `sort_by/1`, `group_by/1`, `unique`, `unique_by/1`, `min`, `max`,
      `min_by/1`, `max_by/1`, `index/1`, `rindex/1`, `indices/1`,
      `to_entries`, `from_entries`, `with_entries/1`, `walk/1`.
      `sort_by(f)` compares the list of `f`'s outputs, and is stable.
   3. Paths: `path/1`, `paths/0,1`, `getpath/1`, `setpath/2`, `delpaths/1`,
      `del/1`, `recurse/0,1,2`, and `..`.
   4. Strings: `tostring`, `tonumber`, `tojson`, `fromjson`,
      `ascii_downcase`, `ascii_upcase`, `explode`, `implode`, `ltrimstr`,
      `rtrimstr`, `startswith`, `endswith`, `split/1,2`, `splits/1,2`,
      `join/1`, `test/1,2`, `match/1,2`, `capture/1,2`, `scan/1,2`,
      `sub/2,3`, `gsub/2,3`. String offsets from `index` and `indices` are
      bytes, as in jq 1.7.1; `match` offsets are code points.
   5. Numbers: `floor`, `ceil`, `round`, `sqrt`, `fabs`, `pow/2`,
      `infinite`, `nan`, `isnan`.
   6. Dates: `fromdateiso8601`, `fromdate`, `todateiso8601`, `todate`
      (`YYYY-MM-DDTHH:MM:SSZ`, whole seconds, as jq 1.7.1), and `now`, from
      the clock the caller gives.
   7. Control: `until/2`, `while/2`, `repeat/1`, `input`, `inputs`, `env`.
5. Regular expressions use `lsc/regex` (RE2-like, linear time), not
   Oniguruma: no backreferences, and lookaround only up to 8 code points
   wide (see `docs/l2-regex.md`). Flags: `g`, `i`, `s`, `n`
   (drop empty matches), `p` (as `s`); `x` and `l` are refused. `^` and `$`
   match only at the ends of the text, as jq's do; `$` does not match
   before a final newline. Compiled patterns are cached per run (at most
   256).
6. Semantics follow jq 1.7.1 as it runs on the Mac mini, and the cases in
   `jqRunCases` were checked against it (`jq-1.7.1-apple`). Where that
   binary differs from jq's manual, the package follows the binary:
   1. `a // b` does not hide an error on its left (item 2.4).
   2. `from_entries` takes the key from the first of `key`, `Key`, `name`,
      `Name` that is not false or null, and it must be a string (`{"key":
      1}` is `Cannot use number (1) as object key`); the value from
      `value` when the entry has it, else `Value`. `k`, `v` and `K` are not
      read.
   3. `@html` writes `'` as `&apos;`.
7. Runtime errors carry jq's messages, such as `Cannot index number with
   string "a"`, `Cannot iterate over number (3)`, `object ({}) and number
   (1) cannot be added`, `Out of bounds negative array index`. Where they
   differ:
   1. a bad regex is `invalid regex at byte N: <lsc/regex message>`;
   2. `fromjson` and `tonumber` name lsc/json's parse error, or `Invalid
      numeric literal (while parsing '...')`, not jq's parser's text;
   3. an undefined `$name` is a compile error from `jqRun`, as in jq, but a
      runtime error from `run` and `runWith`, which do not know the
      globals before they run.
8. Out, each refused by name at compile time:
   1. `label`/`break`, `import`, `include` and `-L`;
   2. destructuring (`. as [$a, $b]`, `. as {a: $x}`) and `?//`;
   3. `$__loc__`, `@base32` and `@base32d`;
   4. builtins not listed in item 4, such as `tostream`, `combinations`,
      `transpose`, `ascii`, `strptime`, `strftime`, `mktime`, `gmtime`,
      `log`: each is ``unknown function `name` ``, or names the arities
      that exist (`` `sub` is defined as sub/2, sub/3 ``).
9. Output is jq's: pretty with two spaces unless `-c`; `--indent`, `--tab`
   and `-S` as in jq.

## Coverage of the fleet's jq

The audit (Oct 5 2026) read the 76 scripts that call `jq` in the Oct 4
inventory of the fleet's shell scripts, from five of the team's
repositories and one workstation. It found 457 `jq` calls; the inventory's 465 counted words such
as "jq failed" in strings too. Each filter was compiled by this package,
and its forms and flags were counted. "Weighted" multiplies each call by
its script's runs a day from the inventory; the two Claude Code hook
scripts, which have no count, are weighted at 1,440 a day. Only these
aggregate counts are in the repository; the per-call table stays out of
it, since the scripts handle finance, AWS and other private data.

1. Coverage, calls whose filter compiles and whose flags have a helper:

   | | Calls | Weighted calls a day |
   |---|---|---|
   | All | 457 | 60,428 |
   | Before (origin/main, flags `-r`, `-c`) | 167 (36.5%) | 30,054 (49.7%) |
   | With variables, flags and builtins | 436 (95.4%) | 60,323 (99.8%) |
   | With `def` too | 452 (98.9%) | 60,424 (99.99%) |
   | Before, without the hook scripts | 161 of 448 (35.9%) | 21,414 of 47,468 (45.1%) |
   | With variables, flags and builtins, without the hook scripts | 427 of 448 (95.3%) | 47,363 of 47,468 (99.8%) |
   | With `def`, without the hook scripts | 443 of 448 (98.9%) | 47,464 of 47,468 (99.99%) |

2. The forms and flags outside the first version's subset, ranked by
   weighted calls (calls; scripts; weighted calls a day). A call can need
   several. Rank order reached 90% weighted with item 19, `max`.

   | # | Form or flag | Calls | Scripts | Weighted |
   |---|---|---|---|---|
   | 1 | variables `$name` | 152 | 52 | 19,805 |
   | 2 | `--arg` | 115 | 44 | 17,241 |
   | 3 | object construction `{...}` | 120 | 40 | 7,927 |
   | 4 | `-n` | 56 | 25 | 3,707 |
   | 5 | `-e` | 35 | 18 | 3,696 |
   | 6 | string interpolation `\(...)` | 36 | 22 | 3,239 |
   | 7 | `+` | 52 | 27 | 2,729 |
   | 8 | `if` | 48 | 30 | 2,647 |
   | 9 | `--argjson` | 35 | 15 | 2,557 |
   | 10 | `sort_by/1` | 17 | 12 | 2,545 |
   | 11 | `as` bindings | 43 | 24 | 2,015 |
   | 12 | `startswith/1` | 25 | 18 | 1,976 |
   | 13 | `sub/2` | 7 | 6 | 1,731 |
   | 14 | `tonumber` | 4 | 3 | 1,464 |
   | 15 | `split/1` | 19 | 13 | 1,371 |
   | 16 | `-s` | 37 | 16 | 1,238 |
   | 17 | `to_entries` | 14 | 8 | 1,155 |
   | 18 | `tostring` | 21 | 15 | 903 |
   | 19 | `max` | 2 | 2 | 816 |
   | 20 | `-R` | 16 | 8 | 772 |
   | 21 | `=` | 18 | 10 | 769 |
   | 22 | `@uri` | 1 | 1 | 720 |
   | 23 | `any/1` | 6 | 4 | 624 |
   | 24 | `rtrimstr/1` | 3 | 2 | 576 |
   | 25 | `fromjson` | 7 | 4 | 433 |
   | 26 | slices `.[i:j]` | 21 | 12 | 417 |
   | 27 | `index/1` | 14 | 12 | 399 |
   | 28 | `del/1` | 14 | 8 | 384 |
   | 29 | `endswith/1` | 3 | 3 | 384 |
   | 30 | `capture/1` | 8 | 3 | 316 |
   | 31 | `@tsv` | 9 | 9 | 313 |
   | 32 | `add` | 16 | 14 | 292 |
   | 33 | `fromdateiso8601` | 4 | 4 | 290 |
   | 34 | `inputs` | 7 | 5 | 288 |
   | 35 | `unique` | 8 | 6 | 218 |
   | 36 | `--slurpfile` | 16 | 12 | 199 |
   | 37 | `group_by/1` | 8 | 7 | 195 |
   | 38 | `gsub/2` | 6 | 5 | 194 |
   | 39 | `contains/1` | 5 | 3 | 194 |
   | 40 | `tojson` | 17 | 9 | 193 |

   Below 190 weighted, each now in the subset: `scan`, `strings`, `sort`,
   `from_entries`, `elif`, `unique_by`, `with_entries`, `ascii_downcase`,
   `+=`, `..`, `objects`, `--rawfile`, `reduce`, `capture/2`, `error`,
   `ltrimstr`, `-`, `/`, `*`, `fromdate`, `floor`, `arrays`, `-S`, `walk`,
   `all/1`, `|=`, `todate`, `getpath`, `max_by`, `test/2`, `try`, `paths`,
   `scalars`, `error/1`, `any/2`, `round`, `-j`, `range/2`, `now`,
   `numbers`, `until`, `--indent`, `-f`, and `def` (16 calls in 15 scripts,
   101 weighted). Out: `include` with `-L` (5 calls in 2 scripts, 4
   weighted).
3. Semantics, not only compilation: each of the 300 fleet filters that
   take no arguments ran on four inputs (null, `{}`, `[]`, a small object)
   through `jq` and through `jqRun`; standard output and exit status agree
   on all 1,200 runs.
   1. The 16 calls with `def` (15 distinct filters; two scripts share one)
      ran twice over: on the same four inputs (one null input under `-n`,
      a two-line text under `-R`) with every `$name` the filter mentions
      bound to null, to `[]` and to a string (147 runs), and on
      hand-made inputs shaped like each script's data, with made-up values
      (23 runs). Standard output and exit status agree on 168 of the 170
      runs, and every one of the 16 calls compiles. The 2 that differ are
      one filter's runs that reach a `\p{..}` class in `gsub`, which
      `lsc/regex` refuses (L2, "Language gaps" item 6, [#325](https://github.com/pacific-pbc/lightscript/issues/325)); the rest of
      that filter agrees.

## Limits and errors

1. Nesting.
   1. JSONPath: brackets, parentheses and function calls nest at most 512
      deep. The 513th is `query nests deeper than 512`, at its offset.
   2. jq: parentheses, brackets, calls, objects, string interpolations,
      `if`, `reduce`, `foreach`, `try`, bindings, `|`, `//` and the
      assignments nest at most 512 deep, and the syntax tree is at most 512
      deep, so `.` followed by 512 `[0]` suffixes is refused. Evaluation
      recurses through that tree, so it is bounded too.
   3. A descendant segment recurses through the document, which
      `lsc/json` bounds at 512. The tests run `$..*` over a document 512
      deep, and a filter nested 512 brackets deep.
   4. A jq value the program builds nests at most 512 deep above the
      document nodes it holds (`a value nests deeper than 512`), so the
      functions that recurse through values (equality, order, output,
      `walk`, `contains`, `*` on objects, `flatten`) recurse at most 1,024
      deep. `setpath` and the assignments take paths of at most 1,024
      keys, and an index at most 100,000,000; `"s" * n` builds at most
      100,000,000 bytes.
   5. Recursion through defined functions (the reviewer reviews
      bounds). The syntax tree stays at most 512 deep, but a call runs a
      function body again, so the host recursion of evaluation grows with
      the call depth. Two caps bound it, each a runtime error at the
      offset of the call or expression that passes it:
      1. calls of defined functions nest at most 1,024 deep: `function
         calls nest deeper than 1024`;
      2. evaluation nests at most 2,048 levels: `evaluation nests deeper
         than 2048 levels`. Each evaluation of an expression or path
         expression inside another is one level, each `$name` parameter
         bound in a call is one, and a builtin with arguments is two,
         because its arguments run under the builtin's larger frame.
         Without definitions a program nests at most 1,024 levels (512 ×
         2), so the cap changes nothing for it.
      3. Calls through filter parameters are bounded by the same caps: a
         parameter runs its argument in the caller's frame, which is
         already on the stack.
      The 2,048 cap was set by measurement, `lsc build` with the default
      16 MiB `--stack`, on the Mac mini (Oct 5 2026); it also holds on
      macOS's 8 MiB main-thread stack since the dispatches were split
      ("Implementation notes" item 4). Each shape below
      recursed without end, with the cap raised by hand; "killed" is the
      stack budget's SIGKILL, before the cap error:

      | Shape of each call | Ran to the cap error at | Killed at |
      |---|---|---|
      | ten nested `map(...)` around the call | 2,048 | 3,000 |
      | ten nested `(. \| ...)` around the call | 4,000 | 5,000 |
      | `.[0] \|= f`; `path(f)` through `.a` | 3,000 | 4,000 |
      | `select`, `sort_by`, `first` | 3,000 | not tried above 3,000 |
      | `reduce`, `{a: ...}`, `//`, string interpolation, `$name` parameters, a parameter passed down | 4,000 | not tried above 4,000 |

      At 2,048 levels, value work 500 deep (`tojson`, `walk`, `paths`,
      `==`) at the bottom of the heaviest shape still completed. A plain
      recursion, `def f: if . > 0 then . - 1 | f else 0 end`, takes three
      levels a call and reaches about 680 calls; `def f: f` reaches the
      1,024-call cap first. jq 1.7.1 has neither cap; a deeper recursion
      that jq runs is an error here.
2. Work.
   1. A segment costs one pass over its input nodes' children. One
      descendant segment visits every node below each of its inputs. A
      chain of them does not stay linear: each `..` runs again from every
      node the previous segment gave, and those inputs overlap. So
      `$..*..*` over a chain of depth d gives about d²/2 nodes, and k
      chained descendant segments give on the order of n·d^(k-1). At the
      512 depth bound, `$..*..*..*..*` over a 512-deep chain is about
      2.8 × 10⁹ nodes.
   2. A filter runs its expression once per child, and a query inside it
      runs again for each child: `$..[?@..x]` is quadratic in the document
      size. Bound the document size when queries come from untrusted
      input.
   3. The backstop for items 1 and 2 is the process memory budget, 64 MiB
      by default (`lsc build --memory`): a run that outgrows it ends the
      process rather than hanging. Fleet scripts write their queries as
      literals. Before a query from outside is run, an option that caps
      the output node count is needed; it does not exist yet.
   4. A name lookup decodes each key of the object (`json.Doc.get`).
   5. jq operators with several outputs on each side take the product of
      both output counts, as jq does; so do object construction and string
      interpolation.
   6. Patterns of `match` and `search`, and of jq's regex builtins, cost
      what `lsc/regex` costs (L2, "Limits and errors" item 4).
   7. The jq step budget (the reviewer reviews bounds). One run of
      a jq program has `max_steps` steps, 10,000,000 by default. Each value
      that `range`, `recurse`, `..`, `paths`, `until`, `while` and `repeat`
      produce or visit takes one step, and so does each call of a defined
      function; a run that spends the budget ends with `the step budget of
      N ran out`. So a recursion that branches (`def f: f, f`) ends within
      the budget, not only at the depth caps of item 1.5. `limit(n; f)`, `first(f)` and
      `nth(n; f)` run `f` to the end, because evaluation is eager, so
      `limit(5; repeat(1))` spends the budget instead of stopping after
      five. `reduce`, `foreach`, `map` and the rest iterate over lists that
      already exist, so they need no budget; their cost is bounded by the
      values the budgeted generators and the document can produce. The
      budget is per run; in `jqRun` all the input values of one call share
      one budget.
3. Memory. The `lsc/json` tape takes about 56 bytes per value. A document
   of 100,000 objects (4.2 MB, 500,000 values) did not parse within the
   default 64 MiB process budget; 50,000 objects (2.1 MB) did. Use
   `lsc build --memory` for larger documents. A built jq value is a
   `Value` struct per node, larger than a tape entry; programs that copy a
   whole document (`walk`, `with_entries` on a large object) need room for
   the copy.
4. The tables in `lib/jsonpath/tests/main.lsc`, `refusedCases`,
   `jqRefusedCases` and `jqFailCases`, list each error message with its
   byte offset.

## Tests

1. `lib/jsonpath/tests/main.lsc`, run by `tests/l3_jsonpath.rs` through
   `lsc run`, as `lib/regex` is (the harness copies the test package out
   and locks it; see L1, "Language gaps" item 9). 633 cases:
   1. `selectCases`, 126: every example of RFC 9535 section 1.5 (the
      bookstore) and the example tables of sections 2.2 to 2.7 (root,
      names, wildcards, indices, slices, filters, child and descendant
      segments, null semantics, Normalized Paths), each with its values
      and Normalized Paths; function semantics of section 2.4; the
      I-Regexp translation; Unicode names; duplicate keys; number text;
   2. `compareCases`, 39: Table 11 of section 2.3.5.3 and further number
      and string comparisons;
   3. `refusedCases`, 65: queries refused, each with its offset and
      message, including the ill-typed examples of section 2.4.9;
   4. `jqCases`, 89: the first version's jq cases, plus `jqLines` and
      `runAt`;
   5. `jqRefusedCases`, 44, and `jqFailCases`, 17: compile errors and
      runtime errors with offsets, including the name, arity and syntax
      errors of `def`;
   6. `jqRunCases`, 216: jq command lines (flags, program, input) with
      `jq`'s standard output and exit status. Each ran through `jq` 1.7.1
      on the Mac mini (`jq-1.7.1-apple`), whose output is the expected
      text. They cover every form and builtin of "The jq subset", each
      flag, streams of inputs, and the shapes of the fleet's filters with
      neutral names (no fleet filter text is in the repository). The 43
      cases of `def` cover arity overloading, filter and value parameters,
      closures over the definition site, recursion (a factorial, a tree
      walk, mutual recursion through nesting), nested and shadowing
      definitions, shadowed builtins, paths and assignments through
      functions, and functions the program never calls;
   7. `jqBoundsCases`, 26: the step budget (`range`, `limit` over
      `repeat`, `recurse`, `until`, `while`, calls of defined functions,
      a branching recursion), the call-depth cap, the evaluation-nesting
      cap through plain recursion, `map`, `$name` parameters, filter
      parameters and `path`, the nesting cap of values, the path cap,
      `now` without and with a clock, and undefined variables;
   8. `deepCases`, 11: a document 512 deep through `$..*`, `locate` and
      `toJson`; JSONPath nesting at 512 and 513; jq nesting at 512 and 513.
2. A wide document of 50,000 objects (2.1 MB): a filter, `$..*` (250,000
   nodes) and the jq program `.[] | select(.state == "open") | .id`. Times
   are printed, not asserted.
3. Reproduce: `cargo test --test l3_jsonpath -- --nocapture`.

## Implementation notes

1. Nine files.
   1. `text.lsc`: `QueryError`, the shared syntax node `QNode`, and the
      lexing of whitespace, string literals, numbers and indices. A string
      literal is validated with its own offsets, rewritten as a JSON
      string, and decoded by `json.parse`.
   2. `value.lsc`: `Value`, equality, jq's ordering, and output: jq's
      string escapes, decNumber text for unchanged numbers, the shortest
      text for computed ones, compact and pretty printing.
   3. `path.lsc`: the JSONPath parser, a recursive descent to a flat node
      list, with the type checks of section 2.4.3, and the I-Regexp
      translation.
   4. `eval.lsc`: the JSONPath evaluator. Nodelists are lists of tape
      indices; Normalized Paths are built only for `locate`.
   5. `jq.lsc`: the jq parser, a recursive descent to a flat node list in
      jq's precedence, and the `Jq` type. Local variables resolve to slots
      at compile time; a name with no binding is a global, looked up when
      it runs. Function names resolve the same way: the parser keeps a
      second scope of definitions and filter parameters, a call becomes
      the slot of its definition, and a function body is kept apart from
      the tree (`Jq.funcs`). A call graph from the top level marks the
      functions the program can run, for the errors of item 3.8.7 of "The
      jq subset".
   6. `jqeval.lsc`: the evaluator, path evaluation (jq's `path(f)`),
      `getpath`, `setpath`, `delpaths`, and the assignments. The evaluator
      appends each output to a list and returns the first error, so `try`
      keeps the outputs before an error, as jq does. An environment holds
      the variables and a closure per function or filter parameter in
      scope; a call starts its body from the closure of its `def`, plus
      itself and one closure per argument over the caller's environment.
      `jqEval` and `jqPaths` wrap the node evaluators to count nesting.
   7. `jqlib.lsc`: the builtins, by id; sorting (a stable bottom-up merge
      sort, with no recursion); regular expressions; formats; dates.
   8. `jqrun.lsc`: `JqOptions`, `JqResult`, `jqRun`, the input stream
      splitter and `jqLines`.
   9. `package.lsc`.
2. M26 (recursive types through `List` and `Map`) carries the values: a
   built list holds `List<Value>`, a built object `Map<String, Value>`,
   whose insertion order is jq's member order.
3. A stream of inputs is parsed as one document (`[a,b,...]`) when it has
   more than one value, so every input is a node of one tape; `--argjson`
   and `fromjson` values are copied into built values.

## Language gaps

Already filed, met again here:

1. [#322](https://github.com/pacific-pbc/lightscript/issues/322): `x = now p.m()!` was refused, so a `mut self` parser method that
   returns `T | QueryError` took two lines (it checks since a later fix).
   The jq parser does this over 60 times.
2. [#329](https://github.com/pacific-pbc/lightscript/issues/329): imports are per module; `jqeval.lsc` and `jqlib.lsc` use `json`
   and `regex` unseen.
3. [#331](https://github.com/pacific-pbc/lightscript/issues/331): `lsc fmt --write` cannot format a library file alone. Each file
   was formatted with `lsc fmt <file>` into a scratch file, copied back,
   and checked with `lsc fmt --check`.
4. [#330](https://github.com/pacific-pbc/lightscript/issues/330): a keyword as a name. `now` cannot be a field name (the clock field
   is `clock`), and `fits` cannot be a local name; nor can `fn` and `error`
   be field names (`JqClosure.func`, `JqPending.failure`).
5. [#253](https://github.com/pacific-pbc/lightscript/issues/253): no tuple destructuring in `for`; the bounds table uses a struct.
6. [#324](https://github.com/pacific-pbc/lightscript/issues/324): no code-point type: `explode`, `implode` and `ascii_downcase`
   decode and encode UTF-8 by hand.
7. [#336](https://github.com/pacific-pbc/lightscript/issues/336): `String.indexOf` has no start offset; `indices` slices the string
   for each search.
8. [#328](https://github.com/pacific-pbc/lightscript/issues/328): strings have no `<`; ordering uses `compare`.
9. [#283](https://github.com/pacific-pbc/lightscript/issues/283): integer facts from conditions. `x.abs()` on an `int` cannot be
   proved in range (`int.min`), so `%` and the number formatting negate
   with `0.sub(x, saturate)`; a divisor taken from a list literal needs an
   `if divisor > 0` guard.

New:

1. A `mut` parameter must be a struct, not a `String`: the output writer
   appends to a `List<String>` and joins it at the end.
2. A line that starts with `(` after a statement is ambiguous ("this line
   could continue the item above"), so a final parenthesized expression or
   tuple is written `return (...)`.
3. `lsc fmt` splits an index on the left of an assignment across lines:
   `now nodes[i] = QNode(` becomes `now nodes[` / `i` / `] = QNode(`.
4. Deep recursion through a long dispatch function was costly. A function's
   frame holds the locals of all its arms, so while `jqEvalNode`, `jqCall`
   and `jqPathsNode` were one long `if` chain each, every level of a deep
   recursion carried the largest arm's frame: on arm64 macOS, whose main
   thread has the OS's 8 MiB stack, 8 MiB held only 476 to 1,185
   levels, under the 2,048-level cap, so `600 | down` crashed with SIGSEGV
   there. Since Nov 24 2026 each dispatches to one small function per node
   kind or builtin (`jqEvalPipe`, `jqBuiltinSelect`, `jqPathsIndex`, ...),
   and the recursion carries only the arms it runs. On a macOS CI host (lsc
   43c7eb8f, `ulimit -s` 8176 KiB), with both caps raised by hand, the
   deepest call each shape of "Limits and errors" item 1.5 reached before
   the stack ran out, before and after: a plain recursion 287 and 997
   calls (3 levels a call), ten nested `map(...)` 22 and 109 (24 levels),
   ten nested `(. | ...)` 74 and 268, `path(f)` through `.a` 268 and 1,173,
   `first(select(...))` 116 and 475, `.[0] |= f` 162 and 498, `sort_by`
   175 and 614. Every shape now reaches the 2,048-level cap error before
   that stack runs out (the nearest, `|=`, at about 2,490 levels).

## Measurements

1. October 4 2026, the Mac mini (Apple M5 Pro, 18 CPU cores, 64 GB
   memory, arm64 macOS 27), `cargo test --test l3_jsonpath`, the
   50,000-object document (2,088,891 bytes), the range over five runs:
   1. `json.parse`: 11 to 18 ms;
   2. `$[?@.state == 'open'].id`, 25,000 results: 39 to 51 ms;
   3. `$..*`, 250,000 results: 53 to 82 ms;
   4. jq `.[] | select(.state == "open") | .id`, 25,000 outputs: 63 to
      92 ms.
2. October 5 2026, the same machine and test, after the jq extension, one
   run each of three: jq 95 to 136 ms for the same program. A `Value` now
   carries an object map and a depth, and `select` dispatches through the
   builtin table.
3. Verification: `cargo fmt --check`, Clippy on `tests/l3_jsonpath.rs`
   with `-D warnings`, and `lsc fmt --check` on each `.lsc` file passed.
   The suites `packages`, `node_packages`, `l1_json`, `l2_regex`,
   `l3_jsonpath` and `l4_search` passed. This change touches no compiler
   code and no other package.
4. October 5 2026, after `def`: the test package built with `lsc build`
   and run on the Mac mini passed all 633 cases, twice. Both runs were
   under heavy load (about 100 on the 18 cores at the first), so their
   times are not comparable with items 1 and 2: parse 26 and 17 ms, filter
   236 and 78 ms, descendants 254 and 100 ms, jq 560 and 186 ms. No
   unloaded run was made; each evaluation now also counts its nesting.
   Clippy ran on
   build-box-1. The cargo suites could not run there: build-box-1 is
   aarch64 Linux, where `clang` refuses the native backend's inline
   assembly for every program, `l1_json` included; with the Mac mini under
   that load, they were not run there either. `def` touches only
   `lib/jsonpath`, which only `l3_jsonpath` uses.

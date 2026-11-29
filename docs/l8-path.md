# L8: the `lsc/path` package

POSIX path names for LightScript, by their text alone, written in
LightScript in `lib/path/` and the same on native and on node (stdlib
roadmap S1-04). One large project builds paths with 183 `+ "/" +` joins, about 15
hand-written dirname and basename routines, and two containment checks
(`nested` in app/review/handoff.lsc, `safePath` in
app/evals/executor/run.lsc); `lib/search` has its own `walkJoin` and
`walkName`. This package replaces them.

## Scope

1. The package: `lib/path/package.lsc`, name `lsc/path`, version `0.2.0`,
   no capabilities and no dependencies. A script imports it as
   `import lsc/path` (lsc carries it, docs/script-mode.md); a package with
   a manifest gives it a `Dep(name: "path", path: ...)`.
2. Pure: no function reads the file system, follows a symbolic link, asks
   for the working folder or waits. So none needs a capability, and none
   can fail: each returns a value for every String.
3. POSIX only. The separator is `/` and nothing else: `\`, `~`, spaces and
   non-ASCII text are ordinary characters, and `~` is not the home folder.
   Windows paths (drive letters, `\`, UNC names) are out of scope.
4. A path is a `String`, so its bytes are valid UTF-8. Every function cuts
   only at `/` and `.`, which are ASCII, so it never splits a character.
   The functions do not refuse a NUL byte; the `fs` operations do.

## API

Each function that gives a path gives a clean one (item 1), and never the
empty string.

1. `clean(p) -> String`: the shortest path that names the same place by
   its text, as Go's `path.Clean` gives it. A run of `/` becomes one, `.`
   elements go, each `..` goes with the name before it, a `..` at the root
   of an absolute path goes (`/../a` is `/a`), a trailing `/` goes (but
   from `/`), and an empty result is `.`. A `..` at the start of a
   relative path stays: `../a` is clean. Lexical: `link/..` is `.` even
   where `link` is a symbolic link whose `..` is elsewhere.
2. `join(...parts) -> String`: the non-empty parts joined with `/`, then
   cleaned. It takes any number of parts, and a list as
   `join(...parts)`.
   1. A part that starts with `/` does not restart the path:
      `join("a", "/b")` is `a/b`, as in Go and Node (Python's
      `os.path.join` would give `/b`).
   2. `..` can still climb out of the first part:
      `join("/srv", "../etc")` is `/etc`. Check the result with `within`
      before trusting a part that came from outside.
3. `dir(p) -> String`: all but the last element, cleaned. Trailing `/`
   characters are not an element, so `dir("a/b/")` is `a`, as POSIX
   `dirname` gives it. `dir("a")` is `.`, and `dir("/")` is `/`. Lexical:
   `dir("a/..")` is `a`; for the folder above a path that may hold `..`,
   write `join(p, "..")`.
4. `base(p) -> String`: the last element, ignoring trailing `/`, as POSIX
   `basename` gives it: `base("a/b/")` is `b`. `.` for the empty path and
   `/` for a path of only `/`. Not cleaned: `base("a/.")` is `.`.
5. `ext(p) -> String`: the extension of `base(p)`, from its last `.` and
   including it: `ext("a.tar.gz")` is `.gz`, `ext("a.")` is `.`. The empty
   string when there is no `.`, when the only `.` is the first character
   (`.bashrc`, `.`), and for `..`.
6. `stem(p) -> String`: `base(p)` without `ext(p)`: `stem("a.tar.gz")` is
   `a.tar`, `stem(".bashrc")` is `.bashrc`. `stem(p) + ext(p)` is always
   `base(p)`.
7. `isAbsolute(p) -> bool`: whether `p` starts with `/`.
8. `split(p) -> List<String>`: the elements of `clean(p)`, with `/` first
   for an absolute path: `split("/a//b/")` is `["/", "a", "b"]`,
   `split("")` is `["."]`. Never empty, and `join(...split(p))` is
   `clean(p)`. A `..` is left only where a relative path climbs above its
   start, so `split(p).contains("..")` says whether a relative `p` leaves
   its folder. This is pathlib's `parts` and Rust's `components`, not Go's
   or Python's `split`, which give a (folder, name) pair: for that, use
   `dir` and `base`.
9. `relative(from, to) -> String | null`: the path from `from` to `to`, as
   Go's `filepath.Rel` gives it: `relative("/a/b", "/a/c/d")` is
   `../c/d`, and `relative("a", "a")` is `.`. Clean, and
   `join(from, relative(from, to))` is `clean(to)`. Null when the text
   cannot say it: one path absolute and the other relative, or `from`
   climbing above where `to` starts (`relative("..", "a")` would need the
   working folder's name). Null means "no such path", per the roadmap's
   C1: the inputs are not wrong, only unrelated.
10. `isWithin(child, parent) -> bool` (`within` until the built-in
    `within` took that name; docs/reference.md, "Names"): whether `child` names `parent` or a
    path under it, both cleaned first. `isWithin("/srv/a", "/srv/a")` holds;
    `isWithin("/srv/ab", "/srv/a")` and `isWithin("/srv/a/../b", "/srv/a")` do
    not.
    1. An absolute path is never within a relative one, nor the reverse.
    2. Two relative paths are taken from the same folder. A `child` that
       climbs above where `parent` starts is not within it, since the text
       cannot say where it lands (`isWithin("../../x", "..")` is false); a
       `parent` of only `..` elements holds what climbs less
       (`isWithin("a", "..")` is true).
    3. It does not follow symbolic links. To keep a file under a folder on
       disk, compare what `fs.realPath` gives for both.

## Differences from the oracles

Go's `path` and `path/filepath` (Unix) and Node's `path.posix` are the
oracles (tests, item 2). They agree on most of the API; where they differ,
or where this package differs from both, it is by choice:

| Call | Go | Node | `lsc/path` |
| --- | --- | --- | --- |
| `clean("a/")`, `join("a", "b/")` | `a`, `a/b` | `a/`, `a/b/` (`normalize`, `join`) | `a`, `a/b`, as Go |
| `join("", "")`, `join()` | `""` | `.` | `.`, as Node: a clean path is never empty |
| `dir("a/b/")` | `a/b` | `a` | `a`, as Node and POSIX `dirname` |
| `dir("a/./b")` | `a` | `a/.` (`dirname` does not clean) | `a`, as Go |
| `base("")`, `base("/")` | `.`, `/` | `""`, `""` | `.`, `/`, as Go and POSIX `basename` |
| `ext(".bashrc")`, `ext("..")` | `.bashrc`, `.` | `""`, `""` | `""`, as Node, Python and Rust |
| `ext("a.dir/")` | `""` | `.dir` | `.dir`, as Node: `ext` reads `base` |
| `relative("a", "b")` | `../b` | resolves against the working folder | `../b`, as Go; null where Go fails |
| `relative("/a", "/a")` | `.` | `""` | `.`, as Go |

Go has no `stem` or `within`, and neither has `split` in this sense.

## Misuse

Each likely misuse has an error that names the fix (tests 3).

1. A local named `path` beside `import lsc/path`. `path: String` appears
   in 73 of that project's files, and a local may not take the name of an
   import of its file (docs/p0-modules.md, "Imports", item 5.6). The error
   now says how to keep the local:
   `` help: or keep the local and import the module under another name, as in `import lsc/path as paths`, then write `paths.` for `path.` in this file ``.
   The help names the alias for any module import, not only this one.
2. A name from another language: `path.dirname`, `basename`, `extname`,
   `normalize`, `isAbs`, `rel`, `parts` and the like give
   `` help: `lsc/path` names it `dir`: write `path.dir` `` under
   `` module `lsc/path` has no item `dirname` ``; inside
   `import lsc/path.{...}`, `` import `dir` ``. Any module gets the same
   help for an item that differs only in case. The table is
   `ITEM_GUESSES` in src/modules.rs. Both errors, and the import clash of
   item 1, now name the `lsc doc modules` topic (src/doc.rs and lsc2's
   compiler/lsc2/doc_topics.lsc).
3. A path method on a String, as Python's pathlib and Rust's `Path` have:
   `p.dirname()`, `p.extension()`, `p.isAbsolute()` and the like add
   `` help: for a path, `import lsc/path` and write `path.ext(s)`: ... ``
   to `` unknown method `extension` for `String` `` (src/check/menus.rs,
   `string_guess`).
4. `import lsc/path.{split}` puts a function `split` in scope beside
   `String`'s own `split`. Until Nov 4 2026, any call
   `"a,b".split(",")` in that module was refused
   (`` `split` is both a method of `String` and a function in scope; rename the function ``;
   docs/p0-modules.md, "Imports", item 4). Now the
   built-in method wins (docs/reference.md, "Methods and your own
   functions"): since lsc/path's `split` takes a String too, the call is
   `` `.split(...)` is `String`'s built-in method `split`, not your function `split`, which takes this receiver too ``,
   whose help says to write `split(x, ...)` to call the function. Write
   `path.split(p)` instead of importing `split` by name, and
   `"a,b".split(",")` calls `String`'s method with no error.

## Tests

`tests/l8_path.rs`, natively and on node, plain and under
`tests/golden_node.rs`'s poisoned prelude; node's output must be native's
byte for byte.

1. `lib/path/tests/main.lsc`, 213 table cases and two sets of laws:
   1. Go's own test tables (`cleantests`, `jointests`, `dirtests`,
      `basetests`, `exttests`, `isAbsTests`, and filepath's `reltests`),
      with the rows of the table above changed to this package's answer;
      Node's documented examples; POSIX's `basename` and `dirname`
      examples; and cases for `stem`, `split` and `within`.
   2. Laws over every path of up to four elements from `""`, `.`, `..`,
      `a`, `b.c` and `.d`, relative and absolute, with and without a
      trailing `/` (4,664 paths): `clean` is idempotent and its result
      clean, `join(dir(p), base(p)) == clean(p)`,
      `stem(p) + ext(p) == base(p)`, `join(...split(p)) == clean(p)`, and
      more.
   3. Laws over every pair of paths of up to three elements from `""`,
      `..`, `a` and `b` (64,516 pairs): `join(a, relative(a, b)) ==
      clean(b)`, `within(b, a)` exactly when `relative(a, b)` does not
      climb, null only for mixed paths or a climbing `a`, and `within`
      both ways only for one path.
2. The oracles, over the 1,391 inputs of `tests/l8_path/corpus.txt` (661
   paths and 730 pairs: hand-picked edge cases, and random ones from a
   fixed seed, `tests/l8_path/corpus.mjs`):
   1. Node: `tests/l8_path/node.mjs` computes each answer from
      `path.posix`, moved by the table above, and the test runs it.
   2. Go: `tests/l8_path/oracle.go` computes each answer from `path` and
      `path/filepath`, likewise. Go is not on every machine, so its
      answers are kept in `tests/l8_path/go.txt`; a test checks the file
      against the program where `go` is on PATH. Write it with
      `go run tests/l8_path/oracle.go < tests/l8_path/corpus.txt > tests/l8_path/go.txt`.
   3. Every field of every answer must equal the oracle's, except
      `within` where `filepath.Rel` fails (Go gives no answer there, 228
      fields). The two oracles agree with each other on every other field.
3. The errors of "Misuse", each in full.

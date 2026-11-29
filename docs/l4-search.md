# L4: the `lsc/search` package

Glob matching, a directory walk, and an rg-style text search, written in
LightScript, in `lib/search/`. It is the third package for the ask of
Oct 4 2026: rewrite the fleet's bash scripts in LightScript, with
first-class regex, JSONPath/jq and rg-style search packages. It builds on
`lsc/regex` (L2).

Over this repository's `docs/`, six patterns give the same files, line
numbers and columns as `rg`. Over a copy of the whole repository (3,943
files, 28.3 MB) on a 64-core Linux host, the search takes 356 to 542 ms
where `rg` takes 24 to 27 ms, and 77 to 109 ms on one thread: 3.7 to 5.8
times rg on one thread. Before it ran in tasks and jumped between the
literal's occurrences, it took 761 to 2,408 ms (Nov 5 2026). See
"Measurements".

## Scope

1. The package: `lib/search/package.lsc`, name `lsc/search`, version
   `0.2.0`, capabilities `[fs.read, task]`, one dependency, `lsc/regex`.
   Code imports it as `search` and grants it `fs.read` and `task`, since
   the walk and the search run in tasks:
   `Dep(name: "search", path: "...", grant: [fs.read, task])`.
2. One package, not three. A walk without its globs, or a search without its
   walk, is rarely wanted, and the three share the gitignore rules. The
   calls read as `search.glob(...)`, `search.walk(...)` and
   `search.search(...)`; `import search.{search}` drops the repeated word.
3. Globs.
   1. `search.glob(pattern) -> Glob | GlobError`. `GlobError` has
      `at: int` (the byte offset in the pattern) and `message: String`.
   2. `g.matches(path) -> bool`: the glob matches the whole path.
   3. One `glob` call serves any number of `matches` calls.
4. The walk.
   1. `search.walk[fs.read, task](root, options) -> List<Entry> | IoError | SearchError`.
   2. `search.walkOptions() -> WalkOptions` gives the defaults; change a
      field on a `mut` copy: `mut o = search.walkOptions()`, then
      `now o.hidden = true`.
   3. `SearchError` has `path: String` and `message: String`.
5. The search.
   1. `search.search[fs.read, task](root, pattern, options) -> List<Hit> | IoError | SearchError`.
   2. `search.searchOptions() -> SearchOptions` gives the defaults.
   3. `search.matcher(pattern, options) -> Matcher | SearchError` compiles a
      pattern once; `m.lines(path, text) -> List<Hit>` searches one text.
      `search` uses both.
6. Each call that touches files waits, as `fs.readText` does:
   `entries <= search.walk(root, search.walkOptions())!`.
7. A caller that lists capabilities lists `task` too:
   `search.walk[fs.read.under(dir), task](...)`.

## Globs

1. `*` matches any run of characters other than `/`, the empty run
   included. `?` matches one code point other than `/`.
2. A leading dot is an ordinary character: `*.rs` matches `.hidden.rs`.
   This follows git and rg. The walk's `hidden` option decides whether
   names that start with `.` are seen at all.
3. `[abc]`, `[a-z]`, and the negations `[!a-z]` and `[^a-z]`. A negated
   class never matches `/`. `]` first in the class is a member (`[]a]`);
   `-` first or last is a member (`[a-]`). Members and range ends are code
   points: `[é-ê]` works.
4. `**` as a whole path component matches any number of components:
   1. `**/foo` matches `foo` and `a/b/foo`;
   2. `a/**/b` matches `a/b` and `a/x/y/b`;
   3. `a/**` matches everything under `a`, but not `a`;
   4. `**` alone matches every path.
   `**` inside a component (`a**b`) is `*`, as in git.
5. `{a,b}` matches either alternative. Alternatives nest (`{a,b{c,d}}`) and
   may be empty (`{,x}y`). A `,` or `}` outside braces is a literal.
6. `\` makes the next character literal: `\*`, `\?`, `\[`. Any regex
   metacharacter other than these is literal: `a.b+(c)` matches only
   itself.
7. Errors: ``missing `]` `` and ``missing `}` `` at the open bracket or
   brace, and `trailing backslash` at the backslash.
8. A glob is case-sensitive. There is no `--iglob` yet.

## The walk

1. Order: within each directory, names sorted by bytes (as `fs.list`
   gives them); each directory comes right before its contents.
2. An `Entry`:
   1. `path`: the root, `/`, and the relative path;
   2. `relative`: the path below the root, with `/` between components;
   3. `kind`: `file`, `dir`, `link`, `loop`, `socket` or `other`. `link` is
      a link that was not followed, or a broken one. `loop` is a followed
      link that leads back to a directory above it; it is listed and not
      entered;
   4. `depth`: 1 for the root's own entries;
   5. `link`: true for a link that was followed;
   6. `size`: from `fs.info`, which does not follow links, so a followed
      link's size is the link's own.
3. `WalkOptions` and their defaults:
   1. `max_depth: -1`: no limit. `1` lists the root's own entries only.
   2. `follow_links: false`. Off, a link is listed as `link` and never
      entered or searched, as in rg without `-L`. On, a link to a
      directory is entered and a link to a file is a file.
   3. `hidden: false`: names that start with `.` are skipped.
   4. `gitignore: true`: see "gitignore rules".
   5. `include: []` and `exclude: []`: gitignore-form globs, as rg's `-g`.
      When `include` is not empty, a file is listed only if one include
      glob matches it; directories are still entered. `exclude` drops
      files and whole directories.
   6. `max_entries: 1000000`: the most entries the walk visits, skipped ones
      included. One more is a `SearchError`:
      `the walk visited more than 1000000 entries; raise max_entries`.
   7. `strict: false`: an entry that cannot be read is skipped. On, the
      walk returns the first `IoError`, and a link loop is a `SearchError`.
4. The root.
   1. A root that does not exist, or that the capability refuses, is an
      `IoError` (`not found`, `permission denied ...`).
   2. A root that is a file lists only itself, with depth 0.
   3. A root that is a link is followed, as rg follows a link named on its
      command line.
5. Capability narrowing. The walk uses only the `fs.read` it is given, so
   `search.walk[fs.read.under(dir), task](...)` stays under `dir`; its
   tasks hold the same narrowed `fs.read`. Under a
   narrowing, a link that leads outside it fails `fs.list` with
   `permission denied` and is listed as `link`, not followed.
6. Link loops. With `follow_links`, each directory reached through a link
   gets a fingerprint: each entry's name, kind, size and mode. A directory
   whose fingerprint equals one above it on the path is a `loop`. A path
   through 32 followed links is a `loop` too. The fingerprint does not
   use `fs.info`'s device and inode numbers yet, so this is a heuristic; see "Language and runtime
   gaps" item 3.

## gitignore rules

1. The walk reads `.gitignore` in the root and in each directory it
   enters whose listing has one (in any case, for a file system that
   ignores case), and applies each file to the paths below its directory.
   It opens the file without following a link at its name, as git does
   since 2.32, and `fs.open` opens only a regular file, without
   blocking: a `.gitignore` that is a symbolic link, a folder, a FIFO or
   another special file is skipped, as if there were none. So a link to
   a file outside the tree, such as a credential file, never decides
   what a walk lists.
2. A line:
   1. A blank line, or one that starts with `#`, is skipped. `\#` starts a
      pattern with `#`.
   2. Trailing spaces are dropped unless the last one follows a `\`. A
      trailing `\r` is dropped.
   3. `!` negates: a matching path is kept. `\!` starts a pattern with `!`.
   4. A trailing `/` matches directories only.
   5. A leading `/`, or a `/` in the middle, anchors the pattern to the
      directory of its `.gitignore`. Any other pattern matches the name at
      any depth below it.
   6. The rest is a glob, as above. A line whose glob does not compile is
      skipped, as git skips it.
3. The last matching rule wins; a deeper `.gitignore` comes after a
   shallower one.
4. An ignored directory is not entered, so a `!` rule cannot bring back a
   file inside it, as in git. The test tree's `!/build/out.txt` shows
   this.
5. `include` and `exclude` take the same form, anchored at the root.

## The search

1. A `Hit`:
   1. `path`: the entry's path;
   2. `line`: from 1;
   3. `column`: the byte offset of the first match in the line, from 1, as
      `rg --column` prints it;
   4. `text`: the line without its `\n`. A `\r` before it stays, as in rg.
2. One hit per matching line, with the column of its leftmost match.
3. Matches never span lines. `^` and `$` are line anchors (the pattern
   runs under `(?m)`). A match that starts on one line and runs onto the
   next is searched again in its first line alone.
4. `SearchOptions`: the fields of `WalkOptions`, with the same defaults,
   then:
   1. `ignore_case: false`: as `(?i)` (L2's simple case folding);
   2. `fixed: false`: on, the pattern is literal text (`regex.escape`);
   3. `max_count: 0`: the most hits per file; 0 has no limit;
   4. `binary: false`: a file with a NUL byte in its first 8 KiB is
      skipped. On, it is searched;
   5. `max_file_size: 16777216`: files larger than 16 MiB are skipped; 0
      has no limit. See "Language and runtime gaps" item 1.
      1. The size is the entry's from `fs.info`. For a followed link it
         is the link's own size, not the target's (gap 4), so with
         `follow_links` on, a link to a multi-GB file passes the cap.
      2. The size is read before `fs.readText`, so a file that grows in
         between is read at its new size.
      3. In both cases the backstop is the process memory budget, 64 MiB
         by default (`lsc build --memory`): the run ends rather than
         hangs.
5. Only `file` entries are searched: a link is searched only when
   followed.
6. A file that cannot be read is skipped, unless `strict`.
7. A pattern that does not compile is a `SearchError` whose message gives
   the offset in the pattern as written:
   ``pattern: missing `)` at byte 0``.
8. A file that is not UTF-8 is read with `fs.readTextLossy` (S1-02), so
   each bad sequence becomes U+FFFD, three bytes. Lines stay the file's;
   a column after a bad sequence counts the text's bytes, not the file's.
   `caf\xe9 needle` gives a hit at column 8 with text
   `caf\u{fffd} needle`; rg gives column 6 and prints the raw byte. A
   `.gitignore` is read as bytes through a file handle and decoded the
   same way, with `textLossy()`. Until node has `fs.readBytes`, the
   package reads other files as text, so that it runs on both targets.

## The literal prefilter

1. Before the regex runs, the search takes a literal that every match must
   contain, and skips a file whose text does not contain it, with the
   runtime's native `contains`. This is the main speed-up rg has over a
   plain regex scan.
2. The literal is the longest run of plain characters outside groups and
   classes. `foo\d+bar` gives `foo`; `colou?r` gives `colo`; `ab*cd` gives
   `cd`; `x(abc|d)+yz` gives `yz`; `\.rs$` gives `.rs`; `[[:digit:]]+x`
   gives `x`. Before Nov 5 2026, a POSIX class ended the class at its own
   `]`, so `[[:digit:]]+` took `]` as its literal and skipped every file
   without one.
3. None is taken when the pattern has a top-level `|`, or any flag group
   with `i`, or under `ignore_case`. A fixed pattern is its own literal.
4. The test reads it back as `matcher(pattern, options).literal`.
5. Inside a file, the search jumps from one occurrence of the literal to
   the next with `String.indexOf(literal, from:)`, and runs the regex
   only for a match that starts on that occurrence's line, with L2's
   `findStartingIn(text, lineStart, lineEnd)`. A match that started on an
   earlier line would run onto this one, and matches never span lines;
   one that starts on a later line holds a later occurrence. The regex
   still sees the whole text, so `^`, `$` and `\b` see the lines around
   it. Without a literal, the regex runs over the whole text from the end
   of the last hit, so L2's first-character skip crosses lines.
6. A pattern that is its literal and nothing else (`fn main`, `a\.b`, or
   any `fixed` pattern without a `\n`) skips the regex: the occurrence is
   the match. The test reads it as `matcher(pattern, options).exact`.
7. Newlines are counted only up to each match, eight bytes at a time;
   the NUL test for binary files reads eight bytes at a time too.

## Tests

1. `lib/search/harness/main.lsc`, run by `tests/l4_search.rs` through
   `lsc run`, as `lib/regex` is. The Rust test builds the file tree in a
   temporary directory, symbolic links included, and passes its path. No
   fixture is committed. The program needs that path, so it sits in
   `harness/`, which `lsc test` passes over and build.rs does not embed,
   not in `tests/`, which `lsc test` would run without one. 140 cases:
   1. globs, 70: 59 match cases covering each feature, 5 refused globs
      with offsets, and 6 checks of which matcher a glob compiles to;
   2. the prefilter literal, 27: 20 literals, and 7 checks of which
      patterns are `exact`;
   3. the walk, 26: defaults (gitignore with `!` in the root and in a
      nested `.gitignore`, `/build/` anchored against `src/build`, `tmp/`
      for directories only against a file named `tmp`, `docs/**/draft.md`
      at zero and two levels, `\#hash`, trailing spaces), hidden names,
      gitignore off, depth limits 1 and 4, followed links with a loop and
      a broken link, `fs.read.under` narrowing (a link out of the tree, a
      root outside), strict mode on the loop, the entry cap, include and
      exclude, a file root, a missing root; and, in a tree the program
      makes itself, a `.gitignore` that is a link (to a made-up
      credential file, with and without links followed, or to a plain
      rules file, or in a folder below the root) skipped as git 2.32+ skips
      it, a FIFO named `.gitignore` skipped without blocking, and a regular
      one applied; a regular one with its rule across byte 65,536, past
      64 KiB, or after bytes that are not UTF-8, applied; and a parent's
      `*.txt` still applied below a skipped linked `.gitignore` whose
      `!keep.txt` no longer brings `keep.txt` back. `big-ignore` runs
      under `--memory 16_mib`, from
      `a_gitignore_past_the_memory_budget_is_skipped`: a 24 MiB regular
      `.gitignore` is skipped and the walk goes on;
   4. the search, 17: line numbers and columns, hit text, a CRLF line,
      a latin1 line, `ignore_case`, `fixed`, a bad pattern, line anchors,
      no match across lines, a match that starts on the line before, empty
      matches, `max_count`, binary skip and the NUL after 8 KiB, include,
      `max_file_size`, and followed links under narrowing.
2. `same_hits_as_rg_over_docs`, ignored by default because it needs `rg`
   and reads the repository's changing `docs/`: six patterns, each list
   of `path:line:column` compared with `rg --line-number --column`.
3. `time_over_the_repository`, ignored by default: four timed searches
   beside `rg`.
4. Reproduce: `cargo test --test l4_search -- --nocapture`, and
   `cargo test --test l4_search -- --ignored --nocapture --test-threads 1`.
5. Verification on October 4 2026: `cargo fmt --check`, Clippy on the new
   test with `-D warnings`, and `lsc fmt --check` on every new `.lsc` file
   passed. The package tests `packages`, `node_packages`, `l1_json`,
   `l2_regex` and `l4_search` passed.

## Measurements

1. November 5 2026. The corpus is a copy of this repository at ff0311e6
   with `target/` removed and `git init` run, so that rg reads
   `.gitignore` as the package does: 3,943 files, 28.3 MB. ripgrep 14.1.0
   on the same host. Two hosts:
   1. a CI host: Linux x86-64, Intel Xeon Silver 4216, 64 cores, shared at a
      load average of 42 to 82 during the runs;
   2. a build host: Linux x86-64, 48 cores, shared at a load average of 160 to
      250.
2. Against rg over `docs/`, identical lists of `path:line:column`:

   | pattern | flags | hits |
   | --- | --- | --- |
   | `capability` | | 265 |
   | `fs\.[a-z]+\(` | | 105 |
   | `^## ` | | 698 |
   | `lightscript` | `-i` | 546 |
   | `a.b` | `-F` | 13 |
   | `\d{4}-\d\d-\d\d` | | 105 |

3. The whole corpus: the wall time of each process, compiling left out
   and process start included for both, as the median of rounds that
   take turns, in ms. "Before" is the package at ff0311e6, "after" this
   version. Hit counts matched rg's line counts each time, and both
   versions gave the same hits, byte for byte.

   On the 64-core host, 9 rounds:

   | pattern | hits | before | after | rg | rg `-j1` |
   | --- | --- | --- | --- | --- | --- |
   | `fn main` | 5547 | 1590 | 398 | 27 | 109 |
   | `capabilit(y\|ies)` | 2695 | 1666 | 431 | 24 | 85 |
   | `[A-Z][a-z]+Error\b` | 7843 | 2408 | 542 | 26 | 93 |
   | `zzz[q]qq` | 0 | 761 | 356 | 24 | 77 |

   On the 48-core host, 5 rounds, at d4a11602, before the review's bounds on the
   number of tasks:

   | pattern | hits | before | after | rg | rg `-j1` |
   | --- | --- | --- | --- | --- | --- |
   | `fn main` | 5547 | 1401 | 543 | 61 | 114 |
   | `capabilit(y\|ies)` | 2695 | 1539 | 643 | 56 | 98 |
   | `[A-Z][a-z]+Error\b` | 7843 | 1974 | 701 | 52 | 111 |
   | `zzz[q]qq` | 0 | 966 | 578 | 46 | 88 |

4. Where the time went. `Matcher.lines` alone, on one thread over every
   file's text already read, on the 48-core host, in ms:

   | pattern | before | literal jump | and bounded regex |
   | --- | --- | --- | --- |
   | `[A-Z][a-z]+Error\b` | 917 | 329 | 131 |
   | `capabilit(y\|ies)` | 513 | 78 | 72 |
   | `fs\.[a-z]+\(` | 421 | 297 | 68 |
   | `fn main` | 471 | 66 | 70 |

   So the line search is now a small part. The rest, about 0.36 s on
   the 64-core host even with no match, is the walk and the reads: about 4,300
   `fs.info` calls, 350 `fs.list` calls and 3,943 reads. Running them in
   tasks took the no-match search from 761 to 356 ms on the 64-core host; fusing the
   search into the walk, so that files are read while directories are
   still listed, gained nothing more and was taken out. Each call is a
   hop to the runtime's four I/O threads, behind one scheduler lock, and
   each resolves its path again from `/` (gap 10). That cost is the
   runtime's, and the next step is there.
5. October 4 2026, the Mac mini (Apple M5 Pro, 18 cores), over the 1,741
   files and 13.9 MB the repository had then, measured inside the
   program: 154 to 362 ms for `fn main`, 99 to 109 ms with no match,
   against rg's 44 to 47 ms and 35 to 43 ms.
6. Timings are reported, not asserted.

## Implementation notes

1. Four files.
   1. `glob.lsc`: the glob parser. A glob compiles to one of five fast
      matchers (equal, ends with `*x`, starts with `x*`, `*`, `**`) or to
      an anchored `lsc/regex` pattern. Most gitignore lines take a fast
      matcher.
   2. `ignore.lsc`: gitignore lines to rules, and the last-match-wins
      decision.
   3. `walk.lsc`: the walk. Each directory it enters is walked in a task
      of its own, and the `fs.info` of a directory's names runs eight
      names to a task. Each frame carries its rules and, when links are
      followed, the fingerprints above it. The parts are put back in walk
      order, so the result is that of `walkInOrder`, the walk one entry
      at a time with an explicit stack, which stays as the reference:
      1. the tasks count their visits together in a `WalkBudget`
         service, and stop once the count passes `max_entries`; the same
         service lets at most 64 directories be walked in tasks at once,
         and a directory past that is walked in place, so the tasks alive
         do not grow with the tree; a large directory's `fs.info` calls
         start at most 16 tasks;
      2. a strict error stops its part, and the parts before it in walk
         order are whole, so their visits are the one-by-one walk's;
      3. a strict walk that passes the cap with no error before it walks
         again one entry at a time, to find whether an error or the cap
         comes first.
   4. `search.lsc`: the options, the prefilter literal, the UTF-8 check,
      and the line search. The files are read and searched in tasks of
      16, and their hits put back in walk order; under `strict`, the
      first read error in walk order is the result, as before. The tasks
      start in waves of up to 1024 files and 16 MiB, or one larger file,
      so the text held at once stays near the one file at a time that the
      search held before.
2. Directory names come from `fs.listRaw`, and visible entries are
   inspected with `fs.info`. When gitignore is enabled and the listing
   contains `.gitignore`, the walk attempts `fs.open`; a successful open
   is followed by one `info` of the handle and one `readAt` of that size,
   whose buffer is allocated fallibly (a `.gitignore` too large for the
   memory budget is skipped), then the handle is closed. Following links
   adds `fs.info` calls for directory fingerprints.
3. Fields and locals are snake_case and functions camelCase, by M21.

## Language and runtime gaps

New gaps only. Issues [#283](https://github.com/pacific-pbc/lightscript/issues/283) (range narrowing), [#322](https://github.com/pacific-pbc/lightscript/issues/322) to [#325](https://github.com/pacific-pbc/lightscript/issues/325) (`now ...!`,
`List.clear`, a code-point type, Unicode data) and [#326](https://github.com/pacific-pbc/lightscript/issues/326) (environment,
`PATH`, stderr bytes, single-file imports; `for` over `Bytes` landed in
S1-19) apply here
as they do to `lsc/regex`; [#319](https://github.com/pacific-pbc/lightscript/issues/319) (`fs.info` gives no modification time)
blocks an rg-style `--sort modified`; [#253](https://github.com/pacific-pbc/lightscript/issues/253) (tuple destructuring in `for`)
made the glob-kind table a struct list.

1. Chunked file reads are available through `fs.open` and
   `FileHandle.readAt` on native and node. The search still loads content
   files with `fs.readTextLossy` and limits them using `max_file_size`
   (16 MiB by default, from `fs.info`'s size).
2. Fixed in S1-02: `fs.readText` gives an `IoError` of kind
   `"invalidData"` for a file that is not UTF-8, and `fs.readTextLossy` replaces each bad sequence with
   U+FFFD, on both targets. Before, native `fs.readText` copied the bytes,
   so a `String` could hold bytes that were not UTF-8, and `caf\xe9 needle`
   gave no hit for `needle`, because `\xe9` read as the lead of a
   three-byte sequence and swallowed ` n`. Still wanted:
   `fs.readBytes(path)` on node, so that columns can be the file's, as
   rg's are ("The search" item 8).
3. Fixed since: `FileInfo.device` and `inode` (task 4128), and
   `fs.realPath` and `fs.readLink` (task 1973, native). `fs.walk(dir,
   follow: true)` (S2-01) stops at a link back to a directory it is
   inside by device and inode. Before, link loops were found by
   fingerprint (two directories with the same names, kinds, sizes and
   modes looked like one).
4. Fixed in S2-01: `fs.info(path, follow: true)` is the `FileInfo` of
   what a link leads to, on both targets. Before, a followed link's kind
   came from trying `fs.list` on it, and its size was the link's own, so
   `max_file_size` did not apply to a followed link to a big file.
5. `fs.list` gives names only, so the walk calls `fs.info` once per entry
   to learn its kind. `readdir` already returns the kind (`d_type`) on
   macOS and Linux. S2-01 adds `fs.listInfo(dir) -> List<DirEntry> |
   IoError` and `fs.walk(dir)`, each entry with its `FileInfo`, but builds
   them from `fs.list` and `fs.info`, so they save the code and not the
   `lstat` per entry. Still wanted: a listing from `d_type` alone. It is
   part of the no-match floor in "Measurements".
6. Fixed since: `String.indexOf(needle, from:)`. The search jumps between
   the literal's occurrences and finds each line's end with it.
7. Fixed since: `fs.symlink` and `fs.makeFifo`. The `.gitignore` link
   cases build their own tree with them; the shared tree is still built
   by the Rust harness.
8. `lsc fmt` wraps an `if` with no `else` in parentheses when it is the
   whole body of an outer `if` that has an `else`. The walk tests the
   `List<String>` case first to avoid it.
9. Code on a task's stack can run several times slower depending on where
   a call falls. The same `Matcher.lines` ran up to 4 times slower inside
   the function that ran in each task than when called from a small
   helper, `searchText`. The task stack starts at 8 KiB and grows by
   segments; a hot call that crosses a segment's end pays for the switch
   each time. Workaround: the helper. Wanted: the runtime keeps the
   segment, or starts a task with a larger one.
10. Each `fs` call costs about 22 system calls on Linux: it is handed to
    one of the runtime's four I/O threads, behind the scheduler's one
    lock, and the path is checked again from `/`, a `getcwd`, an
    `fstatat` per component and an `openat` and `close` per parent
    directory. rg makes one `openat`, `getdents64` or `statx` per entry,
    relative to an open directory. Wanted: `openat2` with
    `RESOLVE_NO_SYMLINKS` on Linux for the parent check, or a directory
    handle (`fs.openDir`) that lists, reads and stats relative to it,
    and per-worker I/O. This is the floor of row `zzz[q]qq`.
11. A call with an explicit capability list that leaves out `task`, as
    `search.walk[fs.read.under(dir)](...)`, is refused with
    "`search.walk` needs `task`; `walkCases` does not hold it" even when
    `walkCases` holds `task`. The message should say that the list
    leaves it out.

## Departures from the brief

1. The function is `search.search`, as the brief's signature, in a package
   named `lsc/search`. `import search.{search}` reads as `search(...)`.
2. `column` counts bytes from 1, as `rg --column`, not from 0.
3. gitignore. rg also reads `.ignore`, `.rgignore`, `.git/info/exclude`,
   the global excludes file, and the `.gitignore` files of the parent
   directories up to the repository root, and it applies `.gitignore` only
   inside a git repository. This package reads `.gitignore` files from the
   root down only, in any directory.
4. Binary files. rg also stops a file at a NUL found after the first
   8 KiB. This package checks the first 8 KiB only, as the brief says; a
   later NUL is searched as text (`late.txt` in the test).
5. The search still reads content files in full and skips files over
   `max_file_size`.
6. The walk lists directories as well as files, with `kind`; rg's
   `--files` lists files only.
7. `strict` is an addition: rg prints an error for an unreadable entry and
   goes on, which is the default here.
8. The two tests against `rg` are `#[ignore]`: CI runners may lack `rg`,
   and `docs/` changes with every PR.

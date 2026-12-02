# A2: the diagnostics log

`lsc` records each diagnostic that it emits, and each success that follows
a failure, in a local file. A review of that file shows which errors agents
hit, which names and syntax they guessed from other languages, and what
fixed each failure. The review feeds the language design, the error
messages, the docs and the examples. The log is on by default, and it
holds lines of your source code, with token-like text redacted.
`LSC_DIAGNOSTICS_LOG=off` turns it off.

Design memo, Sep 28 2026: "Log every compiler error and
every failed guess that an agent hits. Review the logs to improve the
language design, the error messages, the docs and the examples, so that
agents one-shot more."

## Takeaways

1. Every error and warning from `lsc check`, `build`, `run`, `ir`, `fmt`,
   `fix` and `catalog` becomes one JSON line in
   `$XDG_STATE_HOME/lightscript/diagnostics.jsonl`, or
   `~/.local/state/lightscript/diagnostics.jsonl`.
2. A success after a failure on the same sources is also a line. It holds
   the failing line before and after the fix: the most useful signal.
3. A failed guess, such as `s.toUpperCase()`, `===` or `let mut`, carries
   the guessed text and, where a table knows it, the language it came
   from.
4. `LSC_DIAGNOSTICS_LOG=off` turns the log off. Any other value is the
   log's path. Nothing goes over the network.
5. `lsc diagnostics summary` prints the top kinds, the top codes, the top
   failed guesses and the failure-to-success pairs, with counts.
6. A log write never fails a compile. A write that fails is silent.

## What is logged

1. The log covers the compile commands `check`, `build`, `run`, `ir`,
   `fmt`, `fix` and `catalog`, and `caps`, `migrate`, `schema` and
   `sources`. It also covers an unknown command, such as
   `lsc compile`, as a failed guess. `lsc pkg` and `lsc diagnostics` are
   not logged.
2. An unknown command keeps its word only if the word matches
   `[a-z][a-z0-9-]{0,19}`. Any other word, which can be a pasted secret,
   gives the message `unknown command` with no word and no guess.
3. One record per diagnostic from the compiler or the checker, that is, a
   rendered `file.lsc:line:col: error:` or `warning:` line:
   1. each error that makes the command fail;
   2. each warning that the command prints, such as a naming warning.
4. The program that `lsc run` starts writes to the terminal directly.
   `lsc` never reads its output, so the program's own errors and data are
   never logged. A run whose program fails still counts as a success of
   the compile.
5. One success record when a command succeeds and the last error record
   for the same sources, in the log's last 64 KiB, has no success after
   it. A success with no failure before it writes nothing.
6. Any other error, such as `cannot read a.lsc`, a linker error or a
   process error, is one record with the kind
   `error with no source position` and no message, file or excerpt. Its
   text can name paths, arguments or other data, so only its `shape` is
   logged: its first line with each backtick span as `` `_` `` and each
   word as `_` unless it is a plain lowercase word of at most 12 letters,
   so `cannot read docs/a.lsc: not found` logs `cannot read _: not found`.
   A short lowercase word in it, such as a bare argument `foo`, is kept. A
   `usage:` error is logged with the message `usage`.

## Completed compile requests

The compiler also appends terminal-only request summaries to `compiles.jsonl`
beside the effective diagnostics file. It is on by default;
`LSC_DIAGNOSTICS_LOG=off` disables diagnostics, both sibling ledgers and
request-ID generation. The ledger reuses the diagnostics writer's permissions and rotation limit. An
explicit diagnostics path named `compiles.jsonl` suppresses the ledger to avoid
mixing schemas. Nothing goes over the network.

One row is a normally completed checker/compiler submission of a source group,
including an accepted compiled-program cache hit, not an invocation, module or
physical parse. Nested build/check/test requests share a root. `check --each`
records child requests, not a dispatcher request; speculative fluent-fix
checks count individually, but rejected diagnostics stay unprinted. Help,
usage and parse-only operations are not compiles. A compiled program's exit
status never changes its compile's result.

Each row has `v:1`, Unix-seconds `time`, opaque `compile_id` and
`root_compile_id`, full carried release `commit` and compiler `code_digest`
(`dev` when unbound), request `kind`, `cache`, `compiler_result` and
`error_rows`. Compiler results are `success`, `error` or `stands_aside`;
`error_rows` counts error rows successfully appended to diagnostics, not
warnings or failed writes. Diagnostic rows emitted for a request carry the
same IDs. Noncompile diagnostics (for example, `lsc check` without sources)
carry `compile_id: null` and `root_compile_id: null`; count these separately,
never as compile exposure or as a compile-error rate numerator. The ledger
adds no argv, source text, paths, target fingerprints or
caller labels. A root is a correlation group, not necessarily a request row.

A cache `hit` is compiled-program reuse; `module_hit`, `module_partial`,
`module_miss` and `module_verify` describe checker module-cache activity, not
whole-program reuse. `off`, `unknown` and `not_hit` do not establish a cold
compile. Parent identity is checked as usual before dispatch; these local
same-user files and environment values are telemetry, not an audit protocol.

This is best effort, not a census. Kills, opt-outs, failed writes and absent or
rotated logs create gaps, and diagnostics and summaries are not an atomic
transaction. Error-rate reads must state the actual terminal-row denominator,
matched host/hour/release windows and unmatched errors separately. Old rows
without IDs have no fabricated compile denominator.

## Request-end fix outcomes

One extra row in the sibling `fix-outcomes.jsonl` ledger ends each existing
compile request on normal completion, including successful requests with no
repair attempt. It joins through `compile_id` and `root_compile_id`.

This ledger has its own schema: `v:1`, Unix-seconds `time`, opaque
`compile_id` and `root_compile_id`, compiler `build` (the diagnostics build
identity), request `kind` (as in `compiles.jsonl`), `fix_gate` (the request's
actual emission policy, with the precedence in record field 19), and `fix_outcome`.
There is no `command`, `caller`, `target` or diagnostic `outcome`: join IDs
to diagnostic rows when those diagnostic attributes are needed.

The outcome is one of
`not_run` (no actual repair pass entered for this request), `cleared`
(a repair pass entered and the following compilation passed), or
`stopped` (a pass entered but the failure was not cleared). Only a
`stopped` record may include `stopping_rule`, an identifier from the
compiled-in rule table, and only when an actual held rule was
observed. Otherwise it is omitted, never parsed from diagnostic text
or guessed. A `not_run` record has `fix_limit: "hit"` where the build
ended its `lsc fix` child at its limit (`LSC_BUILD_FIX_MS`, 300 s
unset) before the child wrote anything, so a capped fix reads apart
from one that never started. This record retains no help, source, argument, path,
label or environment values in its new fields.

The original failed compile ID owns its eventual repair outcome.
Initial diagnostic rows and the existing sibling compile summary
remain immediate; only this extra record waits for the outer
build/check/run/each repair and recheck. Retry IDs have their own
`not_run` records unless they independently enter repair. Run outcomes
depend on compilation, not the user program's exit status. Successful
original children emit `not_run` immediately, even if another child
is repaired.
Calls without an outer repair orchestrator emit the record at their
own scope end, including cache hits. Noncompile commands get no
invented compile ID or compile-outcome record. Explicit `fix` repair
entry is observed for its parent handoff; any existing compile
requests it starts retain their own IDs.

This is best-effort telemetry, not a transactional census: a kill,
failed scratch handoff or retained-log write can leave an outcome
missing. In particular, an unreadable or malformed structured attempt
report after a fix child starts leaves the original outcome absent,
never an absence-derived `not_run`. This exceptional telemetry failure
is not normal exactly-one coverage. Missing is unknown, not `not_run`.
Parent handoffs use
private, bounded scratch metadata (IDs, fixed names and booleans)
removed with the existing child scratch directories; they copy no
diagnostic or environment text. No diagnostic rows are delayed or
backfilled, and no historical repair outcome is reconstructed.

The filename is resolved beside the effective diagnostics path, including
an override. An explicit diagnostics filename `fix-outcomes.jsonl`
suppresses this ledger rather than mixing schemas, just as a filename
`compiles.jsonl` suppresses the compile ledger. All three files use the
same private, ownership-checked, bounded writer and configured size limit,
but rotate independently. Outcomes never consume the diagnostic 64 KiB
failure-history window or accelerate its 8 MiB default rotation. The
whole-facility `LSC_DIAGNOSTICS_LOG=off` switch suppresses retained and
scratch outcome IO. Writes are best effort, not atomic across the files.

## The record

One JSON object per line. Absent values are left out, apart
from `compile_id` and `root_compile_id`, which are `null` on a record that
belongs to no compile request.

1. `v`: the format version, `1`.
2. `time`: Unix seconds.
3. `lsc`: the compiler version, from `Cargo.toml`. Then `build`: the
   compiler that wrote the record. A release carries its commit and
   writes its release id, `lsc-` and the commit's first 8 hex digits, as
   in `lsc-5ed6cf9e`, which the release's manifest
   names with its `sequence`. Any other build writes `dev`. Records from
   before the field have none; tools/diag-families does not split by it
   yet (its `--since-release` is still to land). Only a command that
   writes a record reads its build, so a command that logs nothing pays
   nothing for it. Then `compile_id` and `root_compile_id`: the IDs of the
   compile request the record belongs to (see "Completed compile requests"),
   or `null`.
4. `command`: the subcommand, such as `check`.
5. `caller`: the caller label (see "The caller").
6. `target`: 16 hex digits of the SHA-256 of the named sources' absolute
   paths, one per line. Records with the same `target` are attempts at the
   same program.
7. `outcome`: `error`, `warning`, `ok` or `edit`.
8. `kind`: the message with each backtick span replaced by `` `_` `` and
   each run of digits by `N`, so that
   ``unknown method `toUpperCase` for `String` `` is
   ``unknown method `_` for `_` ``. Most diagnostics have no code, and
   the kind stands in for one.
9. `code`: on an error record whose diagnostic carries a code, the code,
   as `leading-dot` (see "Codes"). Absent on every other record. The
   format version stays `1`: a reader that does not know `code` skips it.
10. `message`: the message, redacted (see "Privacy"), at most 400 bytes.
11. `file`: the absolute path of the diagnostic's file.
12. `line` and `col`: the position, 1-based, within `file`.
13. `source_sha256`: the SHA-256 of `file`'s bytes when the record is
    written.
14. `excerpt`: `{"line": n, "text": [...]}`, the diagnostic's line with one
    line before and after, `n` being the first. Each line is redacted,
    then cut at 160 bytes.
15. `shape`: on an error with no source position only, its masked first
    line (see "What is logged", item 6).
16. `guess`: for a failed guess, `{"kind": ..., "text": ..., "from": ...}`
    (see "Failed guesses").
17. On an `ok` record only, `fixed`: the error that this success follows,
    with its `kind`, `message`, `file`, `line`, `before` (its line then)
    and `after` (the same line now), and `attempts`, the number of error
    records for the target since its last success. An `ok` record has no
    top-level `kind`, `message`, `file`, `line`, `col` or `excerpt`.
    `after` is read only from a `.lsc` file that the current command
    names, never from a path read from the log. If the error's file is
    not one of them, such as a file inside a named directory, `after` is
    left out.
18. On an `edit` record only, one for each edit `lsc fix --saturate`
    writes: `rule`, the rule
    that wrote it; `file`, the file's absolute path; `line`, its line
    there; `commit`, the commit of the git checkout that holds the file
    (left out where none reads); and `written`, the text written,
    redacted and cut as an excerpt line is. A later read follows each
    line from that commit to see whether its author changed the mode. An
    `edit` record has no `kind`, `message`, `col` or `excerpt`, and the
    success and summary reads pass over it but for its count.

19. `fix_gate`: the automatic-fix policy at row emission, one of `on`,
    `off_lsc_fix`, `off_ci` or `off_flag`. The explicit `--no-fix` flag
    wins; next `LSC_FIX=off` wins over CI; `LSC_FIX=on` overrides CI;
    otherwise CI and our runners disable automatic fixes. Where the fix would
    otherwise be `on`, a `.lsc-no-autofix` marker over the sources turns it
    off and records `off_flag`. These are
    derived enum names, not environment values. This field does not say
    a repair was attempted: whether one ran for that request, and
    whether it cleared the failure, is the `fix_outcome` (`not_run`,
    `cleared` or `stopped`) of the row with the same `compile_id` in the
    sibling `fix-outcomes.jsonl`, as no diagnostic row waits for the
    repair. The failed request a repair answers owns its outcome; a
    retry or recheck under the same command has its own row, `not_run`
    unless it entered repair itself, so whether any repair ran for the
    whole command is read from every row with the same `root_compile_id`
    (see "Request-end fix outcomes"). Compiler children observe their own policy:
    children given `LSC_FIX=off` record `off_lsc_fix`, even where their
    parent will repair the source after they finish.
20. On a positioned error or warning whose constructed diagnostic was
    observed, `fix_offered`: a JSON boolean, true when that diagnostic's
    rendered `help:` offers a backticked `lsc fix` command (including an
    explicitly offered mode such as `--saturate`), false when the
    observed help does not. A mention that leaves the choice to the
    caller, cannot make the edit, or only describes a past rename is
    not an offer. Message and source mentions do not count. This includes
    diagnostics constructed and held for a possible automatic fix, even
    if later suppressed; it is not proof a person saw it. Reruns use
    transformed post-fix help. Unobserved and unpositioned diagnostics
    omit it rather than guess false. Raw native-build diagnostic paths
    without a constructed-help observation are likewise unknown. `ok` and
    `edit` records omit it. Historical missing fields remain unknown; format
    version stays `1`. Existing `fix_flag` (including `saturate`) is
    unchanged.

## Failed guesses

1. A failed guess is a diagnostic about a thing that does not exist in
   LightScript. The compiler tags it from the message:
   1. `method`: ``unknown method `X` for `T` ``;
   2. `name`: ``unknown name `X` ``, and `function`: ``unknown function `X` ``;
   3. `type`: ``unknown type `X` ``;
   4. `field`: ``` `T` has no field `X` ```;
   5. `import`: ``` `import a/b` names no module ```;
   6. `keyword`: ``expected `fn`, found `X` ``;
   7. `command`: an unknown `lsc` subcommand;
   8. `unknown`: another ``unknown ... `X` `` message, such as an unknown
      capability.
2. The compiler also scans the diagnostic's line, without its string
   literals and its `//` comment, for syntax from other languages. A
   match is a `syntax` guess:
   1. `===`, `!==`, `console.log`, and the words `function`, `var` and
      `const`: javascript;
   2. `let mut`, `&mut`, `println!` and `::`: rust;
   3. the words `def`, `None`, `True` and `False`: python;
   4. `&&`, `||` and `++`: c-family;
   5. the words `func` and `nil`: go.
3. A pattern counts only when the diagnostic is a lexer or parser error
   (its message starts with `expected` or `unexpected`), or when the
   message names the pattern's keyword, such as `mut` for `let mut`. So a
   line that holds `||` and fails a type check is not tagged. A syntax
   match takes precedence over a message match, because it names the
   cause.
4. `from` is set only where a fixed table in `compiler/lsc/diag_log.lsc` names the
   language: the syntax table above, and tables of foreign method, name
   and type names, such as `toUpperCase` (javascript), `to_uppercase`
   (rust), `startswith` (python), `Vec` (rust) and `None` (python).
   Otherwise `from` is absent. The compiler does not guess beyond the
   tables.

## Codes

1. A code names a family of mistakes whose messages differ, so that the
   log counts the family as one, where `kind` would split it. The
   rendered error line never shows the code; only the record does.
2. The compiler gives a diagnostic its code where it builds it
   (`Diagnostic::with_code` in `src/diag.rs`, `leadingDotted` in
   `compiler/lsc/lexer.lsc`), never by matching the message's words.
   `src/diag.rs` lists the codes (`CODES`).
3. `leading-dot`: a `.` that starts
   a line, or a case value `.name`, that resolves to nothing, or to
   another meaning than its line suggests. Its diagnostics are:
   1. an item line, `.name` or `.name(...)`, in no block whose function
      gives it a receiver (``` `.name` needs a block whose function gives
      it a receiver ```, ``a `.` item needs a block whose function gives
      it a receiver``), and an item line used as a value (`ITEM_VALUE`
      in `src/parser.rs`);
   2. a case value `.name` that names no case of the type expected
      (``` `T` has no case `.name` ```), one that names a case where the
      type expected has no cases, or where no type with cases is
      expected, and one that names a case of two of the types expected
      (`so it could be either`). The same error for a qualified case,
      `Type.name`, has no code: its type is written;
   3. a `.name` that could be a case or an accessor, and an accessor
      `.name`, a closure of one argument, where a closure of another
      number of arguments is expected;
   4. a line inside brackets that starts with `.` and reads a field of
      the case on the line before it (`reads a field of the case before
      it`, ``reads a field of `.first` ``);
   5. `unexpected indent` at a line that starts with `.`, and the error
      at a line that starts with `.await` or `.then`
      (``` `.await` needs a value before it ```).
4. The Rust lsc records codes on every command it logs. lsc records them on
   `check` and `build`; its `fix`, `migrate` and `schema` records carry
   none yet (a follow-up).

## Where the log lives

1. `LSC_DIAGNOSTICS_LOG`:
   1. `off`: no log, and no file is read or written;
   2. another non-empty value: the log's path;
   3. unset or empty: the default path.
2. The default path, on Linux and macOS alike:
   1. `$XDG_STATE_HOME/lightscript/diagnostics.jsonl`, when
      `XDG_STATE_HOME` is an absolute path;
   2. otherwise `$HOME/.local/state/lightscript/diagnostics.jsonl`;
   3. with no `HOME`, no log.
   macOS follows XDG here, not `~/Library/Application Support`: one path
   on every machine is easier for agents and scripts to find.
   `lsc diagnostics path` prints the path in use.
3. The directory is created with mode 0700 and the file with mode 0600.
4. The log's directory must be a real directory, not a symlink, owned by
   the user:
   1. a wider mode on the default directory is corrected to 0700;
   2. a wider mode on the directory of an `LSC_DIAGNOSTICS_LOG` path is
      refused, and the directory is left alone. So give an override its
      own directory, and let `lsc` create it.
5. The log file must be a regular file owned by the user. `lsc` opens it
   with `O_NOFOLLOW` and `O_NONBLOCK`, and checks after the open that it
   is the same regular file. A symlink, a directory or a FIFO at the path
   is refused. A wider mode on an existing file is corrected to 0600. On
   a platform with no known `O_NOFOLLOW` value, the log is off.
6. Rotation: before a write, a log at or past 8 MiB is renamed to
   `<path>.1`, replacing an older `<path>.1`. So the log holds at most
   16 MiB. `LSC_DIAGNOSTICS_LOG_MAX_BYTES` sets the limit, for tests. If
   `<path>.1` exists and is not a regular file owned by the user, such as
   a symlink, `lsc` does not rotate and does not write. An empty log
   accepts the next write even when LSC_DIAGNOSTICS_LOG_MAX_BYTES=0;
   rotation requires a nonempty log.
7. The log never leaves the machine. `lsc` opens no socket for it.

## Privacy

1. The log holds lines of source code. Excerpts, messages and the
   `before` and `after` lines are source text, which may hold a secret,
   such as a key in a string literal. The bounds: three lines of 160 bytes
   per excerpt, two lines in `fixed`, and 400 bytes per message.
2. Before a line or a message is written, each token-like run becomes
   `[redacted]`. A token-like run is 24 or more characters of
   `A-Z a-z 0-9 + / = _ -` with at least one digit: the shape of a
   base64 or hex secret or an `sk-...` key. A long identifier with no
   digit is kept. Redaction is a heuristic: a short password, or a secret
   with no digit, is not caught.
3. The program that `lsc run` starts, and unknown command words that are
   not short lowercase words, are not logged as text. An error with no
   source position logs only its masked `shape`, in which a plain
   lowercase word of at most 12 letters is kept, so a short lowercase
   argument can appear (see "What is logged").
4. The file is private to its user (mode 0600), but it is plain text.
   Before a person shares a log, or a summary, they must read it. Commit
   neither to a repository. `LSC_DIAGNOSTICS_LOG=off` turns the log off.
5. The caller label is the only environment value retained. `fix_gate`
   reduces the already evaluated automatic-fix gates to a closed enum;
   it retains no variable value. `fix_offered` retains only a boolean,
   never the help used to compute it.

The diagnostics summary reads only diagnostics, not either sibling ledger.
Its diagnostic counts, caller groups and failure-retention window are unchanged.

## The caller

1. `caller` is one of:
   1. the value of `LSC_AGENT`, cut to 32 of `a-z 0-9 - _ .`, lowercased,
      when set;
   2. `claude-code`, when `CLAUDECODE` or `CLAUDE_CODE_ENTRYPOINT` is set;
   3. `clip`, when `CLIP_SESSION_ID` is set: a command from an agent
      harness that sets that variable on every call its model makes. Only
      whether it is set is read, never its value;
   4. `unknown` otherwise: a person, or a tool that does not say.
2. Only this label is logged as an environment value. No other variable,
   value or path from the environment is written; the derived closed
   `fix_gate` enum above contains no environment value.

## Writes

1. Each command submits its records through one nonempty `fs.appendText`
   call on an `O_APPEND` file. Short writes are retried, so concurrent
   records can interleave between retries, although append writes do not
   overwrite existing bytes. A record is at most about 2 KiB.
2. Every failure to create the directory, rotate, open or write is
   ignored, with no message. The command's output and exit status are the
   same with the log on, off, or unwritable.
3. The log is written after the command's work, once per command. A
   success reads at most the log's last 64 KiB. Neither step changes a
   compile's time measurably.
4. lsc rotates under the record lock of `<path>.lock`, a file it makes
   beside the log with mode 0644 reduced by the process umask, and looks
   at the log's size again once it holds the lock
   (compiler/lsc/diag_log.lsc, `diagRotate`). So two lsc processes
   that both find the log full rotate it once: the second finds the
   first's new, short log below the limit and leaves it, rather than
   renaming it over the full `<path>.1`. Where the lock can't be had (a
   FIFO or anything but a regular file at `<path>.lock`, which the
   nonblocking open refuses, or a lock held for half a second), the
   rotation goes on unlocked, as before. The Rust lsc and an older lsc
   take no lock, so a rotation of theirs at the same moment can still
   replace the older `<path>.1`; the log is for review, not for audit,
   so that is accepted.

## `lsc diagnostics`

1. `lsc diagnostics path`: prints the log's path, or `off`.
2. `lsc diagnostics summary [--top <n>]`: reads `<path>.1` then `<path>`,
   skips lines that do not parse, and prints:
   1. a header: the records, the errors, warnings and successes, and the
      records from each caller;
   2. `kinds`: the top `n` kinds of error and warning (10 by default),
      each with its count;
   3. `codes`: the top `n` codes (see "Codes"), each with its error
      records, their share of all the error records, and the number of
      distinct `target`s, that is programs, they came from, as
      `     3  leading-dot  25.0% of 12 errors, 2 targets`;
   4. `guesses`: the top `n` failed guesses, as `kind text (from)`, with
      counts;
   5. `fixes`: per kind of the error fixed, the count, and up to three
      examples of `before` and `after` lines.
3. The summary reads the log only. It is for a person or an agent that
   reviews the log on the same machine.

## Tests

1. Integration tests in `tests/a2_diagnostics_log.rs`. Each sets
   `LSC_DIAGNOSTICS_LOG`, or a stand-in `HOME`, to a path under
   `CARGO_TARGET_TMPDIR`, so no test touches the home directory.
2. `.cargo/config.toml` sets `LSC_DIAGNOSTICS_LOG=off` for every process
   that cargo runs, so the other tests write no log. A test that sets the
   variable itself overrides it.
3. Cases:
   1. an error record has every field, the right hash and a bounded
      excerpt;
   2. `toUpperCase`, `===`, `let mut`, `&&`, `function`, an unknown import
      and an unknown command each give the expected `guess`;
   3. a failure then a success gives one `ok` record, with `before`,
      `after` and `attempts`; a second success writes nothing more to the
      diagnostics log;
   4. warnings are logged and the command still succeeds;
   5. `off`, and an unwritable path, leave the output and exit status
      unchanged;
   6. the file mode is 0600 and the directory mode is 0700;
   7. rotation at a small `LSC_DIAGNOSTICS_LOG_MAX_BYTES`;
   8. the caller label from `LSC_AGENT`, from `CLAUDECODE` and from
      `CLIP_SESSION_ID`, `LSC_AGENT` winning over both and `claude-code`
      over `clip`, and no other environment value in the file;
   9. twenty concurrent `lsc check` processes give twenty whole lines;
   10. `lsc diagnostics summary` counts kinds, codes, guesses and fixes;
   11. a token in a string literal and in a comment is `[redacted]` in the
       excerpt, `before` and `after`, and absent from the file;
   12. an unknown command that is not a short lowercase word logs only
       `unknown command`;
   13. an error with no source position logs only its masked `shape`, in
       which no secret-shaped token appears, and a program that `lsc run`
       starts logs no text of its own;
   14. a symlink or a directory at the log path, and a symlink at `.1`,
       are refused, and the symlink's target is unchanged;
   15. a wider file mode is corrected; an override directory wider than
       0700 is refused; the default directory is corrected to 0700;
   16. a planted error record that points at another file does not make
       `lsc` read that file;
   17. each `leading-dot` diagnostic logs `code: leading-dot`, and an
       unrelated error and the error for a qualified `Type.name` case
       log no code.
   `tests/compiler_lsc_diag_log.rs` runs lsc and checks its records,
   codes and summary, its redaction, and whole lines from concurrent
   writers, an unlocked appender's included. Its `rotation_lock` cases
   (Linux) hold a full log's rotation lock from the test process: lsc
   waits for it and, given it, leaves a log another writer rotated
   meanwhile; a lock held past half a second lets the rotation go on
   unlocked; a FIFO at `<path>.lock` does not hang the command.
4. Unit tests in `compiler/lsc/diag_log.test.lsc` cover the writer: a
   rotation under the lock leaves a log another writer rotated, a record
   appended by path is kept, the lock is released, an empty log at a limit
   of 0 keeps `.1`, a wider mode is corrected, and the owner's write-only
   log or write-and-search folder is written. Kinds, syntax guesses,
   positions, redaction and command words are tested end to end, in
   `tests/a2_diagnostics_log.rs` (item 3's cases 1, 2 and 10 to 13);
   `tests/compiler_lsc_diag_log.rs` checks lsc's summary of kinds and
   guesses and its redaction.

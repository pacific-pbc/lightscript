# Read-only compiler queries

`lsc query` answers questions from the frontend's checked symbol index. It
loads, parses, links and typechecks source, but does not generate code, execute
the queried program, contact the network, run a daemon or write files under the
root. `--read-only`, `--no-daemon` and `--offline` are enabled by default; spelling
them explicitly has the same effect.

```
lsc query def --root . --json --at src/main.lsc:12:7
lsc query def --root . --json --symbol geometry.Point --entry app
lsc query refs --root . --json --symbol geometry.Point --entry app --limit 20
lsc query type --root . --json --at src/main.lsc:12:7
lsc query outline --root . --json --file src/main.lsc
lsc query symbols --root . --json --query Point --entry app --limit 20
```

`def` and `refs` take exactly one of `--at` or `--symbol`; `type` takes `--at`;
`outline` takes `--file`; `symbols` takes `--query`. An empty substring matches
all symbols. `--entry` selects the package, directory or standalone source to
check. Without it, a file selector searches upward for the nearest
`package.lsc`, stopping at `--root`, a checkout boundary, or a nearer legacy
`deps.lsc` scope; a standalone file without a package is checked as a standalone
program. The selected root's test files are included in directory queries, but
never executed. A symbol-only query defaults to the root.
`--help` and `-h` show the command's usage.

The root itself may be absolute. Every file selector and entry is relative to
it; absolute paths, `..` components and symlinks escaping it are rejected.
Returned paths are relative to the root. Lines and columns are one-based.
Columns count Unicode scalar values, exactly as `str.chars()` does—not UTF-8
bytes, UTF-16 code units, grapheme clusters or display cells. Every position
range is half-open: its start is included and its end is excluded. A name's
`end_col` therefore points just after its last scalar, not at the next token.

## JSON contract

Success is one JSON object on stdout with `ok: true`:

- `def`: `symbol`, `kind`, and `def` with `file`, `line`, `col`, `end_line`,
  `end_col`, `signature`, `doc`.
- `refs`: the same definition fields, plus `refs`, `total`, `truncated`. Each
  reference has the position fields and a `role`: `decl`, `call`, `method`,
  `type`, `field` or `ref`. `--limit` is 1 through 200; `total` is the full count,
  not the returned count.
- `type`: `expr_kind`, `type`, `waits`, and optional `symbol`, `signature`, `doc`.
  Optional metadata is consistently `null` when it is unavailable. `waits` is always a list;
  it contains shown awaited-function names, with `task` as the fallback for an
  unnamed wait, and is empty when no wait is associated with the expression.
- `outline`: `file` and `items`; each item has `name`, `symbol`, `kind`, `line`,
  `col`, `signature`, `exported`. Private declarations are included.
- `symbols`: `items`, `total`, `truncated`; items have `name`, `symbol`, `kind`,
  `file`, `line`, `col`, `signature`. `--limit` is 1 through 100.

Symbol paths use module names and dots, such as `geometry.Point.value` for a
field. A short name is accepted only when it resolves uniquely. An ambiguous
name produces candidates; use a qualified name or a source position to select
one. Kinds reuse the compiler index's names, including `function`, `struct`,
`type`, `interface`, `service`, `method`, `field`, `case`, and qualified member
kinds such as `interface method`. Local bindings and parameters are selected
by `--at`, with `kind: "local"`; their `symbol` is the binding name and their
definition position distinguishes shadowed bindings. Local references use the
same checked binding ownership as the compiler's rename tool.

Failure exits nonzero and, with `--json`, writes one deterministic JSON object
on stdout:

```json
{"ok":false,"error":"description","code":"not_found","candidates":[]}
```

Codes are `not_found`, `ambiguous`, `parse_error`, `type_error`, `outside_root`
and `usage`. Every failure includes a `candidates` list, empty except for ambiguity. Each
ambiguity candidate has `symbol` and the same position fields as a reference. Parse/type failures
are returned rather than triggering a build or running the source. Result
ordering follows the compiler's stable symbol-index order; limits preserve the
full count and set `truncated` only when results were omitted. The agreed list
bounds keep individual review-tool replies small; they are not a claim that a
truncated list is complete. This slice has no pagination, so callers must retain
`total` and `truncated` and surface incomplete results rather than hiding them.

## Warm persistent mode

```
lsc query --stdio --root . --read-only --no-daemon --offline
lsc query --stdio --root . --entry app --json
```

`--stdio` keeps a frontend-only process alive on stdin/stdout. It has the same
read-only, offline and root-confinement boundary as single-request mode; it
never builds or executes the queried source and creates no root-local cache.
`--json` is accepted but not required in this mode. `--entry` supplies a default
entry for requests that do not specify one. Startup accepts only `--stdio`,
`--root`, `--entry`, `--json`, `--read-only`, `--no-daemon` and `--offline`;
selectors and limits belong in requests. `--help` or `-h` prints usage and exits
0 without requiring a root. Duplicate `--stdio`, disallowed flags and invalid
roots produce a startup error and exit 1 before reading requests.

Send one UTF-8 JSON object per line, up to 1 MiB per line. Invalid UTF-8 and
oversized lines receive `invalid_json` and do not end the session. Blank lines are ignored. Every nonblank line
gets exactly one single-line JSON response followed by a newline, written
immediately through unbuffered standard output; stdout contains no banners or
warnings. EOF exits successfully,
including an empty input stream. A complete final JSON line is accepted even
without a final newline.

```json
{"id":"find-answer","op":"def","symbol":"geometry.answer","entry":"app"}
{"id":2,"op":"refs","symbol":"geometry.answer","entry":"app","limit":50}
{"id":3,"op":"type","at":"app/main.lsc:12:7"}
{"id":4,"op":"outline","file":"app/main.lsc"}
{"id":5,"op":"symbols","query":"Point","entry":"app","limit":50}
```

Request fields are `op`, `at`, `symbol`, `entry`, `file`, `query`, `limit`, and
optional `id`. Selector names, combinations and limits match the CLI above;
`limit` must be a JSON integer, not a string. JSON strings are literal values,
including `--`-prefixed queries and file names; they are not CLI flag tokens. `outline` discovers the checked
program from `file`, so it accepts no per-request `entry` and ignores a session
default entry, just as single-request `outline` accepts no `--entry`.

Response payloads are the same as in single-request mode, with `id` added when
it was supplied. IDs may be any JSON value: strings, numbers, booleans, null,
arrays or objects. They are echoed without conversion on both successful and
failed requests; an absent ID is omitted. Malformed JSON cannot supply a usable
ID. Invalid JSON, an invalid operation or parameters, and frontend/query errors
produce `ok: false` responses with `error`, `code`, and `candidates`, rather than
terminating the session. A caller can send a valid request immediately after a
bad one.

The process caches at most four checked frontend contexts using least-recently
used eviction, keyed by the resolved entry/package selection. Requests against
an already cached context reuse the loaded, parsed, linked and typechecked
program and symbol index; changing only the operation, selector or limit does
not redo frontend checking when the selected context is unchanged. The cache
is in memory only, not a daemon or a disk cache.

**Snapshot semantics:** this mode is intended for immutable review workspaces.
It does not refresh cached frontend contexts after source, manifest or dependency
changes. Path and confinement checks still run; they are not a freshness check.
After editing any source, manifest, dependency or symlink, restart the process
to obtain a coherent new snapshot. Evicted entries are loaded again on demand. Callers must not treat a
long-lived session as a watcher for a mutable workspace.

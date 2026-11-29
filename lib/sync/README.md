# lsc/sync

Local-first sync of records: a pure planner that compares a base (what
the last run agreed) with a complete read of each side and says what to
send, what to write locally, and what a person must settle. Nothing is
ever deleted by inference and nothing is sent blind.

It is Note's directory-sync record planner (its record section) with
the Notion parts left in the provider. Every state, conflict and loss
reports the exact line that tool prints.

## The seam

```text
import lsc/sync

p = sync.plan(rules, base, local, ready.remote)!
for op in p.ops: ...          // sync.Op: Settle, Create, Adopt, Push, Pull,
                              // AcceptBase, Archive, Move, SyncBody
p.stateLines()                // "record:rec-3 missing_local", ...
p.conflictLines()             // "record:rec-1:status", ...
p.lossLines()                 // "lossy_remote_value:record:rec-1:title", ...
```

- `plan(rules, base, local, remote) -> Plan | SyncError` is pure and holds
  no capability. An incomplete read plans nothing.
- `Rules`: the merged fields, each with its rule and normal form, the
  identity key, and `absent_is_empty` for a remote with no absent value
  (Notion). The model's `@sync(merge: ...)` will write this table; until
  then the caller does.
- `LocalSnapshot` is the caller's store read into data: records by id,
  ids claimed twice (`duplicates`), and per record the marks only the
  store knows (`invalid`, `unsendable`, `body_problem`, `archived`).
- `RemoteSnapshot` is one complete read: records with their remote id,
  our id and status (`archived`, `no_access`, `lossy` fields), plus the
  field marks (`BlockedField`, `Retyped`) and any `Blocked` state the
  provider's `prepare` set.
- `Base`: the agreed values and remote id per record, and the unsettled
  record intents (`Intent`). The next plan (one no `Blocked` state
  stops) settles each one its read decides with a `Settle` op: a push or archive always, a create when the
  read finds it and the record is adopted (before its `Adopt`), proves it
  absent (before the new `Create`) or its record is gone. `Intent` in
  types.lsc lists the creates that stay open.
- `Intent.at_ms`: when the request was sent (ms), 0 when the store kept
  none. A plan that would settle an unanswered create by absence (its
  `Create` again, or its `Settle` with state `ambiguous_create_absent_*`)
  must wait until that request can no longer land: `settleRefusal(base,
  plan, read_ms, settle_ms, ask)` gives the refusal to stop on, or null.
  With no send time it refuses any plan that settles one by absence,
  naming `ask`, the program's way to settle it by hand. `plan` itself
  doesn't wait: a program calls `settleRefusal` before it applies a plan. For example, a create sent at
  `at_ms` 1000, proved absent by a read started at 31000, with
  `settle_ms` 60000:

  ```
  settleRefusal(base, p, 31000, 60000, "stop and ask the app's owner")
  // "too_soon:record:rec-003: an unanswered create may still land; rerun in 31 s; nothing sent"
  ```

  At `read_ms` 61000 it gives null and the plan may be applied.
  The refusal names the record `record:<id>`, as that tool prints it.
- `Remote<P>` (`read`, `prepare`, `send` giving an `Answer`: `Accepted`,
  `Refused` or `NoAnswer`) and `BaseStore<S>` (`lock`, `load`, `save`)
  are interfaces a program implements: the library owns no vendor and no
  file. The provider plans its containers and schema in `prepare`, in
  its own op type.

## v1 scope

- Rules `ThreeWay` (default) and `ReadOnly`; marks `BlockedField` and
  `Retyped{previous}`. `local_wins`, `remote_wins`, `set` and `body` land
  with the first model that declares them.
- A record with no base whose id the remote holds is adopted from its
  create intent, or with no intent once every compared field agrees.
- Bodies: by default never pushed (`unsupported_body_push`). Under
  `Rules.body: MergedBody()` (one side is an OT server, NoteDB), a body
  whose digest changed on either side is a `SyncBody` op the program
  merges through that server, never a conflict or a loss. First user:
  `notedb notion` (a notes program's bridge), Manager Chat's notes as
  Notion pages.
- Intents stay the program's (step A); step B moves them onto
  `lsc/outbox`.

```
lsc test lib/sync
lsc test --target node lib/sync
```

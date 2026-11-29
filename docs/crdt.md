# L2: the `lsc/crdt` package

Status: team-tentative (Sep 28 2026: "you can always chug along with
tentative design decisions"). The API and the binary format can change
until a second user depends on them.

A CRDT library written in LightScript, as a package in `lib/crdt/`: a
last-writer-wins (LWW) map, a Fugue sequence, and a replica that applies
and merges op logs. The convergence test vectors and their oracle
(`tests/crdt_vectors.rs`, over the reference LWW map, Fugue and RGA in
`tests/crdt/reference.rs`) are in [crdt-vectors.md](crdt-vectors.md).
This package passes all 15 vectors.

1. The sequence is Fugue, not RGA. Fugue does not interleave two words
   typed backward at one place (crdt-vectors.md, "Where Fugue and RGA
   differ").
2. Out-of-order ops are buffered, up to a bound per replica and a total
   bound. An op past a bound gets the outcome `Refused`, and the merge
   goes on. Malformed ops are refused with a `CrdtError`. An op that names a map op as a
   sequence origin or target is rejected, with every op that waits on it,
   and the result is the same in every delivery order.
3. A value is a `String` that holds its own canonical JSON text (RFC
   8785 JCS). `validate` parses it and refuses any other text (Scope item
   2.9). The map and the sequence never read it.
4. `encode` and `decode` give a compact binary op log, built on N3 `Bytes`.
5. Replica names, and `key`/`value` sizes, follow the signed CRDT op
   rules of the reference implementation (the separate project lib/crdt's
   signed-op rules come from; the commits this doc cites for it,
   `4cc320be` and `44a9777e`, are that project's, and it is not the
   oracle's reference code in `tests/crdt/reference.rs`), and the
   package computes the same `op_hash` that format defines: RFC 8785 JCS
   of the op, then SHA-256, in lowercase hex (see "Canonical text and
   hash" below). This package implements that op format's validation and
   hashing, and, in "Forks and proofs" below, fork detection, fork
   resolution, the cut, the op-log rebuild and the high-water counter,
   with proofs taken as data the caller verified. It does not implement
   the signing envelope ("Before untrusted peers" below).

## Scope

1. The package: `lib/crdt/package.lsc`, name `lsc/crdt`, version `0.2.0`,
   no capabilities, two dependencies: `lsc/sha256` (`lib/sha256`), for
   `opHash` ("Canonical text and hash" item 7), and `lsc/json`
   (`lib/json`), for the canonical-value check of item 2.9. Code imports
   it as `crdt`.
2. Ids and ops (`id.lsc`).
   1. `crdt.Id(counter: int, replica: String)`, a Lamport timestamp. It
      implements `Key` and `Order`. The derived `compare` orders by
      `counter`, then by `replica` as UTF-8 bytes, as the vectors require.
   2. A valid counter is 1 to 2^53 - 1. `crdt.maxCounter()` gives the
      upper bound. `crdt.validCounter(n)` tests it.
   3. `crdt.idText(id)` gives `"<counter>@<replica>"`, for messages.
   4. The four ops are structs, and `crdt.Op` is their union:
      1. `MapSet(id, key: String, value: String)`;
      2. `MapDelete(id, key: String)`;
      3. `SeqInsert(id, left: Id | null, right: Id | null, value: String)`;
      4. `SeqDelete(id, target: Id)`.
   5. `crdt.opId(op)` gives the id of any op.
   6. `crdt.CrdtError(message: String)` is the one error type.
   7. A replica name must match `[a-z0-9-]{1,64}`, the signed-op rule of
      the reference implementation.
      `crdt.validReplica(name)` tests it. `validate`, `decode` and
      `nextId` give a `CrdtError` for a name that fails this, whether it
      is the op's own id or a `left`, `right` or `target` origin. Every
      valid name is ASCII, so the UTF-8 byte order item 2.1 uses to
      compare ids agrees with RFC 8785's UTF-16 code-unit order on these
      names; a case that needs the two orders to disagree only arises
      inside a `value`, which is JCS content, not a replica name
      (crdt-vectors.md, "The cases").
   8. A map `key` is at most `crdt.maxKeyBytes()` (1,024) UTF-8 bytes. A
      `value` on `map.set` or `seq.insert` is at most
      `crdt.maxValueBytes()` (65,536) bytes of its canonical (JCS) text.
      `validate` gives a `CrdtError` over either bound.
   9. A `value` must be its own canonical JSON text. `validate` parses it
      with `json.parseStrict` (so a key named twice is refused), runs
      `json.jcs` over the parse, and gives a `CrdtError` when the parse
      fails, JCS fails (a fraction, or an integer outside the safe
      range), or the JCS text differs from the input. So `x`, `{"b":1,"a":2}`,
      `[1, 2]`, `1.5` and `"\u001B"` are refused; `"x"`, `{"a":2,"b":1}`,
      `[1,2]`, `1`, `null` and `"\u001b"` pass. `opCanonical` splices the
      value into the hashed text unchanged ("Canonical text and hash" item
      3), so without this check one op could carry two hashes for one
      value, and a peer could send a value no one else can re-hash.
3. The LWW map (`map.lsc`).
   1. `mut m = crdt.LwwMap()` gives a `LastWriterMap`.
   2. `now m.set(id, key, value) -> bool` and `now m.delete(id, key) ->
      bool` store the write if its id is greater than the key's current
      id, or, for one id, its `op_hash` is lower than the current write's
      (the signed-op rules order LWW writes by id, and, for one id, by
      hash, the lowest first). They return
      `true` if the write won.
   3. A delete keeps its id as a tombstone. A delete of an unseen key is
      a tombstone too.
   4. Reads: `m.get(key) -> String | null`, `m.has(key) -> bool`,
      `m.keys()` (live keys in byte order), and `m.state() -> Map<String,
      String>` (live keys only).
   5. The map does not check causality. Any order of the same writes gives
      the same state, including two writes that share one id: unlike a
      plain id comparison, comparing by hash on a tie does not depend on
      which arrives first. The old rule this replaces compared ids alone
      and dropped a second version as a `Duplicate`, so a device that
      applied a loser first kept it.
   6. The hash tie-break computes `crdt.opHash` only when two writes share
      one id, the uncommon case: distinct ids never hash. It rebuilds each
      side's op (`map.set` from the entry's stored `value`, or `map.delete`
      with none) to hash, rather than storing a hash on every entry.
      `op_hash` is lowercase hex of one fixed length (64), so comparing two
      hashes as bytes and comparing them as text agree; `mapWrite` compares the
      `String`s directly.
   7. This is `map.lsc`'s own tie-break rule. `CrdtDoc` never applies two
      versions of one id to the map: a second version with different
      bytes is a fork, and the map only ever gets the resolution's winner
      ("Forks and proofs" item 4.4). The tie-break still holds for a
      caller that applies both directly through `mapWrite`/`m.set`/
      `m.delete`, as `hashTieBreakCases` does, and it agrees with the
      `MapWinner` rule: the lower hash wins either way.
4. The Fugue sequence (`fugue.lsc`).
   1. `mut s = crdt.Fugue()` gives a `FugueSeq`.
   2. `now s.insert(id, left, right, value) -> bool | CrdtError`.
      1. It returns `false` for an id already in the sequence, and
         changes nothing.
      2. It returns a `CrdtError` for an unknown `left` or `right`. The
         caller supplies causal order; `FugueSeq` never buffers.
      3. If `right` is not null and lies in the subtree of `left` (the
         root's subtree holds every element), the element becomes a left
         child of `right`. Otherwise it becomes a right child of `left`.
      4. Same-side siblings are ordered by id, greatest first
         (crdt-vectors.md, "Choices that depart from the paper").
   3. `now s.delete(target) -> bool | CrdtError` hides the element. It
      returns `false` for a tombstone, and a `CrdtError` for an unknown
      target. A tombstone keeps its place and can still be an origin.
   4. Reads: `s.values() -> List<String>` and `s.elements() -> List<Id>`
      (visible, in list order), `s.length()` (visible count), `s.size()`
      (tombstones included) and `s.has(id)`.
5. The replica (`doc.lsc`).
   1. `mut d = crdt.Doc()` gives a `CrdtDoc`: one LWW map and one Fugue
      sequence that share one id space.
      1. `crdt.DocWith(maxPending)` sets the bound on buffered ops for
         each replica (Scope item 6.2). The total bound is
         `crdt.totalPendingFactor()` times it, which is 10 times.
         `Doc()` uses `crdt.defaultMaxPending()`, 100,000, so its total
         bound is 1,000,000.
      2. The argument is positional: a call with named arguments parses
         as a struct literal (Language gaps item 13).
   2. `now d.apply(op) -> Outcome | CrdtError`. `Outcome` is one of:
      1. `Applied(count, rejected, refused)`: the op applied. `count`
         includes the buffered ops that it released. `rejected` counts
         released ops that were rejected (Scope item 6.3). `refused` is 0
         from `apply`; from `applyAll` it counts `Refused` outcomes.
      2. `Buffered(missing: Id)`: the op waits for `missing`.
      3. `Duplicate()`: an op with this id and the same canonical text
         was applied, buffered or rejected before, or, from `applyProof`,
         both versions were held ("Forks and proofs" item 5).
      4. `Rejected(count)`: the op was rejected (Scope item 6.3, or the
         cut, "Forks and proofs" item 4.5). `count` is 1 plus the
         buffered ops rejected with it.
      5. `Refused(reason: String)`: the op must wait, but a buffer bound
         is full (Scope item 6.2). The op is not recorded.
      6. `Forked(id, versions, rebuilt)`: the op is a new version of a
         seen id ("Forks and proofs" item 4.1.2).
   3. `now d.applyAll(ops) -> Applied | CrdtError` applies each op in
      order and sums the counts. `Applied.rejected` sums the rejected
      counts of both `Applied` and `Rejected`. `Applied.refused` counts
      the `Refused` outcomes, and the next op goes on. It stops at the
      first `CrdtError`, a malformed op.
   4. `crdt.merge(logs: List<List<Op>>) -> CrdtDoc | CrdtError` applies
      every log to one fresh replica. Logs and ops can come in any order.
      `crdt.mergeWith(maxPending, logs)` does the same into
      `DocWith(maxPending)`. Both skip refused ops, and `d.refused()` of
      the result counts them.
   5. Reads:
      1. `d.mapState()` and `d.seqValues()`, the merged state;
      2. `d.map` and `d.seq`, the parts, for the reads of Scope items 3
         and 4;
      3. `d.ops()`, every applied op in the order applied. That order is
         causal, so a replay of it rebuilds the state;
      4. the buffer:
         1. `d.pending()`, the number of buffered ops, and
            `d.maxTotalPending()`, its bound;
         2. `d.pendingFrom(replica)`, the buffered ops whose id has that
            replica, and `d.maxPending()`, its bound;
         3. `d.missing()`, the ids that buffered ops wait for, sorted;
         4. `d.refused()`, the number of `Refused` outcomes so far. An op
            refused twice counts twice;
      5. `d.rejected`, the rejected ops (Scope item 6.3);
      6. `d.nextId(replica) -> Id | CrdtError`, the id for the next local
         op: one more than the greater of the greatest counter applied
         and the high water ("Forks and proofs" item 4.8). It is a
         `CrdtError` when that counter is `maxCounter()`;
      7. the fork reads of "Forks and proofs" item 4.7, and
         `d.applyProof` of item 4.2.
   6. `crdt.validate(op) -> null | CrdtError` runs the checks of Scope
      item 6.1 without a replica.
6. Error handling.
   1. `apply` refuses a malformed op with a `CrdtError`, and changes
      nothing. These checks read the op alone, so the result does not
      depend on the delivery order:
      1. an id counter outside 1 to 2^53 - 1;
      2. a `left`, `right` or `target` whose counter is outside 1 to
         2^53 - 1;
      3. a `left`, `right` or `target` whose counter is not less than the
         op's counter;
      4. a `SeqInsert` whose `left` equals its `right`;
      5. a replica name, on the id or an origin, outside `[a-z0-9-]{1,64}`
         (Scope item 2.7);
      6. a `key` over 1,024 bytes, or a `value` over 65,536 bytes (Scope
         item 2.8);
      7. a `value` that is not its own canonical JSON text (Scope item
         2.9). The checks run in this order, so a `SeqInsert` with a bad
         origin and a bad value reports the origin.
   2. `apply` buffers an op whose `left`, `right` or `target` is not
      applied yet. When that id arrives, the buffered op is checked again.
      It applies, waits for its next missing id, or is rejected.
      1. Two bounds apply. The replica of the op's id may have at most
         `maxPending` ops waiting. All replicas together may have at most
         `maxTotalPending()` ops waiting.
      2. An op that would exceed a bound gets `Refused`, not a
         `CrdtError`. The reason names the bound:
         1. `buffer full: 12@a exceeds maxPending 2 for replica a`;
         2. `buffer full: 10@r10 exceeds maxTotalPending 10`.
      3. The refused op is not recorded, so the caller can apply it again
         later. After its origin arrives, it applies.
      4. `applyAll` and `merge` count a refused op and go on to the next
         op. So one replica that floods the buffer does not stop the ops
         of other replicas.
      5. A refusal depends on the delivery order. It is a resource
         refusal that the caller sees, not a merge result
         (Implemented behavior item 4).
   3. An op is rejected if its first dependency that is not a sequence
      element is an applied op or a rejected op. The applied op is a map
      op or a `SeqDelete`. The dependencies are checked in order: `left`,
      then `right`, or `target`.
      1. A rejected op goes to `d.rejected`, its id counts as seen, and
         the state of the map and the sequence does not change.
      2. The ops that wait on a rejected op are rejected too, transitively.
         So `pending()` does not keep them.
      3. If the map op is already applied, `apply` returns `Rejected`. If
         it arrives later, the release rejects the waiting op, and
         `Applied.rejected` counts it.
      4. Both paths give the same state, so `applyAll` and `merge` never
         stop on a rejection, and the result does not depend on the order.
         Example: X = `MapSet(1@a)`, A = `SeqInsert(2@a, left: 1@a)`, B =
         `MapSet(3@a, "k", "later")`. Every order of X, A and B sets `k`
         to `"later"` and rejects A.
   4. A later op with a seen id and the same canonical text is a
      `Duplicate`. One with different canonical text is a fork, and the
      id's versions resolve as one set ("Forks and proofs" item 4). The
      vectors in `vectors/` and `reject-vectors/` never repeat an id
      with different text.
   5. The map ignores causality: a map op never waits.
7. The binary encoding (`codec.lsc`).
   1. `crdt.encode(ops) -> Bytes | CrdtError` validates each op (Scope
      item 6.1), then writes the ops in order.
   2. `crdt.decode(data) -> List<Op> | CrdtError` reads it back. Every
      error names its byte offset: `at byte 10: unknown op tag 4`.
      `decode` accepts only the canonical form that `encode` writes, so
      `decode(encode(ops)) == ops`, and `encode(decode(b)) == b` for every
      `b` that `decode` accepts.
   3. The format, version 1. "varint" is N3's unsigned LEB128, which has
      one encoding for each value. "string" is a varint byte length, then
      UTF-8 bytes.
      1. The magic, `4c 53 43 52` (`LSCR`), and the version, `00 01`, as
         a big-endian `uint16`.
      2. The replica table: a varint count, then each name as a string,
         in order of first use.
      3. A varint op count.
      4. Each op: a tag byte, then fields.
         1. The low 4 bits are the kind: 0 `MapSet`, 1 `MapDelete`,
            2 `SeqInsert`, 3 `SeqDelete`.
         2. On a `SeqInsert`, bit 4 (16) says `left` follows, and bit 5
            (32) says `right` follows. Other kinds carry no flags.
            Bits 6 and 7 are zero.
         3. An id is a varint index into the replica table, then a varint
            counter.
         4. `MapSet`: id, key, value. `MapDelete`: id, key. `SeqInsert`:
            id, then `left` and `right` if flagged, then value.
            `SeqDelete`: id, target.
   4. Example: one `MapSet(1@a, "k", "1")` encodes as
      `4c534352 0001 01 0161 01 00 0001 016b 0131`.
   5. `decode` refuses a bad magic, an unknown version, an unknown tag, a
      truncated field, a length or count larger than the bytes left, an
      unknown replica index, invalid UTF-8, a counter out of range, and
      trailing bytes. A count check against the bytes left bounds the
      memory that a hostile input can make `decode` allocate.
   6. `decode` also refuses a replica table that `encode` never writes:
      1. a duplicate name: `at byte 9: duplicate replica name a`, at the
         second copy;
      2. an index used before a smaller unused index, since the table is
         in order of first use: `at byte 13: replica index 1 before
         index 0`, at the id;
      3. a name that no op uses: `at byte 19: replica name b is not
         used`, at the end of the ops.
   7. `decode` runs `validate` on each op (Scope item 6.1). An error names
      the offset of the op's tag byte: `at byte 10: left origin 1@a is
      not older than 1@a`.

## Canonical text and hash

1. `crdt.opCanonical(op: Op) -> String` gives the op's canonical text: the
   RFC 8785 JSON Canonicalization Scheme (JCS) of the op's JSON form,
   matching the reference implementation's `Op::canonical` byte for byte
   (commit `4cc320be`).
   `crdt.opHash(op: Op) -> String` gives `op_hash`: the lowercase hex
   SHA-256 of that text.
2. The JSON form, per kind, has these fields in this exact order,
   matching the reference implementation's `exact_fields` (which sorts names before
   reporting an unknown or missing one, so the order below is
   alphabetical and is not itself a choice):
   1. `map.set`: `id`, `key`, `op`, `value`.
   2. `map.delete`: `id`, `key`, `op`.
   3. `seq.insert`: `id`, `left`, `op`, `right`, `value`. `left` and
      `right` are always present, `null` when there is no origin
      (its `exact_fields` never omits them).
   4. `seq.delete`: `id`, `op`, `target`.
   5. `id`, and an `left`, `right` or `target` origin, are all
      `{"counter": <int>, "replica": "<name>"}`, `counter` before
      `replica`.
3. `Op.value` already holds its value's canonical JSON text
   (Implemented behavior item 2: values are opaque strings, and a JSON
   caller stores canonical text so equal values compare equal).
   `opCanonical` splices it into the envelope unescaped, as raw JSON,
   rather than re-canonicalizing it. This is safe because JCS is
   compositional: canonicalizing a subtree on its own and splicing its
   text into a larger structure gives the same bytes as canonicalizing
   the whole structure at once. The reference implementation's own `Op::from_value` confirms
   this: it canonicalizes the whole originally-parsed `Value` in one
   pass, over whatever `value` the caller supplied.
4. `lib/crdt` depends on `lib/json` for two things: the canonical-value
   check of Scope item 2.9, `json.parseStrict` plus `json.jcs` inside
   `validate` (`doc.lsc`, `crdtValue`), and `json.jcsString`, which
   writes the `key` and `replica` names that `opHash` hashes
   (`hash.lsc`). This was decided when the
   reviewer of the part-1 pull request asked for that check: a local
   canonical-JSON checker would be a second JSON parser to keep in step
   with `lib/json`, and `lsc/json` has no capabilities, so the dependency
   costs a lock entry and nothing else. `opCanonical` still builds the
   envelope directly from the op's typed fields, writing `key` and
   `replica` names with `lib/json/jcs.lsc`'s `jcsString`, rather than
   building a `json.Doc` to hash: the envelope's field order is fixed by
   item 2, so a general encoder gains nothing there. It had a local copy
   of `jcsString` until a later change, which proved the
   two byte for byte and pinned two ops' hashes over every code point
   from U+0000 to U+00FF (`lib/crdt/tests/main.lsc`, `escapeHashCases`).
   `json.jcs()` is also what `lib/crdt/tests/main.lsc` uses to
   canonicalize a vector's `value` from parsed JSON, and what the
   cross-check test (Tests item 7) uses against the reference implementation's own op vectors.
   1. `json.jcs()` refuses an object with a key named twice (`duplicate
      object key`), found as two equal adjacent keys after the sort. A
      `Doc` from `json.parse`, which keeps both members, has no canonical
      text; before this, `jcs` relied on its caller having used
      `parseStrict`.
5. `json.jcs()`'s string escaper, `jcsString`, is `json.quote()`
   (lib/json/quote.native.lsc and quote.js.lsc): `"`, `\`, `\b`, `\f`,
   `\n`, `\r` and `\t`, and every other control character below U+0020
   as `\u00xx` in lowercase hex, as RFC 8785 section 3.2.2 requires.
   Formerly `quote()`'s hex digits were uppercase and
   `jcsString` was a separate function.
6. `json.jcs()` serializes integers only, in the ECMAScript safe range
   (`-(2^53 - 1)` to `2^53 - 1`): a fraction, or a magnitude outside
   that range, is a `JsonError`, matching the reference implementation's canonical code
   exactly (it likewise refuses a fraction or an out-of-range integer
   rather than guessing). An integral float, such as `1.0` or `1e2`,
   canonicalizes to its integer, and `-0`/`-0.0` canonicalize to `0`.
7. `op_hash` needs SHA-256, which LightScript has no builtin for.
   `lib/sha256` (package `lsc/sha256`) implements FIPS 180-4 from
   scratch, in pure LightScript, with the standard "", `"abc"`,
   448-bit and 896-bit test vectors (Language gaps item 14: no 32-bit
   rotate builtin, so rotation is hand-built from `shiftLeft`/
   `shiftRight`/`bitOr` on `uint32`). `crdt.opHash` depends on it, so
   `lib/crdt/package.lsc` adds `lsc/sha256` as a dependency (Scope item
   1 is amended: "no dependencies" becomes "`lsc/sha256`, for `op_hash`",
   and item 4 above adds `lsc/json`).
   1. `lsc/sha256` also has HMAC-SHA-256 (RFC 2104):
      `hmacSha256(key, message) -> Bytes` and `hmacSha256Hex`, for AWS
      SigV4 signing. Its tests cover RFC 4231 cases 1 to 7 and the AWS
      SigV4 signing-key example.
   2. S2-16 built SHA-256 and HMAC in (`hash.sha256`, `hmac.sha256`), and
      since the release after 2026-11 `lib/sha256`'s functions call them,
      with the same API and the same bytes; its from-scratch code is gone
      (docs/upgrading/2026-11.md, "Next release").

## Forks and proofs

Part 2 of adopting the reference implementation's signed CRDT op rules (at
commit `44a9777e`): what a
device does with a proof, and what `lsc/crdt` changes before it adopts
them, with the reference implementation's resolve, cut, fork and signed-op code. LightScript
has no Ed25519, so `lsc/crdt` takes a fork proof as data the caller
already verified. Everything below is in `lib/crdt/fork.lsc` and
`lib/crdt/doc.lsc`.

1. Terms.
   1. A version of an id is one op with that id, with its canonical text
      (`opCanonical`) and its hash (`opHash`): `crdt.Version(op, hash,
      canonical)`, built by `crdt.versionOf(op)`.
   2. A fork is two or more versions of one id with different canonical
      text. Two ops with one id and the same canonical text are one
      version.
   3. Version order is by hash, then by canonical text, as the reference implementation's
      `version_order`. "Lowest" means first in that order. Every list of
      hashes or versions this section names is in version order.
   4. `crdt.sortVersions(versions) -> List<Version>` sorts a list into
      version order and drops repeated canonical texts.
2. Resolution, `crdt.resolveFork(versions: List<Version>) -> Resolution |
   CrdtError`, exactly `resolve.rs`. It sorts and deduplicates the
   versions, so their order and repeats do not matter, and reads the ops
   alone.
   1. `CrdtError` when fewer than two versions remain (`same bytes`), or
      two versions have different replicas (`different replica`) or
      counters (`different id`).
   2. `crdt.MapWinner(winner: String, needs_rebuild_if_applied:
      List<String>)`: every version is a map op. The lowest version wins;
      the others are its losers.
   3. `crdt.SeqValueWinner(winner: String, replace_if_applied:
      List<String>)`: every version is a `seq.insert` and all share one
      `left` and one `right`. The lowest version's value wins in place.
   4. `crdt.SeqHide(left: Id | null, right: Id | null,
      needs_rebuild_if_applied: List<String>)`: every version is a
      `seq.insert` and some `left` or `right` differs. The element is a
      tombstone at the lowest version's `left` and `right`. The list holds
      every version whose place is not the lowest's.
   5. `crdt.SeqDeleteAll(targets: List<Id>)`: every version is a
      `seq.delete`. Every target is hidden. `targets` is in version order.
   6. `crdt.Poison(hashes: List<String>)`: anything else, such as a map op
      and a sequence op, or an insert and a delete. Every version, and
      every op that names the id, is rejected.
   7. `crdt.Resolution` is the union of the five.
3. Proofs.
   1. `crdt.ForkProof(id: Id, a: Version, b: Version)` holds two versions
      of one id, `a` the lower. `crdt.proof(x: Op, y: Op) -> ForkProof |
      CrdtError` builds one: both ops pass `validate`, share one id, and
      differ in canonical text. `p.forked()` is the id. `p.rejects(id)`
      is true when `id` has the forked replica and a greater counter,
      `fork.rs`'s `ForkProof::rejects`.
   2. The set of versions a replica holds is `Map<Id, List<Version>>`,
      one entry per forked id, each list in version order with two or
      more versions. `crdt.cutOf(forks, replica) -> int | null` is the
      lowest forked counter of that replica, or null. `crdt.
      rejectedWithPoison(forks, log: List<Op>) -> List<Id>` is `cut.rs`'s
      `rejected_with_poison`: the sorted ids of every op in `log` above
      its replica's cut, every poisoned id at a cut, and every op that
      names one of those as `left`, `right` or `target`, transitively,
      judged by id whether or not the named op is in `log`. Poisoned ids
      are in the result whether or not `log` holds a version of them.
      Both read the set of forks, never their order.
4. The replica, `CrdtDoc`. Its state is a function of the set of versions
   it holds per id, never of their order: the tests in "Tests" item 9
   hold this over every delivery order of ops and proofs.
   1. A seen id. `apply(op)` on an id that was applied, buffered or
      rejected compares the op's canonical text with the version held:
      1. the same text is a `Duplicate()`, as before;
      2. a different text is a fork found locally. The op becomes a new
         version of the id (item 4.3) and the outcome is `Forked(id,
         versions, rebuilt)`: the id, how many versions the replica now
         holds for it, and whether item 4.6 rebuilt the state.
   2. `now d.applyProof(a: Op, b: Op) -> Outcome | CrdtError`. The
      caller checked both signatures under the replica's bound key, for
      example with the reference implementation's identity library; `lsc/crdt` never sees a signature. Both
      ops pass `validate` and share one id, else `CrdtError`. Two ops with
      one canonical text are a `CrdtError` too (`same bytes`): a proof
      needs two versions. The proof is keyed by its forked id: its two
      versions merge into that id's list. If neither is new, the outcome
      is `Duplicate()`. Otherwise it is `Forked(id, versions, rebuilt)`.
   3. Recording a version. When an id gains a version (item 4.1.2 or
      4.2), the id's list is sorted into version order, the replica's cut
      is the lowest forked counter of that replica, and the replica
      decides whether to rebuild (item 4.6). If it does not rebuild and
      the id was never seen, it places one version of the id as if it had
      arrived as an op (item 4.4). So a proof's versions count as
      received ops: a replica that only ever sees a forked id inside a
      proof applies that id's resolution, or rejects it, the same as a
      replica that received the versions as ops.
   4. The effective op. An op whose id is forked never applies as
      written. `apply`, `settle` and the buffer use the resolution of the
      id's whole version set:
      1. `MapWinner`: the winner's op; the losers are dropped;
      2. `SeqValueWinner`: the winner's op;
      3. `SeqHide`: the lowest version's op, then a delete of the element,
         so it is a tombstone at the lowest version's place. It can still
         be an origin;
      4. `SeqDeleteAll`: one delete per target. The op waits for every
         target, in version order, and is rejected if any target is a map
         op or a rejected op;
      5. `Poison`: no op. The id is rejected, so every op that names it is
         rejected too (Scope item 6.3).
      The effective op decides buffering and rejection in `crdtMissing`
      too, so a forked `seq.insert` waits for the lowest version's
      origins, whichever version arrived.
   5. The cut. `apply` rejects an op whose counter is above its replica's
      cut, before buffering it, with `Rejected(count)`; the id counts as
      seen and rejected, so a later op that names it is rejected, not
      buffered. `crdtNeed` also rejects an op that names an id above the
      cut that never arrived, so nothing waits forever for an op the cut
      already condemned. A version at the cut is resolved, not rejected,
      unless it resolves to `Poison`. Together this is
      `rejectedWithPoison` applied incrementally: the tests in "Tests"
      item 8 compare `d.rejected` with the reference implementation's `rejected` sets, and
      item 9 compares it with `crdt.rejectedWithPoison` over the same
      versions and log.
   6. The rebuild. A new version can change the treatment of ops the
      replica already applied: a loser applied before the winner, a
      version applied at the wrong place, a poisoned id applied, or ops
      above a cut that fell. The replica then rebuilds: it makes a fresh
      `CrdtDoc`, gives it the whole version set and
      the cuts first, and replays its log (`ops()`, then `rejected`, then
      the buffered ops, then one version of each forked id), all through
      `apply`. The rebuilt state is exactly the state of a replica that
      got every proof before any op. The replay keeps the refusal count,
      the high water and the rebuild count.
      1. The fresh `CrdtDoc` has no buffer cap below the number of ops it
         replays, so a rebuild never refuses an op the replica held. The
         replica's own caps apply again to the next new op.
      2. The clock never goes down. A replay that rejects ops counts
         fewer of them, and a lower clock would let `nextId` reissue a
         counter that this replica already signed: a self-fork.
      3. The replica rebuilds when the new version set changes the
         effective op (item 4.4) of an id it applied or buffered, when
         a rejected id gains a version, or when the cut fell below a
         counter this replica applied, buffered or waits for from the
         forked replica. The effect test compares `crdtEffective` before
         and after the new set; the cut test scans `seen` and the
         buffer's waited-for ids once; no state is kept for either.
      4. Otherwise the new fork touches nothing applied, and item 4.3
         places its effective op without a rebuild when the id is new.
         So "proofs first" costs no rebuild, and the third proof of a
         three-version fork whose winner is already in place costs none
         either.
      5. `d.rebuilds()` counts rebuilds. `Forked.rebuilt` reports one.
      6. A rebuild is linear in the log and only runs on a new version. A
         `SeqValueWinner` whose loser was applied replaces the value in
         place through the rebuild too, rather than through a separate
         `FugueSeq.setValue` path: one mechanism, and forks are rare.
   7. Reads: `d.forks() -> List<Id>` (sorted), `d.versions(id) ->
      List<Version>` (empty for an unforked id), `d.resolution(id) ->
      Resolution | null`, `d.cut(replica) -> int | null`, and
      `d.rebuilds()`.
   8. High water. `d.highWater()` and `now d.setHighWater(counter)`: the
      greatest counter this replica's key signed, which the caller
      persists next to the key. `nextId(replica)` returns one more than
      the greater of the clock and the high water, `signed.rs`'s
      `next_counter(high_water, seen_max)`, so a replica restored from a
      snapshot older than its own last op never reissues a counter. The
      error at `maxCounter()` applies to the greater of the two.
   9. `crdt.merge` and `applyAll` are unchanged: a log that holds two
      versions of one id makes a fork as item 4.1.2 says.
5. What `Duplicate` means now: the op or proof added no version the
   replica did not hold. "Applied, buffered or rejected before" (Scope
   item 5.2.3) is the same statement for an unforked id.
6. Cost without forks. `place` and `settle` each bind `plain`, true when
   the replica holds no fork and no cut: `fork_set.length() == 0 and
   cuts.length() == 0`, two reads of a stored count (`lsc_map_length` in
   `runtime/maps.lsc`). On the plain path an op runs the code of
   commit `2d79e30`: `crdtMissing`, then the four-arm apply in `settle`,
   with no effect list, no extra `opId`, and no call that passes the
   fork set. `apply` tests `fork_set.has(id)` only when the set is not
   empty. Only a replica that holds a fork or a cut calls `cutRejects`,
   `crdtForked`, `crdtEffective`, `crdtMissingOf` and `crdtApplyOne`.
   `seen` now stores where each applied or rejected op is in `history`
   or `rejected` (Implementation notes item 6.3), which costs nothing
   beyond the value it stored before. Canonical text and hashes are
   computed only when an id is seen twice or a proof arrives. Item 10 has
   the timings. Two earlier forms of this part cost more without forks,
   measured against `2d79e30` on the same machine at the same time: one
   built an effect list for every op, about 20 percent on the insert
   paths; one called `crdtForked(fork_set, id)` at three places per op
   and `opId` twice more per op, about 15 percent (Language gaps item
   25).
7. Choices beside the reference implementation's rules.
   1. A proof's versions count as received ops (item 4.3). Its
      `rejected_with_poison` reads the proofs and the log as two inputs;
      here the proof's versions join the version set, and the log is
      whatever arrived. This is what makes "proofs first" and "ops first"
      one state, and what the `proof_only` vector needs.
   2. The rebuild replaces `needs_rebuild_if_applied` and
      `replace_if_applied` bookkeeping. A replica does not track which
      version it applied; it rebuilds when a new version set changes the
      effect of an id it holds (item 4.6.1).
   3. `SeqDeleteAll` with a target that is a map op or a rejected op
      rejects the whole id (item 4.4.4). Its rules do not say; a single
      `seq.delete` with such a target is rejected (Scope item 6.3), and
      the rule is the same for all of them.
   4. A fork found locally (item 4.1.2) has no proof object. The replica
      holds the versions; a caller that wants a `ForkProof` to forward
      builds one with `crdt.proof(x, y)` from `d.versions(id)`.
   5. Proofs whose versions do not `validate` (Scope item 6.1) are a
      `CrdtError`, the same as the ops themselves would be.
8. Not implemented: the signing envelope, and any reading of `sig` or
   `replica_key`. `lsc/crdt` trusts its caller to have verified a proof.
   "Before untrusted peers" lists what remains.
9. Language gaps met in this part are items 19 to 25 of "Language gaps".
10. Timings, as item 9 of "Implemented behavior and choices", on the same
    machine, from `cargo test --release --test l2_crdt typing --
    --nocapture`. "Base" is commit `2d79e30`, the code just before this
    part, built in a scratch worktree; "Forks" is the code with it. The
    two ran in turn, base then forks, four rounds, so both saw the same
    load: the machine ran other work the whole time (load average 6 to
    9), which is why every number here is above the item 9 numbers of
    "Implemented behavior and choices" and why round 1 base and round 4
    forks are the outliers. Milliseconds. None of the benchmark's 100,000
    ops shares an id with another, so no version is ever hashed and
    `forks` stays empty.

    | Case | Base 1 | Forks 1 | Base 2 | Forks 2 | Base 3 | Forks 3 | Base 4 | Forks 4 |
    | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
    | 100,000 inserts, typed forward | 1320 | 492 | 459 | 469 | 427 | 464 | 453 | 512 |
    | read 100,000 values after forward | 39 | 22 | 22 | 21 | 21 | 20 | 20 | 26 |
    | 100,000 inserts, typed backward | 712 | 489 | 487 | 484 | 432 | 478 | 440 | 650 |
    | read 100,000 values after backward | 32 | 21 | 24 | 21 | 21 | 20 | 22 | 29 |
    | merge of two 50,000-op logs | 645 | 490 | 487 | 492 | 440 | 472 | 435 | 596 |
    | encode 100,000 ops | 310 | 227 | 225 | 228 | 218 | 222 | 217 | 263 |
    | decode 100,000 ops | 226 | 172 | 169 | 175 | 169 | 163 | 161 | 192 |
    | 100,000 ops delivered newest first | 692 | 561 | 551 | 544 | 534 | 549 | 511 | 1775 |

    The encoded log is 1,233,966 bytes in every run. Rounds 2 and 3 are
    the quiet ones. There, and in the quiet rounds of an earlier run of
    the same final code (base 483, 476, 482, 557 and 392, 387, 383, 455
    against forks 476, 484, 509, 559 and 404, 399, 407, 494 for forward,
    backward, merge and newest first), forks minus base ranged from -1
    to +11 percent on the insert, merge and reverse paths, median about
    +3 percent, while encode and decode, which this part does not touch,
    moved by up to 5 percent between rounds. A cost of a few percent may
    remain under that noise. The two earlier forms of this part that
    item 6 names measured 15 to 25 percent above base in the same
    set-up.

## Tests

1. `lib/crdt/tests/main.lsc`, run by `tests/l2_crdt.rs` through
   `lsc run . -- <vectors dir>`. For each of the 15 vectors it reads the
   file with `json.parseStrict`, maps each op (Implementation notes item
   1), and checks that each of these reaches the expected state, with no
   op still buffered and none refused:
   1. every device's delivery order, and a replay of that device's
      `ops()`;
   2. the reversed log, and every rotation of the log, the log order
      first. Reversed and rotated orders break causality, so they test the
      buffer;
   3. `merge` of the per-replica logs, in both orders;
   4. every op applied twice: the second apply is a `Duplicate`, and a
      third pass of the whole log gives `count` 0;
   5. `encode`, then `decode`: the decoded ops equal the originals, a
      second `encode` gives the same bytes, and a replay of the decoded
      ops reaches the expected state.
2. The same program runs `orderCases`. Each case runs every rotation of
   its ops, every rotation of the reversed ops, and `merge` of one-op logs
   in both orders. Every run must reach one state: the same map, the same
   sequence, the same rejected ids, and no op buffered.
   1. The map-origin case: X = `MapSet(1@a)`, A = `SeqInsert(2@a, left:
      1@a)`, B = `MapSet(3@a, "k", "later")`. A is rejected, and `k` is
      `"later"`.
   2. The rejected chain: X and A as above, `SeqInsert(3@a, left: 2@a)`,
      `SeqDelete(4@a, target: 3@a)`, `SeqInsert(5@a)` and a later
      `MapSet`. The ops with counters 2, 3 and 4 are rejected, and the
      sequence holds only the element at 5@a.
   3. Direct checks: `apply` after the map op gives `Rejected(count: 1)`.
      Two buffered waiters, then X, then A, give `Rejected(count: 3)` and
      `pending()` 0. A rejected id is a `Duplicate` later.
3. The same program runs `errorCases`:
   1. each refusal in Scope item 6.1, with origin and target counters 0
      and -1 through `apply` and `validate`; the replica names `B`, the
      empty name, `😀` and 65 bytes of `a`, on a `MapSet`, a `MapDelete`
      and `nextId`, and `nextId("Bad")`; the origin `1@X` as `left`,
      `right` and `target`; a 1,025-byte key on `MapSet` and `MapDelete`,
      and a 1,024-byte key that passes; a 65,537-byte value on `MapSet`
      and `SeqInsert`, and a 65,536-byte one that passes; the
      non-canonical values `x`, `{"b":1,"a":2}`, `{"a":1,"a":2}`, the
      empty text, `[1, 2]`, `1.5`, `"\u001B"` and `{"a":1}` with a
      trailing space, on both value-carrying ops, and seven canonical
      values that pass. After all of these, the replica's history and
      buffer are still empty;
   2. a buffered delete and its release;
   3. `nextId`, and its error at `maxCounter()`;
   4. `capCases`, the buffer bounds:
      1. the defaults, 100,000 per replica and 1,000,000 in total, and a
         total of 20 for `DocWith(2)`;
      2. in `DocWith(2)`, a third buffered op of replica a is `Refused`
         with the exact reason, and is not buffered;
      3. an op of replica b still buffers while replica a is full, and
         the origin releases both replicas' ops;
      4. the refused op applies when it is applied again after its
         origin;
      5. the total bound: `DocWith(1)` buffers one op from each of 10
         replicas, and refuses an op from an 11th;
      6. `mergeWith(2, ...)` with a replica that sends 5 ops that wait
         for an id that never arrives, in 3 log orders. Each merge
         reaches the other replicas' state, buffers 2 flood ops, and
         refuses 3. When the missing id arrives, the 3 refused ops apply;
   5. `Fugue.insert` with an unknown origin;
   6. each `decode` error of Scope items 7.5 to 7.7. The five of items
      7.6 and 7.7 are checked by their exact messages;
   7. the exact bytes of Scope item 7.4, and that they re-encode to
      themselves.
4. The Rust test asserts the exact output: `pass <name>` for each vector,
   `pass orders`, `pass errors`, `pass escape-hash`, `pass hash-tie-break`,
   `pass signed-ops`,
   `pass reject/<name>` for each of the 7 files in
   `lib/crdt/tests/reject-vectors/`, `pass forks`, `pass fork-vectors`,
   `pass fork-orders`, then `passed=30 failed=0`.
5. Mutations were tried and reverted:
   1. sibling order ascending made 7 sequence vectors fail;
   2. no replica tie-break made `map-concurrent-set-delete` and
      `map-equal-counters` fail;
   3. a rejected op that keeps its waiters buffered made the rejected
      chain fail with `2 ops still buffered`;
   4. a `CrdtError` for an op that names an applied map op, the old
      behavior, made `orderCases` fail;
   5. a per-replica check against the total count made `capCases` fail
      with `replica b is not buffered while replica a is full`;
   6. an `applyAll` that stops at a `Refused` outcome made the flooded
      merge fail with `crdt: buffer full: 4@z exceeds maxPending 2 for
      replica z`.
6. The benchmark, reported and not asserted:
   `lib/crdt/tests/benchmark/main.lsc`, built by
   `typing_and_merging_one_hundred_thousand_ops` with `--memory 256_mib`.
   Reproduce it with
   `cargo test --release --test l2_crdt typing -- --nocapture`.
7. `signedOpCases`, cross-checking `crdt.opCanonical` and `crdt.opHash`
   against the reference implementation's own signed-op vectors: a handful of ops
   copied byte for byte from its op vectors (commit `4cc320be`) into
   `lib/crdt/tests/signed-ops.json` (a sibling of `lib/crdt/tests/vectors/`,
   not inside it: `tests/crdt_vectors.rs` asserts that directory's listing
   matches its own hardcoded convergence-vector cases exactly, and this
   file's schema does not match that suite's), including the vector whose
   `key` sorts differently by UTF-16 code units than by UTF-8 bytes. For
   each vector, decode the op, compute `opCanonical` and `opHash`, and
   check both against the vector's precomputed `canonical` and
   `op_hash`.
8. Forks ("Forks and proofs"), in the same program.
   1. The 7 reject vectors in `lib/crdt/tests/reject-vectors/` run
      through item 1's checks, with the expected `rejected` ids read from
      each file (`pass reject/<name>`).
   2. `forkCases` (`pass forks`): a fork found locally, the loser applied
      first, is `Forked(id, 2, true)`, the winner replaces the loser and
      `d.rebuilds()` is 1; both versions and their proof are then
      `Duplicate` with no further rebuild; an op above the cut is
      `Rejected` before it buffers, and an op that names an unseen id
      above the cut is rejected too, not buffered; `applyProof` and
      `crdt.proof` refuse one text and two ids, and `resolveFork`
      refuses one version and two replicas; a proof on a new id places
      the winner without a rebuild, and the loser is a `Duplicate` after
      it; a fork on a buffered id keeps the op buffered until its origin
      arrives, then applies the `SeqValueWinner`; `SeqHide` leaves a
      tombstone at the lowest version's place that a later insert can
      name; a `SeqDeleteAll` proof waits for each target and hides both;
      `Poison` rejects the id, the op that named it before the fork and
      the one that names it after; `forks()`, `versions(id)`,
      `resolution(id)` and `cut(replica)`; `setHighWater` never lowers
      the high water, `nextId` is one more than the greater of the high
      water and the clock, and it errors at `maxCounter()` from the high
      water alone; a `DocWith(1)` keeps its high water, its refusal
      count and its buffered op through a rebuild; a rebuild that poisons
      an id keeps the clock, so `nextId` does not reissue a counter; a
      `DocWith(1)` that holds three buffered ops refuses none of them in a
      rebuild, and they apply when their origin arrives.
   3. `forkVectorCases` (`pass fork-vectors`) reads
      `lib/crdt/tests/fork-vectors.json`: the `forks`, `multi_version`,
      `cuts`, `poison_cut` and `rejects` sections of the reference
      implementation's op vectors at commit `44a9777e`, with a `source` note. Each signed op `{op, replica_key, sig}` is
      reduced to its `op`, and `proof_canonical` and `proof_hash` are
      dropped, because they hash the signatures. For each
      `forks` vector: every version's hash, the resolution in both
      orders, the proof's id and lower `a`, three replicas (the versions
      in the vector's order, reversed, and the proof alone) reach the
      vector's resolution, every version and the proof in both orders
      are then `Duplicate`, `forks()` and `versions()`, and the rebuild
      count is 1 for the replica that got the ops in order and 0 for the
      one that got the proof. For each
      `multi_version` vector: the union's resolution, each pair's
      resolution and `crdt.proof` (compared as an unordered pair, since
      the reference implementation lists `a` and `b` by hash), the resolution after each proof
      in the vector's order, three versions held, and all six
      permutations of the versions through `replay`. For `cuts`,
      `poison_cut` and `proof_only`: after each proof, `crdt.cutOf` and
      `crdt.rejectedWithPoison` over the vector's log equal its `cut`
      and `rejected`; for `cuts` and `proof_only` a replica that holds
      the log and gets the proofs one at a time has the same `cut` and
      `rejected` after each step, and no op buffered after the last; for
      `poison_cut` the log alone holds both versions, so the replica
      finds the fork itself and is checked once, with each forked id's
      resolution. For `rejects`: `crdt.proof(a, b).rejects(id)` per case.
   4. `tests/crdt_vectors.rs` checks the same file against the Rust
      reference in `tests/crdt/reference.rs`, which now carries its own
      SHA-256 (checked against the FIPS 180-4 examples), JCS writer,
      canonical text, `resolve_fork`, `fork_proof`, `cut_of` and
      `rejected_by_cuts` (with and without poison): `fork`,
      `multi_version`, `cuts`, `poison_cut` (also `rejected_cut_only`),
      `proof_only` and `rejects`. 17 Rust tests in that file.
9. Convergence (`forkOrderCases`, `pass fork-orders`). Each case names a
   context log, the versions of one forked id, and the proofs among them
   (the reference implementation's three pairs for three versions). `forkConverges` delivers
   every permutation of the versions and proofs, each after the context
   and each before it, and `merge` of the per-replica logs in both
   orders, and checks with `sameState` that every replica equals one
   that got the proofs before anything: no op buffered, the same map,
   sequence values and elements, rejected ids, applied ids, `forks()`,
   resolutions and cuts. The cases: three map sets; three insert values
   (`SeqValueWinner`); three inserts, one moved (`SeqHide`); three
   deletes (`SeqDeleteAll`); a map set, an insert and a delete
   (`Poison`) with two ops that name the id; two insert values with ops
   above the cut and their dependents; three inserts, one moved, with an
   op that names the id and one from the forked replica above the cut.

## Implementation notes

1. The JSON vectors map to the API as follows.
   1. An id object `{"counter", "replica"}` becomes `crdt.Id`.
   2. `"op"` picks the struct: `map.set`, `map.delete`, `seq.insert`,
      `seq.delete`. A JSON `null` origin, or a missing one, becomes
      `null`.
   3. A `value` becomes its canonical JSON text: object keys sorted by
      bytes, no spaces, strings through `json.quote`, and a number as an
      integer when its value is one. So `2` and `2.0` give `"2"`, as the
      vectors require (crdt-vectors.md, "Vector files" item 5).
   4. The expected `map` becomes a `Map<String, String>` of canonical
      texts. The expected `seq` is `fugue`, or `both`.
2. `FugueSeq` is a struct of arrays: `ids`, `items`, and `cells`, seven
   `int`s per element (parent, depth, side, first left child, first right
   child, next sibling, deleted). `index` maps an id to its slot. The flat
   layout makes no allocation per element, and a tree update is a few
   `int` writes.
3. The subtree test walks up from `right` by parent links until it
   reaches the depth of `left`. Its cost is the depth difference, not the
   tree size.
4. A sibling chain is a linked list, sorted greatest first. An insert
   scans it. Typing, forward or backward, makes chains of length 1 or 2.
   Many replicas inserting at one place make the scan linear in their
   count.
5. `order()` is an iterative in-order traversal with an explicit stack,
   because typing makes the tree as deep as the text is long.
6. `CrdtDoc.settle` uses two work lists, not recursion.
   1. `work` holds ready ops. Each applied op releases the ops that
      waited for it. A reverse delivery of 100,000 ops releases one chain
      of 100,000.
   2. `doomed` holds ops to reject. Each rejected op moves the ops that
      waited for it to `doomed`.
   3. `seen` maps each id to 0 (buffered), `n + 1` (applied, at index
      `n` of `history`) or `-(n + 1)` (rejected, at index `n` of
      `rejected`). The rejected state lets a later op that names a
      rejected id be rejected at once, not buffered forever. The index
      lets a second op with a seen id find the version held, to compare
      canonical texts ("Forks and proofs" item 4.1), without a second map
      or a scan; a buffered id's op is found by scanning `waiting`, which
      only a fork on a buffered id does. A rebuild renumbers them.

## Language gaps

1. A `mut` parameter must be a struct. A helper cannot take `mut out:
   Bytes`. The codec helpers return a `Bytes` chunk, and the caller does
   `now out.append(chunk)`.
2. After a pipe-case `if` on a narrowed binding, the binding goes back to
   its declared type, even when every case keeps it in the narrowed type.
   This is a compiler bug. Minimal repro (`lsc run`):
   ```
   struct A:
     n: int

   struct B:
     n: int

   type AB = A | B

   fn number(x: AB) -> int:
     if x:
       | is A: x.n
       | is B: x.n

   fn main[log]():
     mut work: List<AB> = [A(n: 1), B(n: 2)]
     step = now work.pop()
     if step is AB:
       if step:
         | is A: print("a")
         | is B: print("b")
       print(number(step).text())
   ```
   The error is ``21:18: error: expected `A | B`, found `A | B | null` ``.
   1. The cause: `join` in `src/check.rs` keeps a narrowing only when
      both branches have the same type. The cases narrow `step` to `A`
      and to `B`, so the join drops it. It should keep the union `A | B`.
   2. The fix needs the type environment inside `join`, which is a free
      function called from many places. It is not a small change, so this
      PR leaves it.
   3. The workaround in `CrdtDoc.settle`: a `while` on the list lengths,
      with `step = (now work.pop()) ?: first`, so `step` has no `null`
      member.
3. There is no integer remainder. The rotation test computes the wrapped
   index with a comparison and `sub`.
4. In a generic function, `item is T` does not narrow `T | null`. Use
   `item is not null`.
5. A statement cannot start with `(`: the parser refuses
   `(now s.insert(...))!` on its own line as ambiguous. Bind the result:
   `placed = (now s.insert(...))!`. `_` cannot be bound twice in one
   scope, so each binding needs its own name. Since a later compiler change,
   `now s.insert(...)!` on its own line checks, with no parentheses.
6. The formatter wraps a multi-line `if` in parentheses when it is the
   last expression of a block. It also keeps a comma after a binary
   expression that ends a line in a call's argument list, and drops it
   after other arguments. Shorter lines avoid both. It also splits a
   type annotation across lines when a multi-line list literal follows
   it: `typed: List<crdt.Op> = [` becomes `typed: List<` and
   `crdt.Op,`. The test builds such lists with `push`.
7. `lsc fmt --write lib/crdt` fails with "no `fn main()` found", because
   `--write` checks the program. `lsc fmt --check lib/crdt` works.
8. The default 64 MiB budget is too small for a `CrdtDoc` of 100,000 ops.
   A `List<Op>` of union values is large per element, and `history` holds
   every op. `FugueSeq` alone fits. The benchmark builds with
   `--memory 256_mib`, and each phase runs in its own function so its memory
   is freed first.
9. `lsc run` exits 1 with no message when the program dies by a signal,
   such as SIGKILL from the memory budget: `src/main.rs` maps a missing
   exit code to 1. `lsc build` and a direct run show exit 137. Since a change (Oct 10 2026), the memory budget's stop first writes
   `lsc: out of memory: the heap budget (64 MiB) ran out; build with a
   larger --memory`, and since L3.4 (Nov 5 2026) the line names where it
   ran out ([M4](m4-strings-lists.md), "The memory budget", item 6).
10. Closed by the friction log, Compiler 8 (Nov 4 2026): a changing
    method changes a container field in place (docs/reference.md,
    "Values" item 8), as `now self.ops.push(op)`. `lib/crdt` still moves
    each field into a `mut` local, clears the field, changes the local,
    and stores it back, as L1 gap 7 describes; an index write into a
    field still takes that form, and on node a change in place copies
    the field.
11. Fields of a public struct are public. `FugueSeq`, `LastWriterMap` and
    `CrdtDoc` fields are implementation details; change state only through
    their methods.
12. As in L1 gap 9, the test and benchmark packages keep no lock file.
    The Rust harness copies each one out of `lib/crdt`, points its
    dependency paths at the libraries, and runs `lsc pkg lock`.
13. A call with named arguments parses as a struct literal
    (m26-recursive-types.md, the same gap). So the constructor is
    `crdt.DocWith(2)`, not `crdt.DocWith(maxPending: 2)`.
14. There is no 32-bit (or other width) rotate builtin: only `shiftLeft`
    (`wrap` or `checked`) and `shiftRight`. `lib/sha256`'s `rotr` builds it
    from `x.shiftRight(n).bitOr(x.shiftLeft(32.sub(n, wrap), wrap))`.
15. `lsc fmt --write <file>` fails with "unknown type X" whenever the file
    references a type defined in a sibling file of the same package (for
    example `lib/json/jcs.lsc`'s use of `Doc`), even though the type
    checks fine at `lsc run`. This reproduces on pre-existing files too
    (a scratch copy of `lib/json/parse.lsc` alone), so it is a general
    limit of `--write`, not specific to new code: `--write` runs the full
    checker, and a single file out of its package does not resolve.
    Plain `lsc fmt <file>` (no flag) prints the canonically reformatted
    text without needing full resolution, and `lsc fmt --check <file>`
    also passes without it; the workaround is to diff plain `fmt`'s
    stdout against the file and apply it, rather than using `--write`.
16. Ordinary parenthesized list items can occupy consecutive lines at
    the same indentation without separating commas.
    Tuple-starting lines were already accepted.
17. A bare `-` or `+` on plain `int` needs the compiler to prove the
    result cannot overflow `int`'s range; it cannot prove this for an
    unbounded parameter, even one only ever called with small values, and
    refuses with "cannot prove that `-` does not overflow `int`". Unlike
    a fixed-width type, where `.add`/`.sub(b, mode)` is needed only when
    the mode matters, on `int` it is also the escape hatch for an
    unprovable bound: `lib/sha256`'s `rotr(x, n)` writes `32.sub(n, wrap)`
    rather than `32 - n`, and `sha256Schedule` writes
    `at.add(i.mul(4, wrap), wrap)` rather than `at + i * 4`.
18. `lsc fmt <file>` and `lsc fmt --check <file>` both fail on a
    `package.lsc` manifest itself, single-file, with "expected `fn`, found
    `Package`": the parser expects a program (item 15's workaround
    assumes one), and a manifest is a `Package(...)` literal, not `fn`
    declarations. `lsc fmt --check <directory>` still checks a manifest
    inside it correctly (confirmed on `lib/crdt`, `lib/sha256` and
    `lib/sha256/tests`, each with an unformatted-manifest exit code of 0);
    only the single-file form fails.
19. Imports were package-wide: every file of a package shared one
    namespace and one import set, so `import json` in one file named the
    module in every sibling, and a second `import json` in a sibling was
    refused. Since the release after 2026-11, an import binds only in the
    file that writes it (docs/p0-modules.md, "Imports"), and
    `lib/crdt/fork.lsc` imports `sha256` itself.
20. `List.slice` does not exist for a list of structs, and
    `now self.m()!` was refused: the bubble had to wrap the call,
    `(now self.m())!` (gap 5 for method calls; `now self.m()!` checks
    since a later compiler change). `resolveFork` builds `rest` with a `while` and
    `push`.
21. A field and a method cannot share a name: `struct ForkProof` cannot
    have both a field `forked` and a method `forked()`. The field is
    `id`, and `forked()` returns it.
22. There is no `|>` operator: `x |> f` is "expected `,` or a new line,
    found `|`". Bind the intermediate value.
23. In a multi-line list literal, an item that starts with `[` after an
    unparenthesized item was "this line could continue the item above or
    start a new one" (gap 16 for list literals inside list literals).
    `[0]` on a new line at the same indentation
    as a preceding ordinary list item `xs` starts another item; a
    deeper-indented `[0]` continues `xs` as an index.
24. A `mut` binding cannot be reassigned with `now x = ...`: "cannot
    reassign `x`: it is a `mut` binding, not `let`". A `mut` binding
    changes only through its methods; a value chosen by a condition is
    bound once with an `if` expression.
25. A small function is not inlined, and each call has a cost the
    benchmark sees. Three calls per op of `crdtForked(forks, id)`, a
    two-line function that passes a `Map<Id, List<Version>>` and an
    `Id`, plus two extra `opId(op)` calls per op, made the 100,000-op
    insert paths about 15 percent slower than the same code with the
    tests written inline ("Forks and proofs" item 6). Which part of a
    call costs, the retain and release of the arguments or the call
    itself, is not measured. The plain path in `place` and `settle`
    binds one `bool` and keeps the hot code inline.

## Implemented behavior and choices

1. The package is `lsc/crdt` version `0.2.0`, with no capabilities and no
   compiler change.
2. Values are strings that `validate` checks and the map and the
   sequence never read. Each holds canonical JSON text (Scope item 2.9),
   so equal values compare equal and every device hashes an op the same
   way. A future typed value waits for recursive types.
3. One `Doc` holds one map and one sequence, as the vectors' log does. A
   later version can add an object id to each op (crdt-vectors.md,
   "Vector files" item 2).
4. `Doc` buffers any op whose origin is missing, whatever the cause. It
   does not require causal delivery of map ops, since the map does not
   need it. A buffered op waits under one missing id at a time.
   1. The buffer is bounded. Without a bound, a peer can send ops that
      name ids that never arrive, and the replica holds each one forever.
   2. The bound is per replica of the buffered op's id: `maxPending`,
      100,000 by default. So a replica that floods the buffer fills only
      its own share, and the ops of other replicas still buffer and
      release.
   3. A total bound, 10 times `maxPending`, also applies. Replica names
      are not authenticated until the signing envelope (item 10), so one
      peer can claim many names. The total bound caps the memory that
      such a peer can hold. The factor 10 lets 10 replicas each fill
      their own bound at once.
   4. The bounds make the result depend on the delivery order: one order
      buffers an op, and another refuses it. This is a choice. The
      refusal is the outcome `Refused`, the op is not recorded, and the
      caller can apply it again after its origin arrives.
   5. `applyAll` and `merge` count each refusal in `Applied.refused` and
      `d.refused()`, and go on. A merge that hits a bound still applies
      every op it can. Its state can differ from a merge that hits no
      bound, and `refused()` above 0 reports that.
   6. The default holds the benchmark's newest-first delivery, which
      buffers 99,999 ops of one replica.
5. Duplicates: a later op with a seen id and the same canonical text is
   ignored. A buffered or rejected op counts as seen. One with different
   text is a fork (item 10).
6. `nextId` gives one more than the greater of the greatest counter
   applied and the high water, and ignores buffered ops. At
   `maxCounter()` the clock is exhausted, and `nextId` returns a
   `CrdtError`, not a saturated id that repeats.
7. An op that names a map op as a sequence origin or target is rejected
   (Scope item 6.3), not refused with a `CrdtError`.
   1. The old rule gave a result that depended on the order. If the map
      op came first, `apply` returned a `CrdtError`, so `applyAll` and
      `merge` stopped and dropped every later op. If it came later, the
      op went to `rejected`, and the later ops applied.
   2. Now both paths reject the op, mark its id seen, and continue.
   3. The ops that wait on a rejected op are rejected with it,
      transitively. Before, they stayed buffered forever.
   4. A `CrdtError` from `apply` now means one thing: the op is malformed
      on its own (Scope item 6.1). A full buffer gives `Refused` (item 4).
   5. `Rejected` is a separate outcome, not `Applied(count: 0, rejected:
      1)`, so that `outcome is Applied` still means that the op applied.
8. The binary format keeps the op order, so `decode(encode(ops)) == ops`.
   It is canonical: `decode` refuses a duplicate name, a name out of
   first-use order, an unused name and an invalid op, so
   `encode(decode(b)) == b` for every `b` that it accepts. The varints
   are canonical in N3.
9. Timings on the Mac mini (Apple M5 Pro, arm64 macOS 27), Sep 28 2026,
   from `cargo test --release --test l2_crdt`, in milliseconds. Each
   column is one run. "Final" is the code after the first review. "Base"
   is that code rerun just before the per-replica bound, and "Caps" is
   the code with it (item 4). "Map before" and "Map after" are one run
   each, just before and just after "The LWW map" items 5-7's `(id, hash)`
   tie-break, with `lib/crdt/map.lsc` the only file that differs between
   them (confirmed by `diff`): none of these 100,000 ops shares an id
   with another, so the tie-break's `opHash` calls never run, and the two
   columns agree within the run-to-run spread already seen across Run 1
   to Caps.

   | Case | Run 1 | Run 2 | Run 3 | Final | Base | Caps | Map before | Map after |
   | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
   | 100,000 inserts, typed forward | 222 | 232 | 241 | 258 | 250 | 254 | 258 | 260 |
   | read 100,000 values after forward | | 17 | 17 | 18 | 18 | 17 | 16 | 17 |
   | 100,000 inserts, typed backward | 246 | 235 | 235 | 250 | 246 | 249 | 255 | 259 |
   | read 100,000 values after backward | | 17 | 16 | 17 | 17 | 16 | 16 | 16 |
   | merge of two 50,000-op logs | 240 | 236 | 233 | 256 | 252 | 250 | 256 | 261 |
   | encode 100,000 ops | | 88 | 100 | 101 | 100 | 102 | 105 | 107 |
   | decode 100,000 ops | | 25 | 25 | 69 | 65 | 64 | 72 | 74 |
   | 100,000 ops delivered newest first | 254 | 259 | 260 | 270 | 264 | 323 | 316 | 323 |

   The encoded log is 1,033,966 bytes in both columns (item 2 below),
   confirming the tie-break changes no op's outcome when no id repeats.

   1. The merge case is two replicas typing forward from the start,
      concurrently. The result is 100,000 elements.
   2. The encoded log of the merge is 1,033,966 bytes, about 10 bytes an
      op, with one-byte values.
   3. The newest-first case buffers 99,999 ops, and the last op releases
      them all.
   4. Times exclude building the op lists and process startup.
   5. Decode rose from 25 to 69 ms with the canonical checks of item 8:
      `validate` on each op, and the first-use check on each id. The
      split between them was not measured. The insert, merge and
      newest-first cases are 4 to 10 percent slower than Run 3. `FugueSeq`
      did not change, and the cause of that difference was not measured.
   6. The newest-first case rose from 264 to 323 ms with the per-replica
      bound, in two runs (324 and 323). Each buffered op now does a
      `Map<String, int>` lookup and update when it buffers, and another
      when it releases. The other cases do not buffer, and stay within
      the run-to-run spread.
   7. With the canonical-JSON value check (Scope item 2.9) the
      benchmark's one-character values became the JSON strings `"x"`, so
      the encoded log is 1,233,966 bytes: two bytes more an op. Decode
      now parses and re-canonicalizes each value in `validate`. The
      "Values" column of the table in "Forks and proofs" item 10 is the
      run on this code, and is the "before" column for the fork work.
10. Equivocation is detected and resolved ("Forks and proofs"). Two ops
    with one id and different canonical text are a fork, found locally
    by `apply` or delivered as a proof through `applyProof`. Every
    replica resolves the id's whole version set by the same rule, cuts
    the forking replica's log at its lowest forked counter, and rebuilds
    from its op log when a resolution or the cut changes something it
    already applied, so replicas that hold the same versions hold the
    same state. Before this part, `seen.has(id)` made the second version
    a `Duplicate` and replicas diverged silently. What is left is the
    envelope: nothing here checks a signature, so a proof is trusted as
    the caller's verified data, and a fork found locally is only as
    trustworthy as the peer that delivered both versions.
11. Cost under hostile input. This is known and not fixed.
    1. The sibling scan is linear (Implementation notes item 4). Root
       inserts in descending id order put each new element at the end of
       one chain, so n inserts cost O(n^2). The reviewer measured about
       13.5 s for 20,000 such inserts in a debug build.
    2. `descends` costs the depth difference between `left` and `right`
       (Implementation notes item 3). A hostile `left` and `right` far
       apart in depth make each insert cost that difference.
    3. Typing stays fast: forward and backward typing make chains of
       length 1 or 2 (item 9 has the timings).

## Before untrusted peers

This package implements the signed-op format's validation, size caps,
canonicalization and hashing (Scope item 5), and fork detection,
resolution, the cut, the rebuild and the high water ("Forks and proofs").
It does not implement the signing envelope, so it is not yet safe to
apply ops from a peer it does not already trust. Two gaps already on
record in this document say why, and a third is closed:

1. Replica names are not authenticated. "Implemented behavior and
   choices" item 4.3: "Replica names are not authenticated until the
   signing envelope..., so one peer can claim many names." Nothing in
   `lib/crdt` ties a replica name to a key; any caller can apply an op
   naming any replica.
2. The buffer bound (commit `f4255dc`, "Review follow-ups: must-use
   rebinding, CRDT per-replica cap, sample path") is a mitigation
   for that gap, not a fix for it: its own commit message says "Replica
   names are not authenticated until the signing envelope, so the total
   caps what one peer can hold under many names." It bounds the memory an
   unauthenticated flood of names can hold; it does not detect or refuse
   the flood.
3. Equivocation is detected and resolved ("Implemented behavior and
   choices" item 10, "Forks and proofs"): two ops with one id and
   different canonical text are a fork, resolved by the reference implementation's rules, with
   the cut and the rebuild. Without the envelope, a fork proof is data
   the caller verified, and a fork found locally names a replica the
   package cannot tell from a peer that forged one of the two versions.

Closing the first two gaps needs the signing envelope: Ed25519 over
`foundry-op-v1\n` || JCS(op), the key bound to the replica, reading
`sig_clip`, and the
proof as an op on the wire (`{"a", "b", "id", "op": "fork.proof"}`) whose
two signatures a receiver checks before `applyProof`. That is out of this
part's scope. Everything else the reference implementation's rules ask of a device is
implemented: `resolveFork`, `cutOf`, `rejectedWithPoison`, the high-water
counter and the op-log rebuild.

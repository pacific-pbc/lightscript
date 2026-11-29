# CRDT vectors: the operation format and the test cases

Test vectors for the `lsc/crdt` package: an LWW map, a sequence (Fugue or
RGA), and the merge of an operation log. The package does not exist yet.
The project lead picks Fugue or RGA against these vectors. A vision doc in a downstream project asks for this: data is a log of signed
operations, merged by CRDTs, a map and a list first.

1. The vectors: `lib/crdt/tests/vectors/*.json`, one file per case.
   1. They sit inside the future package, as `lib/json/tests/` does for
      `lsc/json`, so the package's own test program reads them by a
      relative path.
   2. Nothing in the compiler or `lsc pkg` scans `lib/`, so the directory
      can exist before `lib/crdt/package.lsc` does.
2. The oracle: `tests/crdt_vectors.rs`, with a reference LWW map, Fugue
   and RGA in `tests/crdt/reference.rs`. The expected states are its
   output, not hand-written. The test fails if any vector disagrees.
3. The crate has no JSON dependency (`Cargo.lock` holds only `lsc` and
   `lsc-pkg`). `tests/crdt/json.rs` is a strict reader of about 300 lines:
   it refuses duplicate keys, lone surrogates and leading zeros.
4. Signatures are out of scope. An op here is the signed payload; the
   signing envelope comes later.

## Where Fugue and RGA differ

1. They differ when two replicas type backward, or one forward and one
   backward, at the same place at the same time.
   1. `seq-backward-typing`: RGA gives `x a y b z c`; Fugue gives
      `x y z a b c`.
   2. `seq-forward-and-backward`: RGA gives `x a b y`; Fugue gives
      `a b x y`.
   3. `seq-deep-right-origin`: RGA gives `a X Y b c`; Fugue gives
      `a Y X b c`. Here `X` is inserted just before an element that was
      itself inserted before another one, and `Y` is concurrent. `X`'s
      `right` is two levels below its `left` in Fugue's tree.
      1. A Fugue receiver that checks only "is the parent of `right`
         equal to `left`?" gets `a X Y b c`, RGA's answer. The ancestry
         walk must go more than one step.
2. Why. RGA places each insert only after its left origin. A backward
   typist always inserts after the same left origin (here the start of the
   list). So each of their characters is a sibling of the other typist's
   characters, and siblings are ordered by id alone. Fugue makes each
   backward character a left child of the one it precedes, so each word is
   one subtree, and subtrees never interleave.
3. This is the interleaving of backward insertions that Weidner and
   Kleppmann describe in "The Art of the Fugue: Minimizing Interleaving in
   Collaborative Text Editing", arXiv
   [2305.00583](https://arxiv.org/abs/2305.00583), Section II-C and
   Figure 2 (items prepended to a shopping list).
4. They agree on the other sequence cases: single inserts at one place,
   forward typing (runs stay whole in both), three replicas, deletes, and
   tombstone origins.
5. The vectors do not cover FugueMax, which differs from Fugue only in the
   order of right-side siblings (by right origin, reversed). No vector has
   two concurrent right-side siblings with different right origins.

## Ids

1. An id is a Lamport timestamp: `{"counter": <int>, "replica": "<name>"}`.
   1. A counter is an integer from 1 to 2^53 - 1 (9007199254740991), so
      that JavaScript can read the vectors exactly. The reader refuses 0
      and 2^53.
2. Ids are totally ordered.
   1. The greater `counter` is greater.
   2. On equal counters, the greater `replica` is greater. Names compare
      as bytes of their UTF-8 text: `"0"` < `"a"` < `"ab"`. A prefix is
      less than a longer name.
   3. A replica name is `[a-z0-9-]{1,64}` (docs/crdt.md, Scope item 2.7;
      docs/identity/formats.md, "Signed CRDT ops"); the reader gives a
      `CrdtError` for any other name. Every such name is ASCII, so UTF-8
      byte order and UTF-16 code-unit order agree on it, and no vector
      here needs a non-ASCII replica to fail an implementation that
      compares the wrong way. UTF-8 byte order still is not UTF-16 code
      unit order in general: U+FF5E (`～`, UTF-8 `EF BD 9E`) is less than
      U+1F600 (`😀`, UTF-8 `F0 9F 98 80`), and in UTF-16 (`FF5E` against
      `D83D DE00`) the order is reversed. That divergence now shows up
      inside a `value`'s object keys, under RFC 8785 JCS, which sorts
      object members by UTF-16 code unit; a downstream project's vector
      `signed-map-set-utf16-key-order` covers it, and this package's canonical-text
      encoder is checked against it (see docs/crdt.md, "Canonical text
      and hash").
3. A replica gives each new op a counter greater than every counter it
   has seen, its own included. Two ops never share an id.
4. A replica name is also the device name in `devices`.

## Map ops

1. `{"id": ..., "key": "<text>", "op": "map.set", "value": <json>}`
2. `{"id": ..., "key": "<text>", "op": "map.delete"}`
3. Per key, the op with the greatest id wins. The order of arrival does not
   matter.
4. A delete is a tombstone. It loses to a set with a greater id and beats
   a set with a smaller id. A delete of a key the replica never saw is
   still a tombstone.
5. Equal counters on different replicas: the greater replica name wins
   (Ids, item 2.2).
6. The expected state is a JSON object of the live keys and their values.
   Key order does not matter.

## Sequence ops

1. `{"id": ..., "left": <id|null>, "op": "seq.insert", "right": <id|null>, "value": <json>}`
   1. `left` is the element just before the new one among the visible
      (not deleted) elements at the origin, or `null` at the start.
   2. `right` is the element just after `left` at the origin, tombstones
      included, or `null` at the end. The Fugue paper defines the right
      origin this way.
   3. The origin's order is its Fugue order. RGA ignores `right`.
2. `{"id": ..., "op": "seq.delete", "target": <id>}`
   1. The target is visible at the origin.
   2. A deleted element stays as a tombstone. It can still be a `left` or
      `right` of a later insert, and it keeps its place.
   3. A second delete of a tombstone changes nothing.
3. RGA.
   1. Each element is a child of its `left` (the root for `null`).
   2. Siblings are ordered by id, greatest first.
   3. The list is the pre-order traversal of this tree.
4. Fugue (the paper's Algorithm 1).
   1. Each element is a left or a right child of one parent.
   2. The list is the in-order traversal: left children, the element,
      then right children.
   3. The paper stores the parent and the side. The op stores `left` and
      `right`, which do not depend on the tree. A receiver recovers the
      side:
      1. If `right` is not `null` and lies in the subtree of `left` (every
         element lies in the root's subtree), the new element is a left
         child of `right`.
      2. Otherwise it is a right child of `left`.
   4. Why that rule matches the paper: at the origin, the element after
      `left` lies in the subtree of `left` exactly when `left` has right
      children. The paper uses a left child of `right` in that case, and a
      right child of `left` otherwise. A parent never changes, so every
      receiver sees the same ancestry.
   5. Same-side siblings are ordered by id, greatest first.
5. The expected state is the list of live values in order.

## Delivery

1. Implementations may assume causal delivery: each device receives an op
   after every op that its origin had seen when it made it.
   1. This includes the ops it names (`left`, `right`, `target`).
   2. It also includes ops it does not name, such as an earlier map op.
      If `b` sees `a1` and then makes `b2`, no device gets `b2` before
      `a1`.
2. So each replica's own ops arrive in counter order.
3. Each device receives every op exactly once. The test checks all three
   rules for every vector, and a self-test checks that it refuses a
   device that gets `b2` before `a1`.
4. The origin of an op is the device with its replica name. Its state
   when it made the op is the ops ahead of it in its own delivery list.
   The test checks each op against that state: the counter, a visible
   `left` and `target`, and the `right` rule above.
5. Most vectors deliver in a different causal order on each device.
   `mixed-three-devices` does this on three devices, with map and
   sequence ops in one log.

## Vector files

1. Top-level fields, in this order:
   1. `description`: what the case tests and why the result is what it
      is.
   2. `devices`: each device name and its delivery order, as indices into
      `ops`, counting from 0.
   3. `expected`: the merged state every device reaches.
      1. `map`, if the log has map ops: the object of live keys.
      2. `seq`, if the log has sequence ops: `{"both": [...]}` where Fugue
         and RGA agree, or `{"fugue": [...], "rga": [...]}` where they
         differ.
      3. `rejected`, if the log has ops that must be rejected: the list of
         their ids, `{"counter", "replica"}` objects, sorted least to
         greatest (Ids, item 2). See "Rejection" below.
   4. `name`: the file name without `.json`.
   5. `ops`: the log.
   6. `v`: the format version, `1`.
2. A log holds one map and one sequence. A later version can add an
   object id to each op.
3. Values are any JSON. The vectors use strings, integers and one list.
4. An object with a duplicate key is invalid: an op, an id, a value, or
   the file itself. `lsc/json` gets `json.parseStrict` to refuse these. The test's reader refuses them too.
5. Values compare by structure, not by source text.
   1. Whitespace does not matter: `[1, 2]` equals `[1,2]`.
   2. Object key order does not matter.
   3. Numbers compare by value: `2` equals `2.0`.
6. Names are `[a-z0-9-]{1,64}` (Ids, item 2.3), so they need no `\u`
   escape; every vector spells a device or replica name as raw ASCII.

## The cases

1. `map-sequential-sets`: one replica overwrites a key; a second adds one.
   `{"x": 2, "y": "hi", "z": [1, 2]}`.
2. `map-equal-counters`: three sets with counter 1 from replicas `a`,
   `ab` and `0`; `ab` wins. On a second key, `a` beats `0`, by bytes. On
   a third key, `b` beats `ab`: the shorter name wins because its first
   byte is greater, so the order is by bytes, not by length.
3. `map-concurrent-set-delete`: equal counters again. A delete from `b`
   beats a set from `a`; a set from `c` beats a delete from `b`.
4. `map-delete-then-later-set`: a set after a delete it saw wins. A
   delete beats an earlier set even when it arrives first.
5. `seq-sequential-typing`: `abc`, insert `X` after `a`, delete `c`:
   `a X b`.
6. `seq-same-position`: on `ac`, `a` inserts `x` and `b` inserts `y`
   after `a`, concurrently: `a y x c`, since `b3` > `a3`.
7. `seq-forward-typing`: between `[` and `]`, `a` types `abc` and `b`
   types `xyz`, concurrently: `[ x y z a b c ]` in both.
8. `seq-backward-typing`: each replica types a word backward from the
   start. Fugue and RGA differ (above).
9. `seq-forward-and-backward`: one replica types backward, one forward.
   Fugue and RGA differ (above).
10. `seq-three-replicas`: three replicas each type two characters
    between `[` and `]`: `[ t u r s p q ]`.
11. `seq-delete-concurrent-insert`: `c` deletes `x`, which `b` inserted
    concurrently with `a`'s `y` at the same place: `a y b`.
12. `seq-concurrent-deletes`: two replicas delete the same element: `a`.
13. `seq-insert-after-tombstone`: an insert after an element deleted
    concurrently, and an insert whose `right` is a tombstone:
    `a Y x c`.
14. `mixed-three-devices`: map and sequence ops from three devices, in
    three causal orders. `{"owner": "b", "title": "shopping"}` and
    `bread eggs`.
15. `seq-deep-right-origin`: an insert whose `right` is two levels below
    its `left` in Fugue's tree. Fugue and RGA differ (above).

## Rejection

1. `lib/crdt/tests/reject-vectors/*.json` holds vectors whose `expected`
   names ops that must be rejected. The format is item 3.3 of "Vector
   files" above: `expected.rejected`, a sorted list of ids. It is optional,
   so the format version stays `v: 1`; a vector with no rejections omits
   the field, as the 15 cases above do. These vectors sit in their own
   directory, separate from `lib/crdt/tests/vectors/`, so that adding them
   does not change the count of the 15 non-rejecting cases that
   `tests/crdt_vectors.rs` and `tests/l2_crdt.rs` check.
2. The rule these vectors check is docs/crdt.md, Scope item 6.3, quoted
   here:
   > An op is rejected if its first dependency that is not a sequence
   > element is an applied op or a rejected op. The applied op is a map op
   > or a `SeqDelete`. The dependencies are checked in order: `left`, then
   > `right`, or `target`.
   >
   > 1. A rejected op goes to `d.rejected`, its id counts as seen, and the
   >    state of the map and the sequence does not change.
   > 2. The ops that wait on a rejected op are rejected too, transitively.
   >    So `pending()` does not keep them.
   > 3. If the map op is already applied, `apply` returns `Rejected`. If it
   >    arrives later, the release rejects the waiting op, and
   >    `Applied.rejected` counts it.
   > 4. Both paths give the same state, so `applyAll` and `merge` never
   >    stop on a rejection, and the result does not depend on the order.
3. Because a rejected op's dependency may resolve after the op names it
   (item 2.3 above, "if it arrives later"), a vector may declare, for a
   rejected op only, a device order where the op it names arrives after it.
   Every other op keeps the causal delivery that "Delivery" above requires:
   an op that is not an expected rejection must still arrive after
   everything its origin had seen, itself included.
4. A device order may also list a rejected op's index more than once, for
   a duplicate delivery. docs/crdt.md, Error handling item 4: "The first op
   with a given id wins. A later op with the same id is a `Duplicate`" —
   so a repeated, rejected id counts as seen and is not rejected again.
   Every other op is still received exactly once.
5. No vector here covers equivocation (two ops sharing one id with
   different content). docs/crdt.md, Implemented behavior and choices item
   10: the package does not detect it yet, and the planned fix — a content
   hash, or detection in a later signed op envelope — has not landed. A
   vector for it waits on that design.
6. The cases:
   1. `seq-insert-left-is-map-op`: a `seq.insert` whose `left` names a map
      op that is already applied. Two observer devices receive the insert
      before and after the map op, exercising both paths of item 2.3
      above.
   2. `seq-delete-target-is-map-op`: the same shape, for a `seq.delete`
      whose `target` names a map op.
   3. `seq-insert-rejected-chain`: an insert whose `left` names a rejected
      insert, and a delete whose `target` names that second rejected
      insert: both are rejected transitively (item 2.2 above). A valid,
      unrelated insert and a valid, unrelated map set apply normally. One
      device delivers the whole log in the opposite order from every other
      device, forcing the chain to resolve through buffering.
   4. `seq-insert-right-is-map-op`: an insert whose `left` names a good
      sequence element and whose `right` names a map op. `left` resolves
      first and is a sequence element, so checking continues to `right`,
      the second dependency, which is not: that is what rejects the op
      (item 2 above, "the dependencies are checked in order"). A device
      receives the map op before the insert, and another after; both
      reach the same state.
   5. `seq-insert-right-buffered-before-map-op`: the same ops as
      `seq-insert-right-is-map-op`. One device receives the good left
      origin, then the insert, then the map op: the insert's `left`
      resolves at once, so it buffers on `right`; the map op's later
      arrival releases and rejects it (item 2.3 above, "if it arrives
      later, the release rejects the waiting op").
   6. `seq-reject-mixed-with-concurrent-edits`: a rejected insert like
      `seq-insert-left-is-map-op`, alongside two concurrent inserts and a
      map set that do not name it or anything it touches. Every device
      merges to the same map and sequence: a rejection does not disturb
      unrelated concurrent edits.
   7. `seq-reject-duplicate-delivery`: a rejected insert, delivered twice
      on one device. State and the rejected set are the same as a single
      delivery.

## Hand checks

The reference computed every expected state. These were also traced by
hand against the paper's definitions, and they match.

1. `seq-backward-typing`.
   1. RGA: every insert has `left` `null`, so all six elements are
      children of the root. By id, greatest first: `b3` x, `a3` a, `b2` y,
      `a2` b, `b1` z, `a1` c. So `x a y b z c`: the interleaving of
      backward insertions in the paper's Section II-C.
   2. Fugue: `a1` (c) is a right child of the root, since the list was
      empty. `a2` (b) has `left` `null` and `right` `a1`; `a1` is in the
      root's subtree, so `a2` is a left child of `a1`. Likewise `a3` (a) is
      a left child of `a2`. The subtree of `a1` reads `a b c`, and that of
      `b1` reads `x y z`. The root's right children are `b1` then `a1`, so
      `x y z a b c`.
2. `seq-same-position`.
   1. RGA: `x` (`a3`) and `y` (`b3`) are children of `a` beside `c`
      (`a2`). Greatest first: `b3`, `a3`, `a2`, so `a y x c`.
   2. Fugue: `a` has a right child `c`, so both new elements are left
      children of `c`. Greatest first: `y`, `x`. So `a y x c`.

## Choices that depart from the paper

1. Same-side siblings in Fugue: the paper orders them by ID ascending
   ("lexicographic order of their IDs"). These vectors order them by id
   descending, as RGA orders siblings.
   1. Same-side siblings in Fugue are always concurrent: a node gains a
      right child only while it has none, and a left child only while it
      has none. So any fixed total order keeps Fugue's properties.
   2. With the same order in both, Fugue and RGA agree on simple
      concurrent inserts (`seq-same-position`). Where the vectors say they
      differ, the cause is the tree shape, not the tie-break.
   3. A Fugue built from the paper as written must flip its sibling order
      to pass these vectors.
   4. A later FugueMax port must reverse condition (3) of the paper's
      Definition 4 as written: when two elements have the same left and
      right origins, the greater id comes first here, not the lower.
2. Ids: the paper's IDs are pairs (replica ID, counter), compared replica
   first ("ID := (RID × N) ∪ {null}", Algorithm 1). These vectors use
   Lamport timestamps, compared counter first, as the map needs. The
   sibling order in item 1 uses this Lamport order.

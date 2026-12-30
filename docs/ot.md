# OT: the tree core of a document app, and its test vectors

The spec and the test vectors for `lsc/ot`, the operational transform (OT)
core of a document app. The maintainers build the package against the vectors.

1. The decision, as amended on Sep 30 2026 (item 2.8 below):
   1. Server-ordered OT in the Jupiter family, the method behind Google
      Docs. The ops are components on a document tree, each addressed by a
      JSON path: insert, delete, move and replace at a path, and text and
      mark edits inside a block's text. Offline edits wait against the last
      revision seen and are transformed on reconnect.
   2. Ops are signed with the existing envelope, and the server refuses
      a second op with a seen id.
2. Review changed this spec in the second round:
   1. The maintainers: offline edits travel as one batch of separate ops,
      each with its own id and time.
   2. The reviewer: the log keeps what each author signed; the log
      is a hash chain with server-signed heads; a refused id is used up;
      size limits; an error kind for an expired base.
   3. The document app's design owner chose signed heads over
      trusting the server.
   4. Later rounds, from reviews of the spec and the two packages that
      follow it: ids keyed by (author, id) and signatures checked
      first; server keys with ranges and rotation; the wire reader with
      byte caps and field checks; `batch_size` in each signed body; clipped
      error texts. The key record's shape matches a downstream
      project's.
   5. Review: no rotation reaches back over a signed
      head; a kept fork proof keeps its key record; `RotationForkProof`
      for a split view of the key record; every verifier binds statements
      to its own note; the JSON profile; `verify_log` checks each entry's
      key; `server_key` in the signed head value; `after` as a digest;
      escaped error texts.
   6. The acceptance-evidence round: an author `ForkProof` carries, for
      each body, a run of log entries inside the body's batch and the
      server's signed head at its end, in the shape of
      the downstream project's OT crate's; each shared side carries its own rotation chain
      (Signing, item 6).
   7. Until Sep 30 2026 the document was the Markdown text of a note, with
      each XML tag one atom and a literal `<` spelled `<lt/>`; the ops were
      retain, insert and delete over its units.
   8. The tree round (Sep 30 2026, relayed from a Mac: "should
      this be over an AST?", and, of tags, "these will nest a lot, so we
      should probably have ops on jsonpaths of a tree"): the document is a
      block tree, ops are components on JSON paths, marks are properties of
      text units, every block has a stable id, a transformed op is capped,
      and names take an underscore. What stayed: server ordering, revisions
      and bases; signed ops and batches with `after` and `batch_size`; the
      hash-chained log, signed heads, the key record and rotations; every
      fork proof, the shared-proof rules, the author-fork evidence, the caps
      that do not depend on the op form, and the JSON profile; the reply
      kinds and error texts. The maintainers' amendments to the brief:
      json1-style move with named results for its conflicts; a stable id in
      each block's props; paths as JSON arrays, never JSONPath strings;
      units and offsets as before inside text; caps in bytes of canonical
      JSON and a depth cap of 64. The mark model departs from the brief's
      "range marks, Peritext style" for a reason given in Choices, item 8.
   9. The reviewer's review: the key cap holds when an op
      is applied; the tree's canonical bytes are capped; mark identities
      order bytewise over UTF-8; each transform step is under the op cap
      and a message has a transform budget; a block id the tree ever held
      is never taken again; a client re-bases after every cap refusal.
   10. The third review (the reviewer and
       the maintainers): a transform step costs at least one, and an op on
       the wire is not empty; the op cap is summed from sizes the components
       keep; the caps are checked from counts kept as ops apply, not by a
       pass over the tree; a client that drops a refused edit drops its
       buffer too; a client re-bases at most 16 times in a row, with
       smaller batches each time, and tells its user what it dropped; a
       refusal it takes no step on counts for its signed head and does not
       stop it; the tag characters and variation selectors are escaped; a
       server lets go of the trees below its floor.
   11. The apply-budget round (the document app's design owner's decision, Sep 30
       2026): a message's applies, at its base and at the head, are
       charged by the block lists on each component's path and the units
       and runs of each block it edits, against a budget of 2^22 (The
       server, item 3.11.3); lsc/ot finds offsets unit by unit and edits a
       block's runs in one pass, so that a charged unit costs it about the
       same everywhere.
3. The vectors, in `lib/ot/tests/`:
   1. `vectors/*.json`: 60 scripts of clients and a server, one file per
      case.
   2. `error-vectors/*.json`: 33 ops that must be refused, one file per
      case, named by error kind.
   3. `limit-vectors.json`: each size limit at its edge and one past it,
      as build rules and sizes.
   4. `canonical-vectors.json`: the exact bytes that are hashed or signed,
      and their SHA-256.
   5. `server-fork-vectors.json`: pairs of server head statements, and
      whether they prove a server fork.
   6. `server-key-vectors.json`: head statements and rotations checked
      against a server-key record.
   7. `wire-vectors.json`: the wire reader's byte caps, and the caps on a
      body's `prov`, at their edges, in a message and in a shared author
      `ForkProof`.
   8. `author-fork-vectors.json`: author `ForkProof`s with their evidence
      of acceptance, and whether a receiver accepts each.
   9. They sit inside the package, as `lib/crdt/tests/vectors/` does for
      `lsc/crdt`. Nothing in the compiler or `lsc pkg` scans `lib/`.
4. The oracle: `tests/ot_vectors.rs`, with a reference in
   `tests/ot/reference.rs`. The expected values are its output, checked by
   hand against the rules below. The test fails if any vector disagrees.
   The ignored test `write_vectors` rewrites the scenario, canonical and
   author-fork files from the reference; a finished vector holds no
   `$head:` or `$digest:` placeholder.
5. The reference reuses, by path, the strict JSON reader in
   `tests/crdt/json.rs` and the SHA-256 and RFC 8785 JCS writer in
   `tests/crdt/reference.rs`. The SHA-256 is checked there against the FIPS
   examples. The crate gains no dependency.
6. Signatures are specified here, byte for byte, but not computed: the
   crate has no Ed25519. Their vectors are a follow-up in the downstream
   project's identity crate, which owns the keys and the `SignedOp` envelope
   ([Signing](#signing)).

## Contents

1. [Document model](#document-model)
2. [Ops](#ops)
3. [Limits](#limits)
4. [Invariants](#invariants)
5. [Canonical bytes](#canonical-bytes)
6. [Messages](#messages)
7. [The wire reader](#the-wire-reader)
8. [The server](#the-server)
9. [Server keys](#server-keys)
10. [The client](#the-client)
11. [Signed heads](#signed-heads)
12. [Verifying a log](#verifying-a-log)
13. [Signing](#signing)
14. [Errors](#errors)
15. [History, versions and forks](#history-versions-and-forks)
16. [The Markdown projection](#the-markdown-projection)
17. [Out of scope](#out-of-scope)
18. [Vector files](#vector-files)
19. [The cases](#the-cases)
20. [Choices this spec makes](#choices-this-spec-makes)
21. [Questions for the product owner](#questions-for-the-product-owner)
22. [Follow-ups](#follow-ups)
23. [Open questions](#open-questions)

## Document model

### The tree

1. A note is a tree, written as JSON: `{"body": [block, ...], "meta": {...}}`.
   1. `meta` is the front matter: an object of opaque values (item 4) under
      name keys.
   2. `body` is the list of top-level blocks.
2. A block is `{"children": [block, ...], "marks": [run, ...], "props":
   {...}, "text": "...", "type": name}`. Every block has all five members.
   1. `type` is a name, such as `paragraph`, `heading`, `code`, `quote`,
      `bullet`, `numbered`, `divider`, `image`, `database-view`, `column`,
      `slide` or `attachment`. The OT layer reads a type only to copy it;
      what a type means, and which types have text or children, are the
      note layer's rules.
   2. `props` is an object of opaque values under name keys. It always
      holds `id`, the block's stable id, a name assigned when the block is
      made and never changed by an op (Paths, item 4). Comment anchors,
      links and saved versions point at block ids, never at paths: a path
      is an address at one revision, and the transform maps paths, so ids
      keep their meaning. An id the tree has ever held is never taken by
      another block, even after its block is deleted (The server, item
      3.12), so an anchor never comes to point at other content; an undo
      of a delete inserts the block again under a new id.
   3. `text` is the block's inline content, a string. Its units are Unicode
      scalar values (Units).
   4. `marks` are the runs of the marks on the text's units (Marks).
   5. `children` are the block's child blocks, in order.
3. A name is `[a-z0-9_-]{1,64}`: a type, a key of `meta` or `props`, a block
   id, and also an author, a note id and an op id (Messages). The underscore
   is for prefixed ids such as `blk_01kx7…` (Sep 28 2026: "sortable Stripe IDs").
4. An opaque value is any JSON value under the profile of The wire reader,
   item 3, in which every number is an integer from 0 to 2^53 - 1 written
   as digits, since those are the only numbers canonical bytes carry. The
   note layer writes a decimal or a negative number as a string. An opaque
   value is replaced whole; no op reaches inside it.
5. Depth. The tree's JSON is at most 64 deep, the root object at 0 and
   every list and object counted, opaque values included: the count the
   JSON profile caps for any value it reads. A block at nesting level `L`,
   a body block at level 1, sits at depth `2L`, its members at `2L + 1`.
   So blocks nest at most 31 deep with flat props, and a path has at most
   64 segments.

### Units

1. A block's text is a sequence of units. A unit is one Unicode scalar
   value (a code point that is not a surrogate). Every offset and count
   counts units: not bytes, not UTF-16 code units, not grapheme clusters.
   1. `👍🏽` (U+1F44D U+1F3FD) is 2 units: 8 UTF-8 bytes, 4 UTF-16 code
      units.
   2. `e` followed by U+0301 COMBINING ACUTE ACCENT is 2 units.
2. Any scalar value is a unit, `<`, `>` and `&` included. There are no tag
   atoms and no reserved spellings: the tree carries structure, so text is
   only text.
3. The OT layer does not normalize text (no NFC), and it does not keep
   grapheme clusters whole. An editor deletes a whole cluster by deleting
   each of its units. `non-ascii-scalars` deletes half of a cluster on
   purpose.

### Marks

1. A mark is `{"props": {...}, "type": name}`: a type such as `bold`,
   `italic`, `code`, `link`, `comment` or `mention`, and opaque props such
   as a link's `href` or a comment's `id`. Two marks are one mark when their
   canonical JSON (JCS of the object) is one text: a mark's identity is its
   whole value.
2. A mark is a property of a unit. Each unit of a block's text carries a
   set of marks, at most 64 (Limits). Bold over `world` is the bold mark on
   each of the five units; a comment over a range is the comment mark, with
   its id in `props`, on each unit of the range.
3. A comment across paragraphs is the same mark, one id, on units in two
   blocks ("part one, part two with the same ID").
4. The snapshot writes marks as runs: `marks` is the list of the maximal
   runs of each mark, each `{"from": offset, "props", "to": offset, "type"}`
   over `[from, to)`, in order of `from`, then of mark identity. Identities
   compare bytewise over the UTF-8 of the JCS text, never by UTF-16 code
   units, JavaScript's default: a comment with the id U+E000 (bytes `EE 80
   80`) sorts before one with the id U+1F600 (bytes `F0 9F 98 80`), while
   code units (`E000` against the pair `D83D DE00`) would put it after
   (`not-normalized-marks-utf16-order`; `op-body-marks-utf8-order` in the
   canonical vectors). JCS itself sorts object members by UTF-16 code
   units, but member names are names, ASCII, so the two orders never meet
   there. A run is never empty, two runs of one mark never overlap or touch,
   and a run ends within the text. Any other list of runs is not in normal
   form and is refused (`not-normalized`, or `bad-component` for a run
   outside the text), so one set of marked units has exactly one spelling.
5. Text ops move units with their marks: a delete removes marked units and
   their marks go with them; an insert adds units carrying exactly the marks
   its component names. So whether typing at the edge of a bold run
   continues the bold is the typist's editor's decision, made when it builds
   the `ti`: the OT layer has no expand rule (Choices, item 8). Two format
   components add a mark to, or remove it from, the units of a range.

### Atoms

1. An inline atom, such as a mention or an inline embed, is one unit of
   text, U+FFFC OBJECT REPLACEMENT CHARACTER, carrying the atom's mark: for
   a mention, `{"props": {"user": "ada"}, "type": "mention"}` on that unit.
   The unit is inserted with a `ti` whose `marks` name the atom's mark.
2. An atom is one unit like any other: a delete removes it with its mark,
   an offset before it counts it once, a comment can cover it. The
   Markdown projection writes a mark that covers exactly one U+FFFC unit as
   an empty tag (The Markdown projection, item 4).
3. The OT layer does not check that a U+FFFC unit carries an atom mark, or
   that an atom mark covers only U+FFFC units. Those are the note layer's
   rules, as tag balance was.

### Paths

1. A path is a JSON list of segments, each a name (a key) or an index (an
   integer from 0 to 2^53 - 1, digits only). It is never a JSONPath string.
   A path names one of:
   1. `["meta", key]`: a key of the front matter;
   2. `["body", i]`, then any number of `["children", j]`: a block, called a
      block path. As an insert's or a move's destination it names a slot:
      the place before the block at that index, or the end of the list when
      the index is the list's length;
   3. a block path then `"type"`: the block's type;
   4. a block path then `"text"`: the block's text, for text and format
      components;
   5. a block path then `"props", key`: a key of the block's props.
2. Any other list, a key where an index is due, a key that is not a name, a
   list of more than 64 segments, or a component kind at a path it does not
   take, is `bad-path`.
3. A path is an address at one revision. The transform rewrites paths as
   concurrent ops move, insert and delete blocks (Transform).
4. `props.id` never changes: an insert, delete or replace at
   `[..., "props", "id"]` is `bad-path`.

## Ops

### Components

1. An op is a JSON list of components, applied left to right. Each
   component's path names a place in the tree as it stands after the
   components before it. An op is a list of edits, not a diff. `[]` is the
   identity op: a transform can leave one, and the log keeps it like any op
   (`delete-same-range`). On the wire an op has at least one component, since
   an op of none carries no edit: `[]` there is `empty-component`
   (`empty-component-op`).
2. The kinds, each an object with exactly these members:

   | Kind | Form | Where | Effect |
   | --- | --- | --- | --- |
   | insert | `{"i": value, "p": path}` | a block slot; a key of `meta` or `props` | puts a block at the slot, or an opaque value at an absent key |
   | delete | `{"d": true, "p": path}` | a block; a key | removes the block with its subtree, or the key |
   | move | `{"m": to, "p": from}` | a block, to a block slot | removes the block at `from`, then puts it at `to`, a slot in the tree without it |
   | replace | `{"p": path, "r": value}` | a block's `type`; a present key | sets the type (a name) or the key's value |
   | text insert | `{"at": offset, "marks": [mark, ...], "p": text path, "ti": text}` | a block's text | inserts the text's units at `at`, each carrying the marks |
   | text delete | `{"at": offset, "p": text path, "td": count}` | a block's text | removes `count` units from `at` |
   | format | `{"at": offset, "mf": mark, "n": count, "p": text path}` | a block's text | adds the mark to the `count` units from `at` |
   | unformat | `{"at": offset, "mu": mark, "n": count, "p": text path}` | a block's text | removes the mark from those units |

3. An inserted block is a whole block value (The tree, item 2), its subtree
   included, with a fresh id in every block. An inserted or replacing value
   at a key is an opaque value. `marks` of a text insert is a list of marks
   in normal form: in order of identity, bytewise over UTF-8 (Marks, item
   4), none twice.
4. A move's `to` is read in the tree after the block is removed. So a block
   cannot be moved into its own subtree: once it is removed, no path leads
   inside it. `to` equal to `from` is not in normal form. The inverse of
   `{"m": t, "p": f}` is `{"m": f, "p": t}`.
5. An offset or count is an integer from 0 to 2^53 - 1, so that JavaScript
   reads every count exactly. The reader takes the number's JSON text,
   which must be digits only: `1.0`, `1e0` and `-1` are refused.

### Normal form

1. Every op on the wire and in the log is in normal form:
   1. every component has exactly the members of its kind, and `d` is
      `true`;
   2. no empty component: no `ti` of `""`, no `td`, `mf` or `mu` of 0;
   3. no move to its own place;
   4. a `ti`'s marks are in order of identity, bytewise over UTF-8, none
      twice;
   5. an inserted block's runs are in normal form (Marks, item 4), and so
      are the runs of every block in its subtree;
   6. on the wire, the op has at least one component (Components, item 1).
2. So each component has exactly one spelling, and an op is the list its
   author wrote: two ops that differ in their components are two ops, even
   when they have one effect. The old normal form merged neighbors, since
   the retain form spelled one edit many ways; a component list does not.
3. A receiver refuses an op that is not in normal form. It does not repair
   it (`not-normalized-*`).
4. A transform drops a component that has become a no-op (a move to its own
   place, a delete of nothing, a format of no units) and never splits a
   component into empty pieces, so its result is in normal form.

### Apply

1. `apply(tree, op)` applies each component in order, then checks the caps
   on the result.
2. A component that names nothing fails with `length-mismatch`: a block or
   slot index past the list, a missing block, an offset or range past the
   text, a key that an insert finds present or that a delete or replace
   finds absent, or a move whose destination list is gone.
3. After the last component, the tree must be within the caps of Limits:
   else `text-too-long`, `too-many-nodes`, `too-deep`, `too-many-keys`,
   `too-many-marks`, `block-id-reused` or `tree-too-large`, in that order.
   So the
   caps hold for a tree built by many small ops as much as for one read
   whole: a genesis, a fork's initial tree or a snapshot is a tree that
   every op kept within them.
4. An implementation checks the caps on what the op changed, never by a
   pass over the tree. The tree before the op was within the caps, so a
   cap can only fail where the op changed something. lsc/ot keeps, with
   each block, its subtree's text units, blocks, canonical bytes and JSON
   depth, and counts of the blocks whose props pass the key cap or whose
   text has a unit past the mark cap. It also keeps the same for the tree.
   Each component brings these up to date on its path, so the caps of item
   3 are read from the tree's counts at the end of the op. lsc/ot also
   keeps, the same way, the count of the subtree's blocks of type
   `note-message`, the block itself included (`Stats.messages`). No cap
   reads it; a host rule does (The server, item 8.4).
   1. A block id check counts the ids the tree holds. The count is built
      once, when a run of ops on one tree first inserts a block. After
      that, each op adds the ids of the blocks it inserts and removes those
      it deletes. A move changes no count. At a server's head, the check is
      against every id the tree ever held instead (The server, item 3.12).
   2. What a component costs lsc/ot: its path, from the root; the text and
      runs of the block it edits, which it rewrites; and the list it puts a
      block into or takes one out of. The first component of an op to reach
      a list copies it, since the tree before the op still holds it; later
      components of the op change it in place. A delete or an unformat on a
      unit past the mark cap sweeps the block's runs once more, and a format
      sweeps the runs of its range. When a change takes out a list's
      deepest block, the list's depth is found again from the other blocks.
      The counts add nothing larger than these costs. A server's apply
      budget charges them (The server, item 3.11.3; Limits, item 4.3).

### Compose

1. An op is a list of components, so the op with the effect of `a` then `b`
   is `a` followed by `b`. There is no compose function. The protocol never
   composes a client's edits: each edit is its own op in the log ([The
   client](#the-client)).

### Transform

1. `transform(a, b, side)` rewrites `a`, which applies to tree `s`, so that
   it applies after `b`, which also applies to `s`. It rewrites `a`'s
   components past each component of `b` in turn: a component of `a` is
   transformed past a component of `b`, which is in turn transformed past
   that component of `a`, so that the next component of `a` meets `b` in
   its own coordinates. A component transforms to zero, one or two
   components.
2. `side` breaks the ties: two inserts at one place, two replaces of one
   thing, two moves of one block, a cycle of two moves, a format against an
   unformat of one mark.
   1. `left`: `a` is the earlier op in the server's order. Its insert goes
      before `b`'s; where the later op wins, `a` yields.
   2. `right`: `a` is the later op. Its insert goes after `b`'s; where the
      later op wins, `a` stands.
3. The rule is Jupiter's: the op the server ordered first goes left. The
   server transforms an incoming op with `right` against each op already
   logged. A client transforms a logged op with `left` against its own
   pending ops.
4. The rules are stated for one component `a` against one component `b`.
   Three principles cover them: a delete wins; the later op wins a tie
   over one thing; an edit follows the block it is in.
5. Paths. A component's block path, or slot, is rewritten past a structural
   `b` (a block insert, delete or move):
   1. `b` deletes the block at `d`: a block path at `d` or inside it is
      gone, and the component is dropped; a path to a later sibling of `d`,
      or through one, moves down by one. A slot in a list inside `d` is
      gone; a slot at `d`'s own index stays, since the next block takes
      that index; a slot after it moves down by one.
   2. `b` inserts a block at slot `t`: a block path at or after `t` in that
      list, or through such a block, moves up by one. A slot in that list
      after `t` moves up by one; a slot at `t` ties: the `left` op's slot
      stays, the `right` op's moves up by one, so the earlier op's block
      goes first.
   3. `b` moves the block at `f` to slot `t`: a path at `f` or inside it
      follows the block (its prefix `f` becomes `t`), and so does a slot in
      a list inside `f`. Any other path or slot is rewritten as for a delete
      at `f`, then as for an insert at `t`, with `t`'s tie rule.
6. A text or format component, a replace of a type, or an insert, delete or
   replace at a key, inside block `X`:
   1. against a structural `b`: its block path is rewritten by item 5; if
      gone, it is dropped. A meta component has no block path and is not
      affected.
   2. against a component inside another block: unchanged.
   3. against a component inside `X`: by items 7 to 10.
7. Text and text, in one block. `a` covers `[p, p + n)` (an insert of `n`
   units at `p`, or a delete or format of `n` units from `p`); `b` covers
   `[q, q + m)`.
   1. insert against insert: if `p < q`, `a` stays; if `p > q`, `a` moves
      to `p + m`; if `p == q`, `left` stays and `right` moves to `p + m`.
   2. insert against delete: `a` moves to `q` if `p` is inside `[q, q + m)`,
      to `p - m` if `p` is at or after `q + m`, else stays. An insert at
      either edge of a deleted range survives, at the point where the range
      collapses (`insert-vs-delete-*`, `delete-range-under-mark`).
   3. delete or format against insert: if `q <= p`, `a` moves to `p + m`;
      if `q >= p + n`, `a` stays; else the insert lands inside `a`'s range
      and `a` splits into two components: the units before the insert,
      `[p, q)`, and the units after it. For a delete the second piece is
      `[p + m, p + m + (n - (q - p)))`, in the coordinates after the first
      piece is applied; for a format it is `[q + m, p + n + m)`. The
      inserted units keep the marks they came with
      (`format-vs-typing-inside`).
   4. delete or format against delete: `a`'s range less the deleted units,
      mapped through the delete: `[p, p + n)` becomes `[lo, hi)` where each
      end is unchanged if at or before `q`, moves down by `m` if at or
      after `q + m`, and collapses to `q` if inside. If `hi == lo`, `a` is
      dropped (`delete-same-range`, `delete-range-under-mark`).
   5. insert or delete against format: unchanged. A format moves no unit.
   6. format against format, one mark, one adding and one removing it,
      ranges overlapping: the later op stands on the overlap. `right` is
      unchanged; `left` keeps only its units outside `b`'s range, as zero,
      one or two components (`format-vs-unformat-overlap`). Two formats that
      both add, or both remove, or that name different marks, or that do
      not overlap, are unchanged.
8. Type against type, one block: the later replace stands. `right` is
   unchanged; `left` is dropped (`type-toggle-concurrent`).
9. Key against key, one key of one object (a block's props or `meta`):
   1. insert against insert: the later value stands. `right` becomes a
      replace with its value; `left` is dropped (`key-ops-later-wins`).
   2. replace against replace: `right` is unchanged; `left` is dropped.
   3. delete against delete: both are dropped.
   4. delete against replace: the delete stands, unchanged; the replace,
      against the delete, is dropped (`delete-key-vs-replace`).
   5. An insert never meets a delete or a replace of one key: one needs the
      key absent and the other present, so no state admits both.
10. Different keys, or a key against a type: unchanged.
11. A block insert at slot `s` against a structural `b`: `s` is rewritten
    by item 5; if gone, the insert is dropped (`block-insert-concurrent`).
    Its value is not touched: no concurrent op can reach inside a block
    that does not exist yet.
12. A block delete at `d`:
    1. against a delete at `r`: dropped if `d` is at or inside `r`;
       otherwise `d` is rewritten by item 5.1 (a delete inside `d` leaves
       `d` where it is).
    2. against an insert: `d` is rewritten by item 5.2.
    3. against a move of `f` to `t`: if `f` is at or above `d`, `d` follows
       the move. If `f` is inside `d` and `t` is a slot inside `d`, `d` is
       unchanged. If `f` is inside `d` and `t` is outside it, the moved
       block has left the subtree that is being deleted, and the delete
       wins: `a` becomes two deletes, the moved block at `t` and then `d`
       (`move-out-vs-delete-of-parent`). Otherwise `d` is rewritten by item
       5.3.
    4. against anything else: unchanged.
13. A move of `f` to `t`, where `t` is a slot in the tree without the block:
    1. against a delete at `r`: if `f` is at or inside `r`, the block is
       gone and the move is dropped. If `r` is inside `f`, `t` is unchanged
       and `f` is rewritten by item 5.1. Otherwise, with `r'` the deleted
       block's path in the tree without the moved block: if `t` is a slot
       inside `r'`, the destination is being deleted, and the move becomes
       a delete of the block at its rewritten `f`: a block moved into a
       subtree that a concurrent op deletes dies with it
       (`move-into-deleted-subtree`). Else `t` is rewritten past `r'` by
       item 5.1.
    2. against an insert at `s`: `f` is rewritten by item 5.2. If `s` is a
       slot inside the moved block, `t` is unchanged; else `t` is rewritten
       past `s`, taken in the tree without the moved block, with the tie
       rule.
    3. against a move of `g` to `u`:
       1. `f == g`, two moves of one block: the later stands. `right`
          becomes a move from `u`, the block's new place, to `t`; `left` is
          dropped (`concurrent-moves-of-one-block`).
       2. `g` above `f`: `b` moves an ancestor. `f` and `t` follow it, by
          item 5.3, with `t`'s tie rule.
       3. `g` inside `f`: `b` moves a block out of, or within, the moved
          block. `f` is rewritten for the insert at `u`. If `u` is inside
          the moved block, `t` is unchanged; else `t` is rewritten past `u`,
          taken in the tree without the moved block, with the tie rule.
       4. disjoint blocks. `f` is rewritten by item 5.3. Let `g'` and `u'`
          be `b`'s block and destination in the tree without the moved
          block. If `u'` exists, `t` is rewritten past the move of `g'` to
          `u'` by item 5.3. If `u'` does not exist, `b` moves its block
          into ours, which to us is a removal of `g'`: if `t` is outside
          `g'`, `t` is rewritten past that removal by item 5.1; if `t` is
          inside `g'`, each block goes into the other, a cycle. The later
          move is a no-op: `right` is dropped. `left` becomes two
          components, the inverse of `b` (`{"m": g, "p": u}`) and then `a`
          as written, so that the client that holds `b` pending ends where
          the server does (`move-cycle-later-is-no-op`).
    4. against anything else: unchanged.
14. Consequences:
    1. TP1 holds on the whole op, since it holds for each pair of
       components and each later component meets the other op in its own
       coordinates (Invariants, item 1).
    2. A transform never makes a path into a block's own subtree, since a
       destination is read in the tree without the block and a cycle makes
       the later move a no-op.
    3. Nothing is lost but by a delete, and a delete loses exactly the
       subtree it names as the log stands, wherever concurrent moves put
       things: a block another member moved out at the same moment dies,
       and so does a block moved in. Neither member is told more than the
       log shows; the content is recoverable from the revision before the
       delete, and only from there (History, item 4).
    4. The tie-break knows nothing of meaning. When one client formats a
       range and another types at its edge, the typed units carry the
       typist's marks, whatever the server's order
       (`format-vs-typing-at-edges`).

## Limits

1. The maximums, each with its own error kind:

   | What | Maximum | Error kind |
   | --- | --- | --- |
   | Units of text in a tree, all blocks together | 1,048,576 (2^20) | `text-too-long` |
   | Units in one `ti` | 65,536 (2^16) | `insert-too-long` |
   | Components in one op | 4,096 | `too-many-components` |
   | Depth of the tree's JSON | 64 | `too-deep` |
   | Blocks in a tree | 131,072 (2^17) | `too-many-nodes` |
   | Keys in one `meta` or `props` object | 64 | `too-many-keys` |
   | Marks on one unit | 64 | `too-many-marks` |
   | Canonical bytes of one opaque value | 16,384 (2^14) | `value-too-long` |
   | Canonical bytes of the tree | 16,777,216 (16 MiB) | `tree-too-large` |
   | Canonical bytes of a transformed op, at every step | 262,144 (256 KiB) | `op-too-large` |
   | Transform steps one message may cost (The server, item 3.11.1) | 1,048,576 (2^20) | `revision-expired` |
   | Apply charge one message may cost (The server, item 3.11.3) | 4,194,304 (2^22) | `revision-expired` |
   | Ops in one batch | 1,024 | `batch-too-large` |
   | An index, offset, count or time | 2^53 - 1 | `bad-component` |
   | A name | 64 characters | `bad-path`, `bad-component`, `bad-author`, `bad-doc`, `bad-id` |
   | Members of one body's `prov` (Messages, item 2.10) | 64 | `bad-prov` |
   | Canonical bytes of one body's `prov` | 16,384 (2^14) | `bad-prov` |
   | Levels below one body's `prov` | 60 | `bad-prov` at a client; `unreadable` on the wire |

2. Why these: each bounds the work one message can cause, or the size of
   the tree. A paste larger than one insert, or a longer offline session
   than one batch, splits into several ops or batches ([The
   client](#the-client), item 2). The op cap is the byte cap of a body
   (The wire reader, item 2.4.2) applied again after the transform, so that
   a logged op is never larger than an op on the wire (The server, item
   3.12).
3. The caps on an op and its values (`insert-too-long`, `too-many-keys` on
   the `props` of a block or mark in a value, `too-many-marks` on a `ti`,
   `value-too-long`, `too-many-components`) are checked while reading, and
   the reader stops at the first unit past them. An opaque value is not
   looked into: only its canonical bytes are capped. The caps on the tree
   (`text-too-long`, `too-many-nodes`, `too-deep`, `too-many-keys` on
   `meta` or a block's props, `too-many-marks` on a unit,
   `block-id-reused`, `tree-too-large`) are checked when an op is applied
   and when a server opens a note at its genesis, so that no sequence of
   small ops grows an object, a unit or the tree past them: 64 single-key
   inserts fill `meta`, and the 65th is refused; a mark of many kilobytes
   over a long text, then an op of 4,096 one-unit inserts that splits its
   run 4,096 times, would add megabytes to the snapshot at each step, and
   the tree cap refuses the op that passes 16 MiB.
4. The work of one message. The figures are for lsc/ot on the reference
   machine, an M-series Mac, from the benchmark program (What the oracle
   checks, item 11). The ratios that program checks hold on any machine.
   1. Transform: the budget bounds it, at about 7 s a message at most
      (The server, item 3.11.1.2), with each transformed op at most 256 KiB
      at every step. A step's charge counts the pieces a split can make and
      the bytes a step copies, and the reference's work is held to at most 8
      units a unit of charge (The server, item 3.11.1.1.5).
   2. Cap checks: no pass over the tree, since the counts are kept as ops
      apply (Apply, item 4). A batch of 1,024 one-unit inserts beside a
      block of 100,000 runs takes about 250 ms; a check of each apply over
      the whole tree, as before this round, sorted that block's runs 2,048
      times.
   3. Apply: the apply budget bounds it, at about 2 s a message at most
      (The server, item 3.11.3). A message applies its own ops at the base,
      at most about 27,000 components, since a message is at most 1 MiB
      and a component at least 38 bytes, and the transformed ops at the
      head, which splits around concurrent inserts can make up to 2^20
      more. A component costs lsc/ot the text and runs of the block it
      edits, which it rewrites, and the block lists on its path, which it
      copies, shifts or looks through (Apply, item 4.2); the budget charges
      exactly these. Before it, the dearest message, a delete split into
      2^20 pieces in a block of 2^20 units, cost lsc/ot about 70 s, and
      4,096 block deletes in a body of 120,000 blocks about 146 s on this
      round's machine. This round also made lsc/ot's cost of a charged
      unit about even:
      1. An offset in non-ASCII text is found unit by unit, not byte by
         byte, and a delete's end from its start. In a text of 1,048,000
         four-byte scalars, a one-unit delete at unit 500,000 took 345 ms;
         one at unit 1,000,000 now takes 37 ms.
      2. A run edit passes over the block's runs once and sorts nothing: an
         insert in a block of 10,000 runs fell from 22 ms to 5 ms.
      3. The mark-cap sweep counts each run once, however many marks a unit
         carries, and the runs' bytes are summed from their marks' keys.
5. A client applies a logged op without the tree caps (The client, item
   10), so a server that holds a key of the note can grow a client's tree
   without limit, up to the client's memory. The client holds two trees:
   what it shows and the tree at `known`. An honest server sends entries
   within the op cap, and a tree within the tree cap. This spec sets no
   bound of the client's own; a client that wants one stops when its tree
   passes it, as on a fork.
6. On the wire, a value inside a message sits six levels below the
   message's root, so the JSON profile's depth of 64 binds a value in one
   op before the tree's depth does: a deep subtree is built over several
   ops.
7. `limit-vectors.json` tests each limit at its edge and one past it.

## Invariants

1. TP1 must hold for every two ops `a` and `b` on one tree `s`, where the
   server ordered `a` first:

   ```
   apply(apply(s, a), transform(b, a, right))
     == apply(apply(s, b), transform(a, b, left))
   ```

   Where the two orders both refuse (two inserts of one block id), they
   refuse with one kind.
2. TP2 is not required. TP2 is the condition that transforming one op past
   two concurrent ops gives the same result in either order. It matters when
   peers apply concurrent ops in different orders. Here one server orders
   every op, batches included, and every client transforms only along that
   order, so the server's order is the only order. TP1 is enough
   (Jupiter's design; Nichols et al., "High-Latency, Low-Bandwidth
   Windowing in the Jupiter Collaboration System", UIST 1995, not
   re-checked here).
3. No two blocks in a tree share an id, no op changes a block's id, and no
   block takes an id the tree ever held. So an id names one block at every
   revision, and a reference to it never finds other content.
4. Every op in the log is in normal form, and `apply` of log entries 1 to
   `n` to the initial tree gives the tree at revision `n`.
5. The log is a hash chain, and a replay of its signed bodies gives the
   log back exactly ([Verifying a log](#verifying-a-log)).

## Canonical bytes

1. Every hash and every signature is over a domain prefix, then the
   RFC 8785 JCS text of a JSON value, as UTF-8.
   1. JCS sorts object members by the UTF-16 code units of their names and
      writes no whitespace.
   2. Only the integer subset of JSON numbers appears: every number is an
      integer from 0 to 2^53 - 1, written in decimal.
   3. Strings escape `"` and `\`, write `\b \f \n \r \t` for those
      controls, write other controls below U+0020 as `\u00xx` in lowercase
      hex, and write every other scalar value as itself.
   4. The prefixes follow the CRDT format's `foundry-op-v1\n` style: a name, a
      version and one newline.
2. The values:

   | Prefix | Value | Used for |
   | --- | --- | --- |
   | `foundry-ot-genesis-v1\n` | `{"doc", "server_key", "tree"}`: the note, its first server key, its initial tree as JSON | the head of revision 0 |
   | `foundry-ot-op-v1\n` | the op body ([Messages](#messages)) | the author's signature |
   | `foundry-ot-entry-v1\n` | `{"body", "op", "prev", "revision"}` | an entry's hash |
   | `foundry-ot-head-v1\n` | `{"doc", "head", "revision", "server_key"}` | the server's signature on a head |
   | `foundry-ot-rotate-v1\n` | `{"doc", "new_key", "revision"}` | the outgoing server key's signature on a rotation |
   | `foundry-ot-message-v1\n` | `{"ops": [body, ...]}` | the digest the server keeps of a message (The server, item 4.3) |

3. A hash is the SHA-256 of those bytes, written as 64 lowercase hex
   digits.
4. Keys and signatures:
   1. A key is an Ed25519 public key, written as 64 lowercase hex digits;
      a key is its own id.
   2. A signature is an Ed25519 signature over the canonical bytes,
      written as 128 lowercase hex digits.
   3. Verification is strict: a signature whose `S` is not below the group
      order (non-canonical `S`) is refused, and so is a key of small order.
      A signature that fails is `bad-signature`.
   4. In this repository's vectors, every signature is modeled as `"valid"`
      or `"invalid"` ([Signing](#signing), item 3).
5. The OT formats replace the CRDT format's `foundry-op-v1\n` for the document app. They
   are separate formats with their own prefixes: an OT op is not a CRDT
   op, and neither wraps the other. Only the replica-key binding is shared.
6. The head of revision 0 is the genesis hash. The head of revision `n` is
   the hash of entry `n`.
7. An entry's hash covers the author's signed body, but not the author's
   signature. The chain commits to what was signed; the signature is kept
   beside the entry and checked on its own, so a re-encoding of one valid
   signature cannot change a head.
8. The tree in a genesis value, and every block in an op, is the JSON of
   The tree, item 2, with marks as runs in normal form, so one tree has one
   canonical text.
9. `canonical-vectors.json` gives the exact bytes and digest for each of
   the six kinds, nine cases, with escapes, non-ASCII text, an atom unit,
   members out of order, and two marks that UTF-8 byte order and UTF-16
   code-unit order sort differently (Marks, item 4).
   1. `op-body-prov` is a body with a `prov` (Messages, item 2.10): the
      member sits between `op` and `time`, in JCS order.
   2. `op-body-prov-changed` is the same body with one number in its
      `prov` changed. Its bytes and digest differ, so a signature over one
      fails over the other.

## Messages

1. A message is a batch of one or more signed ops:
   `{"ops": [{"body", "replica_key", "sig"}, ...]}`.
   1. `body`: what the author signs for that op, below.
   2. `replica_key`: the author's replica key, 64 lowercase hex digits.
   3. `sig`: the signature over the body, after `foundry-ot-op-v1\n`, under
      that key, 128 lowercase hex digits ([Signing](#signing)).
2. The body:
   `{"after", "author", "base", "base_head", "batch_size", "doc", "id", "op", "time"}`,
   and `prov` when the op has one (item 2.10).
   1. `author`: the signer, a name, `[a-z0-9_-]{1,64}`.
   2. `doc`: the note's id, a name.
   3. `id`: the op's own id, a name, opaque to `lsc/ot`, and unique per
      author in a note: the server keys ids by (author, id). The reference
      and the vectors use `<client>-<n>`, with `n` counting the client's
      edits from 1.
      1. A client must never reuse an id, even after a restore from a
         backup or a reset of its edit counter. A reused id with a new body
         is an author fork (Signing, item 6.9.1).
      2. So a client puts a random part in each id, at least 64 bits,
         chosen fresh each time the client starts and never saved with its
         state, such as `<client>-<random>-<n>` with 16 hex digits of
         random, or a prefixed id such as `op_<time><random>`. Then no id a
         restored client mints repeats one the saved client minted after
         the save. `lsc/ot` does not check the form.
      3. The ids minted before the save need their own rule, since the
         saved client may have gone on to use them. The message in flight
         keeps its ids: it was signed under them, and the restored client
         resends it byte for byte, so the server's reply settles it ([The
         client](#the-client), item 7.6). A buffered op is unsigned and
         unsent, but the saved client may have transformed it and sent it
         under its id with another body; so buffered ops take fresh ids at
         every restore, from the new random part (item 7.5).
   4. `after`: the SHA-256, as 64 lowercase hex digits, of the canonical
      bytes of the previous op's body in the batch (`foundry-ot-op-v1\n`
      and its JCS text), or `null` for the first op. It chains each body to
      the whole body before it, not only to its id.
   5. `base`: the revision the batch's first op applies to. Each later op
      applies to the tree after the op before it, as the client made them.
   6. `base_head`: the head of revision `base` as the client computed it.
      It binds the message to the history the author saw, not only to a
      number.
   7. `batch_size`: the number of ops in the batch, 1 to 1,024. With
      `after`, it stops anyone who relays the message from cutting or
      regrouping a batch.
   8. `time`: the client's clock when the edit was made, in milliseconds
      since the Unix epoch, an integer from 0 to 2^53 - 1. The server
      stores it and does not use it for order.
   9. `op`: the op, a list of components ([Ops](#ops)).
   10. `prov`: the op's provenance, optional. The document app's merge batch puts here
       the fork, fork entry and merge that the op comes from. `lsc/ot`
       carries it and gives it no meaning: it never reads a member, and the server, the transform
       and the log treat two bodies that differ only in `prov` as two
       bodies.
       1. A body with no `prov` leaves the member out. Its bytes are the
          nine-field bytes, so every body, signature and vector made before
          `prov` stays valid.
       2. `prov` is an object of 1 to 64 members. `{}` and `null` are
          refused, so that a body has one encoding.
       3. Every number in it, at any depth, is an integer from 0 to
          2^53 - 1, as the canonical bytes allow (Canonical bytes, item
          1.2).
       4. Its JCS text is at most 16,384 bytes, and the body's 256 KiB cap
          (The wire reader, item 2.4.2) counts it.
       5. No value sits more than 60 levels below it. A body's `prov` is at
          depth 4 of a message, so the JSON profile's depth of 64 (The
          wire reader, item 3.3) binds here; the client checks it before
          it sends. In a shared author `ForkProof`, an entry's body sits
          one level deeper, and the proof's depth cap is 65 to match
          (Signing, item 6.7.3).
       6. Else the reader refuses the batch with `bad-prov` (The wire
          reader, item 2.4.9), and a client refuses the edit with
          `bad-prov`.
       7. `prov` is inside the signed body. A `prov` changed after signing
          fails the author's signature, and it changes the `after` of the
          next op of the batch (`op-body-prov-changed`,
          `server-prov-fields`).
       8. `prov` is its author's claim, and nothing in `lsc/ot` checks it.
          The signature ties it to the author, not to the truth, and no
          host `Validator` sees it. The document app's export job checks each trunk
          entry's `prov` against the fork log that it names.
3. Every op of a batch has the same author, doc, base, base head and batch
   size, and the `after` values chain the ops in order. Each op has its
   own `prov`, or none.
4. A client online sends a batch of one op in the common case. A batch of
   several ops is the buffer sent after an ack or on reconnect ([The
   client](#the-client), item 2).

## The wire reader

1. The server reads each message with a reader that stops at the first
   byte or unit past a limit, before it parses more. Its refusals record
   nothing.
2. The checks, in order:
   1. The message text is at most 1 MiB (1,048,576 bytes). The reader
      counts bytes before it parses.
   2. It is JSON under the profile below, and an object with one member,
      `ops`, a list; else `unreadable`. The profile never refuses a number
      for its value: whether a number fits is a field rule, checked in
      item 2.4.
   3. `ops` is not empty (`empty-batch`) and has at most 1,024 items
      (`batch-too-large`, without reading them).
   4. For each signed op, in order:
      1. it is `{"body", "replica_key", "sig"}`, the key is 64 lowercase
         hex digits, and the signature has its form; else `unreadable`;
      2. the body's canonical bytes, `foundry-ot-op-v1\n` and its JCS
         text, are at most 256 KiB (262,144 bytes); else `unreadable`;
      3. the body has exactly the nine fields, or the nine and `prov`;
         else `unreadable`. The byte cap (item 2.4.2) and this shape check
         both give `unreadable`, so their order changes no reply;
      4. `author`, `doc` and `id` have their charset and length: else
         `bad-author`, `bad-doc`, `bad-id`;
      5. `base` is digits only, as a count's text (Components, item 5),
         from 0 to 2^53 - 1; a fraction, an exponent or `-0` is
         `bad-component`, and so is a negative `base`. So `1.5`, `1.0`,
         `1e2`, `1e999` and `-0` are all `bad-component`, although some of
         them name integers. This is the field's rule, so the order is:
         the profile reads the number, then this item refuses it;
      6. `base_head` is 64 lowercase hex digits, and `after` is `null` or
         64 lowercase hex digits; else `unreadable`. A malformed `after`
         and a malformed `base_head` get the same kind;
      7. `batch_size` is digits only, as a count's text, from 1 to 1,024,
         and `time` is digits only from 0 to 2^53 - 1; a fraction, an
         exponent or `-0` is `bad-component`;
      8. `op` parses (Errors, item 1.1);
      9. `prov`, if present, holds to Messages, item 2.10, checked in that
         item's order: an object, 1 to 64 members, depth, numbers, then
         bytes; else `bad-prov`. On the wire the depth check never fires:
         the profile's depth check (item 3.3) refuses the message first,
         as `unreadable`. It can fire on a side's `signed` body in a
         shared author `ForkProof`, whose depth cap is one level deeper
         (Signing, item 6.7.3).
   5. The ops share their author, doc, base, base head and batch size;
      `batch_size` is the number of ops; each `after` is the digest of the
      body before it. Else `unreadable`.
3. The JSON profile:
   1. The text is UTF-8 and RFC 8259 JSON, with no byte-order mark.
   2. An object with two members of one name is `unreadable`, wherever it
      is. Implementations should check names with a hash set, so the check
      stays linear in the object's size.
   3. The top-level value is at depth 0, and no value is deeper than 64.
   4. The profile accepts any RFC 8259 number. The field rules decide: a
      number field is digits only, as a count's text (Components, item
      5), within the field's range; a fraction, an exponent or `-0` is
      `bad-component`, and so is a negative number or one above the
      field's maximum (item 2.4). A number the reader cannot represent at
      all, such as `1e999`, is also `bad-component` at its field, never
      `unreadable` (`server-number-fields`).
   5. Strings hold no lone surrogate, in raw text or in `\u` escapes.
4. `unreadable` is the reader's reply for anything it cannot read as a
   message: over a byte cap, not JSON, or not the shape above. The other
   kinds name the field at fault.
5. The 256 KiB body cap can bind before the 65,536-unit insert limit: a
   `ti` of 65,536 four-byte scalars is itself 256 KiB.
6. `wire-vectors.json` tests both byte caps at their edge and one past it,
   and the `prov` caps of bytes, members and depth;
   `server-boundary-fields` and `server-prov-fields` test the field checks.

## The server

1. Each note has one ordering server. Revision `n` is the tree after `n`
   log entries; revision 0 is the initial tree.
2. The log keeps, for each entry, what the author signed and what the
   server did with it: `{"body", "hash", "op", "prev", "revision"}`, plus
   the author's signature and the server's signed head.
   1. `body`: the signed body, exactly as sent.
   2. `op`: the op as transformed and applied.
   3. `prev`: the head of the revision before; `hash`: this entry's head.
3. The server handles one message at a time, in arrival order: first the
   wire reader, then these checks. It checks the whole batch before it
   logs any of it, so a batch is logged all or not at all.
   1. The wire reader's checks ([The wire reader](#the-wire-reader)).
   2. The server applies the batch limits again when it is handed a
      message by another path: `empty-batch`, `batch-too-large`.
      1. `lsc/ot`'s server also checks again `author`, `doc`, `id`,
         `base`, `time`, `op` and `prov` (The wire reader, items 2.4.4 to
         2.4.9). Then it checks each body's 256 KiB cap (item 2.4.2), which
         counts the `prov`: over it is `unreadable`.
      2. A `prov` longer than 16,384 bytes is `bad-prov` before it is
         parsed: the body must hold the `prov`'s JCS text, and that text
         is at most 16,384 bytes.
   3. If any op's signature does not verify under the key bound to the
      author: reply `bad-signature`, and record nothing. Every later check,
      and every record the server keeps, is about a message the author
      really signed.
   4. The server knows ids by the pair (author, id), never by the id alone.
      If any of the batch's pairs is already known, accepted or refused:
      1. If that pair was accepted in this same message (same digest,
         item 4): reply `duplicate` with the batch's ids and the original
         revision and signed head of its last op. Log nothing. A retry is
         idempotent. Since batches are logged atomically, there is no
         partly logged batch.
      2. If that pair was refused in this same message (same digest):
         send the stored refusal again, with its original revision and
         signed head (`server-refused-retry`).
      3. Otherwise: reply `op-id-reused`.
   5. If the batch names one id twice: reply `op-id-reused`.
   6. If its document is not this note: reply `wrong-document`.
   7. If `base` is above the head revision: reply `unknown-revision`.
   8. If `base` is below the server's floor: reply `revision-expired`.
   9. If `base_head` is not the head of revision `base`: reply
      `head-mismatch`. This refusal names revision `base` and its signed
      head, not the current head (`server-head-mismatch`).
   10. If an op does not apply to the client's own tree (the first to the
       tree at `base`, each later one after the ones before it): reply its
       error (`length-mismatch`, or a cap of Apply, item 3). This is before
       any transform (`server-length-checked-at-base`). Each component
       applied here counts against the apply budget (item 3.11.3).
   11. Let `C` be the ops logged after `base`. For each op `c` of the
       batch, in order: for each `s` in `C`, in order,
       `c' = transform(c, s, right)` and `s' = transform(s, c, left)`; then
       `c = c'` and `s = s'` in place in `C`. The next op of the batch is
       then transformed past `C` as updated.
       1. The transform budget. Before each step the server adds the
          step's cost to the message's total. The cost is the product of
          the weights of `c` and `s`, each against the other, as they
          stand. If the total passes
          1,048,576 (2^20), reply `revision-expired`: the message is too far
          behind, the floor's own meaning. The budget is a rule of this
          spec, the same on every server, since a client must be able to
          count on it. A refusal here uses up the message's ids like any
          other, and the client re-bases (The client, item 10).
          1. An op's weight, against the other op of the step: the sum of
             its components' weights, and at least one. A component weighs
             its size times its pieces, so that the charge counts what the
             step can make of it and copy, not only what it starts as.
             1. Size: a block insert or delete weighs the indexes of its
                path, and a move the indexes of both its paths, since a
                transform rewrites every path past them. Any other
                component weighs one. Each full 1,024 bytes of the
                component's canonical JSON adds one, since a step may copy
                the component, its text, block or marks included, once for
                each component of the other op it meets. lsc/ot's
                `componentBytes` measures each component's canonical JSON
                before the charge, walking its paths and marks, in work
                linear in the op's own size, which the op-size limit bounds;
                no superlinear measure may go there.
             2. Pieces: one, plus the most components a split in this step
                can add to it (Transform, items 7.3, 7.6, 12.3 and 13.3.4).
                A split adds at most one piece for each piece of the other
                op that can split it:
                1. a text delete: one for each text insert of the other op;
                2. a format: one for each text insert of the other op, and,
                   for each format of the other op, one plus the text
                   inserts of this op, since that format can itself split
                   around them first;
                3. each of these two at most its count less one, since
                   every piece holds a unit;
                4. a block delete: for each move of the other op, one plus
                   the moves of this op, since a move can split around a
                   move of this op first;
                5. a move: one for each move of the other op;
                6. any other component: none. An insert and a key, type or
                   prop component never split.
             3. So every step costs at least one, an entry of no components
                included, and a step costs at least the product of the two
                ops' component counts. Without the floor of one, an entry
                of no components cost nothing, and a message could run
                steps without limit.
             4. Without the pieces and the bytes, the charge did not bound
                the work (from review). A delete
                or format split around m concurrent inserts was charged m,
                while each insert takes the pieces as they stand, about m²
                pairs of components; and every step copied text, block and
                mark payloads that weighed one. In the reference, a delete
                around 1,024 inserts in one entry did 2,212,846 units of
                work (item 5) for a charge of 1,024; it is now charged
                1,049,600, past the budget, and refused before the step.
             5. The bound. A unit of work is one component taken past one
                component, or 1,024 bytes of components copied. A step
                meets each pair of pieces four times, since each of its two
                transforms takes each piece past the other both ways round.
                The test `the_transform_charge_bounds_the_work`
                (tests/ot_vectors.rs) counts the reference's units of work
                and holds each step to at most 8 a unit of charge. At this
                round: 2.1 on a delete split around 16 to 1,024 inserts, 2.2
                on eight formats split around 256 inserts, 2.1 on a block
                insert of 60,000 units and on a text insert of 60,000
                scalars, 1.6 on a format of a 16 KiB mark, 0.7 on a block
                delete split around 64 moves, and at most 4.8 on 30,000
                random pairs of up to 18 components, mostly moves. Under the
                former weight the same fixed cases were 36 to 2,161 a unit
                of charge, and the random pairs up to 5.2.
             6. The pieces are what a step can make, counted before it runs,
                so the charge is high where no split happens: a delete of a
                selection behind an entry of one text insert costs 2, where
                it cost 1. A one-unit delete never splits, and a typed unit,
                a paste or a block insert gains no pieces.
          2. What a message costs lsc/ot at the budget, on the reference
             machine under load (Limits, item 4): the dearest steps per
             unit of cost are the smallest. One text component against
             one, 2^20 times, takes 5 to 7 s. Near the budget, the dearest
             split, a delete around 1,023 inserts in one entry, takes about
             6% of that; 22 moves at the top level against 22, and
             3 moves 40 levels deep against 3, take under 1 ms, since their
             pieces count cycles that disjoint moves do not make (lsc/ot's
             benchmark program, on an M-series Mac at this round: 1,021 ms
             for the calibration, 59 ms for the split). A step never scans
             an op's text or a block's subtree (item 3.11.2). So one
             message costs a server at most about 7 s of transform, from
             any member. The former claim of about 2 s did not hold: an
             entry of no components cost nothing, and the op cap re-summed
             every byte of the op at every step.
          3. What fits: a batch of 1,024 one-component text ops behind 1,024
             one-component text entries, an offline session of a thousand
             keystrokes behind a thousand of others', costs 1,048,576, the
             budget exactly. So do a 4,096-component paste, at the
             component cap, behind 256 one-component entries, and a
             one-component op behind 2^20 one-component entries, and a paste
             of 60,000 four-byte scalars, which weighs 235 for its 234 KiB,
             behind 4,096 one-component entries (962,560). What does
             not fit: a 4,096-component op behind one 4,096-component entry
             (2^24), a batch at the caps behind a long run of large
             entries, many deep moves, many moves against many moves, or a
             delete of a long range behind one entry of 1,024 or more
             inserts inside it (1,025 × 1,024). A delete or format of more
             than one unit costs 2 a step behind a one-insert entry, so a
             batch of 1,024 of them behind 1,024 keystrokes is twice the
             budget. So honest batches at the caps do not always fit. The budget is the smallest that admits the
             offline session above. When both sides type in one block,
             that session's applies charge 2,096,128, plus 2,048 for each
             unit and run of the block and each block of the lists on its
             path: within the apply budget while those number at most
             1,024 (item 3.11.3.5).
          4. A refused client is not stuck: its catch-up arrives whatever
             the refusal, so its resend is based at or near the head, where
             `C` holds only what arrived meanwhile, and each resend in a
             row is smaller (The client, item 10). The budget binds only a
             client that stays as far behind as others write.
       2. After each step, if `c'`'s canonical JCS text is over 256 KiB
          (262,144 bytes), reply `op-too-large` at once. The cap holds at
          every step, not only at the end, so a transform stops early, and
          holds a larger op only inside one step, whose pieces and bytes
          the charge counted before it ran (item 3.11.1.1). An
          implementation sums the size from sizes each component keeps:
          lsc/ot keeps a text insert's string length and an inserted
          block's canonical bytes. So the check costs the length of the
          components' paths and marks, never of an op's text or a block's
          subtree.
       3. The apply budget. Each component the server applies adds its
          charge to the message's apply total as it applies: at the base,
          to the client's own tree (item 3.10), and at the head, after the
          transform (item 3.12). If the total passes 4,194,304 (2^22), reply
          `revision-expired`, as for the transform budget, and apply no more.
          The budget is a rule of this spec, the same on every server, since
          a client must be able to count on it. A replay applies none
          (Verifying a log, item 2.5).
          1. A component's charge, on the tree as the component finds it, is
             the sum of:
             1. the length of each block list its path indexes into, from
                the body down to the list that holds the block or slot it
                names; for a move, both its paths, its destination in the
                tree without the block;
             2. for an edit of a block's text, marks, type or props, that
                block's text units plus its runs (Marks, item 4).
             A component on `meta` charges 1, and every component at least
             1. So a text insert in the first of three body blocks, whose
             text is 10,000 units under 2 runs, charges 10,005 at the base
             and as much again at the head.
          2. Why these: they are what lsc/ot's apply costs (Apply, item
             4.2). It rewrites the text and runs of the block it edits;
             shifts the list it puts a block into or takes one out of;
             copies each list an op first reaches; and looks through a list
             again when its deepest block goes. The document app's design owner's
             decision charged the block's units and runs. The path's lists
             were added when this round measured that work unbounded
             without them: 4,096 block deletes in a body of 120,000 blocks
             cost lsc/ot 146 s, and 1,024 one-unit inserts in that body's
             first block, one op each, 22 s, each component charging almost
             nothing by its block.
          3. Why 2^22: it is the smallest power of two that admits every
             message of one one-component op at the head, on any tree within
             the caps. Such a component charges at most about 1.6 million:
             2^20 units, fewer than 420,000 runs in 16 MiB, and path lists
             that hold at most the tree's 131,072 blocks, or twice that for a
             move. Twice that, for the base and the head, is under 2^22. So a
             client that sends less after each refusal (The client, item
             10.5) gets an edit through, one component at a time. A budget of
             2^21 would leave a block of more than about a million units and
             runs that takes no edit at all.
          4. What a message costs lsc/ot at the budget, measured on this
             round's machine, a Mac mini, with other sessions running: the
             dearest charged unit is a run. On a block of 131,072 runs, 64
             marks in runs of 64 units over 262,144 units, each component
             charges 393,217: five one-unit inserts take about 2.0 s as five
             ops, and 1.4 s as one; a sixth is refused, after about 1.9 s.
             On a block of 131,072 one-unit runs, 32 marks on each of 4,096
             units, eleven formats or unformats over the whole block took
             1.2 s at three quarters of the budget. At about the budget, 100
             block deletes in a body of 20,000 blocks take 0.9 s, 100 deletes
             and inserts of the deepest block's child 0.2 s, and four deletes
             near the end of 524,000 four-byte scalars 0.1 to 0.3 s, with the
             calibration at 9 s, under load. So one message costs a server at
             most about 2 s of applies, and with the transform budget about
             9 s, from any
             member. The benchmark program times these attacks against the
             calibration (What the oracle checks, item 11).
          5. What fits: a batch of n one-component ops in one block, each
             charging S with its path's lists, charges about 2nS + n(n - 1)
             when each op adds a unit, its base and the head together. So
             1,024 one-unit inserts fit in a block of up to about 1,500
             units and runs, and a thousand-keystroke batch in a block of
             10,000 units does not: about 200 such ops fit. That honest
             batch is refused, and its client's resends get through at 128
             ops, after five refusals (The client, item 10.5). The budget
             cannot admit it and keep the 2 s bound: 1,024 ops on 10,000
             units charge about 21 million, five times the budget, and on
             the dearest blocks that charge would cost lsc/ot about 10 s.
             Each component charges its path's lists too, so in a note of
             100,000 top-level blocks every edit charges 100,000 more, and
             about 20 one-component ops fit a message. Lighter applies would
             let the budget grow (Follow-ups, item 6).
          6. A refusal here, like the transform budget's, uses up the
             message's ids, and the client re-bases (The client, item 10).
   12. If a transformed op does not apply to the head (`text-too-long`,
       `too-many-nodes`, `too-deep`, `too-many-keys`, `too-many-marks`,
       `block-id-reused`, `tree-too-large`), reply that error. Each
       component applied here counts against the apply budget too, before
       the caps on the op's result (item 3.11.3). At the head,
       the id check of Apply counts every id the tree has ever held, in its
       genesis or in any accepted insert, and every id the message inserted
       before: if a block the op inserts, or a block in that block's
       subtree, has one, reply `block-id-reused`. A deleted block's id is
       not free again, so an anchor to it never finds other content
       (`server-block-id-reused-after-delete`). This check takes the place
       of the check for two blocks with one id, in the same place in the
       order of the caps: any such pair holds an id the op inserts, which
       the tree held before or the message inserted twice. So a logged op is never
       larger than a body on the wire, which bounds every log entry and
       every proof (Signing, item 6.8). A delete or format split around
       many concurrent inserts is what grows (`transformed-bytes` in the
       limit vectors); an honest client whose op is refused this way sends
       the edit again as several smaller ops (The client, item 10).
       1. Then the host's rule, on that op at the head (item 8). If it
          refuses, reply its kind, or `host-rule` for a kind not of the
          form `<namespace>:<rule>`. The next op of the batch is checked
          only after this one passes.
   13. Append one entry per op, with consecutive revisions, each `prev`
       the head before it, and sign each new head with the current server
       key ([Server keys](#server-keys)).
   14. Reply `ack` with the batch's ids, and the revision and signed head
       of its last op.
   15. Send the new entries, in order, each with its signed head, to every
       other connected client.
4. What the server records:
   1. A refusal of a message whose signatures verified uses up every
      (author, id) pair it names that the server did not know. The same
      message again gets the same refusal; any other message from that
      author with one of those ids gets `op-id-reused`. So the server
      never holds two bodies for one author and id, and an honest author
      starts over with new ids (`server-unknown-revision`).
   2. Since pairs are keyed by author, and a message's author is proved
      by its signatures, no one can use up another author's ids. Mallory's
      message naming `alice-1` uses up only (mallory, alice-1); a message
      that claims to be Alice's but that Mallory signed fails item 3.3
      and records nothing (`server-id-squatting`).
   3. The server keeps, for each refused message, only its digest and its
      reply, and for each used-up pair, the digest. The digest is the
      SHA-256 of `foundry-ot-message-v1\n` and the JCS text of
      `{"ops": [body, ...]}`, signatures left out. Accepted pairs map to the
      digest and the revision of the message's last op; the message itself
      is in the log. So memory grows with the ids authors really signed,
      not with the size of refused messages.
   4. Nothing is recorded for a message the reader refuses, or for one
      with a bad signature.
5. Replies. Each names a revision and carries that revision's signed head,
   `{"head", "server_key", "sig"}`, as the server signed it when the
   revision was made:
   1. `{"doc", "head", "ids", "kind": "ack", "revision"}`: the batch's last
      revision;
   2. `{"doc", "head", "ids", "kind": "duplicate", "revision"}`: the
      original last revision;
   3. `{"doc", "error", "head", "ids", "kind": "error", "revision"}`: the
      server's head when it refused, or, for `head-mismatch`, the base.
      A reader refusal names no ids.
   `ids` lists the batch's ids in order. The reply's other fields are not
   signed; only its signed head counts toward a `ServerForkProof`.
6. The floor is server policy: the oldest base the server transforms
   from. With the transform budget (item 3.11.1) it bounds the transform
   work of a late message. The log itself is kept whole, so catch-up and
   verification work from any revision (`server-revision-expired`). A
   server need keep the tree only of the revisions from the floor up,
   since item 3.10 reads the tree at a base the floor admits. lsc/ot lets
   go of the trees below the floor when the floor moves up, and refuses a
   base below the trees it kept with `revision-expired`, as a base below a
   floor it had.
7. The server orders a batch like any other ops: its ops take consecutive
   revisions, and each is transformed only past ops ordered before it. So
   TP1 still suffices, and a batch costs no extra round trip.
8. The host's rule. A host may hold each op to a rule of its own, such as
   who may edit which block. lsc/ot takes it as a `Validator`, passed to
   `receive` and `receiveText` beside the `Verifier`:
   `validate(before, after, op, author)` answers null to admit the op, or
   a kind that refuses the whole batch. A host with no rule passes
   `PassAll`, which admits every op.
   1. The server calls it for each op in turn, after that op applies at the
      head (item 3.12.1): `before` is the head's tree before the op,
      `after` the tree once it applies, `op` the op as transformed, and
      `author` the message's author. So the rule sees each op as it would
      be logged, on the tree it would be logged on.
   2. A kind refuses the whole batch on the refusal path of item 4: the
      batch's new ids are used up, the reply is stored, and nothing is
      logged. The same bytes again get the stored reply, and the rule is
      not asked again (`server-host-rule-refused-retry`).
   3. A kind is `<namespace>:<rule>`, each part a name (The tree, item 3),
      such as `note:read-only`. The colon keeps it apart from every kind of
      this spec. A kind of any other form is a host bug: the server
      refuses the batch with the one fixed kind `host-rule`, and never
      sends the host's string, which may hold anything
      (`server-host-rule-bad-kind`).
   4. Nothing charges the rule's work to the message: neither budget of
      item 3.11 counts it. So a rule reads only `meta` and the blocks its op
      names, never a walk of the tree or of the op's history; else one
      message could cost a server work without bound. A block's kept counts
      (Apply, item 4) tell a rule about its subtree with no walk: the document app's
      rules refuse a delete or a move of a block that holds a `note-message`
      by its `messages` count.
   5. A rule that decides by the author's standing, such as a role in the
      note's ACL, reads that standing fresh on this turn, never from a
      cache. A client drops a batch a host rule refuses (The client, item
      10.7.3), so a refusal from stale standing loses an honest edit.
   6. The replay of Verifying a log is policy-free (item 2.5 there): it
      admits every op. A log that a rule would refuse now, after a change
      to the rule or to an author's standing, still verifies
      (`log-a-host-rule-would-refuse-now` in the log vectors, and lsc/ot's
      `host-rule-replay` case).

## Server keys

1. A note's server-key record is an ordered list of
   `{"key", "from_revision"}`.
   1. A key covers revisions `from_revision` to the next key's
      `from_revision` - 1. The last key covers `from_revision` upward.
   2. The first key has `from_revision` 0. Ranges strictly increase, and no
      key is bound twice.
   3. A head statement about revision `r` verifies only under the key whose
      range holds `r`, and only if that key is not forgotten
      (`wrong-server-key` otherwise).
   4. Every verifier, client or auditor, takes its own note id as an input
      and checks each head and rotation against it: the signed bytes are
      built with that note id, never with a `doc` read from the statement
      or the message that carries it. A head or rotation signed for another
      note is `wrong-document`.
   5. A statement that fails a check (`wrong-document`,
      `wrong-server-key`, `retroactive-rotation`, `bad-signature`,
      `unknown-server`) is dropped: the client does not apply the entry,
      does not advance `known`, and does not add the rotation to its
      record.
2. How a client learns the record:
   1. The first key comes with the note's genesis: the genesis head binds
      it (Canonical bytes). A client that holds the genesis head holds the
      first key.
   2. Each rotation is a statement signed by the outgoing key, after
      `foundry-ot-rotate-v1\n`, over `{"doc", "new_key", "revision"}`,
      where `revision` is the new key's `from_revision`. The server rotates
      between revisions: `revision` is the next revision it will make.
   3. A rotation verifies when the current (last) key signs it, it is not
      forgotten, `revision` is above the current key's `from_revision`, and
      `new_key` is not already in the record. Otherwise `wrong-server-key`.
   4. A rotation also may not reach back over a signed head: its
      `revision` must be above every revision for which a signed head
      exists. The server checks it against its head revision; a client
      against the highest revision for which it holds a signed head.
      Otherwise `retroactive-rotation`, a kind of its own so that the
      refusal says what was attempted. Without this rule a server could
      sign heads 1 to 10 with K0, then rotate to K1 at revision 5: a client
      that took the rotation would find its proof at revision 7 no longer
      verifying, and K1 could re-sign revisions 5 to 10.
   5. The client then appends `{"key": new_key, "from_revision": revision}`.
   6. The server sends each rotation to every connected client when it
      happens. A catch-up puts each rotation the client lacks just before
      the first entry its new key covers (`server-key-rotation`).
   7. A key signs at most one rotation. A server must persist a rotation
      durably before it sends the rotation to anyone, and so before any
      head under the new key. Otherwise an honest server that crashes after
      it sends K → K2 could sign K → K3, or sign `R` under K, after the
      restart; either pair is a `RotationForkProof` against itself (Signed
      heads, item 5).
   8. A client keeps every rotation it receives, signed, so that it can
      show them to other members and to auditors (Signed heads, item 5).
3. A retired key must sign nothing new: a head it signs for a revision past
   its range is `wrong-server-key` to a client that holds the rotation.
   Old heads keep verifying under the key that covered them, since every
   head is signed once, when its revision is made, and replies re-send
   that signed head. A client that did not receive the rotation would
   accept such a head: that split view is caught by a `RotationForkProof`
   (Signed heads, item 5).
4. Forgetting a leaked key:
   1. Who may tell a client to forget a key: only the client's own local
      policy, or a statement signed by the note owner's key. Owner keys are
      out of this spec. An unauthenticated notice, from the server or
      anyone, never makes a client forget a key, and so never freezes a
      note.
   2. A client that forgets a key empties its range: statements under it
      stop verifying. No older key is promoted to cover that range.
   3. If every key in the record is forgotten, every statement gets
      `unknown-server`.
   4. If the forgotten key is the current one, no one can sign a new
      rotation: the outgoing key is the only valid signer, and it is gone.
      The note takes no new statements and is frozen until the note's
      owner re-keys it with the owner's key. That recovery is outside this
      spec.
5. `server-key-vectors.json` tests head statements and rotations against a
   record, forgotten keys included.

## The client

1. A client holds:
   1. `known` and `known_head`: the last revision it has seen, and its
      head;
   2. `tree`: what it shows, which is always the tree at `known`, then its
      in-flight ops, then its buffered ops; and the tree at `known` alone,
      which it shows when it drops its edits (item 10);
   3. at most one message in flight: the batch as sent, and its ops not yet
      acknowledged, as the client now holds them;
   4. a buffer: the list of its edits since it sent the in-flight message,
      each with its own id and time, not composed;
   5. the note's server-key record, and every head the server has stated
      to it, by revision.
2. A local edit applies to `tree` at once, gets the next id and the
   client's time, and joins the buffer. If the client is online and has
   nothing in flight, it sends at once. To send, the client puts the front
   of the buffer, at most 1,024 ops, into one batch with `base = known`
   and `base_head = known_head`, signs each op's body, holds the batch in
   flight, and removes those ops from the buffer. A buffered op that
   transforms left with no components carries no edit: the client drops it
   unsent, since the wire takes no empty op (Components, item 1). An edit
   of no components is refused when it is made.
   1. The batch also stays within the wire reader's component and byte caps
      (Limits, item 1; The wire reader, items 2.1 and 2.4.2). Every op on
      the wire holds at most 4,096 components and a body of at most 256 KiB;
      if the buffer's front op has more than 4,096 components, or has more
      than one component and its single-op body passes 256 KiB, the client
      splits it as in item 10.5 (its first components keep its id, time and
      `prov`, and the rest go back to the front of the buffer as the next
      op, with a new id and the same time and `prov`,
      `client-splits-op-over-component-cap`), unless a single
      component alone passes 256 KiB. Otherwise the batch ends before the
      first op whose body would pass 256 KiB, or whose signed op would take
      the message's text past 1 MiB; that op and the ops after it stay in
      the buffer, in order, for the next send.
   2. The client measures the message as it goes on the wire: each body
      with its batch's `batch_size`, `after` as `null` on the first op and
      64 hex digits on each other, and each signature as 128 hex digits
      (Messages, item 1.3), whatever its signer gave. A host may sign after
      the client builds the batch, and put the signatures in before it
      sends.
   3. Why: the reader refuses a message past a byte cap unread. The document app's host
      closes the socket on a message past 1 MiB, and the server answers a
      body past 256 KiB `unreadable` with no ids. No refusal then matches
      the batch in flight (item 10), so the client would resend it on every
      reconnect, and no later edit would reach the server.
   4. A front op that passes a cap in a batch of its own can never be
      sent. The client drops it and the buffer written on top of it, as on
      an `op-too-large` refusal (item 10.7): it shows the tree at `known`,
      and tells its user the refusal, `op-too-large` for that op, with
      every edit it dropped.
3. An ack, or a duplicate reply, whose ids are the in-flight batch's ids,
   while none of the batch has been acknowledged another way (item 6):
   1. Its revision is `known + n`, for a batch of `n` ops, since the
      server's replies and entries reach a client in revision order.
   2. For each op in turn, the client computes the entry hash from the
      body it signed, the op as it now holds it, its `known_head` and the
      revision, and advances `known` and `known_head`. The last hash must
      be the ack's head, and the ack's signed head, its `server_key`
      included, must verify under the client's key record. Only the
      batch's last revision comes with a signed head.
   3. It clears the in-flight message. If the buffer is not empty, it
      sends (item 2).
4. Any other ack or duplicate reply is ignored, apart from its signed head
   (item 8). It can only be the reply to a resent message whose ops were
   already acknowledged another way (`duplicate-op-id-retry`,
   `offline-batch-lost-ack`).
5. A log entry from another client, at revision `known + 1`, with op `s`:
   1. Its `prev` must be `known_head`, its hash must be the entry hash the
      client computes from it, and its signed head must verify under the
      key that covers its revision.
   2. For each op `p` in flight, then each op `p` in the buffer, in order:
      `s' = transform(s, p, left)` and `p = transform(p, s, right)`; then
      `s = s'`.
   3. Apply `s` to `tree`, and set `known` and `known_head` to the entry's
      revision and hash.
   4. The in-flight message on the wire does not change. The server
      transforms the original ops past the same entries, with the same
      sides, and gets the ops the client now holds.
6. A log entry whose id is the id of the first unacknowledged op in flight
   is the ack for that op: the client checks its hash as in item 3.2 and
   drops the op. When no op is left in flight, it clears the in-flight
   message and sends the buffer if it is not empty. This happens only in a
   catch-up after a lost ack. A batch's entries arrive consecutively and in
   the batch's order, since the server logs a batch atomically.
7. Offline and reconnect:
   1. Offline, the client sends nothing, and its buffer grows with each
      edit. Messages on the way up or down when the connection drops may be
      lost.
   2. On reconnect, the server sends the client every log entry after its
      `known`, in order, with the rotations it lacks (Server keys, item
      2.6), before anything else on the new connection.
   3. If a message is in flight, the client resends it unchanged: same
      base and base head, same ops with the same ids, times and
      signatures. The buffer waits for the ack
      (`offline-resend-in-flight`).
   4. Else, if the buffer is not empty, the client sends it as one batch
      with its old `known` as the base. The server transforms each op of
      the batch past every revision the client missed, and logs the ops as
      consecutive revisions (`offline-catch-up`).
   5. A client restored from a saved state, such as a backup or a file
      that holds the state, comes back offline and draws a new random part
      (Messages, item 2.3.2). Then, before it sends, it gives every
      buffered op a new id from that part and its edit counter, in buffer
      order, and keeps each op, time and `prov`.
      1. Why: a buffered op is unsigned and unsent in the state, but its id
         may be bound. The client that saved the state may have gone on,
         transformed the op (item 5.2), and sent it under that id on a
         later base. The saved copy under the same id is a second body:
         the server replies `op-id-reused`, and a holder of a server key
         can show both bodies as an author fork against an honest author
         (Signing, item 6.9.1).
      2. A fresh id makes the resend safe, not idempotent. If the saved
         client did send the op, the restored client sends the edit again,
         and the log holds it twice.
      3. The reference form `<client>-<n>` has no random part, so a
         restore under it can still repeat an id. It is for the vectors
         only.
   6. The message in flight keeps its ids, times and signatures across a
      restore, and the client resends it byte for byte (item 7.3), so that
      the server's `duplicate` or stored refusal (The server, items 3.4.1
      and 3.4.2), or a catch-up entry with its id (item 6), settles it.
      1. So the saved state holds the in-flight message exactly as the
         client signed it, not its ops alone.
      2. A state is saved only between whole steps. The move of a batch
         from the buffer into flight, signed, is one step. The batch goes
         on the wire only after that step, and a saved in-flight message
         is then either the message sent under its ids or one never sent.
         Either way, no other body carries its ids.
      3. A client never rebuilds, re-signs on a new base, or re-ids a
         saved in-flight message. Only a `revision-expired` refusal gives
         its ops new ids (item 10).
8. Every signed head the server states, in a reply or with an entry, is
   checked against the key record and recorded. A second valid head for a
   revision already recorded is a `ServerForkProof`
   ([Signed heads](#signed-heads)).
9. A rotation is checked (Server keys, items 2.3 and 2.4) and appended to
   the record.
10. Re-basing after a refusal. On `revision-expired`, the client's
    catch-up still arrives, and its ops are transformed past it as in item
    5. Since the refused ids are used up, the client gives its
    unacknowledged ops new ids, signs them with their original times and
    its new base, and sends them as a new batch. The same path serves every
    refusal an honest client can meet at the head. What the client does to
    the edit before the resend is client guidance with no effect on the
    wire or on any other client; the server sees only a new batch:
    1. `op-too-large`: the client sends the edit as several smaller ops,
       each its own component list with its own id, not as one op of more
       components;
    2. `block-id-reused`: another member's block took the id, or the id
       was held before; the client gives every block the refused op inserts
       a fresh id, and re-points its own anchors to the new ids;
    3. `text-too-long`, `too-many-nodes`, `too-deep`, `too-many-keys`,
       `too-many-marks`, `tree-too-large`: concurrent ops filled the cap
       first; the client drops the edit, or shrinks it, and tells its user.
    The reference client and lsc/ot take these steps on an error reply
    whose ids are its whole in-flight batch:
    4. On `revision-expired`, the client re-bases at once: its ops as it
       holds them, transformed past the catch-up, take new ids and keep
       their original times and `prov`, go ahead of its buffer, and are
       sent at the revision
       it knows. It does not wait for more entries. Replies and entries
       reach a client in revision order (item 3.1), so the catch-up up to
       the refusal's revision has arrived before the refusal
       (`client-rebases-on-revision-expired`).
    5. Each re-base in a row sends less. After the k-th `revision-expired`
       refusal in a row, a batch holds at most 4,096 components halved
       k - 1 times, and never fewer than one. If the buffer's front op is
       larger, the client splits it: its first components keep its id,
       time and `prov`, and the rest go back to the front of the buffer as
       the next op, with a new id and the same time and `prov`. An op is
       its components in order, so the two ops have the op's effect. So a
       client behind a peer that logs a 4,096-component entry every round
       trip gets through after five refusals, at 256 components a batch
       (`client-splits-a-batch-after-repeated-refusals`). An ack resets
       the count.
    6. A client re-bases after at most 16 refusals in a row. At the 17th
       it drops its edits, as in item 10.7: a note too busy to take an
       edit at one component a batch is beyond what a re-base can mend
       (`client-drops-edits-past-the-retry-cap`).
    7. On a tree-cap refusal (item 10.3), `op-too-large`,
       `block-id-reused` or `bad-signature`, or a host rule's kind
       (`<namespace>:<rule>`), the client drops the batch,
       and its buffer too, and shows the tree at the revision it knows
       (`client-drops-a-refused-edit`,
       `client-drops-a-refused-edit-and-its-buffer`,
       `client-drops-a-batch-refused-bad-signature`,
       `client-drops-a-batch-refused-host-rule`). It tells its user the
       refusal and every edit it dropped, and sends nothing until its next
       edit. The repairs of items 10.1 and
       10.2 are what a client may do instead; neither has a reference yet
       (Follow-ups, item 2). A front op too large for the wire is dropped
       the same way before it is sent (item 2.4).
       1. Why the buffer goes too: it was written on top of the dropped
          batch. Applied unchanged to the tree at `known`, its offsets and
          paths name other content: if the dropped edit typed 5 units at
          0, a buffered delete of units 5 to 10 would delete other text, in
          every client's tree once logged. To keep it, the client would
          have to transform it past the inverse of the dropped batch. That
          needs exact inverses of every component, a delete's included,
          and the transform rules here do not promise that transforming
          past an op and then past its inverse gives the op back. A
          buffer holds at most one round trip's edits, made on top of an
          edit the server refused. Dropping it, and saying so, is
          predictable.
       2. Why `bad-signature` drops: the batch's bytes and signatures do
          not change on a resend, so a check that failed fails again. The
          key is not bound to the author (an author the note's ACL
          refuses, or a key it no longer binds), or the bytes are not what
          the key signed. Kept in flight, the batch is resent on every
          reconnect and refused each time, and no later edit is ever
          sent. A user whose key is bound again makes new edits.
          This holds only for a fresh answer. So a server answers
          `bad-signature` only from a binding it has just checked, never
          from one it cached. A server that can't tell whether the key is
          bound closes the connection rather than refuses, and the client
          resends the batch unchanged when it reconnects (item 7.3).
       3. Why a host rule's kind drops: the host's rule refused an op as
          it landed at the head (The server, item 8), and the server
          stored the refusal. A resend of the same bytes gets the stored
          reply again, so, as for `bad-signature`, a batch kept in flight
          blocks every later edit. `host-rule`, the kind a server sends in
          place of a host kind of the wrong form, drops the same way. A
          rule may decide by the author's standing, which can change. So
          a server refuses under a host rule only from standing it checked
          fresh on this turn, never from standing it cached. A host that
          can't tell closes the connection rather than refuses, and the
          client resends the batch unchanged when it reconnects (item 7.3).
          A user who gains standing makes new edits.
    8. An error reply for anything else, or one whose ids are not the whole
       batch in flight, counts only for its signed head (item 8). The
       client tells its user, and goes on: it does not stop.
    lsc/ot keeps every refusal it does not re-base on, with the edits it
    dropped, for its user (`Client.takeRefusals`).
    The client applies a logged op it receives without the tree caps: the
    server held it to them when it logged the op, and the client's own
    pending ops may already be past them, to be refused when the server
    sees them. A client that checked the caps on an entry would refuse it
    and fall out of sync (`client-drops-a-refused-edit`, where the entry
    takes the client's unit to 65 marks with its pending op). The server
    side is `server-revision-expired`, `server-block-id-reused`,
    `server-block-id-reused-after-delete` and the `transformed-bytes`
    limit build.
11. So every edit reaches the log as its own entry, with its own id,
    author, time and signature, however long the client was offline.
12. An edit may carry a `prov` (Messages, item 2.10), given by the note
    layer as JSON text (`Client.editWithProv`; `edit` gives none).
    1. The client checks it as the wire reader does, before it applies the
       op. A `prov` the reader would refuse is `bad-prov`, and the client
       makes no edit. That includes a `prov` more than 60 levels deep,
       which the wire reader would refuse as `unreadable`.
    2. The client holds the `prov` as its JCS text, and signs it in the
       body.
    3. The op keeps its `prov` through every change the client makes to
       it: the transform past an entry, a new id at a re-base (item
       10.4) or a restore (item 7.5), and a split (item 10.5). Both pieces
       of a split carry it (`client-keeps-prov-across-refusals`).
    4. Each op of a batch has its own `prov`, or none (`prov-in-the-log`).


## Signed heads

1. A `SignedHead` on the wire is `{"head", "server_key", "sig"}`. The
   signature is over `foundry-ot-head-v1\n` and the JCS text of
   `{"doc", "head", "revision", "server_key"}`, where `doc` is the
   verifier's own note id and the revision comes from the entry or reply
   that carries the head. `server_key` must be the key that covers the
   revision; it is inside the signed value, so a head cannot be moved
   from one key to another.
2. The server signs each head once, when it makes the revision, with the
   key that covers it. Replies and catch-ups re-send that signed head.
3. A `ServerForkProof` is two signed heads that both verify, for the
   verifier's note, under the key whose range holds their revision
   (Server keys, item 1.3), and that name one revision with different
   heads. It proves that the server showed two histories.
   1. A reply's other fields are not signed; only its signed head counts.
4. How a client finds one:
   1. from its own statements: a head for a revision already recorded
      differs (The client, item 8);
   2. from `head-mismatch`: the refusal carries the signed head at the
      message's base, and the client's `base_head` came from an earlier
      signed head for that revision, so the two differ only if the server
      forked;
   3. from other clients: any two clients can compare the signed heads
      they hold.
5. A `RotationForkProof` catches a split view of the key record. A server
   can show rotation K1 → K2 at revision `R` to client A only: A then gets
   K2 heads for revisions from `R` on, while B gets K1 heads for the same
   revisions. No pair of heads is a `ServerForkProof`, since each verifies
   under its client's record.
   1. A `RotationForkProof` has one of two kinds:
      1. `rotation-then-head`: a rotation signed by key K at revision `R`,
         and a head signed by the same K for a revision at or above `R`:
         K signed past its own retirement;
      2. `two-rotations`: two different rotations signed by one key K for
         one note, differing in `new_key` or in `revision`: the server
         showed K1 → K2 to A and K1 → K3 to B, or two switch revisions.
         The same rotation twice is not a proof.
   2. K must be one of the note's server keys: it must be in the
      verifier's key record and not forgotten. The verifier's record is its
      own record, the record stored with a proof it kept itself (item 7),
      or the record it builds from a shared proof's rotation chain (item
      8). Without this, any member could make a key, sign a rotation and a
      later head with it, and freeze the note; so could anyone holding a
      forgotten, leaked key.
   3. Each rotation in the proof must verify as a rotation by K against
      that record: for the verifier's note, `revision` above K's own
      `from_revision`, `new_key` other than K, and a valid signature. The
      retroactive rule (Server keys, item 2.4) does not apply, and K need
      not be the current key, since the proof is about what K signed, not
      about which rotation to accept.
   4. A head in the proof must be for the verifier's note and carry a
      valid signature.
   5. A kept `RotationForkProof`, like a kept `ServerForkProof`, stores the
      record and forgotten keys it was checked against, for the client
      that kept it only (item 7).
   6. Clients keep every rotation they receive (Server keys, item 2.8), so
      that A's rotation and B's K1 head, or A's and B's rotations, can be
      put side by side.
   7. A proof of either kind shows that K signed conflicting statements:
      either the server forked, or K leaked. A retired key that leaked, and
      that no client has forgotten yet, can still make a valid proof.
6. What a client does on finding either proof:
   1. stop: send nothing more to the server for this note, and apply
      nothing more from it;
   2. keep, as the proof, the signed statements, the key record and
      forgotten keys that held when it found them, the signed rotations it
      holds from the genesis key, and its own log up to the fork;
   3. report the proof to its user and to the note's other members, who
      can check it without trusting either party (item 8).
7. A kept proof, of either type, is checked by the client that kept it
   against the record and forgotten keys stored with it, never against a
   later record. A later record can differ, since the client may later
   forget a key or learn of a rotation. The rotation rule (Server keys,
   item 2.4) already stops a rotation from moving the key for a signed
   revision, but the proof does not depend on it: it carries the covering
   key and its range as they were. A key that the keeping client forgets
   after it kept the proof still proves, for that client.
   1. The stored record and forgotten set are not signed, so they count
      only for the client that kept them. Another member never trusts
      them: a sender could store the record `[{K_self, 0}]` with a
      rotation and a head that its own K_self signed, or store a forgotten
      set that leaves out a key everyone else forgot.
8. A shared proof, one member's proof sent to another, carries the signed
   rotations from the genesis key, never a record. The receiver:
   1. builds the record from its own genesis key, applying the carried
      rotations in order by the rules of Server keys, item 2.3: for this
      note, signed by the current key of the record so far, moving forward,
      binding a new key, and not signed by a key the receiver forgot. A
      rotation at revision 0 is refused: it does not move forward from the
      genesis key's `from_revision`, which is 0. The retroactive rule
      (item 2.4) is the receiver's own acceptance rule and is not applied
      here;
   2. applies its own forgotten keys to the result;
   3. checks the proof under that record, as items 3 and 5 say.
   4. On the wire, a shared proof is `{"a", "b", "chain", "kind"}`, read
      under the JSON profile (The wire reader, item 3) and the cap in item
      9.5. A missing member, or any other member, is `unreadable`.
      1. `kind` is `server-fork`, `rotation-then-head` or `two-rotations`.
         For `server-fork`, `a` and `b` are heads. For
         `rotation-then-head`, `a` is the rotation and `b` is the head. For
         `two-rotations`, both are rotations.
      2. A head in a proof is `{"doc", "head", "revision", "server_key",
         "sig"}`, since no entry or reply carries its revision. A rotation
         is `{"doc", "new_key", "revision", "server_key", "sig"}`. `sig` is
         128 lowercase hex digits over the signed value in Signed heads,
         item 1, or in Server keys, item 2.2; `server_key` is the signer.
      3. `chain` is a list of rotations, in order from the genesis key.
      4. A `doc` other than the receiver's own note id fails the proof.
      5. The `shared_proofs` vectors hold this form, with each `sig`
         modeled as `"valid"` or `"invalid"`.
   A `ServerForkProof` and a `RotationForkProof` are shared the same way.
9. The limits of a shared proof:
   1. A chain from a genesis the receiver does not share fails at its
      first rotation, which must be signed by the receiver's own genesis
      key.
   2. Two chains from one genesis can each be valid and give different
      records, since a key can be shown to sign two rotations. A proof
      under either is sound: each key in it was bound by a server key.
      And the two chains put side by side are a `two-rotations` proof.
   3. A receiver that already forgot K, or a key in the chain before K,
      does not accept the proof: to it, statements under a forgotten key
      prove nothing. The client that kept the proof still holds it valid
      (item 7).
   4. Statements valid under different records can form a proof; that is
      the point of a `RotationForkProof`.
   5. A shared proof is at most 1 MiB (1,048,576 bytes) of text, the cap
      in The wire reader, item 2.1, and the receiver counts bytes before
      it parses; over the cap is `unreadable`, the same as the wire
      reader's own byte caps (The wire reader, item 4). So a server that
      signs many rotations cannot make a receiver check an unbounded
      chain.
   6. A sender may send a prefix of the chain: its rotations from the
      genesis key up to and including the one that binds K, the key the
      proof is about. For a proof by the genesis key, the prefix is empty.
      This is sound: every key in a prefix is still bound by a server key
      from the receiver's own genesis, so no member can add a key of its
      own. Under a prefix record, K's range runs from its `from_revision`
      upward. So a head that K signed after a later rotation still
      verifies, and K still signed each statement of the proof.
10. `server-fork-vectors.json` tests both proofs: pairs of heads, retired
    and forgotten keys included; kept proofs against a later record;
    rotation-and-head and two-rotation pairs; and shared proofs, with a
    chain, without one, with an empty prefix for a proof by the genesis
    key, from another genesis, with a chain rotation at revision 0, with a
    skipped rotation, a rebinding, a rotation for another note or a bad
    signature in the chain, with forgotten keys, and with a bare stored
    record naming a key outside the genesis chain.

## Verifying a log

1. Anyone who holds the note id, the initial tree, the genesis key record
   (the first server key), the rotation statements and the log can verify
   the log without trusting the server. The transform is a pure function,
   so the transformed ops follow from the signed bodies and their order
   alone.
2. The steps:
   1. Build the key record: start from the genesis key, and apply each
      rotation in order. A rotation at revision 0 is refused first, as
      `wrong-server-key`: the genesis binds the first key. Each other
      rotation must verify for this note (Server keys, items 2.3 and 2.4),
      with the log's heads up to the revision before it as the signed
      heads.
   2. For each entry, check that its signed head's `server_key` is the key
      the record gives for the entry's revision, and check the head's
      signature; else `wrong-server-key` or `bad-signature`.
   3. Check each entry's author signature on its body, after
      `foundry-ot-op-v1\n`.
   4. Group the entries into batches: each batch is `batch_size`
      consecutive entries, and the bodies must be those of one message.
   5. Replay: feed the batches, in log order, to a fresh server for this
      note from the initial tree, with the server algorithm above but no
      floor, no transform budget, no apply budget and no host rule: the
      floor and the host's rule are the server's policy at the time, the
      budgets bound only the work of a message when it arrives, and the
      bodies were accepted. Each must be accepted. lsc/ot replays with
      `PassAll` (The server, item 8.6).
   6. The replay's entries must equal the log's: the same transformed ops,
      revisions, `prev` values and hashes.
3. The oracle verifies every scenario's log this way; checks that a
   changed transformed op or two swapped entries fail the replay; and, in
   `log-vectors.json`, that an entry signed under a retired key, or under
   a key before its range, fails with `wrong-server-key`.

## Signing

1. Each op's body is signed on its own, after `foundry-ot-op-v1\n`, with
   the author's replica key. This is the OT format; it replaces the
   downstream project's CRDT `SignedOp` bytes (`foundry-op-v1\n`) for the document app and does not wrap
   them. Only the replica-key binding (the downstream project's) is shared.
   The signed op on the wire is `{"body", "replica_key", "sig"}`. A batch
   is not signed as a whole: each op keeps its own signature in the log,
   and `batch_size` and `after` bind it to its batch.
2. The server verifies each op's signature under the key bound to the
   author before it records anything about the message (The server, item
   3.3). Keys are bound to authors by the downstream project's replica-key binding; how a
   note learns its members' keys is out of scope here.
3. In this repository's reference and vectors, signatures are modeled, not
   computed: `sig` is `"valid"` or `"invalid"`, which stands for whether
   the Ed25519 signature, 128 lowercase hex digits on the real wire,
   verifies strictly under the right key. This holds for signed ops,
   signed heads and rotations. Messages from the scripted clients are
   always validly signed, so `sent` lists only their ops. The downstream
   project's identity crate performs the real checks.
4. The server signs heads and rotations with its keys (Server keys).
5. `ForkProof` for an author: two bodies with one id, both *accepted*,
   each with a valid author signature. Item 6 says what evidence shows
   that a body was accepted. A refused message is never
   accepted, and a server never accepts two bodies for one author and id
   (The server, item 4). So a `ForkProof` arises only where two histories
   each accepted one body, as in a server fork or two copies of a note,
   never from an honest author's retry (`server-unknown-revision`,
   `server-op-id-reused`).
   1. A client that holds a `ForkProof` for an author distrusts every op
      of that author in that note, from the first, both bodies of the fork
      included. A cut at the forked id would let the author choose it,
      since nothing makes ids rise across batches.
   2. An honest author can sign two bodies for one id only when a server
      fork showed it two histories. So a client that also holds a
      `ServerForkProof` or a `RotationForkProof` for the note reports both
      proofs, and says that the author fork may be the server's doing.
   3. The client stops taking that author's ops. It cannot undo the ops it
      already applied, so its report lists them, from the author's first
      op (Open questions, item 2).
6. What shows acceptance. A signed body alone shows only that its author
   signed it. An author can sign a body that it never sends, and a server
   or a relay can hold a body that the server refused. So each body of an
   author `ForkProof` carries evidence that a server key of the note logged
   it.
   1. A body with its evidence is a side, `{"entries", "signed",
      "statement"}`:
      1. `signed`: the signed op, `{"body", "replica_key", "sig"}`, as a
         message carries it (Messages, item 1);
      2. `entries`: a run of log entries, each `{"body", "hash", "op",
         "prev", "revision"}` as the log keeps it (The server, item 2). The
         run starts at the entry that holds the body, and ends at any entry
         of the same batch;
      3. `statement`: the signed head of the run's last revision, `{"doc",
         "head", "revision", "server_key", "sig"}`, the form of a head in a
         proof (Signed heads, item 8.4.2).
   2. A side is accepted, for the verifier's note and a key record, when
      these hold, in order. The first that fails is the result:
      1. the run has 1 to `batch_size` entries, `batch_size` read from the
         first entry's body; else `not-accepted`;
      2. each entry's `hash` is the entry hash of its `body`, `op`, `prev`
         and `revision` (Canonical bytes); else `entry-hash`;
      3. the first entry's `body` has the canonical bytes of the signed
         body; else `not-accepted`;
      4. each later entry's `prev` is the `hash` before it, and its
         `revision` is one more; else `not-accepted`. So a gap, or a run
         that splices two histories, fails;
      5. each later entry has the first entry's `author`, `doc`, `base`,
         `base_head` and `batch_size`, and its `after` is the digest of the
         body before it in the run; else `not-accepted`;
      6. the statement is for the verifier's note; else `not-accepted`;
      7. the statement verifies under the record (Server keys, item 1):
         else `unknown-server`, `wrong-server-key` or `bad-signature`;
      8. the statement's `revision` and `head` are the last entry's
         `revision` and `hash`; else `not-accepted`.
      So a server key of the note signed a head whose hash chain holds the
      body. Only the first entry carries an author signature, in `signed`;
      later entries do not. So a server key holder could make up bodies
      for later entries, chained by hash from a real first entry. This
      gains it nothing: the same key could instead sign a head over the
      first entry alone, a run of one, which proves as much. The proof's
      strength rests on the first entry's author signature and the
      server-signed head, not on the run's length.
   3. The run stays inside the body's batch. An entry carries no index
      within its batch, only `after` and `batch_size`, so items 6.2.1 and
      6.2.5 bound it:
      1. The first op of every batch has `after` `null` (Messages, item
         2.4), and the wire reader refuses any other (The wire reader, item
         2.5). So the next batch's first op never chains to the body before
         it, and item 6.2.5 refuses a run past the batch's last entry,
         however the batches' other fields compare.
      2. Item 6.2.1 refuses a run longer than its batch. Only a server that
         logs bodies no reader lets through can make one: bodies that chain
         by `after` but name a smaller `batch_size`.
   4. Why a run, and not only one entry: the server signs the head of
      every revision (The server, item 3.13), and a member receives each
      entry with its signed head (The server, item 3.15; The client, item
      5.1). But an ack carries only the batch's last signed head, so an
      author's own client may hold no head for a body early in its batch
      (The client, item 3.2). A run from the body to the batch's last entry
      then serves. A sender sends the shortest run it holds: one entry,
      when it holds that entry's signed head.
   5. Two sides are an author `ForkProof`, for the verifier's note, when
      these hold, in order. The first that fails is the result. Items 1 to
      7 name no side, so swapping `a` and `b` does not change which one
      fails first. Item 8 checks side `a`, then side `b`: if both fail, the
      result is `a`'s error, so the check is deterministic:
      1. the two bodies name one `doc`; else `different-document`;
      2. that is the verifier's note; else `wrong-document`;
      3. they name one `author`; else `different-author`;
      4. they name one `id`; else `different-id`;
      5. both signed ops carry one `replica_key`; else `different-key`. A
         replica counts its own ids, so two replicas of one author can each
         sign an `a-1` and neither equivocates. Only one replica that signs
         two bodies for one id forks;
      6. both author signatures verify under that key, bound to the author
         (item 2); else `bad-signature`;
      7. the bodies differ in their canonical bytes; else `same-bytes`;
      8. side `a` is accepted, then side `b` (item 6.2), each under its own
         record (item 6.6).
   6. The evidence can come from two histories. A fork is exactly two
      histories, so the sides need not share an entry, a revision or a key.
      Each side is checked alone, under its own record:
      1. for a side the client took from the server itself, its own
         record;
      2. for a side it kept, the record and forgotten keys it stored with
         that side, as for a kept proof (Signed heads, item 7);
      3. for a side sent by another member, the record the receiver builds
         from its own genesis key and that side's own chain, as for a
         shared proof (Signed heads, item 8), with its own forgotten keys
         applied. A chain that does not start at the receiver's genesis key
         fails at its first rotation. A chain that fails gives the kind of
         the rotation that fails (Server keys, item 2.3), and the side is
         checked no further. The receiver builds this record before it
         runs item 6.2's checks on the side. So a chain fault is reported
         before any item 6.2 fault on that side, whichever order the two
         sides are checked in.
      So a side under a rotation the receiver never saw still proves, with
      its chain. The two histories may even hold different key records
      (Signed heads, item 5).
   7. On the wire, a shared author `ForkProof` is `{"a", "b", "kind"}`, in
      the style of Signed heads, item 8.4:
      1. `kind` is `author-fork`;
      2. `a` and `b` are shared sides, `{"chain", "entries", "signed",
         "statement"}`: a side (item 6.1) and its `chain`, the signed
         rotations from the genesis key in order (Signed heads, item
         8.4.3). The chain may be the prefix that binds the statement's key
         (Signed heads, item 9.6); for a statement by the genesis key, it is
         empty;
      3. it is read under the JSON profile (The wire reader, item 3), with
         one change: no value is deeper than 65, not 64. An entry's body
         sits one level deeper in a proof than a body sits in a message.
         The root is at depth 0 in both:
         1. a message: `ops` at 1, the signed op at 2, its body at 3, and
            the body's `prov` at 4;
         2. a proof: a side at 1, `entries` at 2, the entry at 3, its body
            at 4, and the body's `prov` at 5.
         So a `prov` 60 levels deep (Messages, item 2.10.5), which a
         message carries at 4 + 60 = 64, puts a value at 5 + 60 = 65 of a
         proof. So does a value of the body's `op` at depth 64 of its
         message. A side's `signed` body sits at 3, as in a message, and
         the `prov` check (The wire reader, item 2.4.9) still holds each
         `prov` to 60 levels. A missing member, or any other member, of the
         proof, a side, an entry, a statement or a rotation is
         `unreadable`;
      4. an entry's `op` is read in normal form, but not held to the
         component, insert, key, mark and value caps of Limits. Those bind
         an op on the wire; a transformed op can pass the component cap,
         since a transform splits a delete or a format around concurrent
         inserts. It is within the 256 KiB op cap, which the server applied
         before it logged the op.
      5. a side's `chain`, as compact JCS text, is at most 1 MiB
         (1,048,576 bytes); else `unreadable`, the cap of a shared proof
         (Signed heads, item 9.5). This bounds the signature checks on one
         chain to about 4,000 rotations.
   8. A shared author `ForkProof` is at most 4 MiB (4,194,304 bytes) of
      text, and the receiver counts bytes before it parses; over the cap
      is `unreadable`, the same as the wire reader's own byte caps (The
      wire reader, item 4). The cap holds two sides of one entry each, at
      their largest, as compact JCS text:
      1. a chain: at most 1 MiB (1,048,576 bytes), the cap of item 6.7.5;
      2. `signed`: at most 262,354 bytes. The body is at most 262,127
         bytes, the 256 KiB cap less the 17-byte prefix, and the key, the
         signature and the names add 227;
      3. the entry: at most 524,462 bytes. It holds the body again, its
         `op`, and 191 bytes of hashes, revision and names. The op is a
         transformed op, at most 262,144 bytes by The server, item 3.12;
      4. the statement: at most 393 bytes; the side's names: 46 bytes;
      5. so a side is at most 1,835,831 bytes, and a proof at most
         3,671,694 bytes, 3.5 MiB, with its 32 bytes of names. The cap
         rounds that up.
      6. A run's signed bodies lie within one message, at most 1 MiB, and
         each of its transformed ops within the op cap; a run of a whole
         batch can still pass the proof cap. A sender whose run does not
         fit sends one entry with its own signed head, which always fits.
   9. What the evidence proves, and what it does not:
      1. The author's replica signed two bodies with one id. An honest
         replica never does: it never reuses an id, and after a refusal it
         takes new ids (The server, item 4.1; The client, item 10).
         A replica restored from a backup, or with a reset counter, can
         reuse an id by mistake; the proof then names an honest author.
         The random part in each id prevents that (Messages, item 2.3.2),
         with the new ids a restore gives buffered ops (The client, item
         7.5).
      2. Server keys of the note logged both bodies. An honest server never
         logs two bodies for one (author, id) (The server, item 4). So an
         author `ForkProof` also shows that the server keys signed two
         histories, or one history that breaks that rule. Either the server
         did it, or a server key leaked.
      3. Only a holder of a server key can make evidence. A relay that
         holds a refused body has no entry that holds it, and cannot sign a
         head over one. Evidence from another note fails at its statement
         or its first entry, and evidence from another author's op, or from
         another history, fails at the first entry or the hash chain, since
         each entry's hash covers its body.
      4. A server can log a body that it refused in a second history, and
         sign that history's heads. The first history never logged that
         body, so the two heads differ at the revision of the entry that
         holds it, and at each later revision both hold. If the first
         history has not reached that revision, it cannot reach it without
         a second head for it. So the verifier checks each
         statement against the signed heads it holds (The client, item 8).
         A different head for the same revision is a `ServerForkProof`,
         and item 5.2 applies.
      5. Two evidence sets for one body are no author fork
         (`same-bytes`). If they name one revision with different heads,
         their statements are a `ServerForkProof`.
      6. Two sides' chains and statements can also show a split key
         record, in either of `RotationForkProof`'s two kinds (Signed
         heads, item 5.1):
         1. two sides that each verify under records from two chains: the
            chains' rotations by one key, put side by side, are a
            `two-rotations` proof (Signed heads, item 9.2);
         2. one side's chain rotates a key past the revision at which the
            other side's statement was signed by that same key: a
            `rotation-then-head` proof (Signed heads, item 5.1.1).
   10. A kept author `ForkProof` stores, with each side, the record and
       forgotten keys it was checked against, for the client that kept it
       only (Signed heads, item 7).
   11. `author-fork-vectors.json` tests these rules.
7. The signature bytes, the keys and the proof checks are follow-ups in
   the downstream project's identity crate ([Follow-ups](#follow-ups)). They sign exactly the
   canonical bytes in `canonical-vectors.json`.

## Errors

1. Kinds, in check order within each group:
   1. Parse of an op: `empty-component` for an op of no components, then
      `too-many-components`, before any component is read; then for each
      component in reading order: `bad-component` (not
      a list, not an object, not the members of one kind, a bad number, a
      bad value shape, a block without an id, a run outside the text),
      `bad-path` (a path that names nothing, or a kind at a path it does
      not take, or `props.id`), `empty-component`, `not-normalized`, and
      the caps as each part is read: a `ti`'s marks (`too-many-marks`),
      then its text (`insert-too-long`); a value's keys (`too-many-keys`)
      and bytes (`value-too-long`).
   2. Apply: `length-mismatch` at a component; then, on the result,
      `text-too-long`, `too-many-nodes`, `too-deep`, `too-many-keys`,
      `too-many-marks`, `block-id-reused`, `tree-too-large`.
   3. The wire reader, in the order of The wire reader, item 2:
      `unreadable`, `empty-batch`, `batch-too-large`, `bad-author`,
      `bad-doc`, `bad-id`, `bad-component`, then the op's parse kinds,
      then `bad-prov`. A client's edit with a `prov` that Messages, item
      2.10 refuses is also `bad-prov`.
   4. Server, in the order of The server, item 3: `bad-signature`,
      `op-id-reused`, `wrong-document`, `unknown-revision`,
      `revision-expired`, `head-mismatch`, then the apply kinds at the
      base, then, per transform step, `revision-expired` for the budget and
      `op-too-large`, then the apply kinds at the head, where
      `block-id-reused` is for an id the tree ever held, then, per op, the
      host's rule kind, after that op's apply at the head: a
      `<namespace>:<rule>` kind of the host, or `host-rule` for a kind of
      any other form (The server, item 8). At the base and at
      the head, `revision-expired` for the apply budget comes at the
      component whose charge passes it, after that component's
      `length-mismatch` and before the caps on its op's result.
   5. Server statements, checked by a client or a verifier for its own
      note: `wrong-document`, `unknown-server`, `wrong-server-key`,
      `retroactive-rotation` (rotations only), `bad-signature`.
   6. Author `ForkProof`s, checked by a verifier for its own note, in the
      order of Signing, items 6.5 and 6.2: `different-document`,
      `wrong-document`, `different-author`, `different-id`,
      `different-key`, `bad-signature`, `same-bytes`, then for each side in
      turn, its chain's kinds first, then, under that chain's record,
      `not-accepted`, `entry-hash` and the server statement kinds. These
      are proof results, not replies.
2. The first failure is the error. Each error vector has exactly one
   fault, so the order matters only to an implementation's messages.
3. An error text quotes attacker input, such as an id, a key or a type,
   clipped and escaped:
   1. at most 64 Unicode scalar values, then `…` if there were more;
   2. `"`, `\` and every control character escaped as in JSON (`\n`,
      `\u0007`), and so are non-printing characters: U+007F to U+009F,
      U+00AD, U+061C, U+200B to U+200F, U+2028 to U+202E, U+2060 to
      U+206F, U+FE00 to U+FE0F (the variation selectors, which change how
      the scalar before them prints), U+FEFF, U+FFF9 to U+FFFB, and
      U+E0000 to U+E007F (the tag characters, which print nothing). A
      scalar above U+FFFF is escaped as JSON escapes it, as its UTF-16
      pair: U+E0041 is `󠁁`. So a quoted value cannot break a
      log line, forge one, hide text, or reorder the text around it on
      screen.
   A reply carries only the error kind; the text is for logs.
4. A correct client receives an error reply only as `head-mismatch`
   (Signed heads, item 4.2) or as one of the refusals of The client, item
   10: `revision-expired`, `op-too-large`, `block-id-reused` and the tree
   caps, each of which concurrent ops can bring on an honest op, and a
   host rule's kind (The server, item 8). On any
   other error reply a client records the signed head, tells its user and
   goes on (The client, item 10.8).

## History, versions and forks

1. History and provenance come from the log. Each entry keeps its author,
   id, time, base, base head and signature, one entry per edit, and the
   tree at any revision is a replay of the log.
2. A version is a named revision. A fork of a note is a new note whose
   initial tree is the tree at that revision, with its own document id and
   its own log from revision 0. Block ids carry over, so a comment anchored
   to a block id still finds its block in the fork.
3. A delete stores a count or a path, not what it removed. Undo and blame
   read the removed units or subtree from the tree at the revision before
   the entry.
4. For the product: a delete of a block removes its whole subtree as the
   log stands when the delete is applied, which includes a block another
   member moved into it at the same moment, and a block another member
   moved out of it at the same moment (Transform, items 12.3 and 13.1).
   Both are gone from every client's tree; both are in the log, at the
   revision before the delete, and only from there can an undo bring them
   back, under new ids.

## The Markdown projection

1. The tree as JSON is the canonical snapshot: it is what the genesis
   binds, what a version names, and what `expected.tree` holds in the
   vectors. Markdown is a projection of it: a deterministic, one-way export
   for reading, diffing and search, which the note layer may refine. Two
   trees with one projection are still two trees.
2. The export, as the reference writes it and `expected.markdown` holds:
   1. If `meta` is not empty: a line `---`, then each key in key order as
      `key: ` and the value's JCS text, then `---` and a blank line.
   2. Then the body blocks, separated by one blank line, each by its type:
      1. `paragraph`: its inline text (item 3);
      2. `heading`: `#` repeated `props.level` times (1 to 6, default 1), a
         space, then its inline text;
      3. `code`: a fence ```` ``` ```` with `props.lang` if any, the text as
         it is, no escapes and no marks, then a closing fence;
      4. `quote`: `> ` then its inline text; child blocks follow, each line
         prefixed `> `, after a `>` line;
      5. `bullet`: `- ` then its inline text; `numbered`: `1. ` then its
         inline text, always `1.`. Child blocks follow, indented by two or
         three spaces;
      6. `divider`: `---`;
      7. any other type: an open tag `<type k="v" …>` with every prop but
         `id` as an attribute, in key order, the value as itself for a
         string and as its JCS text otherwise, with `&`, `"`, `<` and `>`
         escaped as `&amp;`, `&quot;`, `&lt;` and `&gt;`; then the inline
         text and the child blocks on their own lines; then `</type>`. An
         empty block is `<type …></type>` on one line.
      Child blocks of a paragraph or heading follow it after a blank line,
      not indented.
   3. Ends with one newline if the body is not empty.
3. Inline text. The text is cut at every run edge. The runs that cover a
   piece are ordered by start, then longer first, then by mark identity,
   and kept as a stack: at each piece, the runs that no longer cover it are
   closed, innermost first, and the runs that newly cover it are opened.
   So crossing runs close and reopen: bold over `abcde` and italic over
   `defgh` write `**abc*de****fgh*`. The delimiters: `bold` `**`, `italic`
   `*`, `strike` `~~`, `link` `[` and `](href)` with `props.href`; any
   other mark, a comment included, an open tag `<type k="v">` with all its
   props as attributes, its `id` too, and `</type>`.
   In prose, the characters `\ * _ ` [ ] < > ~ #` are escaped with a
   backslash; other characters, U+FFFC included, are written as they are.
   1. A `code` run is a code span (CommonMark 0.31, section 6.1). Its text
      is written as it is, with no escapes, since a reader keeps a
      backslash in a code span; the delimiters and atoms of the runs inside
      it are written as for prose.
   2. Its fence is one backtick more than the longest run of backticks in
      what it holds, so no run inside closes it: `a[0]` is written as
      `` `a[0]` ``, and x, a backtick, y as ``` ``x`y`` ```.
   3. One space goes inside each fence when what it holds starts or ends
      with a backtick, or starts and ends with a space and is not all
      spaces, since a reader takes one space off each side. So a lone
      backtick is written as ``` `` ` `` ```, and space, a, space as
      ``` `  a  ` ```.
4. An atom, a run over exactly one U+FFFC unit, is written in the unit's
   place as an empty tag with the mark's props: `<mention user="ada"/>`.
5. The export never round-trips: it carries no block ids, no mark props
   of the Markdown-native marks, and no distinction between a `*` typed and
   a `*` written for italic. The note layer's own Markdown, if it wants one
   that reads back, is a follow-up.

## Out of scope

1. Which block types, mark types and props the note layer uses, and their
   rules: which types carry text or children, that a U+FFFC unit carries an
   atom mark, that a comment's id names a comment note. The OT layer moves
   structure and keeps offsets right; the note layer keeps meaning, as it
   did for tag balance.
2. A Markdown that reads back into the tree (The Markdown projection, item
   5).
3. The `.note` SQLite container, its snapshot, and how the log is stored.
4. Transport, authentication, how a note's members' replica keys are
   distributed, and how a note's owner re-keys a frozen note (Server keys,
   item 4.3).
5. Presence and cursors. A cursor is a position in a block's text and
   transforms like a `ti` of one unit at that position; no vector covers
   it.
6. Censorship. Signed heads detect a server that shows two histories. They
   do not detect a server that silently drops an op, never acks it, or
   stalls: such a server shows one consistent history that lacks the op.
   A client sees only that its op stays in flight; what it does then, such
   as retrying, reporting or moving the note, is not specified here.
7. Undo. An editor's undo is a new op; the transform does not know it as
   an undo.

## Vector files

### Scenario vectors

1. Top-level fields, in this order: `clients`, `description`, `doc`,
   `expected`, `initial`, `name`, `server_key`, `steps`, `v`.
   1. `clients`: the client names, names, unique. Each starts online at
      revision 0, showing `initial`, with nothing in flight and the key
      record `[{server_key, 0}]`.
   2. `description`: what the case tests and why the result is what it is.
   3. `doc`: the note's id, a name.
   4. `initial`: the tree at revision 0, as JSON (The tree).
   5. `name`: the file name without `.json`.
   6. `server_key`: the note's first server key.
   7. `steps`: the script, run in order.
   8. `v`: the format version, `1`.
2. Each client has a queue up to the server and a queue down from it. The
   steps:
   1. `{"client": c, "edit": op, "time": t}`: `c` makes a local edit, an op
      on its own current tree, at client time `t` (The client, item 2). An
      edit's op is read as a local edit: non-empty, every component within its
      own caps, but not held to the wire's 4,096-component cap, since the
      client splits it on send (The client, item 2.1). If `c` sends, the new
      message goes onto its up queue. With `"prov": p`,
      `{"client": c, "edit": op, "prov": p, "time": t}`, the op's body
      carries `p` (The client, item 12).
   2. `{"receive": c}`: the server takes the next message off `c`'s up
      queue, reads its wire form, and handles it (The server, item 3). An
      ack, duplicate or error reply goes onto `c`'s down queue; the new entries go
      onto the down queue of every other online client. A client's replica
      key in the reference is the SHA-256 of `replica:` and its name.
      With `"sig": "invalid"`, `{"receive": c, "sig": "invalid"}`, every
      op's signature in the message fails, as for a key the server does not
      bind to `c`. With `"rule": kind`, `{"receive": c, "rule": kind}`, the
      host's rule answers `kind` for every op of this message, and admits
      every op of every other message (The server, item 8).
   3. `{"count": n, "deliver": c}`: `c` takes the next `n` items off its
      down queue, one at a time (The client, items 3 to 9).
   4. `{"disconnect": c}`: `c` goes offline. Both of its queues are
      emptied: what was on them is lost. The server sends it nothing while
      it is offline.
   5. `{"reconnect": c}`: `c` comes back online. The log entries after its
      `known`, with the rotations it lacks, go onto its down queue, then it
      resends or sends (The client, item 7).
   6. `{"submit": message}`: a message in its wire form
      ([Messages](#messages)) reaches the server directly, from no client
      in the list. Its wire text is the compact JSON of the value. The
      reply is recorded and delivered to no one; new entries go to every
      online client.
   7. `{"submit_text": text}`: the same, for a wire text that need not be
      JSON.
   8. `{"floor": r}`: the server's floor becomes `r`.
   9. `{"rotate": key}`: the server rotates to `key`, which covers the next
      revision on; every online client receives the rotation.
3. A script must end quiet: every client online, both queues empty,
   nothing in flight, an empty buffer, `known` at the head, its tree equal
   to the server's, and its key record equal to the server's.
4. `expected`:
   1. `genesis`: the head of revision 0.
   2. `keys`: the final key record, `[{"from_revision", "key"}]`.
   3. `log`: every log entry, `{"body", "hash", "op", "prev", "revision",
      "server_key"}`, where `server_key` is the key that signed its head
      (not part of the entry hash).
   4. `markdown`: the Markdown projection of the final tree.
   5. `replies`: the server's reply to each `receive`, `submit` and
      `submit_text`, in order, each with its signed head.
   6. `rotations`: each rotation, `{"doc", "new_key", "revision",
      "server_key", "sig"}`, where `server_key` is the outgoing key.
   7. `sent`: for each client, every message it put on its up queue, in
      order, resends included, as `{"base", "base_head", "ops"}` with each
      op's `{"id", "op", "time"}`, and its `prov` when it has one; the
      bodies follow (Messages, item 2).
      This checks the client side: an implementation must send exactly
      these batches.
   8. `tree`: the final tree, as JSON in normal form.
5. Values compare by structure. Non-ASCII text, combining marks included,
   is raw UTF-8; U+FFFC is written as `￼` or raw. Signatures are
   modeled: every `sig` is `"valid"` or `"invalid"` (Signing, item 3).

### Error vectors

1. Top-level fields, in this order: `description`, `error`, `name`, `op`,
   `tree`, `v`.
2. `tree` is a valid tree. Reading `op` and applying it to `tree` must fail
   with `error`.
3. The file name starts with the error kind.

### Limit vectors

1. `limit-vectors.json`: `{"cases", "description", "limits", "v"}`.
   `limits` restates the maximums. Each case is
   `{"build", "error", "n", "name"}`, and `error` is `null` where the case
   must be accepted.
2. A case names a build rule and a size, since the data would be
   megabytes. `P(id, text)` below is a paragraph with that id and text, no
   marks, no children; `T(blocks)` is a tree with those body blocks and an
   empty `meta`; `[text]` is the path of the first body block's text. Each
   rule reads the op in its JSON form, then applies it. The rules:
   1. `insert-units`: apply a `ti` of `a` × n at 0, no marks, to
      `T(P(p, ""))`.
   2. `components`: apply `n` components to `T(P(p, ""))`: component `i`,
      from 0, is a `ti` of `a` at 0 for even `i` and a `td` of 1 at 0 for
      odd `i`.
   3. `text-units`: apply a `ti` of `b` at 0 to `T(P(p, a × (n - 1)))`.
   4. `depth`: apply, to `T(P(p, ""))`, an insert at `["meta", "deep"]` of
      `n - 1` nested empty lists, `[[…[]…]]`, so that the innermost list
      is at depth `n`.
   5. `nodes`: apply, to `T(P(p, ""))`, an insert at `["body", 1]` of a
      paragraph `q` with `n - 2` children `P(c0, "")` to `P(c<n-3>, "")`:
      `n` blocks in all.
   6. `keys`: apply, to `T(P(p, ""))`, an insert at `["body", 1]` of a
      paragraph `q` whose props are `id` and `k1` to `k<n-1>`, each `k<i>`
      with the value `i`: `n` keys.
   7. `marks`: apply, to `T(P(p, ""))`, a `ti` of `a` at 0 carrying `n`
      marks, `{"props": {}, "type": "m00"}` to `m<n-1>` with two-digit
      numbers, in key order.
   8. `value-bytes`: apply, to `T(P(p, ""))`, an insert at `["meta", "v"]`
      of the string `a` × (n - 2), whose JCS text is `n` bytes.
   9. `meta-keys`: on `T(P(p, ""))` whose `meta` holds `k1` to `k<n-1>`,
      each `k<i>` with the value `i`, apply an insert of `k<n>` with the
      value `n`: `n` keys after the op.
   10. `props-keys`: on `T(P(p, ""))` whose paragraph's props hold `id` and
       `k1` to `k<n-2>`, apply an insert of `k<n-1>`: `n` keys after the
       op.
   11. `tree-bytes`: apply, to `T(P(p, ""))`, an insert at `["body", 1]` of
       a paragraph `q` whose children are `P(c0, "")`, `P(c1, "")`, ...,
       each with the prop `v` of `a` × 16,000, and a last child whose `v`
       is `a` × k with `k` at most 16,382, the count of full children and
       `k` chosen so that the tree's canonical JSON is exactly `n` bytes.
   12. `genesis-bytes`: open a server for note `limits` at the tree of
       `tree-bytes`, `T(P(p, ""), q)`, of exactly `n` bytes. Accepted means
       the server opens; a server checks its initial tree against the tree
       caps as it checks an op's result.
   13. `batch-ops`: on a server for note `limits` at `T(P(p, ""))`, read and
      handle the wire form of one message from `x` with base 0, the
      genesis head, and `n` ops with ids `x-1` to `x-n`, each a `ti` of `a`
      at 0, no marks, at time 0. Accepted means `ack`.
   14. `transformed-bytes`: on a server for note `limits` whose tree is a
       chain of 30 nested paragraphs `d1` to `d30`, each the only child of
       the one before, all with empty text but `d30`. Let `k = (n - 1) div
       419` and `e = n - 1 - 419 k`, which must be at most `k`; the gaps
       are `k` counts, the first `e` of them 10 and the rest 1, and `G` is
       their sum. `d30`'s text is `a` × (10,000 + G). Client `y` sends one
       message at base 0 with `k - 1` ops `y-1` to `y-<k-1>`, at time 0:
       op `j` inserts `b`, no marks, at offset 10,000 + (the sum of the
       first `j` gaps) + (j - 1) of `d30`'s text. Then `x` sends `x-1` at
       base 0: a `td` of `G` at 10,000 of `d30`'s text. Transformed past
       the `k - 1` inserts, the delete becomes `k` pieces whose canonical
       JSON is exactly `n` bytes: each piece is 418 bytes with a one-digit
       count, 419 with two. Accepted means `ack`. The server applies no
       apply budget: the inserts and the pieces charge past it, and this
       build is about the op cap.
   15. `apply-charge`: on a server for note `limits` at `T(P(p, a × l),
       P(q, a × 262,142))`, where `k = n div 2`, `m = (k - 2) div 262,144`
       and `l = k - 2 - 262,144 m`. If `n` is odd, `y` first sends one op at
       base 0, id `y-1`, time 0: a `ti` of `b` at 0 of `p`. Then `x` sends
       one op at base 0, id `x-1`, time 0: `m` replaces of `q`'s type with
       `heading`, then one of `p`'s. Each replace of `q` charges 262,144,
       the body's two blocks and `q`'s units, and the replace of `p`
       charges `2 + l`, one more at the head if `y`'s insert is there; each
       counts at the base and at the head, so the message charges exactly
       `n` (The server, item 3.11.3). Accepted means `ack`.
3. Every build uses the server key `5e` × 32 and the replica key `5e` × 32.

### Wire vectors

1. `wire-vectors.json`: `{"cases", "description", "limits", "v"}`, cases as
   in the limit vectors, on a server for note `wire` at `T(P(p, ""))`.
2. The rules:
   1. `op-body-bytes`: one op from `x`, id `x-1`, base 0, time 0, a `ti` at
      0 with no marks whose text is U+1F600 repeated, then `a` repeated, so
      that the body's canonical bytes are exactly `n`.
   2. `message-bytes`: five ops from `x`, ids `x-1` to `x-5`, each a `ti` at
      0 of 52,000 × U+1F600, the last also padded with `a`, so that the
      compact wire text is exactly `n` bytes.
   3. `op-body-bytes-prov`: as `op-body-bytes`, with the body's `prov`
      that `prov-bytes` builds at 16,384, so that the body cap counts it.
   4. `prov-bytes`, `prov-keys` and `prov-depth`: one op from `x`, id
      `x-1`, base 0, time 0, a `ti` of `a` at 0, whose body carries a
      `prov`:
      1. `prov-bytes`: `{"note": "a…a"}`, whose JCS text is exactly `n`
         bytes;
      2. `prov-keys`: `{"k1": 1, …, "k<n>": n}`, `n` members;
      3. `prov-depth`: `{"deep": [[…[]…]]}`, `n` nested lists, so that its
         deepest value sits `n` levels below it.
   5. `author-fork-prov-depth`: a shared author `ForkProof` (Signing, item
      6.7) for a receiver of `wire` whose genesis key is 5e…, with no
      forgotten keys. The result is `null` if the receiver reads the
      proof's compact text and the proof proves, else the kind.
      1. Two servers for `wire` at `T(P(p, ""))` each log one op from
         `x`, id `x-1`, base 0, time 0. The first logs the op that
         `prov-depth` builds for `min(n, 60)`: a `ti` of `a` at 0 whose
         `prov` is `min(n, 60)` nested lists. The second logs a `ti` of `b`
         at 0 with no `prov`.
      2. Side `a` is the first server's entry 1 with its head of 1, side
         `b` the second's; neither has a chain.
      3. If `n` is over 60, the proof's text then takes `n - 60` more
         nested lists inside each `prov`, in the `signed` body and in the
         entry's body. No message reader takes such a `prov`, so no server
         logs one; the reader refuses the proof before any hash is checked.
3. `limits` holds `body_bytes`, `message_bytes`, `proof_depth`,
   `prov_bytes`, `prov_depth` and `prov_keys`, each checked against the
   implementation's constant. `proof_depth` is the depth cap of a shared
   author `ForkProof`, 65 (Signing, item 6.7.3).

### Canonical, server-key, server-fork, author-fork and log vectors

1. `canonical-vectors.json`: cases `{"bytes", "kind", "name", "sha256",
   "value"}`. `kind` is `genesis`, `op`, `entry`, `head`, `rotate` or
   `message`, which picks the prefix. `bytes` is the prefix and JCS text as
   a string.
2. `server-key-vectors.json`: cases `{"forgotten", "head", "name",
   "record", "result", "rotation", "signed_up_to"}`. One of `head` and
   `rotation` is `null`. A head is
   `{"doc", "head", "revision", "server_key", "sig"}`; a rotation is
   `{"doc", "new_key", "revision", "server_key", "sig"}`. `signed_up_to`
   is the highest revision for which the verifier holds a signed head; a
   head check ignores it. `result` is `null` if the statement verifies
   under `record` with the `forgotten` keys, else its error kind. The
   verifier's note is `note-1`; a statement's `doc` is the note it was
   signed for.
3. `server-fork-vectors.json`: `{"cases", "description", "kept",
   "rotation_proofs", "v"}`, for a verifier of `note-1`.
   1. Cases `{"a", "b", "forgotten", "fork", "name", "record"}`, where `a`
      and `b` are head statements. `fork` must hold in either order.
   2. Kept proofs `{"later_forgotten", "later_record", "name", "proof",
      "under_later"}`, where `proof` is `{"a", "b", "forgotten", "record"}`
      as the client kept it. The proof must verify under its own record;
      `under_later` is what a check against the later record would give.
   3. Rotation proofs `{"a", "b", "forgotten", "kind", "name", "proof",
      "record"}`. `kind` is `rotation-then-head` (`a` is the rotation, `b`
      the head) or `two-rotations` (`a` and `b` are rotations, and `proof`
      must hold in either order). `proof` is whether they form a
      `RotationForkProof` under `record` and `forgotten`, as the client
      that kept them.
   4. Shared proofs `{"a", "b", "chain", "forgotten", "genesis_key",
      "kind", "name", "proof"}`. `kind` is `server-fork` (`a` and `b` are
      heads), `rotation-then-head` or `two-rotations`. `chain` is the
      carried rotations from the genesis key; `genesis_key` and
      `forgotten` are the receiver's own. `proof` is whether the receiver
      accepts it (Signed heads, item 8).
4. `author-fork-vectors.json`: `{"cases", "description", "v"}`, for a
   receiver of `note-1` whose genesis key is 5e….
   1. Cases `{"description", "forgotten", "genesis_key", "name", "proof",
      "result", "server_fork"}`.
   2. `proof` is a shared author `ForkProof` in its wire form (Signing,
      item 6.7), with each `sig` modeled as `"valid"` or `"invalid"`.
   3. `genesis_key` and `forgotten` are the receiver's own.
   4. `result` is `null` if the receiver accepts the proof, else the first
      check that fails (Errors, item 1.6). It must hold in either order of
      the sides.
   5. `server_fork` is whether the two statements alone are a
      `ServerForkProof` under the record from side `a`'s chain.
   6. The reference server made every history the entries come from, so
      each `hash` is a real entry hash, except where a case names a
      tampered field.
5. `log-vectors.json`: cases `{"name", "result", "scenario", "tamper"}`.
   Each takes the named scenario's log and rotations, sets the signing key
   of the entry at `tamper.revision` to `tamper.server_key` if `tamper` is
   not `null`, and checks the log (Verifying a log): `result` is `null` if
   every entry's key is the one that covers its revision, else the kind.

### What the oracle checks

1. Every file in both directories is listed in `tests/ot_vectors.rs`, and
   every listed name has a file. No file holds a generator placeholder.
2. Every script runs, ends quiet, and matches `expected` exactly. Every
   client message goes over its wire form and through the reader.
3. At every transform the server or a client makes, TP1 holds on the tree
   both ops apply to.
4. After every step, each client's tree is its known revision, then its
   in-flight ops, then its buffered ops; and its known head is the
   server's head at that revision.
5. Each client checks every entry's `prev`, hash and signed head, each
   reply's signed head, and each rotation, as The client says.
6. Every scenario's log is a hash chain from its genesis, every entry's
   key is the one that covers its revision, and a replay of its signed
   bodies gives it back; a tampered log fails; the log vectors give their
   results.
7. TP1 holds, both ways round, for every two messages from different
   clients with one base: on their first ops, and on each whole batch as
   one op, its ops' components in order.
8. Every logged op reads back as itself, so it is in normal form, and so
   does every final tree.
9. Every error vector fails with its kind; every limit, wire and
   server-key case gives its result; every error kind has a vector.
10. The canonical bytes and digests match, for all six kinds; the
    reference builds the genesis, head and rotation values as the vectors
    spell them, and reads the op and entry values, a `prov` included, back
    as themselves; the server-fork rule matches its vectors.
    1. The summed op size (The server, item 3.11.2) equals the JCS text's
       length for every random op and transform of item 12, and for the
       `transformed-bytes` build.
    2. A server whose transform budget is spent refuses with
       `revision-expired`, and the replay of its accepted log applies no
       budget; an entry logged as `[]` still costs a step.
    3. A server whose apply budget is spent refuses with
       `revision-expired`, at the base or at the head, and the replay
       applies no budget; a text insert, a move, a key of `meta` and a block
       insert charge what The server, item 3.11.3.1 says, in the reference
       and in lsc/ot alike.
11. The reviewer's attacks, for the tree: a block with 40,000 props keys
    is refused at the sixty-fifth, a path of 10,000 segments at the
    sixty-fifth, a `ti` with 65 marks and a sixty-fifth mark on one unit
    at the cap, and a block with 131,072 children at the node cap, all in
    under a second; offsets, counts and indexes of 2^53 - 1 give
    `length-mismatch` or `too-many-components`, never a panic; a message
    over 1 MiB is refused before it is parsed; an error text quotes at
    most 64 scalar values of a 1,000-character id, and escapes controls
    and non-printing characters; an underscore is accepted in an id and a
    dot or an uppercase letter is not; the reader holds to the JSON
    profile (duplicate names, depth 64 and 65, a byte-order mark), and the
    reference counts depth as the profile does. lsc/ot's benchmark program
    times, in one process, a calibration, the honest message that spends
    the budget exactly, and the attacks on a message's work: 1,024 ops
    behind entries of no components, a 240,000-byte insert behind 4,096
    entries, 1,024 inserts beside a block of 100,000 runs, five ops of
    4,096 inserts on a body of 100,000 blocks with the apply budget off,
    moves near the budget at the top level and 40 levels deep, and a delete
    split around 1,023 inserts of one entry near the budget; and, each
    spending at least half of
    the apply budget, six formats over that block of 100,000 runs, of
    which a seventh is refused, four deletes near the end of 524,000
    four-byte scalars, 100 block deletes in a body of 20,000 blocks, and 100
    deletes and inserts of a child of its first block, which each time
    takes out the body's deepest block. Each attack must take at most three
    calibrations and a second.
12. 5,000 random pairs of ops, of one to three components each, on random
    trees of one to three blocks nested up to three deep, with text of
    letters, non-ASCII scalars and atom units, marks, props and front
    matter, drawn with a fixed seed: every kind of component is drawn,
    more than 500 moves among them; TP1 holds both ways round; every
    transformed op is in normal form and applies. lsc/ot also checks, on
    each tree an apply makes, that the counts it kept are the ones computed
    from scratch, and, on 2,000 pairs of text ops, that its text transform
    gives the general transform's components. Its outputs, the apply
    charges of both ops and of each one transformed past the other
    included, chain into a digest that must be the reference's. On 3,000
    random blocks of up to five marks, lsc/ot's one-pass edits of a block's
    runs give what a sort into normal form gives.
13. The transform's named cases, each way round, and a server whose
    budget is spent refusing with `revision-expired`: a cycle of two moves; two
    moves of one block; a delete against a move out of and into its
    subtree; an edit inside a moved block; two inserts at one slot and at
    one offset; a delete and a format split around a concurrent insert; a
    format against an unformat of one mark; two replaces, and a delete
    against a replace, of one key. A delete split around 1,024 inserts of
    one entry is refused before the step, and logged as 1,025 pieces
    without the budget.
14. The reference client takes every head's key from the signed heads it
    receives, and never reads the server's own state.
15. Author `ForkProof`s:
    1. every author-fork vector goes through the proof reader, reads back
       as itself, gives its `result` in either order of its sides, and
       gives its `server_fork`; for `split-key-record`, the two chains'
       first rotations are a `two-rotations` proof; for
       `rotation-then-head`, side a's chain rotation and side b's
       statement are a `rotation-then-head` proof;
    2. the reader takes a proof of 4,194,304 bytes and refuses one of
       4,194,305 before it parses it, and refuses a proof with a member
       beside the sides, without `kind`, with another `kind`, or with a
       side without its `chain`;
    3. an honest server that refused a second `a-1` gives no evidence for
       it from any run of its entries, while two servers for one note,
       each given one body, give a proof whose statements are a
       `ServerForkProof`;
    4. a run of a whole batch of 1,024 entries proves, and one more entry
       is past the batch;
    5. a transformed op of more than 4,096 components, a delete split
       around 5,000 concurrent one-unit inserts, is within the op cap,
       reads and proves;
    6. a side's chain of 1,048,576 bytes reads; one of 1,048,577 is
       `unreadable`.
16. Marks are properties of units: a text insert carries its marks, a
    delete takes marked units away, a format changes existing units only,
    adjacent runs of one mark merge in the snapshot, the snapshot reads
    back as itself, and touching runs are refused.
17. The Markdown projection writes the known block types, marks, an atom,
    front matter and a crossing pair of runs as the section says.
18. The transform charge bounds the work (The server, item 3.11.1.1.5).
    The reference counts its own units of work, each component taken past
    one and each 1,024 bytes copied. Each server step of the worst splits
    and payloads, and of 5,000 random pairs of up to 18 components, mostly
    moves, does at most 8 units a unit of its charge. lsc/ot's charge is the
    reference's on a split delete, a one-unit delete and a 2 KiB insert.

## The cases

### Scenario vectors

1. `sequential-typing`: no concurrency; nothing is transformed. `Hi!`.
2. `concurrent-insert-a-first`: on `ac`, two inserts at offset 1; the
   server receives a first: `axyc`.
3. `concurrent-insert-b-first`: the same, b first: `ayxc`.
4. `insert-vs-delete-delete-first`: inserts at the start, inside and end of
   a concurrently deleted range all survive: `aLXRf`.
5. `insert-vs-delete-insert-first`: the same edits, the other order. Same
   text; the delete is logged in three parts.
6. `delete-vs-delete-overlap`: the overlap is deleted once: `ah`.
7. `delete-same-range`: the second delete transforms to `[]`, which is
   logged.
8. `non-ascii-scalars`: emoji, a skin-tone modifier and combining marks,
   counted as scalar values. The acute accent (U+0301) becomes a grave
   (U+0300), the skin-tone modifier is deleted, and `!` and `🎉` are
   added.
9. `format-vs-typing-at-edges`: a makes `world` bold while b types `big `
   at its start with no marks and `!` at its end with the bold mark. The
   typist's marks stand, whatever the order: `Hello big **world!**.`.
10. `format-vs-typing-inside`: a comment over `world` against `big ` typed
    inside it: the comment splits into two runs around the typed units.
11. `format-vs-unformat-overlap`: a sets bold over 0 to 5 while b unsets
    it over 3 to 8: the later op stands on the overlap; bold ends on
    `abc`.
12. `delete-range-under-mark`: a deletes a range that holds a bold run, b
    unformats the run, c types at the range's end: `Keep! part.` with no
    bold; b's op is logged as `[]`.
13. `nested-comment-anchors`: comment c2 nested in comment c1; a types
    inside both with both marks while b deletes text before them: both
    runs cover `very world`, rendered nested with c1 outside.
14. `comment-across-blocks`: one comment id as a run in two paragraphs; a
    types before the first run, b inserts a block between the paragraphs,
    c types before the second run: the runs move and the second's path
    moves from body 1 to body 2.
15. `atom-insert-a-first`: a inserts a mention atom, one U+FFFC unit with
    the mention mark, at the offset where b types; a first:
    `Hi <mention user="alice"/>there `.
16. `atom-insert-b-first`: the same, b first: `Hi there <mention …/>`.
17. `block-insert-concurrent`: two blocks inserted at one slot; a's goes
    first.
18. `block-delete-vs-edit-inside`: a deletes a block while b types inside
    it and c types in the next block: b's op becomes `[]`; c's path moves
    down.
19. `move-block-vs-edit-inside`: b types in a block that a moves to the
    front: the edit follows the block.
20. `move-out-vs-delete-of-parent`: a moves a child out of a section that b
    deletes; the delete wins and is logged as two deletes: the child at
    its new place, then the section.
21. `move-into-deleted-subtree`: a moves a paragraph into a section that b
    deletes; the paragraph dies with the section.
22. `concurrent-moves-of-one-block`: two moves of C; the later, b's,
    stands: `A`, `C`, `B`.
23. `move-cycle-later-is-no-op`: A into B and B into A; the later move is
    logged as `[]`, and the body is B holding A.
24. `key-ops-later-wins`: two replaces of one prop and two inserts of one
    front-matter key; the later stands, and the later insert becomes a
    replace.
25. `delete-key-vs-replace`: a deletes a prop that b replaces; the delete
    wins.
26. `type-toggle-concurrent`: heading against quote; the later stands, and
    an unrelated prop insert survives.
27. `client-drops-a-refused-edit`: a unit one mark short of the cap; a and
    b each add a mark. b's is logged; a applies it without the tree caps,
    to 65 marks with its pending op; a's op is refused at the head with
    `too-many-marks`, and a drops it and is in sync again.
28. `client-rebases-on-revision-expired`: a client's message, lost on the way
    up, is resent after a catch-up at a base below the floor and refused with
    `revision-expired`; the client gives its op a new id and its original
    time, sends it at once at the new base, and every client keeps the
    edit: `xabc12`.
29. `underscore-ids`: prefixed names with an underscore as note id,
    authors, op ids and block id.
30. `in-flight-and-buffer`: a remote op arrives while a client has an op in
    flight and two buffered ops; the ack sends the buffer as a batch of
    two; a later remote op transforms both: `12acCz`.
31. `offline-catch-up`: a client offline at revision 0 makes three edits, a
    block insert among them, sent as one batch after five server ops and
    logged as three entries.
32. `offline-resend-in-flight`: an op lost on the way up is resent with its
    id and base after reconnect; the two buffered ops follow the ack as a
    batch: `x_abcdeZ!`.
33. `offline-batch-lost-ack`: a batch of two is logged, but its ack is
    lost; after reconnect, the catch-up entries acknowledge its ops one by
    one, and the resent batch gets `duplicate` with the original last
    revision: `_aXbc`.
34. `duplicate-op-id-retry`: a lost ack; the catch-up entry acts as the
    ack; the resent message gets `duplicate` with the original revision,
    which the client ignores while its next op is in flight: `Oh Hi!?`.
35. `server-op-id-reused`: an accepted (author, id) with a different op:
    `op-id-reused`.
36. `server-unknown-revision`: a base above the head: `unknown-revision`;
    the same message again gets the same refusal; the refused id with a
    good base gets `op-id-reused`; a new id is accepted.
37. `server-length-checked-at-base`: an op that fits the head but not its
    base: `length-mismatch`.
38. `server-block-id-reused`: an insert of a block id that a logged op
    already used, at an older base: transformed, then refused at the head
    with `block-id-reused`.
39. `server-block-id-reused-after-delete`: a block is inserted and
    deleted; an insert of a new block with its id applies at the base and
    at the head, and is refused with `block-id-reused` because the id is
    in the log.
40. `server-batch-repeats-id`: a batch that names one id twice is refused
    whole: `op-id-reused`.
41. `server-empty-batch`: a message with no ops: `empty-batch`.
42. `server-head-mismatch`: a base head that is not the server's:
    `head-mismatch`, naming the base, revision 1, while the head is at 2.
43. `server-wrong-document`: a message for another note: `wrong-document`.
44. `server-revision-expired`: a base below the server's floor:
    `revision-expired`.
45. `server-id-squatting`: the round-3 reproducer. Mallory's message
    naming `alice-1` is refused (`wrong-document`) and uses up only
    (mallory, alice-1); a message claiming Alice's authorship with a bad
    signature is refused (`bad-signature`) and records nothing; Alice's
    honest `alice-1` is then accepted.
46. `server-refused-retry`: a refused message sent again, after the note
    moved on, gets its stored refusal with the original revision and
    signed head, matched by digest; the same id with a different time gets
    `op-id-reused`.
47. `server-boundary-fields`: the reader refuses an uppercase author
    (`bad-author`), doc (`bad-doc`), a 65-character id and an id with a
    dot (`bad-id`), a time of 2^53 and a negative base (`bad-component`),
    and text that is not JSON (`unreadable`), and records nothing: the id
    `x_1`, with an underscore, is then accepted.
48. `server-key-rotation`: a rotation from the genesis key to a new key
    that covers revision 2 on; an offline client's catch-up puts the
    rotation between entries 1 and 2, and checks each head under its key.
49. `server-number-fields`: `base` -1, `time` 2^53, `base` 1.5, `time`
    1e999, `base` 1.0, `time` 1e2, `base` -0 and `batch_size` 0 are each
    `bad-component` at their field, not `unreadable`, and record nothing;
    the same id with good numbers is then accepted.
50. `client-drops-a-refused-edit-and-its-buffer`: a's op types `HELLO` and
    adds a mark to a unit one short of the cap; a's buffered op deletes
    five units after `HELLO`; b's concurrent mark fills the cap first. a's
    op is refused with `too-many-marks`, and a drops it and its buffer,
    which would delete other text on the tree a knows: `abcdefghij`.
51. `client-splits-a-batch-after-repeated-refusals`: with the floor above
    the head, a's op of three components is refused twelve times; after
    the twelfth the allowance is two components, so a splits it into two
    ops, which are logged when the floor comes down: `xyzabc`.
52. `client-drops-edits-past-the-retry-cap`: with the floor above the head,
    a re-bases after each of 16 refusals in a row and drops its edit at
    the 17th: `abc`, an empty log.
53. `server-apply-budget`: on a block of 65,536 units, a replace of its type
    charges 65,537 at the base and again at the head (The server, item
    3.11.3). x's op of 32 replaces charges 4,194,368, past the apply
    budget, and is refused with `revision-expired`; y's op of 31 charges
    4,063,294 and is logged; a's delete of the whole text is transformed
    past it and logged.
54. `client-drops-a-batch-refused-bad-signature`: a types `XY` at 0, and
    its delete of the `X` waits in the buffer. The server reads a's
    message with every signature failing and refuses a-1 with
    `bad-signature`, recording nothing. a drops a-1 and its buffered a-2
    and shows `abc` (The client, item 10.7). Its next edit, `Z` at 3, is
    sent at once, logged as a-3 and acked; both clients end with `abcZ`.
55. `client-drops-a-batch-refused-host-rule`: the same edits, and the
    host's rule refuses a-1 at the head with `note:read-only`. The server
    uses up a-1, stores the reply and logs nothing. a drops a-1 and its
    buffered a-2 and shows `abc` (The client, item 10.7.3). Its next edit,
    `Z` at 3, is logged as a-3; both clients end with `abcZ`.
56. `server-host-rule-refused-retry`: a-1 is logged; the host's rule
    refuses a-2 with `note:read-only` at revision 1, and the refusal is
    lost when a goes offline. a resends a-2 unchanged on reconnect and gets
    the stored refusal, though the rule now admits the op. Another message
    with the id a-2 gets `op-id-reused`. a-3 is logged: `XabcZ`
    (The server, item 8.2).
57. `server-host-rule-bad-kind`: the host's rule answers
    `revision-expired`, `Note:Read-Only` and `note:read-only:x`, none of
    the form `<namespace>:<rule>`. The server refuses each batch with
    `host-rule`, and a drops each op. a-4 is logged: `abcW` (The server,
    item 8.3).
58. `prov-in-the-log`: on `ac`, a types `x` at 1 with a `prov`, `z` at 2
    with another, and `!` at 3 with none; b types `y` at 1. The server
    logs a-1, then b-1, then a-2 and a-3 as one batch, transformed past
    b-1. Each entry's body is the body its author signed, `prov` included,
    and a-3's `after` covers a-2's `prov`: `axyz!c` (Messages, item 2.10).
59. `client-keeps-prov-across-refusals`: as
    `client-splits-a-batch-after-repeated-refusals`, with a `prov` on a's
    edit. Each re-base gives the op a new id and keeps its `prov`; the split
    gives both pieces, a-13 and a-14, the `prov`, and both are logged with
    it (The client, item 12).
60. `server-prov-fields`: messages from x, submitted to the server. A
    `prov` of `null`, `[]`, `"mrg_01"` or `{}`, with a number `1.5`, `-1`
    or 2^53, or with `2.5` nested in a list, is each `bad-prov`. Then a
    batch of two ops whose x-1 `prov` changed after x-2's `after` was
    computed: the chain breaks, `unreadable`. The batch as signed is
    accepted at revisions 1 and 2. The changed `prov` also changes x-1's
    signed bytes, so a real signature fails as well (Messages, item
    2.10.7).
61. `client-splits-op-over-component-cap`: a makes one local edit of 4,097
    components (4,096 replaces of `meta.k` with `1`, then one replace with
    `2`) with a `prov`. Because the wire caps an op at 4,096 components, a
    splits it into a-1 (the first 4,096 components) and a-2 (the 4,097th),
    both keeping the original `time` and `prov`, sends a-1, then sends a-2
    after its ack; both clients converge to `meta.k = 2` (The client, item
    2.1).

### Error vectors

1. `bad-component-fraction`: `"at": 1.5`.
2. `bad-component-negative`: `"td": -1`.
3. `bad-component-two-kinds`: one component with `td` and `ti`.
4. `bad-component-unknown-member`: `{"keep": 1, "p": …}`.
5. `bad-component-ti-not-string`: `"ti": 5`.
6. `bad-component-number-in-value`: `1.5` inserted as a front-matter value.
7. `bad-component-block-shape`: an inserted block with only a `type`.
8. `bad-component-block-without-id`: an inserted block whose props have no
   `id`.
9. `bad-component-run-past-text`: an inserted block whose run ends past
   its text.
10. `bad-path-key-for-index`: `["body", "first"]`.
11. `bad-path-unknown-tail`: `["body", 0, "colour"]`.
12. `bad-path-insert-at-text`: an insert at a text path.
13. `bad-path-replace-block`: a replace at a block path.
14. `bad-path-move-to-text`: a move whose destination ends in `text`.
15. `bad-path-props-id`: a replace of `props.id`.
16. `empty-component-ti`, `empty-component-td`, `empty-component-mf`: `""`,
    or a count of 0; `empty-component-op`: an op of no components.
17. `not-normalized-move-to-self`: `to` equal to `from`.
18. `not-normalized-marks-unsorted`: a `ti` whose marks are out of order.
19. `not-normalized-marks-utf16-order`: a `ti` whose marks are in UTF-16
    code-unit order, U+1F600 before U+E000, not bytewise UTF-8 order.
20. `not-normalized-runs-touching`: an inserted block with two touching
    runs of one mark.
21. `length-mismatch-offset-past-end`: a `ti` at offset 4 of a 3-unit,
    12-byte text: a byte count would accept it.
22. `length-mismatch-delete-past-end`: a `td` of 2 at offset 2 of 3 units.
23. `length-mismatch-format-past-end`: an `mf` of 3 at offset 1 of 3 units.
24. `length-mismatch-index-past-end`: a delete at body 1 of a one-block
    body.
25. `length-mismatch-missing-key`: a replace of an absent key.
26. `length-mismatch-key-present`: an insert of a present key.
27. `length-mismatch-move-into-own-subtree`: the only way to try to move a
    block into itself: once it is removed, the destination names nothing.
28. `block-id-reused`: an inserted block with the id of one already there.
29. `too-deep`: a chain of 30 nested blocks, and an insert of a child with
    a grandchild whose props would sit at depth 65.
30. `too-many-marks`: a `ti` with 65 marks.

### Limit and wire vectors

1. Thirty limit cases: each of `insert-units`, `components`,
   `text-units`, `depth`, `nodes`, `keys`, `marks`, `value-bytes`,
   `meta-keys`, `props-keys`, `tree-bytes`, `genesis-bytes`, `batch-ops`,
   `transformed-bytes` and `apply-charge` at its limit (accepted) and one
   past it (refused with its kind).
2. Thirteen wire cases:
   1. an op body of 262,144 and 262,145 bytes, and a message of 1,048,576
      and 1,048,577 bytes; the second of each is `unreadable`;
   2. a `prov` of 16,384 and 16,385 bytes, and of 64 and 65 members; the
      second of each is `bad-prov`;
   3. a `prov` 60 and 61 levels deep; the second puts a value at depth 65
      of the message, so it is `unreadable` by the JSON profile;
   4. an op body with a 16,384-byte `prov`, 262,145 bytes in all:
      `unreadable`, since the body cap counts the `prov`;
   5. a shared author `ForkProof` whose side `a` holds a `prov` 60 and 61
      levels deep, in its `signed` body and its entry's body: the first
      proves, with a value at depth 65 of the proof; the second puts one
      at depth 66, so it is `unreadable`.

### Server-key and server-fork vectors

1. Server-key cases, against the record 5e… from 0, 6f… from 5:
   1. a head under the current key, and under an old key in its range:
      verified;
   2. a stale key after its retirement, and a new key before its range:
      `wrong-server-key`;
   3. a bad signature: `bad-signature`;
   4. the covering key forgotten, with or without an older key offered in
      its place: `wrong-server-key`; every key forgotten:
      `unknown-server`;
   5. a rotation by the current key: verified; by a retired key, not
      forward, or rebinding a key: `wrong-server-key`; with a bad
      signature: `bad-signature`;
   6. The maintainers' example: with heads signed up to revision 10, a
      rotation to 6f… at revision 5 is `retroactive-rotation`; at revision
      11 it verifies;
   7. a head and a rotation signed for `note-2`: `wrong-document`.
2. Server-fork cases: two heads under the covering key, current or old,
   are a proof; a retired key at a later revision, an invalid signature, a
   forgotten covering key, the same head, different revisions or
   different notes are not.
3. Kept proofs: a proof at revision 7 under 5e…, found under the record
   `[5e… from 0]`, still verifies under that record when a later record
   would give 6f… from revision 5, or would have 5e… forgotten; checked
   against either later state, it would not.
4. Rotation proofs, against the record 5e… from 0, 6f… from 5:
   1. `rotation-then-head`, for a rotation by 6f… at revision 6: a head by
      6f… at revision 6 or 9 is a proof; a head below the rotation, a head
      or a rotation for `note-2`, a head by the new key, an invalid head
      signature, a key not in the record (77…) and a forgotten 6f… are
      not; a retired key that is not current, 5e…, rotating at 6 and
      signing a head at 6, is a proof;
   2. `two-rotations` by 6f…: two successors (70… and 71…) at one
      revision, or one successor at two revisions (6 and 8), are proofs;
      the same rotation twice, rotations for different notes, a key not
      in the record and a forgotten key are not.
5. Shared proofs, for a receiver whose genesis key is 5e…: with the
   chain 5e… → 6f… at 5, a `rotation-then-head`, a `server-fork` at
   revision 7 and a `two-rotations` by 6f… are accepted, and so is a
   proof on another valid branch from the same genesis (5e… → 71…). A
   `server-fork` by 5e… at revision 3 with an empty chain, the prefix up
   to 5e…'s binding, is accepted too (Signed heads, item 9.6). Not
   accepted: a proof by a key outside the genesis chain with no chain
   (what a bare stored record `[{77…, 0}]` would claim); a chain signed
   by a member's key; a chain from another genesis; a chain rotation at
   revision 0; a `server-fork` without its chain; and any proof whose key,
   or a key in its chain, the receiver forgot.
6. Shared proofs whose chain breaks the rotation rules, each not
   accepted, though the proof after the break would hold:
   1. a skipped rotation: 5e… → 6f… at 5, then 70… → 71… at 8, which 6f…,
      the record's last key, did not sign; the proof is by 71…;
   2. a rebinding: 5e… → 6f… at 5, 6f… → 5e… at 8, then 5e… → 70… at 9;
      5e… is already in the record, and the proof is by 70…;
   3. a rotation for `note-2`: 5e… → 6f… at 5, signed for another note;
   4. a bad signature: 5e… → 6f… at 5, with an invalid `sig`.

### Author fork vectors

1. The histories, all for `note-1` from the genesis key 5e… and the tree
   `T(P(p, "Hello"))`, every op a `ti` in that paragraph:
   1. A: b's `b-1`, then a's batch `a-1` to `a-3` at revisions 2 to 4,
      then a's `a-4` alone at 5;
   2. B: the same `b-1`, then c's batch of three, a rotation to 6f… at 5,
      and a's other `a-1` at 5;
   3. A': A with a rotation to 71… at 2;
   4. two histories that each log one `a-1` at revision 1, and an honest
      server that logs `a-1` X and refuses `a-1` Y with `op-id-reused`;
   5. two histories that each take one message, a's `a-1` at base 0, after
      `b-1` in one and `c-1` in the other.
2. Proofs, each accepted:
   1. `both-bodies-accepted`: A's `a-1` with its own head at 2, and B's
      with its chain, under a rotation the receiver never saw;
   2. `a-run-to-the-batchs-last-entry`: A's entries 2 to 4 with the head of
      4, the head that a's ack carries;
   3. `both-at-one-revision`: the two statements are also a
      `ServerForkProof`;
   4. `split-key-record`: A' under 71… and B under 6f…, each with its own
      chain; the chains' rotations by 5e… are a `two-rotations` proof.
   5. `rotation-then-head`: one history rotates 5e… to 6f… at 5 and logs
      its `a-1` there, with its own chain; another never rotates and logs
      its `a-1` at 6, still under 5e…. The rotation and the later head are
      a `rotation-then-head` proof.
3. Not proofs, by the check that fails:
   1. acceptance: `one-body-never-logged` (no entries);
      `refused-body-with-the-accepted-bodys-evidence`;
      `evidence-from-another-note`; `evidence-from-another-author`;
      `statement-for-another-note`; all `not-accepted`;
   2. the run: `a-gap-in-the-run`, `a-run-that-does-not-chain-by-hash`,
      `a-run-past-the-batchs-last-entry`, `a-run-longer-than-batch-size` and
      `a-run-of-2-to-1025-into-the-next-batch`, all `not-accepted`;
      `tampered-entry-op` and `tampered-entry-after`, both `entry-hash`;
   3. the keys: `rotation-chain-missing`, `chain-from-another-genesis`,
      `evidence-under-a-members-key`, `evidence-under-a-wrong-server-key`
      and `evidence-under-a-forgotten-key`, all `wrong-server-key`;
      `evidence-under-a-forgotten-genesis-key`, `unknown-server`;
      `statement-bad-signature`, `bad-signature`;
      `a-bad-chain-outranks-a-gap-in-the-run`, also `wrong-server-key`:
      the side has both a bad chain and a gap in its run, and the chain
      fault is the result, since the chain is checked first (Signing,
      item 6.6.3);
   4. the pair: `body-for-another-note` (`different-document`),
      `both-bodies-for-another-note` (`wrong-document`), `different-authors`,
      `different-ids`, `two-replica-keys` (`different-key`),
      `author-bad-signature` (`bad-signature`), and
      `same-bytes-in-two-histories` (`same-bytes`), one message at base 0
      taken by two histories, whose statements are a `ServerForkProof`.

### Log vectors

1. `server-key-rotation`'s log as made verifies; the same log with
   revision 2 signed under the retired 5e…, revision 1 under 6f… before
   its range, or its rotation moved to revision 0, is `wrong-server-key`.
   A rotation at revision 0 is refused before anything counts back from
   it.
2. `log-a-host-rule-would-refuse-now`: `server-host-rule-refused-retry`'s
   log verifies, though the host's rule refused an op of a's between a's
   two logged entries. The replay applies no host rule (Verifying a log,
   item 2.5).

## Choices this spec makes

The decision leaves these open. Each one is a place where another
choice would change the vectors.

1. The document is a block tree: `meta` and `body`, blocks with `type`,
   `props`, `text`, `marks` and `children`, every block with all five. A
   Markdown AST (mdast) would model prose well and the document app's database
   views, columns, slides and attachments badly; a block tree models them
   all as blocks with props and children (Questions for the product owner, item 2).
2. Every block carries a stable `id` in its props, a name, set at creation
   and never changed by an op; no two blocks in a tree share one, and no
   block ever takes an id the tree held before, deleted blocks' ids
   included, so an anchor never comes to point at other content. The cost:
   an undo of a delete re-inserts under a new id, and a drag done as a
   delete and an insert (Questions for the product owner, item 1) gives the block a new
   id. Comment anchors, links and versions point at ids; paths are
   addresses at one revision. (the maintainers, Sep 30 2026; from review.)
3. Ops are json0-style lists of components, each on a JSON array path,
   applied left to right, each in the coordinates the ones before it leave.
   Concatenation composes them. A json1-style single op with pick and drop
   phases would spell one edit in fewer bytes and cost a second coordinate
   system in every rule.
4. A move is its own component, json1-style, and a moved block keeps its
   id and its marks (Questions for the product owner, item 1). Its destination is read
   in the tree without the block, so a move into a block's own subtree
   cannot be written, and a cycle can arise only from two concurrent moves,
   where the later is a no-op and the earlier op gains the later's inverse.
5. The conflict rules: a delete wins over everything, including a block
   moved out of the deleted subtree and a block moved into it; the later
   op wins a tie over one thing (two replaces of one key or type, two
   inserts of one key, two moves of one block, a format against an
   unformat of one mark); an edit follows the block it is in. json1's
   default for a cycle deletes both blocks; this spec keeps both, and the
   earlier move's result. json1 preserves a block moved out of a deleted
   subtree; this spec deletes it, since a delete stores no value and the
   moved block's content is not in the deleting op.
6. Text offsets count scalar values inside one block's text, as before; a
   block's text is one string and never splits under any op.
7. Inline atoms are one U+FFFC unit carrying the atom's mark, not nodes of
   their own, so a block's inline content has one coordinate system.
8. Marks are properties of units, written as maximal runs, with `mf` and
   `mu` over ranges and `ti` carrying its units' marks. The brief asked for
   range marks with expand rules, Peritext style. With offsets and no
   tombstones that cannot satisfy TP1: on `x` with bold over it, a `ti` of
   two units at offset 1 against a `td` of the one unit at 0 leaves the
   bold over the inserted units in one order and nowhere in the other, and
   with `expand: none` an emptied range sits before the insert in one order
   and after it in the other. Two anchors that coincide after a delete
   lose their order against a concurrent insert; Peritext recovers it from
   the deleted character's tombstone, which a server-ordered OT has no
   reason to keep. Per-unit marks are what ot-rich-text and Quill do, TP1
   holds (the property test), and the expand rule moves to the editor,
   which knows which marks a typed unit should carry (Questions for
   the product owner, item 3).
9. Opaque values are replaced whole. Ops that reach inside a prop's value
   would need list and object transforms for arbitrary JSON; a database
   cell that wants collaborative text is a block.
10. Two spellings of one op are two ops: normal form is per component, and
    an op is the list its author wrote.
11. A delete stores a count or a path, not the removed text or subtree.
12. The tie-break is the server's order, with no knowledge of meaning.
13. Edits are never composed. The buffer is a list of ops, each with the id
    and time it got at edit time. Every send, online after an ack or on
    reconnect, carries the front of the buffer, up to 1,024 ops and within
    the wire's byte caps (The client, item 2.1), as one batch, so the log
    keeps one entry per edit. (From review: a composed
    buffer lost the per-edit history that provenance reads from the log.)
14. A batch is logged atomically, as consecutive revisions, with the
    batch's base on each entry. Its ack carries its ids and the last
    revision; the per-op revisions are the ones just before it.
15. Each op is signed on its own, not the batch as a whole; its body names
    the op before it (`after`) and the batch's size (`batch_size`). One
    signature per log entry keeps verification and `ForkProof` per op.
16. Acks carry the batch's ids, and a client ignores an ack that is not for
    its whole unacknowledged in-flight batch. A catch-up entry with the id
    of the first unacknowledged op in flight acknowledges that op.
17. A duplicate is the same message digest. It gets the original last
    revision and signed head. A refusal of a validly signed message uses
    up its new (author, id) pairs; the same message again gets the same
    stored refusal. The server keeps digests, not refused messages.
18. The log keeps each author's signed body beside the transformed op, and
    a verifier replays the bodies to check the transformed ops.
19. The hash chain uses SHA-256 over JCS with the prefixes in Canonical
    bytes. An entry's hash covers the signed body, not the signature. The
    genesis head binds the first server key and the initial tree.
20. The server signs each head once, when it makes the revision, with the
    key that covers it; replies and catch-ups re-send that signed head,
    and a reply's other fields are not signed. Two valid signed heads for
    one revision that differ are a `ServerForkProof`, and a client that
    finds one stops, keeps both, and reports.
21. Server keys follow the downstream project's: `{key, from_revision}` ranges, a
    rotation signed by the outgoing key naming the next revision, no
    promotion when a key is forgotten, and a frozen note when the current
    key is forgotten.
22. The limits are the tables in Limits and The wire reader, each with its
    own error kind; `unreadable` covers what cannot be read as a message.
    A transformed op is capped at the body cap at every transform step, so
    every logged op and every proof has a bound that does not depend on the
    tree's size (the former Open questions, item 3), and a message's
    transform work is capped by a budget of 2^20, the floor's kind, a rule
    of the spec rather than a policy so that clients can count on it. A
    step costs the product of the two ops' weights, each against the other
    and at least one, where a component weighs its size (its path indexes
    for a block insert, delete or move, else one, plus one a KiB of its
    JSON) times the pieces a split in that step can make of it (lsc/ot:
    about 7 s of transform a message at most; The server, items 3.11.1.1
    and 3.11.1.2). The pieces and the bytes came from review:
    without them a split around m inserts was charged m
    and cost about m² (from review). Its
    applies, at the base and at the head, are capped by an apply budget of
    2^22, of the same kind (the former Open questions, item 6): a component
    charges the block lists on its path and, for an edit of a block, the
    block's units and runs, which is what lsc/ot's apply costs (about 2 s
    a message at most; The server, item 3.11.3). The document app's design owner chose
    the budget over a rope or caps on one block; the path's lists, and
    2^22 as the smallest budget that admits every one-component message,
    came from this round's measurements. The tree's own size is capped in
    canonical bytes, checked when an op is applied and when a server opens
    a note at its genesis, and the caps
    on the tree hold when an op is applied, not only when a tree is read,
    so no sequence of small ops outgrows them. (From review: without the
    tree cap a 4,096-insert op could add a gigabyte of runs; without the
    apply-time key cap, single-key inserts could grow `meta` without
    bound, and a fork's genesis would then be refused.)
23. Mark identities, and so the order of a `ti`'s marks and of a block's
    runs, compare bytewise over UTF-8, since Rust, LightScript's
    `.compare()` on both targets and any byte-string compare agree there,
    while JavaScript's default string order, by UTF-16 code units, differs
    for scalars at or above U+10000 against U+E000 to U+FFFF. (From review.)
24. `author`, `doc`, `id`, block ids, types and keys are names,
    `[a-z0-9_-]{1,64}`, checked by the reader with `bad-author`, `bad-doc`
    and `bad-id` and by the op parser with `bad-path` and `bad-component`;
    a time or base out of range is `bad-component`, a negative base
    included. The underscore is new (Sep 28 2026: Stripe-style ids).
25. The floor is server policy, and an expired base gets
    `revision-expired`; the log is never truncated.
26. `head-mismatch` names the base and its signed head, not the current
    head.
27. The server checks each op against the client's own tree, before any
    transform, and the transformed op against the head and the op cap
    after it.
28. A client time is milliseconds since the Unix epoch, stored and never
    used for order.
29. Signatures are checked before anything is recorded, and a message that
    fails gets `bad-signature`. Here every signature is modeled by a `sig`
    flag.
30. Error texts clip attacker input at 64 scalar values and escape
    controls and non-printing characters.
31. A rotation must start above every revision with a signed head, and one
    that reaches back gets its own kind, `retroactive-rotation`, rather
    than `wrong-server-key`: the key is right, the range is not.
    (From review.)
32. A kept `ServerForkProof` stores the key record and forgotten keys that
    held when it was found, and is checked against them. (From review.)
33. A split view of the key record is caught by a `RotationForkProof` of
    kind `rotation-then-head` (a key's rotation away at `R` and its head at
    or above `R`) or `two-rotations` (two different rotations by one key).
    The key must be one of the note's server keys and not forgotten.
    Clients keep every rotation they receive. (From review.)
34. Every verifier takes its own note id and never decides by a `doc`
    field; a statement for another note is `wrong-document`. The signed
    head value includes `server_key`. (From review.)
35. `after` is the digest of the previous op's canonical body, not its id,
    so a batch's bodies are chained by content. (From review.)
36. Only local policy or the note owner's signed statement makes a client
    forget a key; a statement that fails a check is dropped and does not
    advance `known`. (From review.)
37. The JSON profile is RFC 8259 UTF-8 with no byte-order mark, no
    duplicate names and depth at most 64; Ed25519 verification is strict.
    The profile accepts any RFC 8259 number, and each field's rule decides
    (`bad-component`). The tree's depth cap is the same count. (From
    review; the maintainers, Sep 30 2026.)
38. A key signs at most one rotation, and a server persists a rotation
    durably before it sends it. (From review.)
39. A stored record and forgotten set count only for the client that kept
    them; a proof sent to another member carries the signed rotation chain
    from the genesis key, and the receiver builds the record itself.
    (From review.)
40. A number field is digits only, as a count's text: `1.0`, `1e2` and
    `-0` are `bad-component`. (From review.)
41. An author `ForkProof` needs, for each body, a run of log entries from
    the body's entry to an entry of its batch, and the signed head at the
    run's end; both bodies under one replica key. The run is bounded by
    `after` and `batch_size`. Each shared side carries its own rotation
    chain, and a shared proof is at most 4 MiB. (Found in lsc/ot and the downstream project:
    `isAuthorFork` took any two signed bodies; the cap was 32 MiB
    while a transformed op had no cap.)
42. The Markdown export is one-way and deterministic; the JSON tree is the
    snapshot. A Markdown that reads back is the note layer's.
43. `prov` is an optional tenth body member, per op, opaque to `lsc/ot`
    (the maintainers' shape).
    1. Optional, so that a body without it keeps its bytes and its
       `foundry-ot-op-v1\n` domain: every vector and signature made before
       it stays valid. A new prefix or a required member would change them
       all.
    2. Inside the signed body, so that the author's signature and the
       batch's `after` chain bind it; it needs no signature of its own.
    3. Opaque, so that the transform, the server and the log stay free of
       the note layer's meaning. The document app reads `{fork, fork_entry_hash,
       fork_head, fork_revision, merge}` from it; `lsc/ot` checks only
       what keeps the bytes canonical and bounded.
    4. One encoding per body: `{}` and `null` are refused, not read as
       "none", so that two encodings of one body never sign differently.
    5. Its own error kind, `bad-prov`, so that a caller can tell a bad
       `prov` from a bad op; a `prov` over its depth is `unreadable` on the
       wire, as every value past the JSON profile's depth is.

## Questions for the product owner

Each is built to the team's default now; a reply changes the vectors. The
project: the document app's editing core, the rules by which two people's concurrent
edits to one note merge.

1. ❓ Should a drag of a block be a move, or a delete plus an insert? A move
   is one op that keeps the block's id, so comments anchored to it and links
   to it survive the drag, and a concurrent edit inside the block lands in
   it at its new place. The cost is the conflict rules of Transform, item
   13, which json1 has and text OT never needed.
   1. 🔘 reply "tree move": keep the move component, the team's default,
      built.
   2. 🔘 reply "tree no-move": drop it; an editor drags by delete and insert,
      the dragged block gets a new id, and a comment on it is lost or
      re-anchored by the editor.
2. ❓ Which tree shape: the block tree here, or a Markdown AST (mdast)? The
   block tree gives every element of the document app's docs (comments, mentions,
   embeds, database views, columns, slides, attachments) one form, a block
   with a type, props and children, and projects to Markdown one way. mdast
   is the tree Markdown tools already speak, so import and export are
   nearer to free, but database views, columns and slides have no mdast
   node and would be extensions anyway.
   1. 🔘 reply "tree blocks": the block tree, the team's default, built.
   2. 🔘 reply "tree mdast": mdast node types and fields; the vectors and the
      projection change, the transform rules do not.
3. ❓ How is inline formatting kept: as a property of each character, or as
   ranges over the text? Per-character marks, as here, are what Google Docs
   and Quill do: bolding a range marks its characters, a comment is a mark
   with an id on each character it covers, and whether typing at the end of
   a bold word stays bold is the editor's choice when it makes the edit.
   The result is the same on every client (the TP1 test). Range marks with
   expand rules, Peritext style, read more naturally in the snapshot, but
   without the tombstones a CRDT keeps they do not converge here: Choices,
   item 8 has the two-edit example. Inline nodes, a third option, would
   split the text into leaves at every format edge, and a format against a
   concurrent insert in the same leaf is the costly case the maintainers
   named.
   1. 🔘 reply "inline units": per-character marks written as runs, the
      team's default, built.
   2. 🔘 reply "inline marks": range marks with expand rules; this needs
      tombstones or another anchor scheme, a design the team would bring
      back before building.
   3. 🔘 reply "inline nodes": text leaves with marks as node properties.

## Follow-ups

1. The downstream project's identity crate: the OT signed-op bytes, after
   `foundry-ot-op-v1\n` (a format separate from the CRDT `SignedOp`, which
   it replaces for the document app); strict Ed25519 verification; the server keys,
   their signatures on heads and rotations, and its key record;
   `ForkProof` from two accepted bodies with their evidence (Signing,
   item 6); the `ServerForkProof` and
   `RotationForkProof` checks with real signatures, shared proofs with
   their rotation chains included; the verification under the author's
   bound key; and signature vectors over the bytes in
   `canonical-vectors.json`. This repository has no Ed25519, so the
   vectors here model every signature with `sig`. The browser host signs
   with WebCrypto meanwhile and passes the downstream project's OT crate's
   signature vectors. That signer lives in a downstream app (it
   left lightscript on Oct 7 2026).
   1. `prov` (Messages, item 2.10): the OT crate's body
      takes the optional member and
      `bad-prov`, and signs `op-body-prov` with a real key, so that its
      signature fails over `op-body-prov-changed`. An author-fork vector of two `a-1` bodies
      that differ only in `prov` is also still to come.
2. The client repairs of The client, items 10.1 and 10.2 (several ops for
   `op-too-large`, fresh block ids for `block-id-reused`) have no reference
   and no scenario vector; the reference client drops such an edit and its
   buffer (item 10.7). It scripts the re-base after `revision-expired`, its
   smaller batches and its cap (items 10.4 to 10.6), and the drop of an
   edit a tree cap refused. Vectors for the other repairs are a later
   round.
3. A scenario with a forgotten key and a frozen note: the key vectors cover
   the rule, but no script freezes a note.
4. The note layer: the block and mark types and their rules, the atom
   convention for U+FFFC, the editor's expand rule for typed marks, and a
   Markdown that reads back into the tree.
5. The downstream project's OT crate and lsc/ot follow this spec: the
   tree op model, the `tree` member of the genesis value, names with an
   underscore, the op cap and `op-too-large`, the 4 MiB proof cap (that crate's
   is 64 MiB), and Signing, item 6 as before: the batch bound on a run
   (items 6.2.1 and 6.2.5; that crate caps a run at 1,024 entries and does not
   check `after`) and the shared form with a chain per side (that crate's proof
   is `{"a", "b", "doc", "id"}`, checked under the verifier's own record).
   lsc/ot's vector program reads the same files, so its counts move with
   them: 53 scenarios (32 before), 33 error vectors (17), 30 limit cases
   (12), 7 canonical cases (6), 31 error kinds (25); the other files keep
   their counts. LightScript's `.compare()` on strings is UTF-8 byte order
   on both targets (the maintainers), which is the order mark identities
   take (Marks, item 4).
6. Lighter applies, so that the apply budget can grow and an honest batch
   of a thousand keystrokes in a 10,000-unit block fits (The server, item
   3.11.3.5). lsc/ot rewrites a block's whole text and runs at each
   component, and copies or shifts whole block lists. A rope or a
   log-structured text, a tree of runs, and block lists that insert and
   copy in pieces would make an edit cost about the log of the block's
   size; the charge could then count that, and the budget become larger.
   This changes lsc/ot, and the charge and the budget with new limit
   vectors. Two smaller costs go with it: lsc/ot's server keeps the tree of
   every revision from the floor, each holding the lists its op copied,
   and a format sweeps the units of its range once.

## Open questions

1. A proof never expires. The note's owner can re-key a note to recover
   it, after a proof or a forgotten current key (Server keys, item 4.4).
   After that, a member can send an old proof again. A receiver that
   accepts it stops (Signed heads, item 6), so the old proof freezes the
   note again. The re-key design must say how it retires old proofs. This
   spec does not answer it. (From review.)
2. An author fork cannot be undone in the tree. The client stops taking the
   author's ops and lists those it already applied (Signing, item 5.3),
   but later ops by others were transformed against them. How a note
   repairs or marks that content is for the document app's client to decide. (From
   review.)
3. A block id is never taken twice in one note, live or deleted
   (`block-id-reused`). Two clients that both insert a block with one id
   concurrently lose the later insert, and a member who learns a pending
   block id can make its insert fail once. Random ids make both rare; a
   rule for the note layer's id minting is not set here. A fork of a note
   keeps the source's ids in its initial tree, so anchors carry over, and
   the fork's log then forbids them again from its genesis.
4. The op cap refuses an honest delete or format split around more than
   about six hundred concurrent inserts in a deep block, or about six
   thousand in a shallow one (the `transformed-bytes` build); the
   transform budget refuses a message that is far behind; and the apply
   budget refuses a batch of many edits in a large block (The server, item
   3.11.3.5). The client then sends the edit as several ops, or fewer ops
   a batch (The client, item 10); no vector scripts the first of these.
   The transform budget charges a split for the pieces it can make, before
   the step (The server, item 3.11.1.1), so a delete around 1,024 or more
   inserts of one entry is refused with `revision-expired` before the op
   cap is reached. The charge counts every insert of the entry, not only
   those inside the range, since it is counted before the step.
5. The tree cap, 16 MiB of canonical JSON, is one number for every note.
   A note that outgrows it splits, or the cap becomes per-note policy like
   the floor; this spec does not choose.

# P3b: key rotation, owner transfer, yanks and blocks

This is part of the design in
"LightScript: packages, the lock file and the registry".
P3b builds on the log of [P3a](p3-log.md). HTTPS serving and the
compiler-pinned log key are P3c; witnesses are P5.

## New log entries

Each entry is a statement, then `sig <hex>` lines. The statement's first
line names its kind, so no statement of one kind reads as another. Owner
keys sign in the namespace `lightscript-package`.

Every P3b statement names `origin <origin>`, the log's origin, and
`after <index>`, the entry it follows. So the log operator cannot replay an
old owner-signed statement: a copy of an old unyank after a new yank, or of
an update A→B after A→B→A, names the wrong predecessor, and every client
refuses the log (the reviewer and the project lead, in review).
Nor can a statement from one registry verify in another.

Each entry has one byte form: its statement, then its `sig` lines in
lowercase hex. A client refuses any other bytes, such as `threshold +1` or
`\r\n`.

1. An owner update: `lightscript-owner-update v1`, the origin, `after` the
   entry that set the owner's current keys, the owner, the new threshold
   and the new keys.
   1. The owner's keys as of that log position sign it, at least their
      threshold: they authorize it.
   2. The new keys sign it too, at least the new threshold, and every key
      it adds signs: proof that their holder has them and accepts. A typo
      in a key cannot lock the owner out, and the log never names a key
      whose holder did not agree.
   3. It replaces the owner's keys and threshold for every later entry.
   4. A key rotation, a key added or revoked, and an owner transfer are all
      owner updates. A transfer is an update to the new holder's keys.
   5. `lsc pkg owner update` needs `--threshold`: a default could quietly
      lower it.
2. A yank, `lightscript-yank v1`, and an unyank, `lightscript-unyank v1`:
   the origin, `after` the release's previous yank or unyank or else the
   release, the package, the version and a reason. The owner's keys as of
   that position sign them, as a release. The newest holds.
3. A block: `lightscript-block v1`, the origin, `after` the release, the
   package, the version, `by owner` or `by operator`, and a reason.
   1. `by owner`: the owner's keys sign it, as a release.
   2. `by operator`: the log key signs it, in the namespace
      `lightscript-operator`.
   3. A block is final: no unblock exists, and a second block is refused.
4. A reason is one line of 1 to 200 characters.
5. The log writer refuses a yank or block of a version that is not in the
   log, a yank of a yanked version, and an unyank of one that is not.

## Reading the log

1. A client folds the log in order, in one pass. Each owner-signed entry
   is checked against the owner's keys and threshold at its own position,
   so a release signed before a rotation still verifies after it, and a
   release by a key retired before it does not.
2. The client refuses, as log misbehavior, what the writer refuses:
   1. an owner update without enough valid signatures, old or new, or
      without an added key's;
   2. a P3b statement whose `origin` or `after` is wrong;
   3. a second `lightscript-owner v1` entry for one owner, and a second
      release of one version;
   4. a yank or block before its release, a yank of a yanked release, an
      unyank of one that is not, and a second block;
   5. an entry not in its one byte form.
3. A yank or block whose signatures do not verify is log misbehavior.

## Commands

1. `lsc pkg owner update --registry <reg> --log-key <key> --sign <key>... [--threshold <n>] <owner> <new key.pub>...`
   1. The `--sign` keys include the current keys and the new keys, each at
      their threshold. A key that is in neither set is refused.
2. `lsc pkg yank|unyank --registry <reg> --log-key <key> --sign <key>... <pkg> <version> <reason>`
3. `lsc pkg block --registry <reg> --log-key <key> [--sign <key>...] <pkg> <version> <reason>`
   1. With `--sign`, an owner block; without, an operator block, signed by
      the log key.
   2. After the entry commits, the registry removes the version's files.
      The log keeps the entry and its tree hash, and the version number is
      never reused. If the removal fails, a second `block` removes the
      leftover files and reports the block as final.

## Confusable names

1. The log writer holds a new owner name, and a new package name inside
   one owner, when it is confusable with an existing one:
   1. equal after mapping `0`→`o`, `1`→`l`, `rn`→`m`, `vv`→`w`, `cl`→`d`,
      and dropping `_`;
   2. or one edit away: a letter added, dropped or changed, or two
      neighbors swapped (`acm`, `acmee`, `acem`, all near `acme`).
2. The error names every existing name the new one resembles, not only the
   first:
   `` `lsd` is confusable with the existing owner `lsc`, `lsa`: the registry operator reviews it; if it is no impersonation, pass `--confusable-ok lsc --confusable-ok lsa` ``.
3. `--confusable-ok <existing>`, repeated, on `lsc pkg owner add` or
   `lsc pkg publish` is the operator's review. It must name each existing
   name the check found. The operator holds the log key, so the flag needs
   no other proof.
4. A new version of an existing package name is not checked, and each
   owner's package names are checked only against that owner's.
5. The check runs on the log writer only; a client never runs it, since
   the operator is the reviewer.
6. One edit catches many short names (`lsc`, `lsd`, `lsq`). The rule holds
   at every length while the operator reviews each hold; revisit it, for
   example with the edit rule only from 4 or 5 characters, if holds become
   frequent.
7. A capability name in a release entry is a word of `[a-z_.]`. A
   capability outside that set would need a new entry version, since old
   clients refuse it.
8. Later: the owner's proof, a domain or a GitHub organization, shown
   beside the owner by `lsc pkg audit` (P4); registry maps and
   reservations against dependency confusion.

## The client

1. `lsc pkg lock`:
   1. A blocked version fails, with the reason and who blocked it:
      `` `lsc/json` 1.0.0 is blocked: malware, reported by a user (blocked by the registry's operator): raise every requirement of `lsc/json` 1.0.0 in this build, … ``.
      That holds for a version that resolution only visits, too: its
      requirements are in its withheld files. The requirement to raise may
      be in a dependency's manifest, so the message says so. Follow-up:
      keep a blocked version's `package.lsc` servable, or record
      requirements in the log.
   2. A yanked version is never a new selection:
      `` `lsc/json` 1.0.0 is yanked: wrong results for 0: require a version that is not yanked ``.
      If the old lock already selects it, it stays, with a warning.
   3. If an owner's keys changed after the old lock's entry for one of its
      packages, a notice names the log entry. The lock's `key` lines show
      the change as a diff.
2. `lsc pkg fetch`: a blocked version fails; a yanked one warns.
3. The offline trust record: `lock` and `fetch` write
   `<cache>/registries/<id>/status`: the yanks and blocks of the releases
   they checked, each with the checkpoint size and Unix time of its own
   check.
   1. An offline build reads it: a blocked version fails and a yanked one
      warns, each naming its mark's size and time.
   2. A cache with no record builds as in P3a.
   3. Known gap: the record is only as fresh as the last `lock` or
      `fetch`. A block made after that does not stop an offline build until
      the next `lock` or `fetch`.
   4. Known gaps: two `lsc` processes can race on the record's
      read-modify-write and lose a mark; `fetch` stops at the first blocked
      version, so later marks wait for the next run.

## Tests

1. `pkg/src/registry.rs`:
   1. a rotation with proof of possession, refused with only the old or
      only the new key, and an added key that did not sign; releases on
      both sides of it;
   2. a forged owner update in the log;
   3. yank, unyank, yank; operator and owner blocks; a block is final;
   4. forged blocks, both kinds;
   5. replays: an old unyank after a re-yank, and an update A→B after
      A→B→A;
   6. a yank from another log's origin, and a second block;
   7. a forged yank and a forged unyank, a yank moved onto another
      package, and a release by a key retired just before it;
   8. entries not in their one byte form.
2. `tests/owners.rs`:
   1. rotation: the old lock still fetches; moving to a release by the new
      key prints the notice and changes the `key` line;
   2. transfer to two new keys, two of two;
   3. yank: an old lock warns in `lock`, `fetch` and the build; a new lock
      fails; an unyank takes it back;
   4. operator block: an offline build before the next fetch still builds;
      then `lock`, `fetch` and the build fail with the reason; the files
      are gone; the version is never reused; a block is final;
   5. an owner block of its own release.

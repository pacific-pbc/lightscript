# P3a: signed releases and the registry's log

The design decision "LightScript: packages, the lock file and the registry"
has the full design.
P3a works on a local registry directory; HTTPS serving (P3c), key rotation,
owner transfer, yanks and blocks (P3b), and witnesses (P5) come later.

## The log

1. `lsc pkg registry init <reg> --origin <name> --log-key <key>` starts a
   log in `<reg>/log/`: an append-only Merkle tree with RFC 6962 hashing
   (SHA-256; a leaf is `0x00 || entry`, a node `0x01 || left || right`).
2. Storage follows the C2SP tlog-tiles layout for level-0 hash tiles and
   entry bundles, in tiles of 256: `tile/0/…` and `tile/entries/…`, with
   `.p/<width>` for a partial tile. Tiles are written before the checkpoint,
   so a reader of the old checkpoint always finds its tiles.
3. The checkpoint, `log/checkpoint`, holds the origin, the tree size and the
   root hash, then a blank line, then the log key's OpenSSH SSHSIG over
   those three lines (namespace `lightscript-log`). One file, written
   atomically, so a reader sees a checkpoint and its signature together.
   The log key's public half is `log/key.pub`.
4. Every write takes `log/lock`, created new and removed when the write
   ends. It holds the writer's pid and start time. A second writer fails at
   once, and the error says whether the holder still runs:
   `` another writer holds `reg/log/lock`: pid 4242, started 1790000000; wait for it ``, or
   `` `reg/log/lock` names pid 4242, started 1790000000, which is not running: the writer stopped; remove the file ``.
   No writer takes a lock over, since two takers could both win.
   `registry init` creates `log/` itself as its exclusive step.
5. Any part of a log means a log: the file `checkpoint`, `key.pub` or
   `lock`, or the directory `tile/0` or `tile/entries`. A log with no
   checkpoint is broken, and every command refuses it; it never falls back
   to P2. A `log/` that holds only legacy P2 packages is not a log, and
   `registry init` asks to move them out first. A failed `registry init`
   removes the `log/` it created.
6. Every write checks `--log-key` against `log/key.pub` and signs the new
   checkpoint before it writes anything:
   `` `keys/other` is not this registry's log key (`log/key.pub`) ``.
7. Departure from C2SP: a C2SP checkpoint is a signed note with a raw
   Ed25519 signature, which outside witnesses cosign. That needs Ed25519
   in-tree; P3a uses `ssh-keygen -Y` instead, as another project's signed releases
   do, so its checkpoints are not yet witness-compatible.
8. `ssh-keygen` gets data on stdin and writes signatures on stdout.
   Verification writes the signer list and the signature into a new
   directory with a random name and mode 0700, removed afterwards. A key
   must be one `ssh-ed25519 <base64>` line.
9. A client reads every level-0 hash and recomputes the root. That checks
   inclusion and consistency exactly; proofs over higher tiles are a later
   optimization for large logs.

## Owners

1. `lsc pkg owner add --registry <reg> --log-key <key> [--threshold <n>] <owner> <key.pub>...`
   appends an owner entry: the owner's name, its Ed25519 keys, and how many
   of them must sign a release.
2. An owner name is 2 to 40 characters of `[a-z0-9_]`, and not `log`. No package name has the owner `log` either, in a manifest or at publish, since `<reg>/log/` is the log.
3. Keys given twice count once. The threshold is from 1 to the number of
   distinct keys.
4. In P3a the log key alone authorizes a new owner: trust on first use. A
   second entry for an existing owner is refused until key rotation (P3b):
   `` the owner `lsc` already exists: change its keys with `lsc pkg owner update` `` (P3b; see [p3b-owners.md](p3b-owners.md)).
   A client refuses a log with two entries for one owner, and re-checks each owner entry as `add_owner` does.
5. The owner of `lsc/json` is `lsc`.

## Signed releases

1. `lsc pkg publish --registry <reg> --sign <key>... --log-key <key> <dir>`
   on a registry with a log:
   1. runs every P2 check (manifest, capabilities, library type-check, path
      rules);
   2. checks the log key and takes `log/lock`, held to the end;
   3. signs the release statement with each `--sign` key (SSHSIG,
      namespace `lightscript-package`): the name, the version, the tree hash
      and the capabilities;
   4. refuses a key that is not the owner's, and fewer distinct keys than
      the owner's threshold, before it writes anything;
   5. copies the files, then appends the release entry and its signed
      checkpoint.
2. A publish that stopped after the copy left files with no log entry. The
   same tree finishes it; another tree is refused as already published.
3. The tree hash covers `package.lsc`, so the signature also binds the
   release's dependency requirements and grants. An edited dependency line
   in a published manifest changes the tree hash, and a fetch refuses it.
4. A registry without a log stays P2's; `--sign` is refused there.

## The client

1. The first use of a registry pins its log key, under
   `<cache>/registries/<id>/key.pub` (trust on first use; a compiler
   release pins it in P3c). The newest checkpoint seen is kept beside it.
2. `lsc pkg lock` and `lsc pkg fetch` check, for each release from a
   registry with a log, against one read of the checkpoint and the log:
   1. the checkpoint's signature under the pinned key:
      `` the registry's checkpoint is not signed by its pinned log key ``;
   2. that the log gives the checkpoint's root, and that it extends the
      checkpoint seen before:
      `` the log's checkpoint of size … does not extend the one of size … seen before: the log forked or shrank; keep both checkpoints and report them ``;
   3. that the release is in the log, signed by enough distinct keys of its
      owner;
   4. that the release's files have the tree hash the log states.
3. A registry that hides its log is a downgrade, and is refused:
   1. by a client that pinned its key:
      `` `../reg` had a log, whose key this client pinned, but shows none now: the registry may be hiding its log ``;
   2. by `lsc pkg lock`, when the old lock has a package from that log:
      `` package.lock has `lsc/json` from the log of `../reg`, but the registry now shows no log: … ``.
4. The lock's entry for such a release records the owner, the first key
   whose signature verified, and the registry and log index:
   `log    ../reg 1`. `fetch` refuses a log that states another tree,
   index, owner or key than the lock.
5. A build stays offline: it checks the cached bytes against the lock's tree
   hash, as in P2; the log was checked at `lock` and `fetch`. The build
   compares each package's origin with the lock's field for field, so a
   logged entry never matches an unlogged one.

## Known gaps, for P3b

1. Offline trust. An offline build runs the tree the lock names, with no
   check against the log. A hand-edited lock that names another tree
   already in the cache runs it. `lsc pkg lock --check` refuses the edit,
   with LSC_PKG_MIRRORS set too (it reads the log through the mirror), so
   CI catches it; `lsc pkg fetch` refuses it where it reads the registry,
   but not with LSC_PKG_MIRRORS set, where it checks the release against
   the lock's `tar` and `tree` lines only. P3b adds a signed trust record
   to the cache so the build checks it too.
2. `save_seen` reads, compares and writes the newest checkpoint seen with
   no lock. Two clients at once can keep the older one, which weakens fork
   detection for that client until its next fetch.
3. The lock records no fingerprint of the log key.
4. The write lock does not detect pid reuse: a stopped writer's lock whose
   pid now belongs to another live process reads as held. "Not running"
   matches the English text of `kill`; a localized `kill` reads as "cannot
   check", the safe direction.

## Tests

1. `pkg/src/log.rs`: RFC 6962 roots and the empty-leaf vector, tile paths,
   300 appends with a consistency check each, a changed entry, a fork, the
   write lock.
2. `pkg/src/sign.rs`: sign and verify; refusal for another text, namespace
   or key, and for a key with options or a second line; private, new
   scratch directories.
3. `pkg/src/registry.rs`: owners, thresholds, one key given twice, the pinned
   log key, a rewritten log.
4. `tests/log.rs`: a signed release locks and builds; publish rules; a
   changed release, manifest or checkpoint signature; a rewritten log; a
   hidden log; a wrong or missing log key; parallel publishes; a publish
   finished after a stop; owner names and duplicate keys.

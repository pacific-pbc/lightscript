# P4: audit, update gates, diffs, advisories and review records

P4 builds on the design "LightScript: packages, the lock file and the
registry".
Status: plan approved by the project lead and the reviewer,
with their changes folded in; P4a is built.

## Takeaways

1. P4a: `lsc pkg audit <dir>` shows every package in the lock, with its
   capabilities in the order of what they reach, its grant, its owner and
   key, and its yank or block.
2. P4a: `lsc pkg lock` gains the update gates of the design. Against the old
   lock, it fails until the root manifest accepts:
   1. a signing key new for a package (an owner transfer is always one,
      since the owner is part of the package name);
   2. a package new to the build that holds capabilities;
   3. a package that declares capabilities its locked version did not.
3. P4b: `lsc pkg diff <dir> <pkg> <A> <B>`: the source diff, the capability
   diff, the key change and the new dependencies between two versions.
4. P4c: OSV advisories and signed review records (cargo-vet's model), with
   `audits:` in the root manifest and a rule that requires a record for
   every package granted `proc`, `fs.write`, `net` or `listen`.

## P4a: audit and the gates

1. `lsc pkg audit <dir>` reads the lock, the manifests on disk and the
   trust record only; it never uses the network. One block per package:
   ```
   lsc/clock 1.0.0
     caps     clock
     grant    clock
     origin   registry ../reg, log entry 2
     signed   owner lsc, key SHA256:<43 characters>
     state    no yank or block recorded
   ```
   1. Packages sort by their widest capability, in the design's order:
      `proc`; `fs`, `fs.write`; `env`; `net`, `listen`; the read or local
      ones; `mem`, `task`; none. An unknown name sorts with the widest.
   2. Every line is escaped before it prints: C0 and C1 control
      characters and the bidi overrides U+202A to U+202E and U+2066 to
      U+2069 print as `\u{…}`, so no ANSI or Trojan Source sequence from a
      package or a registry reaches the terminal (the project lead). A
      yank's or block's reason refuses them on write and on read too.
   3. The key is the full fingerprint; `audit` never shortens it.
2. The gates run in `lsc pkg lock` against the old lock, for registry
   packages. A path package is code in this repository: its changes, and
   the grant that allows them, are reviewed with it. The error lists every
   unaccepted change, each with the one line that accepts it.
3. The root manifest's acceptances, one list with one constructor per
   meaning (the project lead), so no line mixes two:
   `accept: [NewKey(pkg: "lsc/http", key: "SHA256:…"), NewPackage(pkg: "acme/tls"), MoreCaps(pkg: "lsc/http", caps: [net]), Unsigned(pkg: "acme/old")]`.
   1. `NewKey`: a signing key new for a package, by its full `ssh-keygen
      -l` fingerprint. An owner transfer is always one, since the owner is
      part of the package name.
   2. `NewPackage`: a package new to the build that holds capabilities.
   3. `MoreCaps`: a package that declares capabilities no locked version
      of it did (the reviewer). A grant is often wider than what a
      package uses today, so a trusted package that starts to reach further
      is a reviewed line, not a silent change within its grant. When the
      lock holds two versions of a package, the new one is compared with
      their capabilities together.
   4. `Unsigned`: a package that was signed and now comes unsigned, from a
      registry with no log (the project lead). The loss of a signature is a
      change of its own; a key new to the lock is `NewKey`.
   5. `KnownSurface(pkg: "lsc/json", version: "0.2.0", carried:
      "sha256:…")` is no lock change: it tells `lsc check` that the
      package's `lsc/json` row, at that release, differs in public surface
      from the built-in copy whose typed surface `carried` fingerprints, on
      purpose, so the check's warning stays quiet until either changes
      (`lsc doc reference`, "A package outside `lib/`", item 3). The gates
      pass it by; `lsc check` warns of each one that quiets nothing
      (the cases are listed there).
4. An acceptance that matches no change (the project lead):
   1. stale, when the new lock records its change: a warning names the
      line, so the next `lock` and CI's `lock --check` stay green after an
      update lands;
   2. an error, when it names a change that did not happen: a key the
      build does not have, a package not in the build.
5. No old lock means no file (the project lead). Then nothing is gated,
   and the audit of every package with capabilities is printed; `lsc pkg
   lock --check` in CI, which fails on any change to the lock, is the gate
   with force there. A lock file that does not parse is an error that names
   it, a lock that cannot be read (a permission error, a directory in its
   place) is an error, and an empty but valid lock gates like any other, so
   one bad edit never turns the gates off.
6. Because no gate runs on a new lock, a pull request that deletes or
   re-creates `package.lock` needs a reviewer to read the whole new lock,
   or its `lsc pkg audit`, not only the diff (the reviewer).

## P4b: diff

1. `lsc pkg diff <dir> <pkg> <A> <B>` fetches both versions through the
   same checks as `lock` (in the log, signed by the owner as of each
   entry, the tree hash the log states, not blocked) and prints, in this
   order: the capability diff, widest first; each version's signing key
   by full fingerprint and log entry, and whether the owner's keys changed
   between them; dependencies added or removed; the change to the public
   surface, each with the bump it needs ([P6](p6-publish-check.md)); then
   a unified source diff through `diff -ru`.
   ```
   lsc/json 1.0.0 -> 1.3.0
   capabilities  none -> clock
     gained      clock
   signed        SHA256:… (entry 1) -> SHA256:… (entry 4)
     the owner `lsc` changed its keys at log entry 2 after 1.0.0
   dependencies  unchanged
   surface       a breaking change
     breaking    declares the capability `clock`, which no capability of the release before covers
     …
   source
   …
   ```
2. `diff -ru` runs on two temporary directories that the tool creates and
   fills from snapshots that passed the archive path rules, never on paths
   from the package; its output is escaped as `audit`'s is (both
   reviewers).

## P4c: advisories and review records

1. Advisories (built in P4c part 1): OSV JSON files, one per advisory.
   1. A source is a directory or URL holding `index`, one file name per
      line (a static server lists nothing), and the files it names. A name
      is one file: no path.
   2. The sources are the registry's `advisories/`, and each entry of
      `advisories:` in the root manifest. The registry is the party under
      audit and could leave an advisory out, so another source, such as a
      git repository of OSV files, is merged in (the project lead).
   3. An advisory affects a package of the ecosystem `LightScript` by
      `SEMVER` ranges (`introduced`, `fixed`, `last_affected`; `introduced:
      "0"` is from the first version) or by a list of versions. Other
      ecosystems are skipped; other range types are refused.
   4. `lsc pkg fetch` checks each source and copies it into the cache, whole;
      a bad file fails the fetch and names it. `lsc pkg audit` reads only
      the cache, so it stays offline, and shows
      `advisory LSA-1: <summary> (fixed in 1.0.1; from <source>)` under each
      affected package. Any advisory fails the audit, so CI can run it.
   5. Each source is read on its own, and each hit names its source: no
      merge by id, so a registry cannot hide another source's advisory by
      publishing an empty one with the same id (the project lead).
   6. Only a missing `index` (a missing file, or HTTP 404) is an empty
      source. Any other failure, such as an outage or an HTTP 500, fails
      the fetch and leaves the cache as it was. The new copy replaces the
      old one through a rename, with the old copy moved aside first.
   7. A source that the cache has never mirrored is an error in `audit`
      (`no advisory cache for …: run lsc pkg fetch first`), so an audit
      with no fetch before it never passes as clean.
   8. A summary with a control character is refused when the source is
      read, and each advisory line is escaped again before it joins the
      report, so a newline in a summary cannot forge a line.
   9. A field that is present must have its type (the reviewer):
      `"versions": "1.0.0"`, a `ranges` or `events` object, or an
      `affected` object is refused, never read as "affects nothing". So is
      an ecosystem spelled `lightscript`, and a package name that is not
      one. Each file is read at most 1 MiB, checked before the whole file
      is read, and an index cannot name `index`, `fetched` or a missing
      file.
   10. Registry advisories are not covered by the log's signature, so a
      man-in-the-middle, or a mirror, can drop them. The independent
      sources of item 2 are the answer.
   5. The crate has no dependencies, so `pkg/src/json.rs` is a small strict
      RFC 8259 reader: nesting capped at 64, input at 1 MiB, duplicate
      members refused as `lib/json` refuses them, lone surrogates and
      trailing text refused; tested on a table of invalid input and on every
      prefix and one-byte change of an advisory.
2. Review records (built in P4c part 2): a signed statement that a
   reviewer read a package at a tree hash, or the change from one tree
   hash to another, and that it meets criteria.
   ```
   lightscript-review v1
   origin pkg.lightscript.org
   package lsc/json
   tree sha256:…
   from sha256:…            (a diff record only)
   criteria does-what-it-says safe-to-run
   key ssh-ed25519 AAAA…
   sig <hex>
   ```
   1. The signature uses its own namespace, `lightscript-review`, apart
      from the log's, the owners' and the operator's. The record names the
      registry's origin, as P3b's statements do. Each record has one byte
      form. The criteria are `safe-to-run` and `does-what-it-says`;
      `safe-to-build` is always true here, since nothing runs at build time.
   2. Trust comes from keys, not from write access to a repository (both
      reviewers): `reviewers: ["SHA256:…"]` in the root manifest lists
      the reviewers' full fingerprints, and a record counts only if one of
      them signed it and the signature verifies.
   3. A diff record from A to B counts for B only for criteria that a
      counting record for A meets, from a listed key; chains follow.
   4. `audits: ["../audits"]` names record repositories, feeds with the
      same rules as advisories: `lsc pkg fetch` caches them, a repository
      never fetched is an error in `audit`, and a failed read keeps the old
      copy.
   5. `require_review: [proc, fs.write, net, listen]` makes a
      `safe-to-run` record mandatory for packages that declare those
      capabilities, or any part or whole of one, optional or not:
      `[fs.write]` asks it of a package that declares `fs`, `fs.write` or
      `fs?` (before, only the exact
      word counted); `lsc pkg audit` prints `review   missing: …` and fails
      when one lacks it. With `audits:` or `require_review:` set, each
      package shows the criteria its records meet, or `review   none`.
      1. A path package is reviewed with this repository, as the gates
         treat it: `review   path: reviewed with this repository`, never
         missing (both reviewers).
      2. A package from a registry with no log has no origin for a record
         to name, so a listed capability there always fails: fail closed.
      3. The audit counts advisories and missing reviews as it writes the
         report; it never parses its own text.
      4. One malformed file in any `audits:` or `advisories:` source fails
         `lsc pkg fetch` for the whole build. That fails closed, and it
         means a third-party repository can stop your fetch until it is
         fixed or removed from the manifest.
   6. `lsc pkg review --sign <key> --criteria <c,…> [--from <A>] <dir>
      <pkg> <version> <records dir>` signs a record for the trees that
      the registry's log states, and adds it to the repository's index.

## Order

P4a first (audit plus gates), then P4b, then P4c. Each is one PR.

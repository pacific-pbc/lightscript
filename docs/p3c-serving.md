# P3c: serving the registry, and the pinned trust root

The design is the packages design (the lock file and the registry): its
log-key and trust-root decisions and "The cache and offline use".
P3c builds on [P3a](p3-log.md) and [P3b](p3b-owners.md). Status: the
archive, the URL client and the pin mechanism are built, and `ROOTS` in
`pkg/src/trust_root.rs` pins `https://pkg.lightscript.org` (origin
`pkg.lightscript.org`, the log key made on Sep 28 2026).

Status, Nov 5 2026: `https://pkg.lightscript.org` is live on the tailnet
only, served from a tailnet host by the registry's server,
as requested: "making pkg.lightscript.org exist now but only within our
tailnet". The public hosting below (GitHub Pages) is not used while the
registry is private; the hosting that replaces it is the tailnet host above,
because the registry stays private for now.
Going public still waits for approval.

## Takeaways

1. The registry becomes static files that any HTTPS server can serve: the
   log (`checkpoint`, `key.pub`, tiles) and one archive per release,
   named by its tree hash. No directory listing is needed, because a
   client asks only for a checkpoint, tiles, and the archives of releases
   the log names.
2. The client reads a registry at `registry: "https://…"` through `curl`,
   as it runs `ssh-keygen` for signatures: the crate keeps no outside Rust
   dependencies. Tests use `file://` URLs, so they need no network.
3. `lsc` pins the trust root of `pkg.lightscript.org`, its origin and its
   log key, in the compiler source. A first use there is no longer trust
   on first use. Other registries keep trust on first use.
4. Proposed hosting: GitHub Pages from a `pages` branch of a new public
   repository, `pacific-pbc/lightscript-registry`, with the custom domain
   `pkg.lightscript.org`. It costs nothing and needs no new account; git
   history keeps a second copy of the log.
5. The reviewer approved the hosting, the two DNS records and the
   log key's custody, on the conditions in "Hosting and the log key". The
   repo, its ruleset, Pages and the key exist; the domain verification and
   the records wait for approval to verify `lightscript.org` for the
   organization, a GitHub settings change with no API.

## The archive

1. `archives/<tree hex>`: the files of one release, in the tree hash's
   order: `lightscript-archive v1\n`, then per file its path, a newline,
   its byte length in decimal, a newline, and its bytes.
2. The client reads the whole archive and checks it in memory before it
   writes any file (project lead's review):
   1. it recomputes the tree hash from the files and refuses a mismatch,
      so the server needs no trust;
   2. it refuses a path that is empty, absolute, or holds a `..`, `.` or
      empty part, a backslash or a NUL: a path is ASCII letters, digits,
      `.`, `_` and `-`, as the tree hash's rules require;
   3. it refuses a duplicate path, and paths out of the tree hash's order;
   4. it refuses a length past the end, and bytes after the last file
      (they would read as a further file, which the hash then refuses).
3. `lsc pkg publish` writes the archive beside the version directory. The
   version directory stays for P2 local use.
4. A block removes the archive too.

## The client over HTTPS

1. A registry named by an `https://` or `file://` URL is read through a
   `Source`: the log's files and the archives. A local path stays a
   directory.
2. `curl --fail --silent --show-error --location --proto =https,file
   --proto-redir =https --max-filesize 64M`: HTTPS or `file://` only,
   never plain HTTP; a redirect goes to HTTPS only, never to plain HTTP or
   to `file://`.
3. A registry URL has one spelling: a lowercase host and no trailing `/`.
   `https://PKG.LightScript.org/` is `https://pkg.lightscript.org`.
4. The P3a rules hold unchanged for a URL registry: a served checkpoint
   that does not extend the cached one, a smaller one included (a
   rollback), is refused.
5. Only reads go over the network. The writer (`publish`, `owner`,
   `yank`, `block`) runs on the operator's local copy, which is then
   synced to the host.
6. The cache keys trust by the registry text, as today, so a URL and a
   local path are different registries.

## The pinned trust root

1. `pkg/src/trust_root.rs` holds, per pinned registry, its URL, its
   origin and its log key line (`ssh-ed25519 …`), as a compiled constant:
   no environment variable or file can add or change a root.
2. Pin matching (project lead's review): the normalized URL
   must equal the root's URL. A URL on a pinned root's host that is not
   that URL (another path or port) is refused, so no spelling of a pinned
   registry falls back to trust on first use.
3. For a pinned registry, `load_trust` uses the compiled key and origin
   and never the server's `key.pub`. The server's `key.pub` must equal
   the pinned key, or the client refuses the registry.
4. The origin is pinned too (project lead's note): a
   checkpoint with another origin is refused.
5. A key rotation is a new `lsc` release (a design decision). A
   log-key rotation entry, signed by the old key, is P5 work with the
   witnesses.

## Hosting and the log key (approved Sep 28 2026)

The hosting items below are the public plan, on hold while the registry
is private; the log key's custody (item 3, with item 3.3's host copy from
R6) holds on the tailnet.

1. Hosting: GitHub Pages from the `pages` branch of
   https://github.com/pacific-pbc/lightscript-registry, custom domain
   `pkg.lightscript.org`.
   1. The operator runs the writer on a local clone, commits, and pushes
      `pages` (not `main`). Each push is one or more log entries.
   2. A ruleset on `pages` blocks force-pushes and deletion: the log is
      append-only, and a rewritten history is what clients must never see.
   3. `lightscript.org` is a verified domain of the pacific-pbc
      organization before the CNAME exists, so a Pages site switched off
      or a deleted repo cannot leave the name open to takeover by another
      GitHub account.
   4. "Enforce HTTPS" is on once GitHub issues the certificate.
2. DNS: two records in the `lightscript.org` zone, which is in a personal Cloudflare account and which the fleet token reaches (the IT lead,
   Sep 28 2026), both DNS-only (not proxied), so GitHub can issue the
   certificate:
   1. `pkg.lightscript.org CNAME pacific-pbc.github.io`;
   2. the TXT record GitHub gives for the domain verification,
      `_github-pages-challenge-pacific-pbc.lightscript.org`.
   Each is read back after it is made; no other record changes.
3. The log key: an Ed25519 key generated on the Mac mini, private half in
   `~/.foundryos/keys/lightscript-registry/` (mode 0600, never committed,
   printed, or put in a PR, an artifact or mail; its other copies are
   item 3.3's), public half
   compiled into `lsc`. Only the registry writer reads it.
   1. Until agent sessions run as separate macOS users, any session on the
      mini could use it; the design names that limit for Pacific's owner
      keys too. The key moves to the separate registry user when those
      users exist.
   2. What a compromise costs before P5: the thief can sign checkpoints,
      so can append entries and fork the log. Owner-signed entries still
      need owner keys, so the thief cannot publish, yank or transfer in an
      owner's name; but they can show one client a log without an entry
      another sees, or block a release (an operator block needs only the
      log key). A client that saw the real log refuses a fork. Rotation is
      a new `lsc` release, so old clients trust the old key until they
      upgrade. That is acceptable while the registry has no outside users;
      the P5 log-key rotation entry, and witnesses, ship before the first
      outside user.
   3. A host copy, from Nov 28 2026 (approved by the language lead,
      ☑️; amended that evening by the hosts lead, ☑️): a dedicated
      publish host that runs nothing but the registry's publishing unit,
      not the release build host, where build jobs run with sudo. The
      key is a systemd credential sealed to that host for the unit,
      which runs as its own user and passes lsc only the credential's
      path. Since Nov 28 the key is also held in the team's password
      vault, which the seal reads from; the vault items stay, and the
      host copy is the second working copy. Once sealed, the Mac mini's
      copy stays as the fallback and is not deleted, and the Mac, the
      vault and the host are the key's whole custody. Removing the vault
      items, like any secret delete, waits for approval first.

## Tests

1. `pkg/src/tree.rs`: the archive round trip; a tampered archive; one
   case per path and framing rule.
2. `pkg/src/remote.rs`: URL parsing and normalization; `file://` reads;
   `http://` refused.
3. `pkg/src/trust_root.rs`: a pin matches its URL and refuses other
   spellings on its host.
4. `pkg/src/registry.rs` `a_pinned_root_overrides_the_server`: the pinned
   key and origin hold; a server offering another key, and a log with
   another origin, are refused; no trust-on-first-use record is written.
5. `tests/serving.rs`: a registry at a `file://` URL locks, fetches and
   builds from its archives alone (its version directories deleted); a
   changed archive; a served registry without a log; plain HTTP; a block
   removes the archive.

# `lsc update`: the system lsc, apart from project pins

`lsc update` is a command of the lsc
binary (compiler/lsc/update.lsc). It installs the promoted lsc release for
this machine, switches to it with one rename, and keeps the previous
version for a rollback. It never writes a project's `lightscript.pin`:
`lsc pin upgrade` (compiler/lsc/pin.lsc) is the one command that does
("Project pins").

In the public copy of the repository, `lsc update` is not wired to a public
release feed yet. A public release flow will publish its own pointer and
manifests.

## Takeaways

1. A binary installs only when its sha256 and size match the release
   manifest on forge main, and the manifest is vouched for: by one of
   this lsc's own release keys ("Signed manifests"), or by the release
   hash lines on main. Where main has a release's own hash file (one
   per release tag, beside the whole list), lsc reads it as well, and a sha256
   there that differs from the manifest's is refused, signed or not. An
   unsigned release with no hash file of its own is checked against the
   whole hash list, read up to 16 MiB. A signed one
   with none is checked against its signature alone: the release bot writes
   the manifest and the list in one commit, so the list adds nothing to a
   carried key's signature (Nov 29, 2026). A
   `SHA256SUMS` beside an asset is never read.
2. Two new kinds of file on main hold the release-discovery manifest:
   1. A release manifest, one per release and named by its tag, with
      every target.
   2. The promoted pointer: a `#` line, then the promoted release's tag.
   3. The release bot writes both files alongside the hash list in a
      commit pushed directly to main.
3. Each version lives in its own folder, `versions/<commit>/`. A folder
   never changes after lsc writes it. One symlink, `current`, names the
   active version, and `previous` the one before. An update or a rollback
   moves `previous`, then `current`, each with its own `rename(2)`.
4. A build that started before an update keeps its binary, because lsc
   never touches the folder that the build runs from.
5. Background updates are off until `lsc update --background on`.
6. The forge needs sign-in. lsc reads a token from a file that the user
   makes. The token never goes on a command line.
7. `lsc pin upgrade` is the explicit project-pin upgrade ("Project pins",
   item 4):
   1. It checks the release as `lsc update` does, and puts it in
      `versions/<commit>`. `current` does not move.
   2. It runs the pin's own `validate` command with `LSC` set to the new
      lsc.
   3. It rewrites the pin only when that command exits 0. It never commits.
8. Not built yet (item list in "What is left"): the rest of the release
   side. The release bot writes both files ("Who writes the files"), but
   its releases are on the forge, which a client outside the team cannot
   read without a forge sign-in.

## Commands

1. `lsc update --check [--version <commit>] [--target <target>]` reads
   the manifest, its signature and the release's hash lines (Takeaways,
   item 1), and prints:
   1. the promoted release (or the one `--version` names), and main's
      commit;
   2. each target, `available` or `unavailable` with its reason;
   3. this machine's target, its asset, size, sha256 and needs;
   4. the installed version, and `update available: <old> -> <new>` or
      `up to date`;
   5. after `version:`, the manifest's signed order: `sequence: <n>` or
      `sequence: none`, and `keys: <fingerprint> ...` or `keys: none`
      ("Signed manifests", item 5).
   6. It downloads nothing and writes nothing. A failed trust check (item
      "The checks", below) exits 1.
   7. With `--target <target>`, it runs the same checks (the signature,
      and the hash lines of Takeaways, item 1) for that target's
      asset instead of this machine's, and prints `checked for: <target>
      (named by --target)` in place of `this machine: ...`; every other
      line is the same. A target the manifest lists as unavailable, or
      does not list, is refused as an install refuses this machine's.
      `--target` goes with `--check` only.
2. `lsc update --dry-run [--version <commit>] [--allow-older]` runs every
   check, the download and the smoke test, in a private temporary folder.
   It removes that folder after, and never writes under the install root.
3. `lsc update [--version <commit>] [--allow-older]` installs the promoted
   release, or the one `--version` names. `<commit>` is 8 to 40 lowercase
   hex, or a tag `lsc-<8 hex>`. When that version is current already, it
   says so and downloads nothing. An lsc that trusts a release key refuses
   a release whose signed sequence is lower than the current one's;
   `--allow-older` installs it anyway ("Signed manifests", item 5).
4. `lsc update --rollback` makes the previous version current, and the
   current one previous. A second `--rollback` undoes the first.
5. `lsc update --status` prints the install and which lsc runs ("Which lsc
   runs", below). It reads no network.
6. `lsc update --background on|off` turns background updates on or off.
7. `lsc update --auto` is for a scheduler. It installs as item 3 does, but
   only when background updates are on. When they are off, it prints one
   line and reads no network.
8. `lsc update --verify-manifest <manifest> <sig>` checks a release
   manifest and its signature, two local files, against this lsc's
   release keys, and prints each target's sha256. It reads nothing from
   the forge and no token ("Signed manifests", item 4).
9. Environment:
   1. `LSC_UPDATE_ROOT`: the install root. Default:
      `${XDG_DATA_HOME:-$HOME/.local/share}/lsc`. Under lsc's own
      `cargo test` (`CARGO_PKG_NAME=lsc`), it must be set: a test never
      installs into the user's home.
   2. `LSC_UPDATE_FORGE`: the forge, with `LSC_UPDATE_REPO`. Default:
      the install's recorded source ("The source").
   3. `LSC_UPDATE_REPO`: the repository, `<owner>/<name>`, with
      `LSC_UPDATE_FORGE`: one without the other is an error. Default: the
      recorded source's.
   4. `LSC_UPDATE_TOKEN_FILE`: the token file ("Forge sign-in").
   5. `LSC_UPDATE_RELEASE_KEYS` and `LSC_UPDATE_REVOKED_KEYS`: release
      keys to trust and key fingerprints to refuse instead of lsc's own,
      for a forge other than the recorded one only ("Signed manifests",
      item 3).
   6. `LSC_UPDATE_S3`: where the release asset is read first ("Release
      assets on S3"). Unset: the recorded source's bucket for the
      recorded forge, and no S3 for another forge. `off`: the forge only.
      A bucket name: that bucket, for any forge.
   7. `LSC_UPDATE_AWS`: the aws CLI that reads S3, an absolute path.
      Default: the first of `/usr/local/bin/aws`, `/opt/homebrew/bin/aws`
      and `/usr/bin/aws` that exists; never `PATH`'s.

## The release-discovery manifest

The release manifest is a JSON file named for the release tag, schema 1. It
builds on the `manifest-<target>.json` that the release tool stages: each entry of
`targets` has that file's `target`, `asset`, `sha256` and `bytes`, and adds
`status`, `url` and `needs`.

```json
{
  "schema": 1,
  "version": "5d1cce4b726d7184f9655db381827da5340fa0e8",
  "commit": "5d1cce4b726d7184f9655db381827da5340fa0e8",
  "tree": "69c261516a3eae915139f0cfccf32c80fb988dda",
  "tag": "lsc-5d1cce4b",
  "targets": [
    {
      "target": "aarch64-apple-darwin",
      "status": "available",
      "asset": "lsc-aarch64-apple-darwin",
      "bytes": 9876543,
      "sha256": "365f5a019c542f57f1ff1914f66c37469a83bbf1bac3af646afba47f3be3a110",
      "url": "https://forge.example.com/owner/lightscript/releases/download/lsc-5d1cce4b/lsc-aarch64-apple-darwin",
      "needs": {
        "clang": "16 or later, for build and run (Xcode Command Line Tools)",
        "node": "22.18 or later, or 24.2 or later, for --target node",
        "lsc pkg": "curl, ssh-keygen and /usr/bin/diff"
      }
    },
    {
      "target": "x86_64-unknown-linux-gnu",
      "status": "unavailable",
      "reason": "no Linux build host for releases since Oct 9 2026"
    }
  ],
  "provenance": {
    "source": "https://forge.example.com/owner/lightscript/commit/5d1cce4b726d7184f9655db381827da5340fa0e8",
    "source_archive": "https://forge.example.com/owner/lightscript/archive/5d1cce4b726d7184f9655db381827da5340fa0e8.tar.gz",
    "test_record": "CI success for 5d1cce4b726d7184f9655db381827da5340fa0e8, <the run's URL>",
    "builder": "the release bot on a build host"
  }
}
```

(The sizes and URLs above are an example. The release tool's `manifest`
command writes one per release, and the release bot records it on main:
"Who writes the files".)

1. Top-level fields. lsc refuses the manifest when one is missing or
   malformed.
   1. `schema`: the number 1. A later schema gets a new number. lsc refuses
      a number it does not know.
   2. `commit`: 40 lowercase hex, the commit lsc-release built.
   3. `version`: what `lsc --version` of every asset prints after `lsc `.
      It is the commit; a release's semver is its own field, `semver`
      (item 1.10). No spaces.
   4. `tree`: 40 lowercase hex, the commit's tree. lsc shows it but cannot
      check it: the forge API answers `git/commits/<sha>` with the commit's
      own sha as the tree (seen Oct 14 2026). A reviewer checks it with
      `git rev-parse <commit>^{tree}`.
   5. `tag`: `lsc-<first 8 hex of commit>`, as today's releases are tagged.
      The file name is `<tag>.json`.
   6. `targets`: a list, one entry per target, each target at most once.
   7. `provenance`: an object of strings. lsc prints it with `--check`.
      `source` is required; the other keys are free.
   8. `sequence` and `keys`, which only a signed manifest has, after
      `tag` ("Signed manifests", item 5). Each is optional, and lsc
      refuses the manifest when one is there but malformed. `sequence` is
      a whole number from 0 to 9223372036854775807, written plainly (no
      sign, fraction, exponent or leading zero). `keys` is a list of key
      fingerprints, `SHA256:<base64>` as `ssh-keygen -l` prints them.
   9. `lsc2_key`, optional, after `tree`: 64 lowercase hex, the
      portable stage-2 key of `commit` for `x86_64-unknown-linux-gnu`
      (computed by the release tooling), by
      which `lsc-for` finds the release whose lsc a tree with that key
      builds. lsc leaves it alone. The release bot leaves it out when it
      can't compute it, or while its `lsc-key.off` is there.
   10. `semver`, optional, before `tag`: the release's
      `<major>.<minor>.<patch>`, each part plain digits, which the release
      bot counts and tags `v<major>.<minor>.<patch>` at `commit`. lsc
      checks nothing with it; the commit and sha256s still decide the
      bytes. `lsc version` prints it ("Which lsc runs", item 3). A
      `semver` of another shape is passed over as if it were not there,
      never refused: a semver never holds an install. The bot leaves it
      out while its `semver.off` is there, for `lsc2-` and train releases,
      when it can't count one safely, and
      in every release before Nov 28 2026.
   11. `s3_bucket`, optional, after `semver` and before `tag`: the S3
      bucket the release's assets are kept in, 3 to 63 of `a-z`, `0-9`,
      `.` and `-`, starting and ending with a letter or digit. Absent means
      none; it is never `null`. `lsc update` takes it from the installed
      version's kept manifest.json when `<root>/source` names no bucket.
      Releases before Nov 28 2026 have none.
   12. `compiler_inputs`, optional, after `targets` and before
      `provenance`: the release's `compiler-inputs.txt`, the list of repo
      paths that reach lsc's binary (the release tooling
      defines the format and parses it). It is an object of exactly `asset`
      (`compiler-inputs.txt`), `bytes` (1 to 1 GiB) and `sha256` (64
      lowercase hex), with a hash-list line of its own, so a signed
      manifest vouches for the list a reader such as lsc-fleet's compiler
      hold fetches from the release bucket. lsc leaves it alone. Releases
      of a tree without compiler/lsc/carried.lsc, releases built with
      LSC_RELEASE_COMPILER_INPUTS=off, releases whose listing failed, and
      every release before this field, have none. A reader skips only
      releases older than the first with the field, and fails on a later
      one without it.
   13. Any other field is left alone, as every lsc before `sequence` and
      `keys` left those alone, so a manifest that adds a field still
      installs with an older lsc.
2. A `targets` entry:
   1. `target`: a Rust target triple.
   2. `status`: `available` or `unavailable`.
   3. An `unavailable` entry has `reason`, a string, and nothing else is
      required. lsc prints the reason, and refuses to install.
   4. An `available` entry has:
      1. `asset`: the file name, as in the hash list (1 to 100 of
         `A-Z a-z 0-9 . _ -`, not starting with `.` or `-`).
      2. `bytes`: the exact size, a whole number from 1 to 1 GiB.
      3. `sha256`: 64 lowercase hex.
      4. `url`: where to download it ("Forge sign-in", item 3).
      5. `needs`: an object of strings, the runtime and toolchain needs.
         lsc prints them; it checks none of them. docs/install.md, "What
         must be on the machine", is the source of the text.
      6. `installer`, optional, after `needs`: the target's lsc-install
         tool. It is an object of exactly `asset`
         (`lsc-install-<target>`), `bytes` (a whole number from 1 to 1
         GiB, written plainly) and `sha256` (64 lowercase hex), with a
         hash-list line of its own. lsc update, lsc pin upgrade and
         lsc-install read it with the one parser they share
         (compiler/lscinstall/manifest.lsc, `manifestInstaller`), and
         each refuses a manifest whose `installer` is malformed or has
         another member, so adding a member to it needs a new `schema`.
         An lsc from before that parser leaves it alone (item 2.5). An
         `unavailable` entry's `installer`, if one were there, is never
         read.
   5. Any other member of an entry is left alone: lsc reads an entry's
      members by name (compiler/lscinstall/manifest.lsc, `manifestAsset`), so an entry
      that gains a member, as `installer` was added, still installs with
      an older lsc.
3. The first two targets are `aarch64-apple-darwin` and
   `x86_64-unknown-linux-gnu`. A manifest lists both, and marks a target
   `unavailable` when its release has no build. Other targets
   (`x86_64-apple-darwin`, `aarch64-unknown-linux-gnu`) may be listed.

## Where the manifest lives, and how lsc finds it

1. lsc reads four things from the forge, in this order:
   1. `GET /api/v1/repos/<repo>/branches/main`: main's commit, M.
   2. The promoted pointer file, read with `GET /api/v1/repos/<repo>/raw/...?ref=M`: the
      promoted tag. The file holds one tag line; `#` lines and blank lines
      are allowed. With `--version`, lsc skips this file and makes the tag
      from the commit.
   3. The release manifest for that tag, read the same way at M.
   4. The release's hash lines (Takeaways, item 1), read the same way at
      M.
2. All three files are read at the one commit M, so a merge during the
   reads cannot mix two states of main.
3. Then `GET /api/v1/repos/<repo>/commits?sha=<commit>&not=M&limit=1&...`
   must answer an empty list: the release commit has no commit main lacks,
   so it is on main. Both sides are full ids, which git reads as object ids
   before any ref of that name (compare looks up a branch or tag of that name
   first, so a forge writer could make a compare pass or fail falsely). An answer that is
   not a list is a refusal.
4. Why files in git, and not the forge's releases API:
   1. The release bot records verified assets in git, allowing clients to
      read the manifest, hash list and promoted pointer at one main
      commit.
   2. Releases are on the forge, which requires sign-in.
   3. One promoted release at a time is all a client needs. Older
      manifests stay, for `--version`.

## Who writes the files

Since Nov 5 2026, **the release bot writes all three on forge main**, for
every main commit that CI tests green:
the release's lines in the hash list, its manifest
(from `lsc-release manifest`, item 1
below), and the promoted pointer: the bot updates
the pointer when promotion is enabled and the release passes
the ordering and target-completeness checks the release bot makes. With release trains on, a frozen train's tip
is released the same way before it is on main; its record moves no
pointer, and `promoted` moves to it when its train PR's merge reaches main.
`lsc update` itself reads
these files, then asks the forge for the release commit's commits that main lacks
and refuses a commit main does not hold ("is not on main",
compiler/lsc/update.lsc). That list counts every parent of main's
merges, so a release on a merge's second parent passes and needs nothing
new here; a train tip's release passes once its train PR's merge reaches
main, not before. The bot writes them in one commit that changes only
the release files, pushed to main, and only after it downloaded each asset
of the forge release again and checked its sha256. The bot's `yank <tag>` command
takes a release's lines and manifest off main, moves `promoted` back, and
lists the tag in a yanked list. The manifest moves to
a separate yanked area, where lsc never looks: a signed one
with its `.sig`, so the release that replaces a yanked one is signed with
a higher sequence ("Signed manifests", item 5); an unsigned one with no
`.sig`.

The bot makes the manifest with the release tool:

1. `manifest <dir> --tree <tree> --record <text> --builder <text> --out
   <file>` writes it with no network and no git, and prints the hash-list
   lines: the step the release bot runs once every target is staged. It never
   overwrites `<file>`.
   1. Each staged target is `available`. Its `asset`, `sha256` and `bytes`
      come from the staged `manifest-<target>.json`, which the tool first
      checks against the file and `SHA256SUMS`. So the manifest and the
      hash-list lines come from one source.
   2. `aarch64-apple-darwin` or `x86_64-unknown-linux-gnu`, when not
      staged, is `unavailable`, with a reason.
   3. `needs` is the text of docs/install.md, "What must be on the
      machine".
   4. The `url` and `provenance` URLs start with `LSC_RELEASE_PUBLIC_URL`,
      default the project's own forge and repository. The tool refuses a
      value that `lsc update` would refuse.
   5. `provenance` has `source`, `source_archive`, `test_record` and
      `builder`.
   6. `--lsc-key <64 hex>` writes the `lsc2_key` line after `tree`
      ("The release-discovery manifest", item 1.9); a key that is not 64
      lowercase hex is refused before anything is written.
   7. `--semver <x.y.z>` writes the `semver` line before `tag` (item 1.10);
      a value that is not three plain-digit parts is refused before
      anything is written.
   8. `--s3-bucket <name>` writes the `s3_bucket` line after `semver` and
      before `tag` (item 1.11); a value that is not an S3 bucket name is
      refused before anything is written.
   9. Each staged binary must hold its commit (lsc's stage 2 carries
      lsc's files for its commit, so its `--version` prints `lsc
      <commit>`), and each `manifest-<target>.json`'s `version` must be
      its commit, so every `available` asset passes items 7 and 11 of "The
      checks before activation" (docs/install.md, "Building an lsc that a
      pin accepts").
2. The bot writes the promoted pointer itself: one `#` line, then the
   tag.

## Signed manifests

A release manifest may have a signature beside it on main, in a file
with the manifest's name and a `.sig` ending: an OpenSSH SSHSIG over the
manifest's bytes, in the namespace `lsc-release`, by an Ed25519 key. The
signature binds every sha256 in the manifest to its tag and commit, so a
forge token alone cannot make a release that lsc accepts once releases
are signed.

1. **The keys.** lsc trusts the public keys in `compiler/lsc/release-keys`,
   built into it (`updateReleaseKeys` in compiler/lsc/update.lsc). Nothing at check time reads keys from the
   forge or main. A key is added or removed only by a reviewed PR, and it
   reaches each machine inside a release.
2. **The check.** lsc reads the signature at the same main commit as
   the manifest and runs `/usr/bin/ssh-keygen -Y verify`, by that path and
   never from PATH, with an empty environment (so no variable such as
   `LD_PRELOAD` reaches it) and each trusted key in turn
   (compiler/lsc/update.lsc, `updateVerifyWithKeys`).
   1. This lsc trusts no key: it cannot check a signature, so it goes on
      and prints on standard error `warning: release <tag> is not
      signed: ...`, `... has a signature, ..., but this lsc trusts no
      release key to check it with`, or, when the forge's answer for the
      signature is an error, `... may have a signature, ..., which lsc
      cannot read (...)`. `--check` prints `signature: none` or
      `signature: not checked`.
   2. This lsc trusts a key, and one of them verifies the signature:
      `--check` prints `signature: ... verifies with the release key
      <name>`.
   3. This lsc trusts a key, and the signature is missing, cannot be
      read, is not an SSH signature, does not verify with any trusted key, or cannot be
      checked (no `/usr/bin/ssh-keygen`; on Ubuntu, `apt install
      openssh-client`): lsc refuses the release, as it refuses a bad
      hash. After a change of release keys, install the release that
      added the new key first.
3. **Another forge.** With `LSC_UPDATE_FORGE` set to a forge other than
   the recorded one ("The source"), `LSC_UPDATE_RELEASE_KEYS` may name a
   file of keys in the same form to trust instead of lsc's own, and
   `LSC_UPDATE_REVOKED_KEYS` a file of fingerprints in
   `compiler/lsc/revoked-keys`'s form to refuse instead of lsc's own
   (item 5). Each file is read whole, at most 64 KiB,
   and a malformed line refuses all of it. With the recorded forge, lsc
   refuses both variables. The tests use them with throwaway keys.
4. **Followers.** The tools that follow releases and install them check a
   release through the installed lsc, with its keys, not with the
   release's `SHA256SUMS` (they move to
   these commands in a later step):
   1. `lsc update --check --version <tag> --target <target>` checks, at
      forge main, the signature and the hash lines (Takeaways, item 1)
      of `<target>`'s asset, for an lsc tag (`lsc-<8 hex>`).
   2. `lsc update --verify-manifest <manifest> <sig>` checks a manifest
      and its `.sig` fetched elsewhere (lsc-fleet's `--via` copies from a build host, say, or its pointer) against this lsc's keys, by the rules
      of item 2 in words for files. It reads nothing from the forge and
      no token, and refuses a file larger than 1 MiB or not a regular
      file. A `<sig>` that does not exist counts as no signature. With no
      key, it warns on standard error and goes on (`warning: release
      <tag> is not signed: there is no file <sig>, so only where the file
      came from vouches for it ...`). With a key, a missing, unreadable or
      bad signature exits 1 (`error: release <tag> is not signed: there
      is no file <sig>, and this lsc requires a signature by one of its
      release keys (<names>) ...`, `error: <sig> is not an SSH signature,
      ...` or `error: <sig> does not verify with any release key this lsc
      trusts (<names>), ...`) and prints nothing on standard output.
      On success it prints, on standard output:

      ```
      release: lsc-f7d6f31a
      commit: f7d6f31ac6886a1eb5c7954372c59a6f12dfba85
      version: f7d6f31ac6886a1eb5c7954372c59a6f12dfba85
      sequence: 42
      keys: SHA256:szgTUBOxTO74YP7UUJXMr71Joi6/IWCNr4P1DHIQWwI
      signature: lsc-f7d6f31a.json.sig verifies with the release key <name>
      target aarch64-apple-darwin: available, lsc-aarch64-apple-darwin, 57544544 bytes, sha256 9932819261365181cd50af29caca76002dcfefa0cacdc47865664eedee8a6307
      target riscv64gc-unknown-linux-gnu: unavailable: no build host
      ```

      Without a key, the `signature:` line is `signature: none (there is
      no file <sig>)` or `signature: not checked (this lsc trusts no
      release key to check <sig> with)`. A manifest with no `sequence`
      or `keys`, as every one before the first key, prints `sequence:
      none` and `keys: none`.
   3. The `target` lines are an interface that followers read with awk,
      and `--check` prints them in the same form: `target <target>:
      available, <asset>, <bytes> bytes, sha256 <sha256>`, or `target
      <target>: unavailable: <reason>`, one for each target of the
      manifest, in its order. The sha256 of a target's asset is the 8th
      field: `awk -v t="$target:" '$1 == "target" && $2 == t && $3 ==
      "available," { print $8 }'`. Their form changes only with an
      upgrade-guide entry.
   4. The `sequence:` and `keys:` lines come after `version:`, in the
      same form for `--check` and `--verify-manifest`: `sequence: <n>`
      or `sequence: none`, and `keys: <fingerprint> <fingerprint> ...`,
      one space between, in the manifest's order, or `keys: none`. A
      follower that keeps the installed release's sequence reads it here: `awk '$1 == "sequence:" { print $2
      }'`. Their form changes only with an upgrade-guide entry too.
5. **Order and revocation.** A
   manifest the release bot signs gives `sequence`, the place of its
   release in the order the bot signs them (one more than the highest
   signed one on main; a commit's `lsc-` and `lsc2-` releases share one, and a
   heal keeps it), and `keys`, the fingerprints of the release keys its
   own lsc trusts (its commit's compiler/lsc/release-keys). Both rules apply
   only once a trusted key verifies the signature, so an lsc that trusts
   no key, as every lsc built before the first key (item 6), checks
   neither:
   1. Rule 4, for `lsc update`, `--auto`, `--version` and `--dry-run`: a
      release whose signed `sequence` is lower than that of the current
      version, or the same for another commit, is refused before any
      download, with `release <tag>'s signed sequence <n> is lower than
      <m>, the current <tag>'s, so lsc update refuses to move back to
      it: pass --allow-older to install it anyway, or run `lsc update
      --rollback` to go back to the previous version` (or `... is the
      same as the current <tag>'s, another commit's, so lsc update
      refuses it: ...`). The current version's sequence is the one in
      `versions/<current>/manifest.json`, which each install keeps; a
      manifest with none, or no manifest, counts as 0, and one lsc
      cannot read refuses the install, unless `--allow-older`.
      `--allow-older` skips the rule for that one command. `--rollback`
      never makes it: it goes back to the local previous version, as it
      always has. `lsc pin upgrade --to` does not make it either: a pin
      names the release it wants, older or not. So a yank rolls forward,
      with a newer release: a machine that installed the yanked one
      stays on it when `promoted` moves back, and under `--auto` only
      update.log says so.
   2. Rule 5, for every command that reads a release, `lsc pin upgrade`
      and `--verify-manifest` included: lsc carries a list of revoked key
      fingerprints, `compiler/lsc/revoked-keys` (`updateRevokedKeys` in
      compiler/lsc/update.lsc, the same lines), one `<name>
      SHA256:<base64>` a line. A release signed by a revoked key is
      refused (`release <tag> is signed by the release key <name>
      (<fingerprint>), which this lsc lists as revoked (<name>), ...`),
      and so is one whose signed `keys` lists a revoked key (`release
      <tag>'s signed `keys` lists <fingerprint>, which this lsc lists as
      revoked (<name>), so lsc refuses it: no release that trusts a
      revoked key installs ...`). A key is revoked only by a reviewed PR,
      in the release that the recovery key signs.
6. **The keys.** lsc carries three keys, all AWS KMS Ed25519 keys whose
   private halves never leave KMS:
   1. `lsc-release-20261111`, fingerprint
      `SHA256:bG9rAT+aqZTFxRFOtg76GHYLTWNiGzNxOo+TRmGwLKE`, in us-east-2:
      the release bot signs every internal release with it;
   2. `lsc-release-recovery-20261111`, fingerprint
      `SHA256:MHnW24wqtEMPl6j7N9I1C0SDL4ghpWGmC8MLYgTBIcY`, in
      ca-central-1: no host's credential may sign with it, and it signs
      only two things: (1) the release that revokes a misused key, and (2) the
      recovery rehearsal's signatures, which install nothing: its sign
      test (the bot's `sign-test --recovery`, over `lsc-release-test
      <time> <host>` in namespace `lsc-release-test`) and inert
      manifests, which number nothing. Any other
      use is not allowed without an amendment approved per
      the decision process.
   3. `lsc-release-oss-20261128`, fingerprint
      `SHA256:vKbipdpHp1bjgXdLjST5A+8sOp8PKpdE/3jxVLXSLwc`, in us-east-2:
      the release bot signs with it only the binaries it publishes to
      the public repository, github.com/pacific-pbc/lightscript: each
      `lsc-<target>.sig` is an SSHSIG of `lsc-<target>` in namespace
      `lsc-release-binary`. It never signs a manifest (namespace
      `lsc-release`), so it gives no `sequence`: a public release is an
      internal release that was promoted, the same commit's binaries, and
      its place in the order is that release's. A public manifest, if one
      is ever published, gives the same sequence as the internal release
      of the same binaries and never mints its own; its commit, URLs, key
      and namespace are a later reviewed design. lsc still
      trusts this key for manifests (compiler/lsc/release-keys);
      narrowing that to binaries is a separate change.

   The revoked list is empty. Once its config carries `release_signing`
   (on a build host since 12:45 AM ET Nov 15, the HOLD's step d), the
   release bot signs every release whose commit carries the keys, with
   `sequence` and `keys`. A bot whose config has neither
   `release_signing` nor route B's `outside_signing` publishes them
   unsigned, which every key-carrying lsc refuses; with
   `outside_signing`, the bot records none until its desk signature is
   attached. The
   first such
   release installs as any release did before, with the old lsc's
   warning, and keeps its sequence in its version folder. Its lsc and
   every later one require a signature, refuse a release signed lower
   than the current one, and refuse a revoked key. A version installed
   before the first key has no sequence, so it counts as 0 and any signed
   release may follow it. An lsc built before the keys trusts none, so it
   warns on every release and checks rules 4 and 5 for none.

## The source

lsc names no forge of its own. Where it updates from is recorded in
`<root>/source`, beside `versions/` and `current`, by whoever installs lsc
deliberately: a follower such as lsc-follow, or the user by hand, and later
lsc-install from its `--source forge:<url>/<owner>/<repo>`. `lsc update`
reads it and never writes it:

```
forge = https://forge.example.com
repo = owner/lightscript
token_file = /home/me/.config/lsc/forge-token
s3_bucket = some-release-bucket
```

1. `forge` (an https URL, or http to 127.0.0.1, [::1] or localhost; a
   trailing `/` is dropped) and `repo` (`<owner>/<name>`) are required;
   `token_file` (an absolute path) and `s3_bucket` are optional.
   Blank lines and `#` lines are skipped; an unknown key is an error.
2. lsc reads it only when the root is this user's and closed to writes by
   group and others, and the file is a regular file of this user's that
   group and others may not write, opened without following a symlink, at
   most 4 KiB.
3. Where this user's root has no `source`, the host's `/etc/lsc/source` is
   read (`LSC_UPDATE_SYSTEM_SOURCE` names another file; empty, none; lsc's
   own tests read none unless they name one): on a host where an
   administrator placed lsc for every account (lsc-follow's build and agent
   hosts), it names the forge for accounts that never installed lsc. It
   must be an absolute path, and it and its folder must be root's or this
   user's and closed to writes by group and others. This user's own file
   wins.
4. Nothing else designates a forge. A version installed from a forge the
   environment named, perhaps under keys the environment named, leaves no
   source behind: the next run without that environment takes no source
   from it: with no other source, it reads no token file and asks no forge.
5. A recorded source with no `s3_bucket` takes the installed version's
   manifest's `s3_bucket` when that manifest's assets
   (`<forge>/<owner>/<repo>/releases/download/<tag>/<asset>`, all agreeing)
   give the same forge and repository. Only the bucket is taken.
6. `LSC_UPDATE_FORGE` with `LSC_UPDATE_REPO` override the forge and the
   repository; `LSC_UPDATE_TOKEN_FILE` and `LSC_UPDATE_S3` the rest.
7. The recorded forge is trusted as this user's own: its token file is
   read ("Forge sign-in"), it is held to lsc's own release keys ("Signed
   manifests", item 3), and its bucket is read ("Release assets on S3"). A
   forge the environment names instead gets none of these unless the
   environment names them too.
8. With no source and no forge in the environment, the modes that read the
   forge (an install, `--check`, `--dry-run`, `--auto` when on, `lsc pin
   upgrade`) stop with one line, before any token file is read:
   ``lsc update has no source: set LSC_UPDATE_FORGE and LSC_UPDATE_REPO, or
   write `<root>/source` (docs/update.md, "The source")``.
   `--verify-manifest`, `--status` (which prints `source: none`),
   `--rollback` and `--background` need no source. A source file lsc can't
   use (malformed, unsafe or unreadable) is set aside: with no forge in the
   environment it stops the same modes, with the file's problem in place
   of the line, and `--status` prints `source: none: <the problem>`; a
   forge the environment names is used as one that is not recorded (item
   7), and `--status` adds `source file: not used: <the problem>`.

## Forge sign-in

The forge needs sign-in for every read, the API and raw files too. The
user makes a token once, and puts it in a file.

1. The token file is `LSC_UPDATE_TOKEN_FILE`, else
   the recorded source's `token_file`, else
   `${XDG_CONFIG_HOME:-$HOME/.config}/lsc/forge-token`. The recorded or
   default file is read only when the forge is the recorded one ("The
   source"): with `LSC_UPDATE_FORGE` set to another origin, a token is
   sent only from a file named by `LSC_UPDATE_TOKEN_FILE`, so the token
   for the recorded forge never goes elsewhere by a slip.
   1. To make a token: on the forge, Settings, Applications, a token with
      `read:repository`.
   2. The file must be a regular file (not a symlink), owned by this user,
      with no group or other permission bits (`chmod 600`).
   3. It holds one token: 1 to 256 printable ASCII characters, with no
      space and no quote. A trailing newline is fine.
   4. lsc refuses a file that breaks a rule, before any network call.
   5. With no file, lsc reads with no token. The forge then answers 401,
      and lsc names the file to make.
   6. `--forge-token-stdin` (with an install, `--check`, `--dry-run`,
      `--auto` or `lsc pin upgrade`) reads the token from standard input
      instead, with the same rules on its text, and wins over any file: for
      a host that keeps no token at rest and pipes one from a credential
      socket or a vault (`nc -U <socket> | lsc update --check
      --forge-token-stdin`). It goes only to the recorded forge: with
      `LSC_UPDATE_FORGE` naming another, lsc refuses before any request.
      lsc reads up to the first line end, or the end of the input, and
      drops anything after the line end, so a socket that keeps its
      connection open after the token line is not waited on; it refuses a
      terminal, and a first line past 258 bytes.
2. The token never goes on a command line or in an environment variable.
   lsc gives curl the header on standard input, as one config line
   (`curl --config -`). `ps` shows no token.
3. lsc sends the token only to the forge's own origin: the scheme, host and
   port of `LSC_UPDATE_FORGE`. An asset `url` on another host gets no
   token. curl does not resend an `Authorization` header when a redirect
   goes to another host.
4. lsc never prints the body of a 401 or 403 answer: Forgejo repeats the
   token that it refused. It prints no other body either, only the status.
5. Every URL is `https://`. The one exception is `http://` to a loopback
   host (`127.0.0.1`, `[::1]` or `localhost`): the tests' fake forge, or a
   forge on this machine. A URL with a user name or password is refused.

## Release assets on S3

Requested on Nov 15 2026: "Can we please do releases on s3? even if it
means moving off forge as the release hub?" (as later amended). The release bot's
uploader copies release assets to the bucket its `release_s3` config
names, in us-east-2, under `releases/<tag>/<asset>`; once its change lands,
the manifests it signs with the release keys name that bucket in
`s3_bucket`. An install reads the bucket from its recorded source, which
takes it from the installed version's manifest when it has none ("The
source"). lsc reads the asset from there first and from the forge (the
manifest's `url`) when S3 misses. The bucket alone is recorded: lsc
assumes the region us-east-2 and the key `releases/<tag>/<asset>`
(`updateS3Region`, `updateS3Url`), as the release fetch tool does, so
a release bot whose `release_s3` names another region or prefix needs a
manifest field and an lsc that reads it, together.

1. Only the asset's bytes move. The promoted pointer, the manifest, its
   signature and the release's hash lines are main's, read from the forge as in
   "Where the manifest lives". S3 is only another place the same bytes
   come from: every check of "The checks before activation" runs on the
   file whichever place gave it, in the same order.
2. The read is `aws s3api get-object` with the profile
   `lsc-release-reader`. The intended lsc-release-reader profile is
   provisioned with a read-only `credential_process`, and lsc runs aws
   only when that is the profile's one credential source:
   1. lsc selects the aws config path: `AWS_CONFIG_FILE`, else
      `$HOME/.aws/config`. lsc treats an empty AWS_CONFIG_FILE as unset
      and passes its selected path explicitly to aws. lsc selects and
      checks a config path that aws will open without further expansion;
      unsupported paths cause a miss before aws runs. A relative path, or
      one containing ~, $ or % anywhere, causes a bad-config miss before
      aws runs; this conservative restriction prevents path expansion.
   2. The preflight accepts a supported subset of aws configuration and
      rejects syntax it cannot interpret consistently with botocore
      before starting aws. The whole file must be printable ASCII, tab
      and LF (no CR, so no CRLF line ends, no form feed and no non-ASCII
      character), and every line whose first non-blank character is `[`
      must be a head at the start of its line: `[default]`, or `[profile <name>]`, `[sso-session <name>]` or
      `[services <name>]` with one space and a plain name (letters,
      digits, `.`, `-`, `_`), and nothing after the `]` but white space.
      A quoted, spaced or commented head, a `[profileX ...]` alias and a
      `[DEFAULT]` section are all refused. Botocore uses the last
      distinct section that maps to a profile name; configparser rejects
      duplicate raw section names. lsc requires exactly one
      `[profile lsc-release-reader]` head. Blank lines are skipped; every
      nonblank indented line in the reader section is refused. That
      covers a continuation, a nested block such as `s3 =`, and an
      indented comment.
   3. The section must hold `credential_process`, and nothing else but
      `region`, `output`, `retry_mode`, `max_attempts`, `ca_bundle`,
      `cli_pager`, `cli_timestamp_format` and `cli_binary_format`. Keys
      outside the allow-list are refused because they can select another
      credential source or are unsupported by this preflight, such as
      `aws_access_key_id`, `role_arn`, `source_profile`,
      `credential_source`, an `sso_` key or `s3`. Unsupported config
      syntax or reader keys cause bad-profile; an absent reader section
      in an otherwise supported file causes no-profile; unsupported paths
      cause bad-config.
   4. aws gets that same config path as `AWS_CONFIG_FILE`, and its other
      credential sources turned off: `AWS_SHARED_CREDENTIALS_FILE=/dev/null`,
      `BOTO_CONFIG=/dev/null` and `AWS_EC2_METADATA_DISABLED=true`.
      Leaving AWS credential variables out of aws's environment keeps
      environment credentials away from it; choosing a profile alone
      would not turn off aws's other credential providers.
   5. lsc reads the AWS config to locate the reader profile; it does not
      extract or forward credential values or print aws output. It reads
      the whole file, which can hold static keys in other sections, and
      retains only the reader section's key names and refusal markers
      (there are no DEFAULT or nested key names to retain, since both are
      refused). An AWS key in lsc's own
      environment is not passed to aws.

   aws runs from a fixed path (`LSC_UPDATE_AWS`), in a process group of
   its own, at most 1860 s, with PATH, HOME, USER, LANG, TMPDIR and
   XDG_RUNTIME_DIR copied from the parent, a default PATH if absent,
   AWS_CONFIG_FILE and the three settings of item 2.4, and AWS_PAGER set
   empty. It reads at most the manifest's `bytes` plus one (`--range`),
   so an object longer than the manifest says fails the size check
   without filling the disk.
3. A miss prints one line on standard error and the forge download runs
   as before:
   `lsc update: S3 MISS (<kind>) for s3://<bucket>/releases/<tag>/<asset>: <why>; falling back to the forge`.
   The kinds: `no-aws`, `no-profile` (no aws config, or no reader
   section in it; aws does not run), `bad-config` (item 2.1; aws does
   not run), `bad-profile` (items 2.2 and 2.3; aws does not run), `no-credential`, `not-found`, `denied`, `timeout`, `disk`,
   `name` (the tag or asset is not a plain name), `bad-bytes` and
   `error`. lsc constructs the reason from fixed templates and local
   paths, limits or exit status; it never copies aws's message, which
   can quote the credential helper's output. A file that lsc cannot
   remove after a miss is an error, not a miss, and no forge download
   follows it.
4. Bytes from S3 whose size or sha256 is not the manifest's (and so not
   the hash list's) are a `bad-bytes` miss: lsc removes them and
   downloads from the forge, whose bytes then pass every check or are
   refused as before. A damaged or stale S3 object never stops an
   update the forge can still serve; it never installs either. Bytes
   from S3 that match the manifest and then fail the header,
   `--version` or smoke check are refused, as the forge's would be,
   with no second try from the forge.
5. A hit prints `lsc update: read s3://... from S3 (<n> bytes); checking
   it as the forge's` on standard error.
6. `--check` downloads nothing, from either place. `--dry-run`,
   an install, `--auto` and `lsc pin upgrade` read S3 the same way.
7. The forge stays the fallback until every consumer reads S3 and a
   restore from S3 has been proved; `LSC_UPDATE_S3=off` returns to the
   forge alone.

## The install layout

```
$LSC_UPDATE_ROOT/                 (default ~/.local/share/lsc)
  bin/lsc -> ../current/lsc       put $LSC_UPDATE_ROOT/bin on PATH
  current -> versions/<commit>    the active version
  previous -> versions/<commit>   the version before it
  versions/<commit>/lsc           mode 0555
  versions/<commit>/manifest.json the manifest it came with, mode 0444
  staging/<random>/               downloads in progress
  lock                            held during staging cleanup, version installation and link switches
  background                      `on` or `off`; missing means off
  update.log                      one line per install, rollback, --auto or pin upgrade
```

1. lsc creates the root, `versions/` and `staging/` with mode 0755 less the
   umask, owned by
   this user. It refuses a root or folder that another user owns, or that
   group or others may write.
2. A version folder never changes once it is in `versions/`. Its name is
   the release commit. The binary's mode 0555 keeps a slip from changing
   it. The folder stays 0755, so the user can remove an old version by
   hand.
3. `current` and `previous` are relative symlinks. lsc switches one by
   making a new symlink under a random name in `staging/`, then renaming it
   over the old one. `rename(2)` is atomic: a reader sees the old target or
   the new one, never neither.
4. An install writes `previous` first, then `current`. A crash between the
   two leaves `previous` equal to `current`, and the install works.
5. `bin/lsc` is made at the first install, and never moves after.
6. lsc deletes no version folder. Pruning is left for later.

## The checks before activation

An install, `--dry-run` and the background job run the same checks, in this
order. The first failure stops the command, and `current` does not move.

1. The manifest parses, and holds this machine's target as `available`.
   This machine's target comes from the lsc binary's own build:
   `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu` or
   `aarch64-unknown-linux-gnu`. macOS on x86_64 has none since that target
   was dropped (Nov 5 2026): no release ships it, and an lsc there says
   `lsc update has no release target for this machine`.
2. The manifest's tag, commit and file name agree. With `--version`, the
   commit starts with the hex given. An lsc that carries a release key
   requires a signature on main that one of its keys verifies; one that
   carries none warns and goes on ("Signed manifests").
3. The release commit is on main (the commits list, above).
4. The hash lines (Takeaways, item 1): the release's own hash file,
   where main has one, every line of it
   for that tag; else, for a manifest no carried key verifies, the whole
   hash list, up to 16 MiB, past which lsc refuses
   it. Each parses as a whole: lsc refuses it on any malformed line, when it
   has no line for the asset and tag, and when a line for them gives
   another sha256. The line's sha256 must equal the manifest's. A manifest
   a carried key verifies, with no file of its own on main, reads no hash
   lines.
5. The download goes to `staging/<random>/download` (a private temporary
   folder for `--dry-run`), from S3 first ("Release assets on S3"), else
   from the forge. curl stops past the manifest's `bytes`, and the S3 read
   asks for at most one byte more. The file must
   be exactly `bytes` long. lsc reads it in and removes it, and its sha256
   must equal the manifest's.
6. The file's header must be this machine's target: ELF64 little-endian
   with `e_machine` x86-64 (62) or AArch64 (183) on Linux, or a thin
   Mach-O 64 with CPU type arm64 on macOS. This catches an asset
   that was uploaded under the wrong name, whose hashes match.
7. lsc writes the bytes as `staging/<random>/lsc` and makes it mode 0555.
   `lsc --version` must print exactly `lsc <version>`, or
   `lsc <semver> (<version>)` with a semver of item 1.10's shape (the
   form `lsc --version` may take once the fleet's lsc accepts it: "Which
   lsc runs", item 2), within 30 seconds.
   This item, the smoke test, and the manifest written beside the binary
   are compiler/lscinstall's `stageBytes`, which lsc-install runs too.
   Both checks run the new binary with a clean environment: only `PATH`,
   `HOME` and `TMPDIR` from lsc's own, where set, so no token file,
   credential or other setting of the caller's reaches a binary not yet
   trusted.
8. The smoke test: in a fresh private folder, `lsc run smoke.lsc` with
   `LSC_RUN_CACHE=off` added to that environment, within 300 seconds. It must exit 0, and the last
   line on standard error must be `ok`. This is lsc-update's smoke program:
   ```
   fn main[log]():
     log.error("ok")
   ```
   It needs the downloaded compiler's own dependencies. Current
   self-hosted releases run no clang (compiler/lsc/run.lsc,
   `ignoredVariables`).
9. Only then does lsc rename the staging folder, with the manifest it
   wrote beside the binary as `manifest.json`, to `versions/<commit>`
   (compiler/lscinstall's `moveIn`). When that folder exists already,
   from an earlier install, lsc checks that its `lsc` has the manifest's
   sha256, and uses it (`versionThere`). An install's download refused at
   any step from 5 on has its staging folder removed at once
   (`removeStaging`); `--dry-run` removes its temporary folder either way.
10. lsc checks `bin/lsc`, or makes it if it is missing, then switches
    `previous`, then `current`.
11. After the switch, `bin/lsc --version` must print `lsc <version>`, or
    item 7's semver form. When
    it does not, lsc switches both symlinks back and reports the failure.
    This is the rollback after a failed check. When a switch back fails
    too, the error's first line, which `update.log` keeps, names where
    `current` and `previous` were left, the switch back's cause and the
    check's, and the full texts of both follow. The switch, for an install
    and a rollback, is compiler/lscinstall's `switchTo`, which lsc-install
    runs too.
12. Once installed, lsc says `put <root>/bin on PATH to run it as lsc`
    unless an entry of `PATH` names that folder, compared part by part,
    so `<root>/bin/` counts (`pathHint`). It edits no shell file.

## Concurrency and failures

1. Installs, automatic updates and rollbacks create and check the root
   directories before taking the exclusive `flock` on `lock` through
   `fs.tryLock` (compiler/lscinstall/layout.lsc's `lock`). They hold it
   through staging cleanup, version and link changes, and logging. A
   competing command stops at the lock before staging cleanup or release
   changes, reporting `another lsc update or lsc-install is running`; root
   directories may already have been created. lsc-install uses the same
   lock.
2. The kernel drops the lock when the process ends, however it ends. A
   killed update leaves no stale lock.
3. A download never touches `current`, `previous` or `versions/` until it
   has passed every check. A refused or corrupt one's staging folder is
   removed at once; when that removal fails, the error says so. One that
   an interrupted run left in `staging/` stays there until the next
   command that holds the lock removes what is left in `staging/`, apart
   from a name that is not UTF-8, which no LightScript call can name
   yet: it is left there, and the command goes on.
4. `--check`, `--dry-run` and `--status` take no lock and write nothing
   under the root. Nor does `lsc pin upgrade --dry-run`.
5. `lsc pin upgrade` holds the lock only while it puts the release in
   `versions/`. It drops the lock before the validation, which may run
   long: a version folder never changes once written.
6. `--background on|off` takes no lock. It writes its one file under a
   random name, then renames it into place, so it works while an update
   runs.

## Rollback

1. `lsc update --rollback`, under the lock:
   1. `previous` must exist, and name a folder with an `lsc` and a
      `manifest.json`.
   2. That `lsc`'s sha256 must equal its manifest's entry for this target.
   3. lsc swaps the two symlinks: `current` gets the old `previous`, and
      `previous` gets the old `current`.
   4. `bin/lsc --version` must print the version its manifest names.
      Otherwise lsc swaps back.
   5. These steps are compiler/lscinstall's `rollbackLocked`, which
      `lsc-install --rollback` runs too.
2. It reads no network. It can roll back to a release that the hash list
   no longer names. That is on purpose: the release was trusted when lsc
   installed it, its binary is re-hashed against the manifest kept beside
   it, and a rollback must work while the forge is down, which is when a
   bad release most needs undoing. The cost: a release pulled from the hash
   list on main after it was installed can still be rolled back to. A
   later revocation list would close that, read when the forge answers.
3. A failed install needs no rollback. Its checks run before the switch, so
   `current` never moved (item 11 above is the one exception).

## Background updates

1. Off by default: a root with no `background` file is off.
2. `lsc update --background on` writes `on`; `--background off` writes
   `off`. `lsc update --status` shows the setting, and the last line of
   `update.log`.
3. lsc installs no scheduler. The user adds one, which runs
   `lsc update --auto`:
   1. cron: `17 */6 * * * $HOME/.local/share/lsc/bin/lsc update --auto`
   2. launchd: a `~/Library/LaunchAgents` job with `ProgramArguments`
      of the same command, and `StartInterval` 21600.
4. `--auto` with background updates off prints `background updates are
   off` and exits 0. It reads no network and takes no lock. So turning
   them off needs no change to the scheduler.
5. `--auto` installs only the promoted release, never a `--version`.
6. Each `--auto` run appends one line to `update.log`.

## Project pins

1. `lsc update` writes only under its root. It never writes a project's
   `lightscript.pin`, a project manifest, or a compiler that a project
   installed (such as `$LSC_PIN_DIR/<commit>/lsc`). `tests/lsc_update.rs`
   checks that a pin file in the working folder has the same bytes after
   an install, a rollback and `--auto`.
2. `lsc update --status` reads the nearest `lightscript.pin`, from the
   working folder up, and says whether it names the system lsc's commit.
   It reads the commit as `lsc pin path` does ("Finding the pinned lsc",
   item 6): the top-level `commit = "<hex>"` line, or a bare commit
   line, above the first table. A `commit` key or a bare line under a
   table names nothing.
3. Pins today take three shapes, and the reader takes all three:
   1. one bare commit line (two downstream projects, the sqlite repositories);
   2. `commit = "<hex>"` and `lsc_sha256 = "<hex>"`, with `#` comments
      (two downstream apps). One app's value may be `"commit-only"`, for an
      lsc built locally that no release names. Its pin also has a
      `[vendored]` table (item 5 below);
   3. `commit = "<hex>"` and a `[lsc_sha256]` table, one line per target.
      No consumer uses it yet.
   4. Shapes 2 and 3 may also carry identity lines (a downstream project, Nov 2
      2026): `version_output = "lsc <version>"`, which its Bazel
      rule compares with `lsc --version`; `verified_target = "<target>"`;
      and `verified_on = "<YYYY-MM-DD>"`. `lsc pin upgrade` rewrites
      `version_output` to the new release's. The new release must have
      `verified_target` available, or the upgrade is refused. When the
      pin's validation runs, `verified_target` becomes this machine's
      target and `verified_on` today's UTC date; with `--no-validate`, both
      are kept, and lsc says so.
   5. Any other table, such as a downstream app's `[vendored]`, is kept unread. lsc
      cannot update it, and `[vendored]`'s digests name copies of
      lightscript files at `commit`, which go stale when `commit` moves.
      So `lsc pin upgrade` refuses a pin with such a table, before any
      network read, unless `--keep-tables` is given; it then keeps the
      table byte for byte and says so. For that app, the same change must
      re-copy each `[vendored]` path from lightscript at the new commit and
      update its digest; that app's `tests/pin.rs` checks both only when
      `LIGHTSCRIPT_DIR` is set, so a bump job must set it.
   6. Two downstream projects' own pin readers refuse a top-level key they do
      not know. Their pins cannot carry a `validate`
      line, so they are upgraded with `--no-validate`, and their CI is the
      validation.
4. `lsc pin upgrade [--to <commit>] [--dry-run] [--no-validate] [--target <triple>] [--keep-tables]`
   (compiler/lsc/pin.lsc) upgrades the nearest `lightscript.pin`, from the
   working folder up. It takes `lsc update`'s environment.
   1. It resolves the release as `lsc update` does (the promoted one, or
      `--to`), and runs every check ("The checks before activation", items
      1 to 9). It puts the release in `versions/<commit>`, with the code
      that `lsc update` uses. It does not move `current`.
   2. It prints the change:
      1. the old and new commit;
      2. the old and new sha256 for each target the pin names;
      3. each line of the pin file that changes, as `line <n>: - <old>`
         and `line <n>: + <new>`.
      4. When the pin names the release already, it says so, and runs and
         writes nothing.
   3. `--dry-run` runs every check, the download and the smoke test in a
      private temporary folder, as `lsc update --dry-run` does. It writes
      nothing: not the pin, and nothing under the root.
   4. It runs the project's validation, with `LSC` set to the new binary's
      path in `versions/`.
      1. The command is the pin's `validate = [...]` line, a list of TOML
         strings on one line, above the first table. For example:
         `validate = ["cargo", "test", "--release"]`.
      2. It runs with no shell, in the pin's folder. A first word with a
         `/` is a path from the pin's folder; a bare name is found on
         `PATH`.
      3. A pin with no `validate` line is refused, unless `--no-validate`
         is given. The refusal comes before any network read.
      4. `lsc pin upgrade` runs the command that the pin names, with your
         rights, as a build script runs. Read the pin of a cloned project
         before you run it.
      5. `$LSC` in the list is not expanded. The command reads `LSC` from
         its environment.
   5. The pin changes only when the validation exits 0.
      1. lsc writes the new text to a temporary file in the pin's folder,
         with the pin's mode, syncs it, and renames it over the pin. It
         syncs the folder after.
      2. It keeps every other line, every comment and every byte of the
         lines that change, apart from the values.
      3. When the validation fails, the pin keeps its bytes. lsc prints the
         validation's last 20 lines, from standard output and standard
         error together, and its exit code (or signal), and exits 1.
      4. A pin that changed while the validation ran is not written.
   6. It updates each sha256 the pin names:
      1. Shape 1 has none. Shape 2 has one, for one target; shape 3 has
         one per row.
      2. Shape 2: the target is the one whose asset, in the pinned release,
         has the pin's sha256. lsc reads the pinned release's manifest on
         main, or, when it is gone, that release's own hash file, else
         its lines in the whole hash list (asset `lsc-<target>`). When no
         target,
         or more than one, has that sha256, lsc refuses, and says to name
         the target with `--target <triple>` (a downstream app's `<arch>-<os>` spelling
         works too) or to write the pin as shape 3. With `--target`, lsc
         uses that target and reads no old release. `--target` is refused
         for any other shape.
      3. Shape 3: each row's key is a Rust target triple, or `<arch>-<os>`
         as that app writes it: `x86_64-linux`, `aarch64-linux`, `x86_64-macos`,
         `aarch64-macos`. Each row gets the new release's sha256 for its
         target, from the manifest, once it is vouched for (Takeaways,
         item 1). The
         other tables, such as `[vendored]`, are kept (item 3.5 above).
      3a. `"commit-only"`, in either shape, is the project's way of
         skipping the sha256 check of its lsc (that app's pin documents it).
         lsc keeps it as written, and says so: only `commit` and the other
         values move. A `"commit-only"` row's target, or `--target` for a
         single `"commit-only"` line, must still be available in the new
         release; a single `"commit-only"` line needs no `--target`.
      4. When the new release lacks a target the pin names, or marks it
         `unavailable`, lsc refuses before it downloads anything. It never
         drops a target.
   7. Shape 1, a bare commit line, has no room for a `validate` line. lsc
      refuses it, and prints shape 2's two lines to write instead. With
      `--no-validate`, it upgrades the one line and keeps the shape. So a
      pin that cannot carry a validation is upgraded only when the user
      asks for no validation, by name.
   8. It never commits, and never runs git. The project's own pull request
      carries the pin change, and its review.
   9. It appends a line to `update.log` when it puts a release in
      `versions/`, when the validation fails, and when it writes the pin.
   10. It changes the pin only. What a project's code must change for a
       release is in that release's upgrade notes, under docs/upgrading/:
       docs/upgrading/2026-11.md for the first release from the 2026-11
       candidate.

### Finding the pinned lsc

`lsc pin path`, `lsc pin verify` and the carried package `lsc/pin`
(lib/pin) find the lsc a project's `lightscript.pin` names, and check its
bytes before anything starts it, so a tool never runs whatever `lsc` is
first on PATH. The commands are the package's own code:
compiler/lsc/pin.lsc imports lib/pin. The package's functions are in docs/reference.md's package table.

1. The pin is the nearest `lightscript.pin`, from the working folder up,
   for the commands; a tool passes `lsc/pin` the pin's text and its root,
   the folder that holds the pin.
2. It looks in this order, and the first candidate that passes item 3
   wins:
   1. the explicit override: `LSC_PIN_LSC` for `lsc pin path`, and
      `lsc/pin`'s `explicit` argument, which a project reads from its own
      variable. It must be an absolute path; a relative one is refused,
      by name, since what it names depends on the working folder. When it
      is given, it is the only candidate.
   2. Bazel's runfiles compiler: under `bazel test` (`TEST_SRCDIR` set),
      `lsc` in the runfiles folder whose name ends `lsc_toolchain`.
   3. `<pin folder>/.compiler/versions/<commit>/lsc`, a checkout's own
      copy.
   4. `<dir>/<commit>/lsc` for each folder of `LSC_PIN_DIR`, in order,
      `:` between them. An empty entry is skipped; a relative one is
      refused, by name, and not searched. A host whose pinned compilers
      are shared, such as a CI host, sets it to their folder.
   5. `$LSC_UPDATE_ROOT/versions/<commit>/lsc`, where `lsc pin upgrade`
      and `lsc update` install. The root defaults as `lsc update`'s does,
      to `${XDG_DATA_HOME:-$HOME/.local/share}/lsc` ("The install
      layout"); a relative one is refused.
   6. With `lsc pin path --use-path` (`use_path` in `lsc/pin`), last, the
      first `lsc` on PATH this process may run.

   Places 3 to 5 need the pin's commit.
3. Each candidate is resolved, links followed, and its bytes hashed. It
   passes only when its sha256 is the one the pin names for this host:
   shape 3's `[lsc_sha256]` row for the host's target, keyed by its Rust
   triple or `<arch>-<os>`, or shape 2's one `lsc_sha256` line. A
   candidate with other bytes is refused without being started, and the
   search goes on to the next place. A pin with no sha256 for this host
   (shape 1, `"commit-only"`, or no row for the target) or a host with no
   release target cannot authenticate a compiler, so every candidate is
   refused. `lsc/pin`'s `also_sha256` names other bytes its caller vouches
   for, such as a CI's build of a LightScript pull request.
4. `lsc pin path` prints the resolved path of the candidate that passed:
   run that path, not the name you started from. Otherwise it exits 1
   with `no pinned lsc found; looked in`, then each place it looked, in
   order, with why it gave none: not there, a setting that named none, or
   why its candidate was refused. It never starts a candidate.
5. `lsc pin verify <path>` checks one file against the nearest pin, and
   exits 0, or 1 with the sha256 found and the one the pin names. It never
   starts the file.
6. Unknown keys and tables are kept unread, as item 3.5 says: only the
   top-level `commit` (or a bare commit line), `version_output` and
   `lsc_sha256` lines and the `[lsc_sha256]` table are read. An older
   `lsc/pin` reading a newer pin finds the rows it knows; a shape that put
   the sha256 somewhere it does not read would give no sha256 for this
   host, so the check fails closed, never open.
7. `checkExplicit(pin_text, explicit)` is one downstream app's check of
   its explicit override: its bytes must be the row's, but a pin that is
   `"commit-only"` for this host, or has no row for it, leaves the
   override to that app's own version check.
8. `lsc/pin` is the one reader of what a pin names. `lsc update
   --status` and `lsc migrate` take the commit from its `commit`, so they
   see what `lsc pin path` sees, even in a pin `lsc pin upgrade` refuses.
   `lsc pin upgrade` also rewrites the pin, so it finds the bytes of each
   value itself and holds its commit to the one `lsc/pin` reads. It
   refuses what it must not rewrite, where `lsc/pin` takes the first
   match: a key given twice, a second bare commit line, a bare commit line
   beside keys, two `[lsc_sha256]` rows for one target (such as
   `x86_64-linux` and `x86_64-unknown-linux-gnu`) and a line it cannot
   read. Those refusals sit on top of `lsc/pin`'s reading and change none
   of it.

## One compiler per build

1. A process that runs `versions/A/lsc` keeps running A after an update.
   The update writes a new folder and moves a symlink. It never writes,
   moves or deletes `versions/A`.
2. The build caches key on lsc's own identity (`ownBuildIdentity` and
   `ownIdentity`, compiler/lsc/build_cache.lsc). A release binary that
   carries its bound, code and semantic digests is keyed by its semantic digest for
   the run and build caches and every cache a build opens (imports memo,
   units, lowering, link, check and encode) and for `lsc check`'s own
   cache, and by its code digest for the facts caches and the server, read
   from the binary itself, so a switch in the middle of a run cannot change its key.
   A release with no semantic digest, or any release under
   `LSC_CACHE_IDENTITY=code`, is keyed by its code digest for every cache.
   A binary without bound and code digests is keyed by its executable's identity
   (compiler/lsc/cache.lsc, `identityOf`): its resolved path, device,
   inode, size and modification time, with its bound digest. A switch in
   the middle of a run can change that key, so resolve lsc once (item 3).
3. A build tool that runs lsc more than once should resolve it once, at
   the start: `lsc update --status` prints the resolved `path:`, or use
   `realpath "$(command -v lsc)"`. Then every step of that build runs one
   binary.
4. Those digests are fixed in the binary when it is built, so they cannot
   change under a running build.

## Which lsc runs

`lsc update --status` prints, for example:

```
root: /home/me/.local/share/lsc
current: 5d1cce4b726d7184f9655db381827da5340fa0e8 (lsc 5d1cce4b..., lsc-5d1cce4b, aarch64-apple-darwin)
previous: a981c429...
versions: 2 kept: 5d1cce4b..., a981c429...
path: /home/me/.local/share/lsc/versions/5d1cce4b.../lsc
running: /home/me/.local/share/lsc/versions/5d1cce4b.../lsc (lsc 5d1cce4b...): the system lsc
project pin: /home/me/app/lightscript.pin names 68307e36...: not the system lsc
background updates: off
last: 1760480000 install 5d1cce4b... ok
```

1. `running` is this lsc's own resolved path and version. It says `the
   system lsc` when that path is the one `current` names, else `not the
   system lsc` (a project's pinned lsc, a checkout's build, or an older
   version).
2. `lsc --version` stays one line, `lsc <version>`, since
   `tests/version.rs` and the release tools read it, and every installed
   lsc's update check (items 7 and 11 of "The checks before activation")
   wants exactly that line of the release it switches to. An lsc from
   the first release whose `lsc version` names a semver (item 3) on
   accepts `lsc <semver> (<version>)` there too, so once
   every host's and every pin's lsc does, `lsc --version` can print the
   semver form; before then, an older lsc would refuse to update to it.
3. `lsc version` prints `lsc <semver> (<version>)`, for example
   `lsc 0.46.61 (1a50a08f...)`, where a manifest of the commit that lsc
   carries, naming a `semver` (item 1.10 of "The release-discovery
   manifest"), is in one of two places, looked for from the running lsc's
   own file with links resolved, the first that has one winning:
   1. `manifest.json` beside it: its `versions/<commit>/`, which
      `lsc update` and lsc-install keep;
   2. the prefix layout, for an installer that copies lsc to
      `<prefix>/bin/lsc`: `<prefix>/lib/lsc/lsc-<the commit's first
      8>/manifest.json`, where `<prefix>/bin` is the folder of the real
      file (for `/usr/local/bin/lsc`, `/usr/local/lib/lsc/lsc-<8>/`).
   Anywhere else (a pinned lsc in a cache, lsc-prebuilt's, a checkout's
   build, a release from before Nov 28 2026) it prints what
   `lsc --version` does. It reads only those two files and never fails
   for them; a manifest of another commit in either place counts for
   nothing.

## What is left, and why

1. `lsc pin upgrade` is built ("Project pins", item 4), with its tests in
   `tests/lsc_pin_upgrade.rs` ("Tests", item 12). Left for it:
   1. A pin with a `validate` line that spans several lines is refused;
      lsc reads one-line lists only.
   2. The validation has no time limit. A user stops a hung validation
      with Ctrl-C; the pin then keeps its bytes.
2. The release side:
   1. The release bot writes the manifest and the pointer ("Who
      writes the files").
   2. A host for the assets that a client outside the team can read. The
      bot's releases are forge releases (Nov 5 2026), which need a forge
      sign-in like the rest of the forge.
3. Pruning old versions, keeping `current`, `previous` and each version a
   pin on this machine names.
4. Installing the scheduler for background updates (a launchd job or a
   systemd timer). Today the user adds the line in "Background updates".
5. Signatures: lsc carries the release keys and refuses an unsigned
   release ("Signed manifests", item 6). Left: the other paths that fetch
   and run a released lsc refuse one only once their local lsc carries
   the keys (a later step), and `promoted` and the yank
   list are not signed, so a forge token can still hold a machine on the
   release it has (a known limit).
6. Windows: no release target exists.

## Tests

`tests/lsc_update.rs` runs `lsc update` against a fake forge and a fake
asset host in the test (each a `TcpListener` on 127.0.0.1), and a temporary
install root. The fake releases are built from
`tests/lsc_update/fake_lsc.lsc`: each prints `lsc <commit>` for `--version`,
or `lsc 0.1.0 (<commit>)` while `fake_version_semver` is on, and `ok` for
`run`. The acceptance tests map to these:

1. First install and upgrade: `first_install_then_upgrade_then_rollback`.
2. Bad hash: `a_bad_hash_is_refused_before_any_switch`. It also covers a
   manifest that disagrees with the hash list, no hash-list line, an
   oversized body, a commit not on main, and no promoted release. The
   hash lines of Takeaways, item 1:
   `the_whole_hash_list_is_read_only_for_an_unsigned_release` and
   `a_whole_hash_list_past_16_mib_is_refused`.
3. Wrong target: `a_binary_for_another_machine_is_refused`. The asset's
   hashes match; only the header check catches it.
4. Interrupted download: `an_interrupted_download_never_touches_the_install`.
5. Simultaneous updates: `a_second_updater_stops_while_the_first_runs`.
6. Smoke-test failure and rollback:
   `a_failed_smoke_test_or_switch_check_keeps_the_old_version`, and
   `--rollback` in item 1.
7. An old build during an update:
   `a_running_build_keeps_its_binary_through_an_update`.
8. Project pins unchanged: `project_pins_are_never_written`.
9. Background updates off until enabled:
   `background_updates_are_off_until_turned_on`.
10. The installed binary from a fresh folder outside the checkout:
    `the_installed_lsc_runs_from_a_fresh_folder_outside_the_checkout`. It
    installs the compiler `lsc_test_compiler::path()` names, and runs
    `lsc run` with it.
11. The token: `the_token_goes_only_to_the_forge_and_never_on_a_command_line`
    reads every process's arguments and environment while curl runs.
12. The explicit project upgrade, `lsc pin upgrade`, in
    `tests/lsc_pin_upgrade.rs`. It shares the fake forge of
    `tests/lsc_update/forge.rs`. The validation is the fake lsc's
    `validate` mode: it writes the `LSC` it sees to a file, prints three
    lines, and exits 0 or 1.
    1. Each pin shape upgrades, and the printed lines name each line that
       changes: `each_pin_shape_upgrades_and_prints_the_lines_that_change`.
       It keeps the pin's mode, comments and `[vendored]` table.
    2. A validation that exits 1 keeps the pin's bytes, inode and mtime,
       and `current`, and prints the exit code and the last lines:
       `a_failed_validation_keeps_the_pin_and_current`.
    3. A validation that passes sees `LSC` = `versions/<commit>/lsc`, and
       runs with no shell: `a_passing_validation_sees_the_new_lsc_in_the_pin_folder`.
       It also covers `--to`, and a pin that names the release already.
    4. No `validate` line is refused, and `--no-validate` upgrades:
       `a_pin_with_no_validate_line_is_refused_unless_no_validate`.
    5. `--dry-run` writes nothing, to the pin or the root:
       `a_dry_run_writes_nothing`.
    6. A sha256 no asset has, an ambiguous one, a target the new release
       lacks or marks unavailable, and a bad asset hash are refused, and
       the pin is unchanged: `a_bad_hash_or_a_missing_target_is_refused`.
    7. `lsc update` never writes the pin: `project_pins_are_never_written`,
       item 8.
    8. The help and argument errors: `help_and_usage_name_the_command`.
    9. The pin reader's unit tests, as they were in the Rust lsc's
       `src/update/pin.rs` (deleted with it; compiler/lsc/pin.lsc has no
       unit test file of its own):
       `the_three_shapes_parse_and_keep_every_other_byte` and
       `pins_lsc_cannot_read_are_refused`.
    10. A root, `versions/` or `staging/` that group or others may write, a
        changed kept binary, a hash list that disagrees with the manifest,
        and a pinned manifest for another commit are refused, and nothing
        runs; a stray `staging/` folder is cleared:
        `a_writable_root_a_kept_folder_and_a_hash_list_that_disagrees_are_refused`.
    11. A running `lsc update`, a symlinked pin and a pin that the
        validation edits are refused, and the pin keeps its bytes:
        `a_running_update_a_symlinked_pin_and_an_edited_pin_are_refused`.
    12. An `lsc update` during the validation leaves the validated binary
        in place:
        `an_update_during_the_validation_leaves_the_validated_binary_in_place`.

13. Signatures ("Signed manifests"). lsc carries the release keys, whose
    private halves never leave KMS, so the fake forge's `lsc` names an
    empty key list in `LSC_UPDATE_RELEASE_KEYS` and trusts no key, as
    every lsc built before the first; a test of signatures names a list
    of throwaway keys instead. `an_lsc_with_its_own_release_keys_requires_a_signature`
    removes the variable: lsc's own keys refuse an unsigned release and
    another key's signature, and a throwaway key under the release key's
    name, beside the recovery key's line, installs. In
    `tests/compiler_lsc_update.rs`,
    `the_release_keys_are_the_kms_release_and_recovery_keys` holds
    `compiler/lsc/release-keys` and lsc's built-in copy to the three keys and their
    fingerprints, which `ssh-keygen -l` prints.

14. Release assets on S3 ("Release assets on S3"), with a fake aws CLI
    that the test writes as a `/bin/sh` script and names in
    `LSC_UPDATE_AWS`. The fake checks the selected environment variables
    and the three credential-provider disable settings; it does not
    parse aws configuration or resolve credentials. The tests:
    `s3_hit_installs_with_no_forge_download` (no asset-host
    download; the words aws gets; no AWS key or AWS_PROFILE in its
    environment), `s3_miss_falls_back_to_the_forge` (the loud line,
    without aws's message), `wrong_s3_bytes_fall_back_to_the_forge`,
    `no_aws_or_no_profile_falls_back_at_once` (aws never runs; then the
    profile read from `$HOME/.aws/config` with no `AWS_CONFIG_FILE`, a
    real host's path), `the_aws_config_preflight_takes_a_supported_subset`
    (the plain head, an empty `AWS_CONFIG_FILE` and the path aws gets;
    a profile with no helper or another credential source, quoted and
    `profileX` heads, a bare CR, U+00A0 indentation, and `$HOME` and `~`
    config paths all miss before aws runs),
    `an_s3_miss_leaves_no_file_for_the_forge_download`,
    `an_s3_hit_still_takes_the_header_version_and_smoke_checks` and
    `s3_is_off_for_another_forge_and_with_off`.
    `compiler/lsc/update_s3.test.lsc` holds the miss kind of each real
    aws CLI v2 error line, the aws child's environment, the reader
    section's parsing and its allowed keys, the config path, bucket
    names, the source file's reading and the asset-URL reading, and the
    bucket `updateConfig` picks for the recorded forge,
    another forge, `off` and a named bucket.
15. The semver ("Which lsc runs", items 2 and 3):
    `a_release_that_prints_its_semver_beside_its_commit_installs` (a fake
    release printing `lsc 0.1.0 (<commit>)` passes `--dry-run`, the
    staging check and the after-switch check) and
    `lsc_version_names_the_semver_of_the_manifest_beside_it`.
    `compiler/lscinstall/tests/manifest.test.lsc` reads `lsc version`'s
    line (`semverLineBeside`) through a real install layout (`bin/lsc` ->
    `../current/lsc` -> `versions/<commit>/lsc`): its own commit's
    manifest, another commit's lsc, one over the size limit, one with no
    semver, none at all and an lsc path that doesn't resolve; and through
    the prefix layout (a plain `<prefix>/bin/lsc` with
    `<prefix>/lib/lsc/lsc-<8>/manifest.json`): none in either place, its
    own commit's manifest, through a link to it from elsewhere, another
    commit's lsc, another commit's manifest in the folder, one over the
    size limit, one with no semver, and one beside the binary winning or,
    with no semver, falling through. `checks.test.lsc` holds the forms the
    update check accepts and refuses.

The release bot's `test_e2e_*.lsc` test the release side ("Who writes
the files"): the real `lsc update` reads the files the release bot wrote
on main, from a fake forge (a fake forge under the release bot's testdata)
that answers from the test's git repository. Its `lsc update` names an
empty key list in `LSC_UPDATE_RELEASE_KEYS` too, unless a test names
another, since nothing there can sign for lsc's own keys.

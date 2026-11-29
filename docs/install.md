# Installing lsc

Releases are on the project's forge, on its releases page, and `lsc update`
installs them (docs/update.md).

1. Each release is tagged `lsc-<first 8 hex of the commit>` and holds
   `lsc-<target>`, `lsc-install-<target>`, `manifest-<target>.json`
   and `SHA256SUMS`.
2. The release bot makes one for each main commit
   that CI tests green, and records each asset's sha256 on main, in
   the release hash files, where `lsc update` trusts them.
3. The promoted pointer, a file on main whose last line is the promoted
   release's tag, names the release `lsc update` installs.
4. A box with no lsc yet gets one by stage 0 ("A box with no lsc",
   below).

`lsc` ships as one binary per target, built by the repository's release tool.
Since R-day it is lsc2, the self-hosted compiler, built by the release
before it. The Rust lsc's
build, `lsc-release <commit> --out <dir>`, which ran cargo, went with the
Rust lsc: it builds nothing and says what to run instead.
lsc-release-follower, which published the GitHub releases of Oct 2026
from the Mac, is gone too, and so, since Nov 15 2026, is lsc-release's
manual publish route (`publish`, `publish-github`, `promote` and
`promote-github`): the release bot publishes releases.
Pins are by commit and sha256, not by a semver tag.

## How a release is staged

1. `lsc-release lsc2 <commit> --out <dir> --seed <file> --ci-record <file>
   [--targets <t>[,<t>]] [--pin <file>] --asset lsc` stages a release's
   binaries (the release tool's header, "lsc2"; the release
   bot's `stageSwitched` runs it):
   1. `<commit>` must be an ancestor of `origin/main` (`git merge-base
      --is-ancestor`; `LSC_RELEASE_MAIN_REF` names another ref).
   2. `--ci-record` is CI's record of the commit, which must be a
      main-lane success: of the commit itself, or of a later commit of
      main whose changes since it are all release files (the release
      bot's own commits).
   3. The seed is the lsc release that the commit's
      bootstrap pin file names (or `--pin`'s), its asset for
      this machine; its sha256 must be the pin's for this host, or
      nothing is built.
   4. In a clean `git worktree` of the commit, the seed builds stage 1,
      stage 1 writes lsc's files for the commit (`--write-home --commit
      <commit>`) and builds stage 2 with them (`--home`), and stage 2
      builds stage 3, which must be stage 2 byte for byte. Each other
      target of `--targets` is built by stage 1 and again by this host's
      stage 2, and the two must match. Every stage builds with
      `LSC_BUILD_CACHE=off`.
   5. The same chain runs again in a second worktree whose path is
      longer, and each target's stage 2 must be the first's, byte for
      byte. This is what lets a consumer check a release by building it
      ("Rebuilding a release binary", below).
   6. Stage 2 ships as `lsc-<target>`, never stripped. This host's is
      smoke tested: `--version` must print `lsc <commit>`, it must build
      and run `examples/fib.lsc`, and a `#!/usr/bin/env -S lsc run`
      script must run.
   7. `lsc-<target>`, `manifest-<target>.json` for each target that built,
      `SHA256SUMS` and `unbuilt` (a line `<target>: <why>` for each
      target of `--targets` that did not build or match) are written to
      a folder beside `--out`, then renamed to it, so `--out` (new or
      empty) holds all of it or nothing. This host's target failing
      stages nothing.
   Without `--asset lsc` the assets are `lsc2-<target>`, as the
   `lsc2-<8 hex>` releases that shipped beside each Rust release until
   R-day were.
2. The release bot publishes what is staged: it uploads the assets to the
   forge and takes the release from there. lsc-release itself uploads nothing:
   its manual `publish` route, which uploaded with a forge token file
   outside the bot, was removed on Nov 15 2026, and its words now say so.
3. There is no semver-bump logic yet: the version a staged binary reports
   is the commit itself. `lsc --version` of a staged `lsc-<target>` prints
   `lsc <commit>`, and `manifest-<target>.json`'s `version` field is the
   commit too.
   1. `manifest` refuses a `manifest-<target>.json` whose `version` is not
      its `commit`.
   2. `lsc-release manifest <dir> --tree <tree> --record <text> --builder
      <text> --out <file>`, the network-free step the release bot runs
      once every target is staged,
      also refuses a staged `lsc-<target>` that does not hold its commit's
      40 hex bytes: one that carries no lsc files for its commit, whose
      `--version` prints `lsc 0.1.0`. It reads the bytes rather than
      running the binary, since it may run where a target's binary
      cannot. It names the target and the command that stages it, and
      writes nothing. It writes the release manifest that `lsc update`
      reads and prints the release's hash-list lines.

## What a staged target holds

1. `lsc-<target>`: lsc2's stage 2, not stripped.
2. `manifest-<target>.json`:
   `{"target","asset","sha256","bytes","commit","version","compiler","carries_home","reproduced","stages","smoke","seed"}`.
   1. `version` is the commit (no semver bump yet).
   2. `commit` is the commit `lsc-release` built.
   3. `compiler` is `"lsc2"`, so the release manifest gives lsc2's
      `needs` (no clang).
   4. `carries_home` is whether the binary carries lsc's files; every
      release's does.
   5. `reproduced` is `true`: the second worktree's build was the same
      bytes. `stages` says that stage 2 was stage 3.
   6. `smoke` says which smoke tests ran, and where: only this host's
      target runs where it was built.
   7. `seed` is the release that built stage 1, its commit, the host
      target of its asset and that asset's sha256.
   A release from before R-day holds the Rust lsc, stripped, and its
   manifest has `toolchain` (rustc, cargo, cc, strip and the OS) in place
   of `compiler`, `stages` and `seed`; this file before R-day says what
   each field meant.
3. `SHA256SUMS`: `sha256sum` format, one line for each `lsc-<target>` and
   each `manifest-<target>.json`.

## How to verify a staged binary

1. Check the hash: `shasum -a 256 -c SHA256SUMS` in the `--out` directory.
2. Check `manifest.json`'s `commit` against the commit you expect.

## Building for another machine, a Mac included

`lsc build` builds for any of its native targets on any host, as Go
does: no Mac, no Xcode, no macOS SDK, no linker and no `codesign`.
An arm64-macos program's ad-hoc signature names it for its `-o` file, as
Apple's ld64 does, so two builds under different file names differ in
that name alone; build under the same name, in two folders, to compare.

```
lsc build --target arm64-macos main.lsc -o out/mytool    # Apple-silicon macOS
lsc build --target arm64-linux main.lsc -o out/mytool    # arm64 Linux
lsc build --target x86_64-linux main.lsc -o out/mytool   # x86_64 Linux
```

1. The names are lsc's: `arm64-macos`, `arm64-linux` and
   `x86_64-linux`. Rust's and Go's names for them, such as
   `aarch64-apple-darwin` or `darwin/arm64`, are an error that gives
   lsc's name.
2. An `arm64-macos` program is a thin arm64 Mach-O that lsc's own
   writer links (compiler/macho) and signs ad hoc, as Apple's ld64 does
   (`adhoc,linker-signed`), under its output file's name. macOS runs it
   as it is; it makes raw system calls, so it needs no SDK. Build it to
   the name it is installed under (`-o <dir>/<installed name>`): the
   name is in its signature (item 6 of "Rebuilding a release binary").
3. Copy it to the Mac by rsync, scp or `lsc update`'s routes, not a
   browser: a download a browser marks is killed ("A Mac binary you
   fetched yourself").
4. A build that fails with an error `lsc fix` can repair runs that fix,
   as a native build does: `lsc fix` takes a native `--target` as
   native, since its edits are the same for every native target.
5. A program built for `arm64-macos` on Linux has the same bytes as one
   built on a Mac by the same lsc under the same name (item 6 of
   "Rebuilding a release binary").

So a Mac's program builds on a Linux build host; a Mac is needed only
to run it.

## A Mac binary you fetched yourself

macOS on arm64 kills (`Killed: 9`, exit 137) an ad-hoc-signed program
that carries the `com.apple.quarantine` attribute, before it prints
anything. Browsers, Mail, AirDrop and other apps ask macOS to set it
on what they download; curl, `lsc update`, lsc-install and stage 0 don't. It also kills a
program written into while a copy of it runs. Both were shown on
a macOS CI host (macOS 27.2) on Nov 25 2026, the first for lsc-b5e53b34's and
lsc-dfd60a3d's `lsc-aarch64-apple-darwin` alike; re-signing it ad hoc
(`codesign -s - -f`) with the attribute still set doesn't help. The
release's signature is not at fault (`codesign --verify --strict`
passes). `lsc update` and lsc-install install each lsc
by one rename and set no attribute, so they meet neither.

So for an lsc (or any of our Mac programs) you download by hand:

1. Check its sha256 against the release's
   (`shasum -a 256 <file>`; the asset's `sha256` in
   the release's manifest on main, the file that the lsc-install tool's
   README, "Running stage 0", step 2, names). A checked hash from
   our forge stands in for Gatekeeper's check, which never passes an
   ad-hoc signature. From a checkout of main you trust, one line does it
   and prints `<file>: OK`:

   ```
   echo "$(grep -A3 '"asset": "lsc-aarch64-apple-darwin"' \
     <manifest-file> | grep -o '[0-9a-f]\{64\}')  <file>" \
     | shasum -a 256 -c
   ```
2. Only then, and only on that file: `xattr -d com.apple.quarantine
   <file>` (it says "No such xattr" when there is none, which is fine).
3. Install by rename, never by copying over the old file: copy it to a
   new name in the same folder, `chmod 755` it, then `mv` it over the
   old one (`cp <file> ~/.local/bin/lsc.new && chmod 755
   ~/.local/bin/lsc.new && mv ~/.local/bin/lsc.new ~/.local/bin/lsc`).

Already hit: `xattr -d com.apple.quarantine <path>` and run it again;
if that finds no attribute, put the file in place again by rename.

## Building an lsc that a pin accepts

Since the Rust lsc was deleted (docs/upgrading/next/the-rust-lsc-is-gone.md),
lsc is lsc2 and builds itself; the cargo steps elsewhere in this file
describe the releases made before then.

1. A pin names a commit, and a consumer checks the compiler by its
   `lsc --version` line: a downstream project's `version_output = "lsc <commit>"`,
   and `lsc update`'s check after an install. lsc prints `lsc <commit>`
   only when it carries lsc's files for that commit: stage 1 wrote them
   with `--write-home --commit <commit>` and stage 2 was built with
   `--home` (compiler/lsc2/home_file.lsc).
2. A stage built without `--home` prints `lsc 0.1.0`, which no pin
   accepts.
3. Every release path builds that way: the release tool's lsc2
   chain, from the seed the bootstrap pin file names, with stage 2
   building stage 3 byte for byte, and `lsc-release manifest` refuses an
   asset that does not print its commit.
4. To build one by hand, from a clean checkout of the commit, with the
   seed (the pinned release's asset for this machine):

   ```
   LSC_BUILD_CACHE=off <seed> build compiler/lsc2 -o stage1
   ./stage1 --write-home --commit $(git rev-parse HEAD) -o home
   LSC_BUILD_CACHE=off ./stage1 build --home home --embedded-units required --target <target> compiler/lsc2 -o lsc
   ./lsc --version     # lsc <the commit>
   ```

   Set `--commit` only to the commit the source is: a pin trusts the
   line. Give `--target` (such as `x86_64-linux`) and `--embedded-units
   required` as the release chain does (the release tool's
   `stageWords`): `--write-home` writes `home.units` beside `home`, the
   runtime units checked, and the build carries them, or fails where they
   are missing or differ from its own check, never giving other bytes.
5. To check a release asset's sha256, or a pin's `lsc_sha256`, by building
   the commit yourself: "Rebuilding a release binary", below.
6. What a project must change when it moves to a new compiler is in the
   upgrade notes: docs/upgrading/2026-11.md.

## Rebuilding a release binary

A release's `lsc-<target>` is reproducible: `lsc-release lsc2` builds it
twice, in two worktrees at paths of different lengths, and stages nothing
whose two builds differ (its manifest says `"reproduced": true`). Built
from the same commit, for the same target, from the same seed, it has the
same bytes in any directory. So a consumer, or a consumer's CI, can check
a release asset or a pin's `lsc_sha256` by building the commit as the
release chain does (the release tool's `buildChain` and `stageWords`):

```
mkdir <empty dir> && git -C <clone> archive <commit> | tar -x -C <empty dir>
cd <empty dir>
# <seed>: the asset for this machine of the release that
# the bootstrap pin file names, with the pin's sha256 for it
env -i HOME="$HOME" PATH=/usr/bin:/bin LSC_BUILD_CACHE=off <seed> build compiler/lsc2 -o stage1
env -i HOME="$HOME" PATH=/usr/bin:/bin LSC_BUILD_CACHE=off ./stage1 --write-home --commit <commit> -o home
env -i HOME="$HOME" PATH=/usr/bin:/bin LSC_BUILD_CACHE=off \
  ./stage1 build --home home --embedded-units required --target <word> compiler/lsc2 -o lsc-<target>
shasum -a 256 lsc-<target>     # the release's sha256 for <target>
```

1. `<word>` is lsc2's name for the target: `x86_64-linux`,
   `arm64-linux` or `arm64-macos` for `x86_64-unknown-linux-gnu`,
   `aarch64-unknown-linux-gnu` and `aarch64-apple-darwin`. Stage 1 builds
   every target on any of them, so the Mac asset can be checked on Linux.
2. The seed must be the one the release's `manifest-<target>.json` names
   in `seed`: another seed's stage 1 may build other bytes.
3. `LSC_BUILD_CACHE=off` builds from the sources alone, as the release
   does: no cached executable or module reaches the binary.
4. Nothing is stripped: the release ships stage 2 as it was built.
5. A release from before R-day is the Rust lsc, built with cargo and
   stripped, and is rebuilt with the cargo recipe this section gave then
   (`git log -p -- docs/install.md`); its manifest's `toolchain` names
   what it needs.
6. Any program, not only lsc, built for `x86_64-linux`, `arm64-linux` or
   `arm64-macos`, has the same bytes from any folder, with the same lsc
   (tests/compiler_lsc2_driver.rs,
   `a_program_has_the_same_bytes_from_any_folder_under_one_name`). An
   `arm64-macos` program is signed under its output file's name (the part of `-o`
   after its last `/`, as Apple's ld64 names it), so two builds of it
   match only under one name: compare them built to the name it is
   installed under (`-o <dir>/<installed name>`). An lsc built with
   `--home`, as a release is, is always signed as `lsc`; one built
   without it, such as stage 1, is signed under its file's name.

## A box with no lsc

A laptop or a box with no lsc on it runs stage 0,
`stage0.sh` from the lsc-install tool: one
POSIX sh file that fetches the release's `lsc-install`, checks it
against the sha256 you give it, and runs it with the rest of the
arguments. It needs only what macOS and Ubuntu ship:
`/bin/sh`, `/usr/bin/curl`, `/usr/bin/sha256sum` (`/sbin/sha256sum` on
macOS), and the base `mktemp`, `cat`, `find`, `chmod` and `rm`.
`lsc-install` then installs one exact pin, in `lsc update`'s layout
(the lsc-install tool's README), so `lsc update` takes over from there.

In the public copy, stage 0 has no published pin yet: a public release
flow will publish one, as `lsc update` gets its own feed (docs/update.md).
Inside the repository, the steps to run it, with the files that hold the
pin, are in the lsc-install tool's README ("Running stage 0").

What a run proves: the installer's bytes are the pinned ones (stage 0's
check), and lsc's are the pinned manifest's (lsc-install's). Until S6,
lsc-install checks no release's signature, so a pin you read from a
checkout is only as good as that checkout; every install prints a
`trust:` line saying so. `lsc-install --follow` refuses until then.

## Building lsc2 from the public copy

The public copy builds lsc2 the way the repository does: with Bazel, from
a seed lsc of the release that `release-hashes/bootstrap.pin` names
(`bazel build //:lsc2 //:lsc2_reproduced`, BUILD.bazel). The pin holds the
release's name and the sha256 of its `lsc` for each target, and the build
takes a seed only if its sha256 is the pin's for the machine
(bazel/lsc_seed_repo.bzl).

1. Set `LSC_BAZEL_SEED` to the path of an `lsc` of that release.
2. Run `bazel build //:lsc2 //:lsc2_reproduced`. Stage 2 builds stage 3,
   and the build fails unless the two are the same bytes.

There is no public download of a release yet. So today a public reader
can't get a seed that matches the pin, and can't build lsc2 from the
public copy alone. A public release flow will publish one.

## How to roll back

1. Pin an earlier commit and its sha256 instead.
2. Roll back by pinning an earlier release's commit and sha256: the
   release bot never moves a published release's tag, and deletes a full
   release only on purpose.

## Pin branches

A pin that names a commit not on main lives on a branch `pin/<name>` in
the forge, such as the pin branch for a downstream app's
`lightscript.pin`. The forge's `pin/**` rule keeps the
pinned commit reachable: only two designated maintainers
may push, a push must fast-forward, and the branch cannot be deleted.
On Oct 11, deleting a scratch `pin/probe-20261011` was refused
("protected from deletion"); force-push is off in the rule as
The forge lead set it. Retire a pin branch by asking
the forge lead, once no pin names it.

## What must be on the machine

1. For `lsc check`, `fmt`, `fix`, `ir`, `caps` and `diagnostics`: nothing.
   1. The LLVM IR runtime and the JS runtime are compiled into the binary
      (`include_str!` in `src/runtime.rs` and `src/jsgen/entry.rs`).
2. For `lsc build` and `lsc run` (native, the default): `clang` 16 or later.
   On x86_64, lsc refuses a clang older than 19, other than Apple's: clang
   18's x86_64 backend turns a rotate compared with its own input into a
   compare of two bytes (LLVM issue 108722), so a program can print a wrong
   answer. An arm64 image (`--target aarch64-none`) still
   links with clang 16 or later.
   1. `lsc` writes LLVM IR and runs `clang -O2 -pthread <file>.ll -lm`.
   2. `CC` overrides the clang binary.
   3. Without `CC`, on x86_64, where `clang` is older than 19, lsc runs the
      newest of `clang-19` to `clang-30` on PATH. Ubuntu 24.04 installs
      `clang-19` beside clang 18 (`apt install clang-19`) and leaves `clang`
      on 18.
   4. On macOS, the Xcode Command Line Tools provide it. lsc does not hold
      Apple's clang to the floor of 19: Apple numbers its versions apart
      from LLVM's. So on an Intel Mac, whose Apple clang may rest on an LLVM
      older than 19, a program can still print the wrong answer. lsc's macOS
      runs are on an arm64 Mac.
   5. `LSC_CLANG_JOBS=<n>` or `auto` (half the cores) caps the links of
      this user that run clang at once on the machine (src/clang_slots.rs).
      1. Each link holds a `flock` on one of the files
         `$TMPDIR/lsc-clang-slots-<uid>/slot-<i>`, or under `/tmp` when
         `TMPDIR` is unset, empty or relative. A killed lsc frees its slot.
      2. A link that waits `LSC_CLANG_WAIT_SECS` seconds (600 by default)
         warns and runs clang without a slot.
      3. Unset, there is no cap. lsc2, which runs no clang, ignores
         `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS`; `lsc run` and
         `lsc test` say so in one warning line on standard error (N35).
         Nothing replaces them: lsc2 shares no slots between processes,
         so nothing waits for one. Within one lsc2 process,
         `LSC_CPU_WORKERS` sets the runtime's CPU workers
         (docs/reference.md), and `LSC_CHECK_JOBS` the checker's jobs
         (compiler/lsc2/check_cache.lsc, `checkJobs`). This
         repository's `cargo test` leaves the clang variables unset;
        on a small machine, run the Rust lsc's tests with
         `LSC_CLANG_JOBS=auto`.
      4. On Linux x86_64, a link of IR of 8 MiB or more, such as lsc2's,
         splits it into 16 parts with `llvm-split` and links them with
         ThinLTO, up to 16 clang at once. It holds up to 16
         slots, and runs as many clang at once as it holds. With one slot,
         it links one module. Without `llvm-split` (Debian and Ubuntu
         package `llvm-<n>`, beside `clang-<n>`) or clang's LTO plugin, it
         warns once and links one module.
3. For `lsc run --target node`: `node` 22.18 or later on the 22 line, or
   24.2 or later.
   1. `lsc build --target node` writes `.mjs` and needs no node.
4. For `lsc pkg`: `curl` for registry fetches, `ssh-keygen` for signing
   and verification, and `/usr/bin/diff` for comparing versions.
5. The Linux binary links glibc dynamically. It needs a glibc at least as
   new as that of the machine that built it: a CI host, where `bb-cargo`
   builds the `x86_64-unknown-linux-gnu` target from a Mac, or the Linux
   x86_64 machine that ran `lsc-release`.

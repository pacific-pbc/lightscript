---
kind: new
fix: none
pr: 857
---

# Faster builds (Toolchain 8 to 11, Runtime 2)

From `lsc/land-build-speed`, a build-speed batch (built on 97eb94d0 as
`lsc/fw-build-speed`). It answers build-speed problems project Q
reported (Nov 2): four under toolchain and builds, one under runtime
and performance. No program's meaning changes
and no source needs a change, so `lsc fix` has nothing to do; what
changes is how a native build is made, its bytes, and where its time
goes. docs/build-speed.md has the times.

1. `lsc build` uses the `lsc run` cache (Toolchain 9). A build of a
   program that an earlier build made, with the same sources, flags and
   lsc, compiles nothing: it copies the kept program to the output. It
   shares `lsc run`'s entry where the run warns of no node gaps (a
   `// targets: native` line, or `LSC_NODE_GAPS=off`). A one-file edit of
   a large program compiles only what it changed (item 3). What a
   consumer may see:
   1. The output is written as a copy under a temporary name beside it
      (`.<name>.lsc-<pid>`), then renamed into place, mode 0755 whatever
      the umask. A hard link to the old output keeps the old program; a
      running output is never changed in place.
   2. With `LSC_RUN_CACHE_LOG=1`, `lsc build` prints
      `lsc build: cache hit`, `cache miss` or `cache off` on standard
      error, as `lsc run` does. A script that sets it and reads a build's
      standard error sees these lines.
   3. Historical, the Rust lsc's: a hit needed no clang, and the key did
      not name clang's version, so after a clang upgrade
      `~/.cache/lsc/run/` had to be deleted. lsc2 runs no clang, so its
      entries depend on the sources, the flags and lsc only
      (docs/script-mode.md, "Limits").
   4. In a build sandbox that should write nothing outside it, set
      `LSC_RUN_CACHE=off`. With no `HOME` and no `XDG_CACHE_HOME`, as
      under Bazel's strict action environment, the cache is off already.
   5. Runtime 2's CLI tests, which `proc.start` an `lsc build` of
      project Q's main program, copy the kept program after the first run.
2. A build's bytes no longer depend on the `-o` name (Toolchain 8). lsc
   links every native program as `program` in a directory of its own,
   then writes it to the output: macOS signed the program under its file
   name, and the Linux symbol table named the `.ll` file beside it.
   1. Who sees it: anyone who checks a release binary's sha256 by a
      rebuild. The rebuild now matches under any name.
      On macOS, lsc2 signs a program under its file name again, as
      Apple's linker does (docs/upgrading/next/a-macos-program-is-signed-under-its-file-name.md),
      so there it matches under the same file name, in any folder; lsc's
      own release binary still matches under any name.
   2. Every native binary's bytes differ from the 2026-11 release's for
      the same source (items 2 and 3 change them), so a hash
      recorded with the release's lsc does not match a build with this
      one. Rebuild and record it again when the pin moves.
3. Historical, the Rust lsc's; lsc2 splits no link and keeps no part cache,
   and reuses each unchanged module's lowering and link from
   `~/.cache/lsc/build/` instead (item 6). With the Rust lsc, a program
   whose IR is 1 MiB or more links split (Toolchain 9): compaction names
   each renamed global and type by a hash of what it names, code generation
   names each helper by its function, and the module is cut into 4 to 32
   parts by a hash of each function's name. Each part compiles in its own
   clang, at once, and is kept in `~/.cache/lsc/run/objects/`, so a rebuild
   after an edit compiles only the parts whose text changed: the edited
   function's, and, where it is small, each part that holds a copy of it to
   inline. The same holds for `--dev` and release builds.
   1. Who sees it: programs as large as project Q's main
      program (24 MB of IR, 32 parts), its messages program
      (3 MB, 16 parts) and lsc2 (58 MB, 32 parts). Every program in
      tests/programs is under 1 MiB and links one module as before.
   2. The IR that `lsc ir` prints names globals differently: a renamed
      global is four letters and a `.` (`@aBcD.`), and a renamed type is
      three letters. A tool that reads `lsc ir` output by name sees new
      names, never C names, as before.
   3. A large program can run a little slower. clang no longer sees the
      whole program at once: each part holds copies of the small functions
      it calls in other parts, to inline, but no more. lsc2 checking itself
      took 39.3 s on a Linux build host, against 35.2 s to 35.8 s linked as before
      (llvm-split and ThinLTO): 10% to 12% more. A program under 1 MiB of
      IR is unchanged.
      docs/build-speed.md, "Decisions", item 3, has the choice and its
      alternatives.
4. The run cache's size limit (Toolchain 10). The Rust lsc kept a tenth of
   the free disk, from 1 GiB to 8 GiB; lsc2 then kept 1 GiB. Now lsc2 keeps
   8 GiB in `~/.cache/lsc/run/` per cache home until it reads the free
   disk, and `LSC_RUN_CACHE_MAX_BYTES` still sets it; the build cache,
   `~/.cache/lsc/build/`, keeps 1 GiB (the new default is its own entry,
   docs/upgrading/next/the-run-cache-keeps-8-gib.md). With
   `LSC_RUN_CACHE_LOG=1`, a prune of the run cache that evicts a kept
   program prints one line (one that removes only manifests, orphaned
   lock files or stale `.build-` folders prints none): how many
   programs, how many MiB, how long unused, and the limit and where it came
   from. Delete `~/.cache/lsc/run/` to get the space back.
5. New: `lsc sources <source>... [--dep <name>=<dir>]...` (Toolchain 11)
   prints each file on disk that a build reads, one per line as
   `<sha256>  <path>`, in path order: the format of `sha256sum`, so
   `lsc sources app/main.lsc | sha256sum -c` checks them. It lists every
   source file of every module the program imports, each `package.lsc`
   and the `package.lock` of a manifest build, and the package's
   `catalog-read-overrides.toml`. The packages lsc carries are not on
   disk and not listed: lsc's own hash pins them. A test-binary cache or
   a Bazel rule can key on this list and lsc's hash, in place of
   resolving imports itself (project Q's test runner's `graph.lsc`).
6. lsc2, the self-hosted lsc, keeps both caches: programs of `lsc run` and
   `lsc test` in `~/.cache/lsc/run/` (8 GiB, item 4) and `lsc build`'s
   executables, with each module's check, lowering and link, in
   `~/.cache/lsc/build/` (1 GiB, `LSC_BUILD_CACHE_MAX_BYTES`), and it
   prints `lsc sources` (item 5). It writes its own executables with no
   clang, so item 3 has no counterpart there. Item 2 holds there for the
   output's folder: its ELF writer names no file, but it signs an arm64
   macOS program under its file name, so there the bytes depend on that
   name. docs/upgrading/next/a-macos-program-is-signed-under-its-file-name.md
   has the details.

# Script mode: a `#!` line and a cached `lsc run`

New scripts and tools are LightScript first, with no new sh
or bash (Oct 5 2026). A port ships as one `.lsc` file and a
test, with no shell launcher to build and cache the binary.

```
#!/usr/bin/env -S lsc run
fn main[args, log]():
  for a in args.list():
    print(a)
```

`chmod +x hello.lsc`, then `./hello.lsc a b` prints `a` and `b`.

## The `#!` line

1. Line 1 of the program's first file may be a `#!` line. The lexer skips it.
2. A `#!` anywhere else is a parse error at that position:
   `` a `#!` line is allowed only as line 1 of the program's first file ``.
   1. That covers line 1 of a second file named on the command line, and of
      an imported module's file: neither is the program's line 1.
3. `lsc fmt` keeps the line unchanged, with one blank line after it when the
   source had one.
4. Diagnostics keep their line numbers: the header is line 1.

## The embedded `lib/` packages

lsc-embed-stdlib: a script outside this repository can `import lsc/jsonpath`
and the other packages under `lib/` with no `--dep` flag and no
`package.lsc`, since lsc carries `lib/` in its own binary.

1. A release lsc carries the `.lsc` sources of each `lib/<package>/`
   that compiler/lsc/carried.lsc and its shards under
   compiler/lsc/carried_shards/ list, packed into its binary by
   compiler/lsc/home_file.lsc; an lsc built in a checkout without
   `--home` reads the same files from its home folder. They leave out
   `package.lsc`, `package.lock`, `tests/` and `harness/` (the programs
   that only a test runs). The packages, which
   tools/docs-packages.lsc writes here from lib/, are:
   <!-- docs-packages: list -->
   `bigint`, `browser`, `catalog_server`, `catalog_web`, `crdt`, `css`,
   `csv`, `done`, `flags`, `git`, `gzip`, `hold`, `html`, `http`,
   `https`, `icons`, `ids`, `jobs`, `json`, `jsonpath`, `jsonschema`,
   `log`, `migrate`, `notedb`, `oslog`, `ot`, `outbox`,
   `outbox_durable`, `page`, `path`, `pin`, `plist`, `push`, `regex`,
   `retry`, `scrub`, `search`, `sha1`, `sha256`, `sourcelines`,
   `sqlite`, `sqlite_disk`, `sqlite_reader`, `sqlite_registry`, `sse`,
   `store`, `svc`, `sync`, `testing`, `time`, `tls`, `tls_client`,
   `tls_roots`, `toml`, `tzdata`, `ui`, `url`, `utf8`, `wasm`, `web`,
   `websocket`, `which`, `yaml` and `zoneinfo`.
   <!-- /docs-packages: list -->
   1. tests/compiler_lsc_n7.rs fails while compiler/lsc/carried.lsc or
      compiler/lsc/carried_shards/ is stale, and writes them again from
      these files with `LSC_WRITE_CARRIED=1`, so a package added under
      `lib/` is carried once those files are written again.
2. `import a/b` (P0) resolves, in order:
   1. the directory `a/b` under the importing module's package root;
   2. else the module `b` of a dependency `a` given with `--dep a=dir`, or,
      with `package.lsc` (P1), declared there;
   3. else, only for `a` = `lsc`, and only when nothing above already names
      `lsc`, the matching package lsc carries in its own binary.
3. An explicit `--dep lsc=dir` or a manifest dependency named `lsc` wins
   over the embedded packages; so does a local `lsc/` directory beside the
   sources, through step 2.1 above. On `--target dom`, though, only the
   carried `lsc/page` is `lsc/page`: one from such a folder is refused.
4. A typo under the embedded library names what lsc actually carries. For
   a script whose `#!` line is line 1 and `import lsc/nosuch` line 2,
   naming every package under `lib/`:
   <!-- docs-packages: error -->
   `` typo.lsc:2:1: error: `import lsc/nosuch` names no module: lsc carries bigint, browser, catalog_server, catalog_web, crdt, css, csv, done, flags, git, gzip, hold, html, http, https, icons, ids, jobs, json, jsonpath, jsonschema, log, migrate, notedb, oslog, ot, outbox, outbox_durable, page, path, pin, plist, push, regex, retry, scrub, search, sha1, sha256, sourcelines, sqlite, sqlite_disk, sqlite_reader, sqlite_registry, sse, store, svc, sync, testing, time, tls, tls_client, tls_roots, toml, tzdata, ui, url, utf8, wasm, web, websocket, which, yaml, zoneinfo ``
   <!-- /docs-packages: error -->
   A package lsc
   removed names what replaced it instead: `import lsc/base64` says
   "lsc removed lsc/base64, since base64 is built in", with each
   replacement (src/retired.rs).
5. The embedded files count in the `lsc run` cache key like any other
   module (see "The build cache", below): a program that imports a
   different one, or an lsc binary built from a changed `lib/`, is a
   different build.
6. A `package.lsc`-based (P1) build gets the implicit `lsc` dependency
   too, per package, unless its manifest names a dependency named `lsc`,
   or its folder holds an `lsc/` folder. A registry row whose `pkg` is
   `lsc/<x>` takes the place of the embedded `lsc/<x>` in that package:
   `import lsc/<x>` names the row, whatever its name (reference.md, "A
   package outside lib/", item 3).
7. The embedded packages are the ones this lsc binary was built with, and
   carry no version. After an lsc upgrade, a script compiles against the
   new `lib/` with no notice. To pin a version, use a `package.lsc` build
   with a dependency.
8. Known limit, until the compiler fix: a root module that declares a
   top-level function named like a conversion mode (`truncate`,
   `saturate`, `nearest`, `round`, `floor` or `ceil`) breaks an embedded
   package that uses that mode, such as jsonpath's
   `.to(int, truncate, saturate)`. The error is
   `` `truncate` is not defined in module `lsc/jsonpath`: it belongs to the root module ``.
   Rename the function.

## Arguments

1. The kernel runs `./hello.lsc a b` as `lsc run ./hello.lsc a b`.
2. When the first source that `lsc run` is given starts with `#!`, it is a
   script:
   1. the script is the only source;
   2. every argument after it goes to the program unchanged, `--`, `--dep`,
      `--target` and names of `.lsc` files included.
3. `lsc run`'s own flags go before the script, in the header or on the
   command line: `#!/usr/bin/env -S lsc run --dep http=../http`. A dev
   script says so there: `#!/usr/bin/env -S lsc run --dev`.
   So do the heap and stack budgets:
   `#!/usr/bin/env -S lsc run --memory 256_mib --stack 32_mib`.
4. A script needs no `.lsc` extension: an installed tool can be named
   `git-lock-check`.
5. Any other `lsc run` call splits its arguments as before (M10).
6. `--memory` and `--stack` (Oct 12 2026):
   1. `lsc run` takes each one once, before the first source, as
      `lsc build` takes them. Native heaps grow on demand by default; an
      explicit `--memory` sets a fixed cap. Hosted task stacks also grow on
      demand; `--stack` selects a separate finite cap. Size parsing and
      checks are `lsc build`'s.
   2. After a source, both are the program's own arguments, as `--dev` is.
      So no program's arguments change meaning.
   3. Before, `lsc run` always built with the defaults. A `--memory` after
      the source went to the program, and a program that outgrew 64 MiB
      could not get more through `lsc run`.
7. A flag and its value can be one word: `--dep=name=dir`,
   `--target=node`, `--memory=64_mib`, `--stack=16_mib` and
   `--test-gpu-max-length=n`. (`--opt-level` went with clang: lsc refuses
   it, item 8.)
   1. `--dep=` splits at its first `=` only: `--dep=json=lib/json` is the
      dependency `json` in `lib/json`.
   2. A tool that refuses a bare `name=dir` word, such as the benchmark
      runner's shell, passes the one-word form.
   3. `lsc run` takes the one-word form before its first source, so a
      header such as `#!/usr/bin/env -S lsc run --memory=256_mib` works. From
      the first source on, a word such as `--memory=2_mib` is the program's.
   4. The other commands take it anywhere, as they take the two words.
8. `--timings` follows item 6's rule: lsc's before the
   first source, the program's after it. It prints `lsc timing: <phase>
   <ms> ms` lines on stderr: for `run`, `build` (or `parse`, on a hit) and
   `run`; for `build`, `load`, `cache`, then on a miss `parse`,
   `typecheck`, `prepare`, `instantiate`, `bind`, `units`, `lower`,
   `encode`, `link` and `store`, and last `build`; with the cache off or unusable, no
   `cache` or `store` (compiler/lsc/timings.lsc). Historical:
   the Rust lsc also took `--opt-level 0|1|2`, clang's optimization level;
   lsc runs no clang and refuses it (docs/upgrading).

## The build cache

1. `lsc run` keeps each native build in
   `${XDG_CACHE_HOME:-$HOME/.cache}/lsc/run/`. `lsc build` and `lsc test`
   use the same cache (a downstream project's friction log, Toolchain 9,
   Nov 2 2026): a build of a program that an earlier build made compiles
   nothing. `lsc test` of a program test (`main` and no `it` blocks)
   and `lsc run --dev` of it share entries; a test with `it` blocks is a
   `--tests` build, which `lsc run` does not make. A native
   `lsc run` keeps its node-gap warnings with its entry, so `lsc build`,
   which gives none, shares `lsc run`'s entry only where the run gives
   none either: a `// targets: native` line, or `LSC_NODE_GAPS=off`.
   `lsc build` keeps its executables in a cache of its own,
   `lsc/build/` beside `lsc/run/`, with the runtime units' ops and each
   module's check, lowering and link that a later build reuses
   (compiler/lsc/build_cache.lsc); a build takes a run's kept program
   where the two key alike, and a run a build's. Its limit is item 9.1's.
   1. An `XDG_CACHE_HOME` that is not an absolute path is ignored.
   2. With no `HOME` and no `XDG_CACHE_HOME`, `lsc run` builds in a temporary
      directory, as before.
   3. `lsc build` writes the kept program to its output, hit or miss: a
      copy under a temporary name beside the output (`.<name>.lsc-<pid>`),
      mode 0755, renamed into place. So a running output is never changed
      in place, and a link to the old output keeps the old program.
   4. lsc writes native code itself, with no linker (Toolchain 8). It
      keeps the program the cache holds unnamed, and signs a macOS program
      for its output's file name as it writes it, as Apple's linker does
      (compiler/lsc/home_file.lsc, `signedFor`): there the same file
      name, in any folder, gives the same bytes, and lsc's own release
      binaries do not depend on that name. With the same sources, compiler
      and build options, compare hashes using the same `-o` base name as the
      other build, not a name it was renamed to later: build with the final
      installed name when comparing hashes only if it was built under that
      name too. On Linux the output's name changes no byte.
2. The key is the sha256 of length-prefixed fields (compiler/lsc/run.lsc,
   `runKey`):
   1. lsc's own identity (compiler/lsc/build_cache.lsc, `ownBuildIdentity`):
      for a release lsc, the semantic digest its build wrote into it, the
      sha256 of its sources' and carried files' tokens without plain
      comments or spacing within a line, with each carried file's line
      numbers and its checked runtime units' entry list, so a reinstall,
      a release of the same code, or an edit to a comment of lsc's own
      sources keeps every entry; with `LSC_CACHE_IDENTITY=code`, or for
      a release with no semantic digest, the sha256 of its code and of the
      files it carries (`ownIdentity`); for an lsc built in a checkout, its file's real
      path, device, inode, size and modification time, so the same binary
      at another path, or installed again, is another entry;
   2. the host target, and how lsc reads the runtime units (`carried` for
      a release lsc, else each unit file's identity);
   3. dev, prod or a test build, so `lsc run --dev` and
      `lsc run` are two entries;
   4. whether node-gap warnings are on (`LSC_NODE_GAPS`), the memory and
      stack budgets, whether the sources are `linked` or `one file`, each
      `--stamp`, each `--grant`, the read-overrides list beside
      the program and each `--dep`; the cut, lowering and verify switches
      in force (compiler/lsc/run.lsc, `runSwitchWords`: `LSC_REUSE_VALUES=off`
      and the other lowering switches, the reached-only cut's words, and
      each verify mode, such as `LSC_CHECK_OWNERS=verify`, which CI sets
      when unset), each only where it applies;
   5. with packages, each package manifest's package, path, name and
      capabilities, and each of its `Dep`s' name, grant and place,
      so a change of a grant alone
      is a miss;
   6. historical: the Rust lsc's key also held the opt level and `CC`,
      clang's settings; lsc runs no clang, and its key holds neither;
   7. the name and text of every source file, and the package, path,
      dependencies and text of every module. A file's name is the one an
      error trace gives it, from the program's folder, so `./a.lsc` and `/home/me/a.lsc` run from
      `/home/me` share one entry, as do two checkouts of the same sources.
      A file outside the program's folder is keyed by its name from the
      repository's root that holds it (by its absolute real path when it
      is outside that root; with no `.git` above, from the deepest folder
      that holds the program's folder and every file beside it). Three cases key a name as it
      was given: a program whose code or strings name `callerLocation` (a
      comment that names it doesn't count), and a test
      build (a program with `describe` or `it` blocks), since each prints
      its places as written; and a program of packages (package.lsc),
      whose key holds each manifest's path as written, since a warning
      names it, though its executable is the same for any spelling.
3. A hit skips the compile and the link. (lsc never needs a C compiler.)
   1. The package rules and the lock (P1, P2) are still checked on a hit,
      since they read files that are not in the key.
   2. The warnings of the build are kept with it, one set for each way the
      sources were written, since a warning names its file as written, and
      print again on each hit. Under `lsc run`, a hit under a new
      spelling of a program with warnings runs the check once for its
      own set, keeps it, and prints it; it builds nothing. `lsc test` and
      `lsc build` under a new spelling build again. `lsc test` then keeps
      only its own set, so a warned program test that `lsc test` runs by
      two spellings in turn builds on each switch; `lsc build` keeps its
      executable in its own build cache; its run-cache lookup renews
      metadata and can overwrite a concurrently added warning set.
   3. A hit of a run of one source, file or folder, also skips
      the load: no source is read, parsed or hashed
      (compiler/lsc/run_manifest.lsc). Each run
      that finds or builds its entry keeps a manifest beside it,
      `<name>.manifest`, named by a sha256 of the key's fields that no
      source gives (lsc itself, the folder of its runtime files, the
      flags, the budgets, the cut, lowering and verify switches
      `runSwitchWords` gives, the source as given and the working
      directory), and sealed, as each entry's meta file is, by
      `<name>.manifest.id`, a symbolic link whose target is the unpadded
      base64url of the sha256 of its bytes: a manifest whose bytes are not the ones lsc wrote is
      none (`manifestKey`).
      It lists what can change the load, as it was right after the load,
      with nothing changed since 2 s before it: the source and the
      read-overrides list beside it; unless `LSC_HAND_JSON=off`, the
      lsc-baselines.txt of each folder the hand-json gate's walk looks
      at, there or not, and each `.git` on that walk, from each of the
      program's files' folder up to the baseline's root
      (`manifestBaselineFiles`), so an edited baseline, or a nearer one
      added, is a stale manifest; the runtime files' folder; each
      `.git` from the program's folder up to the first that is there,
      whether it is there; and, for a
      program that imports, or a folder, its packages (the root folder's,
      each `--dep`'s and each deps.lsc names) and, of each, the folders
      the load looks at: the package's own folder, each folder the load
      read a module from, and each folder on the way down to one.
      A name in any other folder cannot change the load, so it neither
      slows a hit nor makes one miss. For each folder it keeps every name
      in it, with the kind of each, a folder's device and inode, and, for
      a `.lsc` file, package.lock or read-overrides list, its whole state:
      kind, mode, owner, size, modification time in ns, device and inode.
      A link keeps what it leads to as well, a link to such a file or to
      a folder its real path too, as do the source and each folder the
      walk starts from; a link that leads where it cannot be read, as
      through a loop of links, keeps no manifest. So a new module, `lsc/`
      folder or deps.lsc on a module's path, a file put in another's
      place, a folder or link that now leads elsewhere, a dependency that
      deps.lsc now finds elsewhere, and a link that led nowhere and now
      leads to a file or where it cannot be read all show.
   4. A run stats those files, lists those folders and finds the packages
      again and, where each is the same, runs the entry the manifest names:
      a cached Claude hook of 1.6 MB took 1.96 s on a build host, of which 1.9 s
      was the load, and now takes 10 to 13 ms (Nov 10). Any change loads
      the sources and keys them as before.
   5. A file that changed within 2 s before the load keeps no manifest
      (git's "racy" rule): a second edit in the same tick of a coarse clock
      could keep the first one's state. What the manifest lists is read
      right after the load and again after that; then the manifest's name
      is taken again and the load runs again and must key the same; then what
      the manifest lists is read a third time. It is kept only where each
      is what the run had, and no folder that holds what it lists changed
      from 2 s before the load until the end. So a file, link or folder
      moved into another's place during the load, and moved back, which
      keeps each one's own time, still keeps no manifest. The next run that
      loads keeps one once the change is older. Only a run that keeps a
      manifest loads twice.
   6. A hit opens each `.lsc` file the manifest lists in a folder the load
      read a source from (a module's folder; not the folder of a lone
      program's own file, which its own line covers, nor the runtime
      files), and each package.lock, deps.lsc, package.lsc and
      read-overrides list it lists, as the load would read it,
      and compares with whether the run that kept the manifest could, as
      it asked right after its load and twice more after it; the
      manifest's name holds whether lsc can read its own file,
      which carries the `lsc` library: a group, an access list or a sandbox
      such as Landlock can take away the right to read a file and change
      neither its time nor its mode.
   7. The change the states cannot see is an edit that keeps the file's
      inode, mode and size to the byte and puts its modification time back
      to the ns. Such a run runs the program kept before the edit
      (docs/upgrading/next/a-cached-lsc-run-checks-its-files-by-their-state.md).
      Nor can a run that keeps a manifest see files swapped and swapped
      back in step with its own reads and loads, each change between two
      of them, which takes a hand at least as deliberate.
      `LSC_RUN_CACHE=verify` loads and keys the sources on every run too,
      and fails a run whose manifest named another entry.
   8. A program of packages (package.lsc), several sources, a run under
      `--os-sandbox` or with `--target node`, a manifest of more
      than 16 MiB
      (`manifestMaxBytes`, 4 MiB before Nov 22 2026; about 240,000 `.lsc`
      names in one listed folder), a read-overrides list beside the
      source, and a
      program of the `lsc` library run by an lsc that reads that library
      from its home rather than carrying it (a stage built without
      `--home`) keep no manifest, and load their sources on each hit as
      before.
4. Each named program in an entry is two files and a seal:
   1. `<key>/<name>`, the program, mode 0700, in a folder of its own named
      by the key, mode 0700;
   2. `<key>.<name>.meta`, the program's size, inode, modification time and
      status change time and the warnings, a set for each way the sources were written (at most
      8), mode 0600, sealed by `<key>.<name>.meta.id` (a symbolic link
      whose target is the unpadded base64url of its sha256). Keeping one
      meta file and seal per `<name>` lets two distinct run names under one
      cache key hit without invalidating each other's meta.

   The program's file has the program's name, so `ps`, `top` and Activity
   Monitor show it, since an OS names a process after its executable's
   file (and macOS has no reliable way to rename one that runs):
   1. The name is the first source's last part as written, without
      `.lsc`: `lsc run review.lsc` runs as `review`, and a script
      `tools/deploy` as `deploy`.
   2. A `main.lsc`, a script or folder named `main`, takes the name of the
      folder that holds it: `tools/builder/main.lsc` runs as `builder`.
   3. Where the path as written has no such part, as `.` or a `main.lsc`
      with no folder, its real path's.
   4. Each character outside A-Z, a-z, 0-9, `.`, `_` and `-` becomes `_`,
      and it keeps the first 32 (macOS shows 32 in Activity Monitor;
      Linux's `/proc/<pid>/comm`, which `ps` and `top` show, keeps 15).
      `program` where none is left.
   5. Two programs whose sources key the same, as two copies of one
      `main.lsc` in folders of different names, share one kept program,
      which runs under the name the first run gave it.
   6. `lsc test` keeps its test programs the same way, under the test
      file's or folder's name, so a program test and `lsc run --dev` of the
      same file still share one entry. With the cache off, `lsc run` runs
      its build as `named/<name>` in the build's temporary folder, and a
      build the cache can't keep as `named/<name>` in its
      `.build-<pid>-<time>` folder (item 5), so each has the name too;
      `lsc test` with the cache off still runs each test as `program`
      there. `lsc run --target node` sets node's `process.title` to the
      name, which Linux shows as the process's name and command line; on
      macOS, whether Activity Monitor shows it is not yet checked.
   7. `lsc run` starts the program as its child (item 8), so a process list
      shows `lsc` too, as the program's parent.
5. A build links in a fresh `.build-<pid>-<time>` directory inside the cache,
   then renames the program into its key's folder and its `.meta` file into
   place. A reader never sees half a file.
6. A hit needs the program, its meta file and its seal, owned by this user, and the program's size,
   inode, modification time and status change time to match the `.meta`
   file (the status change time, which a write, chmod, link or unlink
   through any name sets, is taken after the program's rename). A truncated
   program, a missing or cut `.meta` file, or a wrong mode rebuilds the
   entry. The size limit counts the files in each key's folder, and an
   evicted entry's folder goes whole.
7. The directory is private.
   1. `lsc/` and `lsc/run/` are created with mode 0700.
   2. Each must be a directory, not a symlink, owned by this user. A wider
      mode is corrected to 0700.
   3. Otherwise `lsc run` prints `lsc run: building without the cache: ...`
      and builds in a temporary directory.
8. lsc starts the program as a child, as before. The child inherits lsc's
   standard input, output and error, and its exit status is lsc's.
   1. A program that dies by a signal makes `lsc run` exit 1, on both
      targets, as before (from review; tests/golden_node.rs).
      So lsc waits for the child, and does not replace itself with it.
   2. While the child runs, lsc forwards SIGTERM, SIGINT and SIGHUP to it,
      so a cron or launchd job stopped with SIGTERM to lsc leaves no orphan.
      The child dies by the signal, or handles it with `signals` (M13), and
      lsc then exits as above.
   3. A terminal sends SIGINT (Ctrl-C) and SIGHUP to its whole foreground
      process group, the child included. When lsc is in that group, it does
      not forward those two, so the child receives each one once.
   4. A signal that lsc was started with ignored, such as SIGHUP under
      `nohup`, stays ignored for lsc and the child.
   5. `lsc run --target node` forwards the same way to `node`.
9. After a build, the entries used least recently are removed until the
   cache is under its limit (Toolchain 10). A build walks the whole cache
   to do so only when a walk is due (item 10.3 for the run cache): the
   build cache keeps its own `lsc/build/.prune-ledger`, and holds at most
   its limit and a sixteenth between walks, beyond what builds storing at
   the same moment add. `lsc check`'s store is gated the same way.
   1. The run cache's limit (`lsc/run/`) is `LSC_RUN_CACHE_MAX_BYTES` when
      set, else 8 GiB, for each cache home (`XDG_CACHE_HOME`), not each
      user. The build cache (`lsc/build/`, item 1) keeps its own limit:
      `LSC_BUILD_CACHE_MAX_BYTES`, else `LSC_RUN_CACHE_MAX_BYTES`, else
      1 GiB. The Rust lsc's was a tenth of the disk space free to the cache
      (`statvfs`), counting the bytes the cache holds as free, from 1 GiB
      to 8 GiB. lsc reads no free disk yet, so it takes the top of that
      range until it does (compiler/lsc/run.lsc, `runCacheLimit`). Its
      limit was 1 GiB until this change, which evicted a build host's kept
      hook within about 90 seconds and turned a host's cache over every
      6 minutes.
   2. lsc keeps no part cache. An `objects/` folder the Rust lsc's part
      cache (item 13) keeps counts toward the run cache's limit: each of
      this user's regular files there counts, each `<key>.o` goes in its
      turn by its last use, oldest first, with the program folders, while
      the cache is past its limit, and a `.write-` file a day old is
      removed (compiler/lsc/cache.lsc, `runObjectsScan`). The
      initial open of `objects/` rejects a symlink, so an `objects/` that
      is a link is passed over. Metadata checks and deletions use the held
      directory, never a path. If its listing fails, fallback enumeration
      resolves the current path and may follow a replacement symlink. A
      name there that is not UTF-8 is passed over and not counted; one
      with a literal U+FFFD, which is valid UTF-8, counts. Kept or leased
      programs, files the prune may not remove and failed removals can
      leave the cache above its limit.
   3. A leftover build at the cache's top, a file or folder whose name
      starts with `.build-`, is removed once it is a day old, and a
      `.build-renew-` file once it is a minute old. Nothing inside other
      folders is removed this way, but for the build cache's `outputs/`
      (item 9.5).
   4. A kept program is leased from its check until it exits. `lsc run` and `lsc test` take a
      shared flock(2) of `<key>.lock`, an empty file beside the entry,
      before they check it; `lsc run` holds it until its program has
      exited, as a program may run its own binary again by its path, and
      `lsc test` until the test ends. A prune removes an entry only under
      that lock, taken exclusive with no wait, so it leaves one a run
      holds, whose bytes still count, and removes the lock file with its
      entry. So while many kept programs run, the cache can sit over its
      limit until they end. The lease is `lsc run`'s, not the program's:
      where lsc is killed with SIGKILL, or the program daemonizes and its
      first process exits, the program runs on unleased, and a prune can
      remove its file again. A lease that can't be taken is a miss,
      never an error or a wait. Where the lock file can't be opened other
      than for a missing folder, as in a run cache that can't be written,
      the run takes no lease and checks and starts the entry as lsc did
      before leases. A kept program that is gone when it is to start
      anyway, as an older lsc's prune, which takes no lock, can leave it,
      is built again once; a second loss fails with "the kept program ...
      was removed before it started".
   5. The build cache's `outputs/` holds a record for each file
      `lsc build -o` wrote, which says that file still holds an entry's
      bytes, so a hit need not write it again, and each record's seal,
      `<record>.id`. Each walk of the build cache prunes it too
      (compiler/lsc/cache.lsc, `outputsPrune`). A record goes with its
      seal where it names no entry the cache or its read layer
      (`LSC_BUILD_CACHE_READ`, whose hits record their outputs here) holds,
      where its seal is not that of its bytes, or where no build has
      written it for a day (or it is dated more than a minute ahead, as a
      clock set back leaves it). A seal whose record is gone and a
      `.build-` file there a day old go too. A record under a minute old
      stays. A build finds a removed record current only once its entry
      is stored again, so a removed record costs at most one write of its
      output, at that output's next build, which records it again. These
      files count toward no limit. A walk removes at most 4096 records,
      so a large backlog goes over several walks rather than slowing one
      build. `outputs/` is opened once and each name is read and removed
      in the folder held; an `outputs` that is a symbolic link is passed
      over.
10. Environment:
    1. `LSC_RUN_CACHE=off` turns the cache off. `LSC_RUN_CACHE=verify`
       keeps it on, and loads and keys the sources even where a manifest
       names the entry (item 3.7). The build's own caches' modes,
       `LSC_LOWER_CACHE`, `LSC_LINK_CACHE`, `LSC_CHECK_CACHE`,
       `LSC_ENCODE_CACHE`, `LSC_SOURCES_CACHE` (the tree cache),
       `LSC_CODEC_TREE` (the codecs' kept tree), `LSC_LINK_CODECS` (the kept
       link of the json codecs) and `LSC_CHECK_END_KEPT`
       (the check end's kept facts; each `off`, `verify` or `on`), and
       `LSC_LOWER_RELOCATE` (`off` or `on`), `LSC_LOWER_INSTANCES_IN_G`
       (`off` or `on`), `LSC_LOWER_TYPES` (`names` or `ids`),
       `LSC_LOWER_INSTANCE_RUNS` (`off` or `on`), `LSC_LOWER_KEY` (`slot`
       or `reach`), `LSC_REFUSAL_SCANS` (`fast`, `old` or `verify`),
       `LSC_KEEP_FACTS_STATIC` (`off` or `on`, which
       leaves the run cache on, since it changes no output),
       `LSC_TREE_MOVE` (`tasks`, `serial` or `verify`, where `serial`
       leaves the run cache on, since it changes no output) and
       `LSC_KEY_PRESENCE` (`on`, `off` or `verify`, which leaves the run
       cache on in every mode, since it changes no output; unset is
       `verify` in CI and on our own runners, and an explicit `on` stays
       `on` there, so set `on` only to measure the shipped mode), are read
       before any hit, by `lsc run` and `lsc test`: any other value is
       refused, as `lsc build` refuses it, and `off` or `verify` (for
       `LSC_TREE_MOVE`, only `verify`; for
       `LSC_ENCODE_CACHE`, only `verify`, since an encode with the cache
       off gives the same bytes; for `LSC_LOWER_RELOCATE`, `off`; for
       `LSC_LOWER_INSTANCES_IN_G`, `on`; for `LSC_LOWER_TYPES`, `ids`; for
       `LSC_LOWER_INSTANCE_RUNS`, `off`; for `LSC_LOWER_KEY`, `slot`; for
       `LSC_REFUSAL_SCANS`, `old` or `verify`)
       turns the run cache off for that
       run, so it builds,
       honouring the mode, and logs `cache off: LSC_LINK_CACHE=off` (or
       the variable and mode it was).
    2. `LSC_RUN_CACHE_LOG=1` prints `lsc run: cache hit`, `cache miss` or
       `cache off` to standard error (`lsc build: ...` for a build); a miss
       says why where it is not a plain one: `cache miss: the entry's lease
       could not be taken` or `cache miss: the kept program <path> was
       removed before it started` (item 9.4), and a run that takes no lease
       says `no lease: cannot open the entry's lock file (<why>), so the
       entry is checked and run without one`. `lsc test` prints the last
       two, of a test's kept program, as `lsc test: ...`.
       `LSC_RUN_CACHE_LOG=2` prints those, and what the manifest
       did: `lsc run: manifest hit`, `manifest stale: <why>`, `manifest
       kept` or `no manifest kept: <why>`. The tests read this line, not
       timings. It also prints one line for each prune of the run cache
       (`lsc/run/`) that evicts a kept program or an object (the build
       cache's prunes print none, and a prune that removes only manifests,
       orphaned lock files or stale `.build-` folders prints nothing), as
       `lsc run: evicted 3 programs and 0 objects (412 MiB, each unused for
       2 days or more); the cache holds 8191 MiB of its 8192 MiB limit
       (LSC_RUN_CACHE_MAX_BYTES)`. lsc keeps no part cache, but an
       installed Rust lsc keeps one in the same folder, `lsc/run/objects/`
       (item 13); that lsc printed a line for each split link. The limit is for
       the folder as a whole: lsc's prune counts those objects with its
       own programs and removes them in their turn, oldest first, as the
       Rust lsc's did (where each lsc counted only its own half
       and a cache of an 8 GiB limit reached 15 GiB).
    3. `LSC_RUN_CACHE_MAX_BYTES` sets the run cache's size limit, and
       `LSC_BUILD_CACHE_MAX_BYTES` the build cache's (item 9.1). A store
       (a miss, or the end of `lsc test`) walks the whole run cache to
       prune it only when one is due: at the first store, once the stores
       since the last walk reach a sixteenth of the limit or number 4096,
       or at the first store 10 minutes after the last walk. The stores in
       between add their bytes to `lsc/run/.prune-ledger`. So the run
       cache holds at most its limit and a sixteenth, beyond what running
       programs' leases keep and what runs storing at the same moment
       add. A walk of a cache of about 199,000 entries took more than 20 s
       of system time on each miss (CI's main lanes, Nov 24 2026).
    4. `LSC_RUN_CACHE_WAIT_S` sets how long a miss waits for another run's
       build of the same program, 600 by default, 0 for no wait (item 14).
    5. `LSC_RUN_CACHE_READ=<dir>` adds a read-only run-cache layer laid out as
       `lsc/run/` is, read by `lsc run` and `lsc test` after the private cache
       misses (and when no private cache is available). It is used only where
       this user cannot write to it: `<dir>`'s real path and every ancestor up
       to `/` must be another user's with no group or other write (unless
       sticky); each entry folder (`<key>`), meta file (`<key>.<name>.meta`) and
       executable (`<key>/<name>`) must not be a symlink, must be another
       user's with no group or other write, and each executable must have
       neither setuid nor setgid bits and must be executable by others
       (`0o001`). Otherwise lsc prints one line,
       `lsc: LSC_RUN_CACHE_READ=<dir> is not used: <why>`, and continues
       without it; a bad entry is a miss, quiet by default and logged with its
       path and reason under `LSC_RUN_CACHE_LOG=1`. Matching binaries are
       executed directly from the layer with no writes, locks, leases, mtime
       touches, copies or prunes in it, and `LSC_RUN_CACHE_LOG=1` logs
       `cache hit from the read layer`. Because layer hits hold no lease, a
       published layer snapshot must stay in place until no run that opened it
       can still read it; if a layer binary disappears anyway before it starts,
       `lsc run` and `lsc test` (including `--file-times` and
       `// lsc test: parallel` runs) rebuild it once. `LSC_RUN_CACHE=off`,
       cache-disabling build modes, and `lsc run --os-sandbox` ignore
       `LSC_RUN_CACHE_READ`.
11. `lsc run --target node` is not cached: it compiles to JavaScript, which
    is fast, and runs `node` as before.
12. lsc keeps the runtime units' ops that a build lowered with the build
    cache, in `lsc/build/` (compiler/lsc/units_cache.lsc), under its limit
    (item 9.1); `LSC_BUILD_CACHE=off` builds without it. Historical, the
    Rust lsc's: it kept the units' IR in `lsc/units/`, with its own
    switches `LSC_UNIT_CACHE=off`, `LSC_UNIT_CACHE_LOG=1` and
    `LSC_UNIT_CACHE_MAX_BYTES`. lsc refuses `LSC_UNIT_CACHE`: `lsc run`
    and `lsc test` stop with an error that says to unset it.
13. Historical, the Rust lsc's: lsc writes its own executables, with no
    clang, splits no link and keeps no part cache; a rebuild after an edit
    reuses each unchanged module's lowering and link from `lsc/build/`
    instead (item 1). With the Rust lsc, a program whose IR was 1 MiB or
    more linked split (src/split.rs): each function goes to one of 4 to 32
    parts by a hash of its name, each part compiles in its own clang, at
    once, and each object is kept in `lsc/run/objects/`, named by the
    sha256 of clang's path and version, the flags, the part's file name and
    its text (src/part_cache.rs).
    1. A rebuild after an edit compiles only the parts whose text changed.
       Compaction names each renamed global and type by a hash of its old
       name, and code generation names each closure, task and service
       helper by its function and its count there, never by its place in
       the module, so an edit to one function leaves every other part's
       text as it was. Before, a one-character edit to a string changed
       the names in about 92% of a downstream app's functions.
    2. A link that fails with an object from the cache links again with
       every part compiled, so a damaged object costs a rebuild, never a
       failed or wrong program.
    3. The part count depends on the IR's size only, and the parts link in
       a fixed order, so the bytes do not depend on the host's cores,
       `LSC_CLANG_JOBS` or what the cache held.
    4. A module the splitter does not read (module-level assembly,
       metadata, aliases, comdats and the like) links as one module, as
       before.
    5. So that clang optimizes the parts about as it does one module:
       1. each part holds a copy, `available_externally`, of each
          `alwaysinline` function and each function of at most 64
          instructions that it calls in another part, for clang to inline
          there. An edit to such a function compiles its own part again and
          each part that copies it.
       2. An internal function that one other function alone names goes to
          that function's part, and stays internal there.
       3. With both, lsc checks itself in 39.3 s on a build host, against 35.2 s
          to 35.8 s linked by llvm-split and ThinLTO as before (10% to 12%
          more), and 93 s with neither.
    6. A module where a call to a function in another part would pass more
       than 512 bytes of stack past its arguments' size links as one module.
       A call passes a first-class aggregate one scalar to a register or an
       8-byte slot, so a `[12288 x i8]` by value takes 98,304 bytes; in one
       module clang can fold such a call to an internal function, and the
       bound that the stack check uses counts on it.
    7. docs/build-speed.md has the times.
14. Runs that miss on the same key at once build it once (compiler/lsc/cache.lsc,
    `cacheFlight`). A miss takes an exclusive flock(2) on `<key>.flight`
    in the run cache, then checks the entry again: the first run builds,
    and the others wait, then run the program it kept.
    1. A builder that dies, or that SIGTERM, SIGINT or SIGHUP stops, lets
       one waiter build, or every waiter where the key's last build under
       the flight failed. A build that keeps nothing lets every waiter
       build at once. A waiter that gets one of those signals stops at
       once, as a run in its build does.
    2. A run that has waited 3 s says `lsc run: waiting for another build
       of the same program (<n> s so far)` on standard error, and again
       every 30 s.
    3. A wait ends after `LSC_RUN_CACHE_WAIT_S` seconds, 600 by default, 0
       for none; then the run builds on its own.
    4. Ten concurrent cold runs of a downstream forge tool took 122.5
       CPU-s and 4.5 GB, against 724.2 CPU-s and 14.3 GB before.
    5. `lsc test` takes the same flight for each native test it builds
       (compiler/lsc/tester.lsc, `buildNativeTest`), so `lsc test`s of
       one test by one spelling build it once between them; a program
       test with warnings run by another spelling builds again (item
       3.2). A program test, a file with
       `main` and no `it` blocks, keys as `lsc run --dev` of the file
       does, so it shares that run's build too; a test file with `it`
       blocks keys as a test build (`--tests`), which no `lsc run`
       makes. Its lines begin `lsc test:`, and a stop while it waits ends
       the test by the signal.

## Limits

1. Historical, the Rust lsc's: its key did not include the C compiler's
   version or `PATH`, so after a clang upgrade an entry built by the old
   clang was still used, by `lsc build` too, until `~/.cache/lsc/run/` was
   deleted; its part cache's objects did name clang's path and version.
   lsc runs no clang and keeps no part cache (item 13), so its entries
   depend on the fields of item 2 only: the sources, the flags, the
   package manifests' capabilities and grants (item 2.5) and lsc's own
   identity (item 2.1): a release's semantic digest, or its code digest under
   `LSC_CACHE_IDENTITY=code` or where it has none, else its file's.
2. A `kill -INT` or `kill -HUP` sent to lsc's pid while lsc runs in a
   terminal's foreground is not forwarded: lsc cannot tell it from the
   terminal's own signal, which the program already received.
3. Under this repository's Rust tests (`cargo test`, `cargo nextest`),
   cargo sets `CARGO_PKG_NAME=lsc`, which the lsc they run inherits;
   there `lsc run` uses only an explicit `XDG_CACHE_HOME`, never
   `~/.cache` (compiler/lsc/cache.lsc), so tests write nothing to the
   user's cache. tests/script_mode.rs sets its own `XDG_CACHE_HOME`.
4. A cache shared by two machines reuses an entry only where every field
   of item 2 matches: the same inputs, and the same lsc identity (item
   2.1). For a release, that is the same semantic digest, which another
   release of the same code and carried files shares. For an lsc built in
   a checkout, it is the file's real path, device, inode, size and
   modification time: two independent installs normally differ in these,
   but nothing in the key names the machine, so a cloned filesystem can
   match and share entries.

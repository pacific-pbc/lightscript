# The pinned sqllogictest corpus

The corpus stays out of every git repository (1.12 GB). This file pins it, so the gated pass count always means the same files.

## The pin

1. Repository: SQLite's sqllogictest fossil, https://www.sqlite.org/sqllogictest
2. Check-in: `ab599cbdd0976a63c5cfc7755588f716a7621f27`, 2026-10-07 13:13:26 UTC, trunk, "Merge the 3.54.0 beta sources for testing" (drh). It was trunk's tip on Oct 11.
3. Files: the 622 files `test/**/*.test`, 1.1 GB.
4. Tree hash: `6f7da5b356247afb503625a7c3f29d832a6c8954f6e880fbe907459a689282b1`. This is the SHA-256 of the `sha256sum` listing (`<hash>  <path>` lines) of those 622 files, with their paths relative to the checkout root and sorted in byte order.
5. The check-in's own `src/sqlite3.c` is the 3.54.0 beta, not the release: its `SQLITE_SOURCE_ID` is `2026-10-07 10:41:59 d232720b7932c1cebe4cf5b1a1e9096889e1807844351390149dfeb2ea7fc304` (`src/sqlite3.h`:151), where the release is `be8d059e…` (README.md, "SQLite's release"). So a reference `sqllogictest` built at the pin as it stands runs the beta. slt's reference checks (the headers of `testdata/*.test`) build it with the release amalgamation in place of the bundled one.

## Licence

`COPYRIGHT.md` at the pinned check-in: "Copyright 2008 D. Richard Hipp". The author lets anyone redistribute or modify it, with no attribution required, under whichever of the GNU GPL, BSD, MIT or CC0 licences fits. The corpus is read at test time and never copied into a repository.

## The route, and why

1. The fossil tarball at `/sqllogictest/tarball/<check-in>/...` redirects to a login page: fossil gates tarballs behind sign-in, which is a robot check. We don't get around it.
2. So the route is the one sqllogictest's own page gives, `fossil clone`. The build host had no `fossil`, so it was built from the release source `fossil-src-2.23.tar.gz`, from https://fossil-scm.org/home/tarball/47362306a7dd7c6fc3cab77cebe5d25469b0a9448479d9718eb5c49c8337b29/fossil-src-2.23.tar.gz (sha256 `93700bc7be6ce5a67b9b48dde76ca661b3ee67def90aad0bd256ef2a0449b844`), with `./configure && make`. It is a development tool: it is never linked, shipped, or needed to build or test the product.
3. The steps, run on a build host on Oct 11:
   ```
   fossil clone https://www.sqlite.org/sqllogictest sqllogictest.fossil     # 145.7 MB received
   mkdir sqllogictest && cd sqllogictest
   fossil open ../sqllogictest.fossil ab599cbdd0976a63c5cfc7755588f716a7621f27
   find test -type f -name '*.test' | LC_ALL=C sort | xargs sha256sum | sha256sum
   ```
   The last line must print the tree hash above.
4. A second route, one file at a time and with no fossil, checked on a build host on Oct 11:
   1. `https://www.sqlite.org/sqllogictest/raw/ab599cbdd0976a63c5cfc7755588f716a7621f27` is the check-in's manifest (52,173 bytes, without sign-in). Its SHA1 is the check-in id itself, so it checks itself. Its `F <path> <sha1>` lines list the 622 `test/*.test` files.
   2. `https://www.sqlite.org/sqllogictest/raw/<path>?ci=ab599cbdd0976a63c5cfc7755588f716a7621f27` is one file. Each must have the SHA1 its `F` line gives: `test/select1.test` came back 257,999 bytes, SHA1 `8bf320a7c5bd74569cd228ccbc4ada475bc0b51e`, as the manifest says.
   3. With all 622 checked that way, the tree hash above must come out as it does for the clone. (Only `select1.test` has been fetched this way so far.)

## To do

1. `slt corpus verify <dir>`: the same tree hash, computed in LightScript with lightscript's `lib/sha256`, so checking the corpus needs no shell.

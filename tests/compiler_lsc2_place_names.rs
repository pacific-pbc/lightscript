//! Place names across modules (a review finding): lsc2 names a `for (a, b, c)` loop's hidden item
//! `$for<tag>_<L>_<C>` and a closure's tuple pattern `$arg<tag>_<L>_<C>`,
//! with `L` counted from the module's own first line and `<tag>` its
//! module's (modules.lsc, `moduleNameTag`). Two modules with the same
//! places at the same lines and columns then make different names, unless
//! their tags clash. A block's copy keeps the caller's names when the
//! inliner puts it beside the callee's own locals (inline.lsc).
//!
//! This program has `util.each`, a block function, and `util.gen`, a
//! generator. Each has such a loop and such a closure. `main` calls
//! `each` with a block, and loops over `gen` (which fuses it), with the
//! same places at the same line and column within `main.lsc`. The test
//! checks that such a program builds and prints the right values with the
//! build cache off and on; the module tags, which place_names.test.lsc
//! checks, are what keep the names apart.

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::PathBuf;
use std::process::Command;

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2;

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-place-names")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

// Lines 4 and 6 (the block's loop and closure) and 13 and 15 (the fused
// loop body's) hold the same places at the same columns as util.lsc's.
const MAIN: &str = "import util
fn main[log]():
  s = util.each(1): (v) =>
    for (a, b, c) in [(v, 1, 2)]:
      _ <= log.out(f'block item ${a.add(b, wrap).add(c, wrap)}')
    q = [(v, 3)].map(((x, y)) => x.mul(y, wrap))
    v.add(q.get(0) ?: 0, wrap)
  _ <= log.out(f'each ${s}')
  let sum = 0
  for g in util.gen(2):
    let inner = 0
    now inner = inner.add(g, wrap)
    for (a, b, c) in [(g, 1, 2)]:
      now inner = inner.add(a, wrap).add(b, wrap).add(c, wrap)
    q = [(g, 3)].map(((x, y)) => x.mul(y, wrap))
    now sum = sum.add(inner, wrap).add(q.get(0) ?: 0, wrap)
  _ <= log.out(f'gen ${sum}')
";

const UTIL: &str = "pub fn each(n: int, body: (int) -> int) -> int:
  let total = 0
  if n >= 0:
    for (a, b, c) in [(n, 1, 2)]:
      now total = total.add(body(a.add(b, wrap).add(c, wrap)), wrap)
    q = [(n, 3)].map(((x, y)) => x.mul(y, wrap))
    now total = total.add(q.get(0) ?: 0, wrap)
  total

pub fn gen(n: int) -> Seq<int>:
  let i = 0
  while i < n:
    for (a, b, c) in [(i, 1, 2)]:
      yield a.add(b, wrap).add(c, wrap)
    q = [(i, 3)].map(((x, y)) => x.mul(y, wrap))
    yield q.get(0) ?: 0
    now i = i.add(1, wrap)
";

/// `each(1)`: its loop calls the block with 1 + 1 + 2 = 4. The block
/// prints 4 + 1 + 2 = 7 and gives 4 + 4 * 3 = 16, and `each` adds 1 * 3:
/// 19. `gen(2)` yields 3, 0, 4, 3. For each `g`, the loop adds
/// g + (g + 3) + g * 3 = 5g + 3: 18 + 3 + 23 + 18 = 62.
const EXPECTED: &str = "block item 7\neach 19\ngen 62\n";

#[test]
fn two_modules_with_the_same_places_keep_their_locals_apart() {
    let directory = scratch("apart");
    std::fs::write(directory.join("main.lsc"), MAIN).unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), UTIL).unwrap();
    for cache in ["off", "on"] {
        let built = Command::new(lsc2())
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE", cache)
            .args(["build", "main.lsc", "-o", "out"])
            .checked_output();
        let err = String::from_utf8_lossy(&built.stderr);
        assert!(built.status.success(), "the build (cache {cache}) failed: {err}");
        let ran = Command::new(directory.join("out")).current_dir(&directory).checked_output();
        assert!(ran.status.success(), "the program (cache {cache}) failed");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), EXPECTED, "cache {cache}");
    }
}

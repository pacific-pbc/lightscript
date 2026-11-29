//! The programs tests/crypto_more.rs runs natively and
//! tests/node_crypto_more.rs runs on node (stdlib S2-16; docs/reference.md,
//! "Crypto"), each as its files and what it prints. The vectors of
//! tests/programs/crypto-*.lsc run on both targets through tests/golden.rs
//! and tests/golden_node.rs; these are the programs that need several
//! modules, or more time than a golden program should take.

#![allow(dead_code)]

/// Names a program used before S2-16 that it keeps beside the namespaces:
/// struct fields `hash` and `uuid`, a parameter, a `for` variable, a
/// closure's parameter and an `if ... :=` binding named `hkdf`, and locals
/// `hash` and `uuid` with methods called on them. A root `fn hash` and
/// another module's `pub fn hash` are built-in names now (the CEO's Q2),
/// so this is the program as `lsc fix` leaves `OWN_ITEMS`, with
/// `myHash`; a module named `uuid` and an import bound as `hmac`, which
/// `lsc fix` does not rename, are `ids` and `sha`.
pub const OWN_NAMES: &[(&str, &str)] = &[
    (
        "main.lsc",
        "import common
import ids
import lsc/sha256 as sha

struct Entry:
  hash: str
  uuid: int in 0..100

fn myHash(text: str) -> str:
  text + \"!\"

fn size(hkdf: str) -> int:
  hkdf.length()

fn maybe(n: int) -> str | null:
  if n > 0: return \"yes\"
  null

fn main[log]():
  _ <= log.out(myHash(\"a\"))
  _ <= log.out(common.myHash(\"b\"))
  _ <= log.out(common.uses())
  _ <= log.out(ids.make())
  _ <= log.out(sha.sha256Hex(\"abc\".bytes()).slice(0, 8) ?: \"\")
  _ <= log.out(size(\"four\"))
  e = Entry(hash: \"h1\", uuid: 7)
  _ <= log.out(e.hash.length().add(e.uuid, saturate))
  for hkdf in [\"a\", \"bb\"]:
    _ <= log.out(hkdf.length())
  lens = [\"x\", \"yyy\"].map(hkdf => hkdf.length())
  _ <= log.out(lens.length())
  if hkdf := maybe(1): _ <= log.out(hkdf.length())
",
    ),
    (
        "common/common.lsc",
        "pub fn myHash(text: str) -> str:
  text + \"?\"

fn finish(xs: List<int>) -> int:
  xs.length()

pub fn uses() -> int:
  let hash = 3
  now hash = hash.add(1, saturate)
  uuid = \"abcd\"
  [1, 2, 3].finish().add(hash, saturate).add(uuid.length(), saturate).add(uuid.bytes().length(), saturate)
",
    ),
    // A module beside the root module's `fn myHash` reaches the namespace.
    (
        "ids/ids.lsc",
        "pub fn make() -> str:\n  \"mine \" + (hash.sha256(\"x\".bytes()).finish().hex().slice(0, 4) ?: \"\")\n",
    ),
];

pub const OWN_NAMES_PRINT: &str = "a!\nb?\n15\nmine 2d71\nba7816bf\n4\n9\n1\n2\n2\n3\n";

/// `OWN_NAMES` as it was before Q2, with a root `fn hash` and another
/// module's `pub fn hash`: each is an error now, and `lsc fix` renames
/// them to `myHash`, which gives `OWN_NAMES`.
pub fn own_items() -> Vec<(&'static str, String)> {
    OWN_NAMES.iter().map(|(path, text)| (*path, text.replace("myHash", "hash"))).collect()
}

/// A hasher beside free functions named `update` and `finish`, called with
/// method syntax, in the root module and in another: each call keeps its
/// meaning, and the hasher's methods are its own. Beside them, a type of
/// its own with `Key`'s `hash` method.
pub const BESIDE: &[(&str, &str)] = &[
    (
        "main.lsc",
        "import work

struct Point:
  x: int

  fn hash(self, mut into: Hasher):
    now into.add(self.x)

  fn equals(self, other: Point) -> bool:
    self.x == other.x

fn finish(xs: List<int>) -> int:
  xs.length()

fn main[log]():
  mut h = hash.sha256()
  now h.update(\"ab\".bytes())
  _ <= log.out(h.finish().hex().slice(0, 8) ?: \"\")
  _ <= log.out([1, 2].finish())
  _ <= log.out(work.run())
  mut seen = Map<Point, int>()
  now seen[Point(x: 1)] = 2
  _ <= log.out(seen.get(Point(x: 1)) ?: 0)
",
    ),
    (
        "work/work.lsc",
        "fn update(xs: List<int>, n: int) -> int:
  xs.length().add(n, saturate)

fn finish(xs: List<int>) -> int:
  xs.length()

pub fn run() -> str:
  mut h = hash.sha512()
  now h.update(\"ab\".bytes())
  n = [1, 2, 3].update(4)
  m = [1].finish()
  d = h.finish().hex().slice(0, 8) ?: \"\"
  d + \" \" + n.text() + \" \" + m.text() + \" \" + hmac.sha256(\"k\".bytes(), \"m\".bytes()).length().text()
",
    ),
];

pub const BESIDE_PRINT: &str = "fb8e20fc\n2\n2d408a07 7 1 32\n2\n";

/// A million `a`s, fed in pieces of 1000 bytes, as FIPS 180-4's long
/// example: SHA-512's 64-bit arithmetic on 7,813 blocks.
pub const MILLION: &str = "fn main[log]():
  mut piece = Bytes.withCapacity(1000)
  let i = 0
  while i < 1000:
    now piece.push(97)
    now i = i + 1
  mut long = hash.sha512()
  mut short = hash.sha256()
  mut middle = hash.sha384()
  let k = 0
  while k < 1000:
    now long.update(piece)
    now short.update(piece)
    now middle.update(piece)
    now k = k + 1
  _ <= log.out(long.finish().hex())
  _ <= log.out(short.finish().hex())
  _ <= log.out(middle.finish().hex())
";

pub const MILLION_PRINT: &str = "e718483d0ce769644e2e42c7bc15b4638e1f98b13b2044285632a803afa973ebde0ff244877ea60a4cb0432ce577c31beb009c5c2c49aa2e4eadb217ad8cc09b\ncdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0\n9d0e1809716474cb086e834e310a4a1ced149e9c00f248527972cec5704c2a5b07b8b3dc38ecc4ebae97ddd87f3d8985\n";

/// SHA-256 of 0 to 300 bytes, each message a prefix of one run of bytes,
/// as the program `LENGTHS` prints them: one hex digest a line.
pub const LENGTHS: &str = "fn main[log]():
  mut data = Bytes.withCapacity(300)
  let i = 0
  while i < 300:
    now data.push((i * 7 + 3).to(uint8, wrap))
    now i = i + 1
  let n = 0
  while n <= 300:
    _ <= log.out(hash.sha256(data.slice(0, n) ?: data).finish().hex())
    now n = n + 1
";

/// The bytes `LENGTHS` hashes.
pub fn lengths_data() -> Vec<u8> {
    (0..300u32).map(|i| (i * 7 + 3) as u8).collect()
}

/// The hashes and HMACs at their edges, as `EDGES` and `LIBRARY` make
/// their bytes: byte `i` of `run(n, seed)` is `i * 7 + seed`, wrapped.
const RUN: &str = "fn run(n: int, seed: int) -> Bytes:
  mut out = Bytes.withCapacity(n)
  let i = 0
  while i < n:
    now out.push(i.mul(7, wrap).add(seed, wrap).to(uint8, wrap))
    now i = i + 1
  out
";

/// Every form the hashes take, which node hands to `node:crypto` where it
/// has it (compiler/lsc2/carried/jsgen-runtime-hash.js): one message across the padding's
/// edges, the 16 KiB a hasher holds before it folds, and 64 KiB; a
/// String's UTF-8 bytes; the same bytes in
/// pieces of each size, with digests along the way; copies before and
/// after a fold, each fed its own; `finish` twice; a hasher copied,
/// updated and finished again and again, which folds what it holds at its
/// second use; empty pieces; a buffer
/// changed after a hasher took it; a hasher in a struct, in a list,
/// through a `mut` parameter and in a union; HMAC with keys and messages
/// across their blocks' edges; `hmac.verify`; and HKDF.
pub fn edges() -> String {
    RUN.to_string()
        + "
struct Held:
  label: str
  h: hash.Sha512

fn feed(mut h: hash.Sha256, piece: Bytes, times: int):
  let i = 0
  while i < times:
    now h.update(piece)
    now i = i + 1

fn either(n: int in 0..100) -> hash.Sha256 | Bytes:
  if n > 0: return hash.sha256(run(n, 1))
  run(1, 2)

fn main[log]():
  for n in [0, 1, 55, 56, 57, 63, 64, 65, 111, 112, 113, 127, 128, 129, 1000, 16383, 16384, 16385, 65535, 65536, 65537, 200000]:
    b = run(n, 3)
    _ <= log.out(f'${n} ${hash.sha256(b).finish().hex()} ${hash.sha512(b).finish().hex()}')
  for text in [\"\", \"abc\", \"héllo ✓ 😀\"]:
    _ <= log.out(f'${hash.sha256(text.bytes()).finish().hex()} ${hmac.sha512(text.bytes(), text.bytes()).hex()}')
  total = run(300000, 5)
  for size in [1, 3, 63, 64, 65, 127, 128, 129, 1000, 4096, 65536, 70000, 300000]:
    mut short = hash.sha256()
    mut long = hash.sha512()
    let at = 0
    let k = 0
    mut along: List<str> = []
    while at < 300000:
      let end = at.add(size, saturate)
      if end > 300000: now end = 300000
      piece = total.slice(at, end) ?: Bytes.withCapacity(0)
      now short.update(piece)
      now long.update(piece)
      now at = end
      now k = k.add(1, saturate)
      if k == 15 or k == 16 or k == 17 or k == 33: now along.push(short.finish().hex().slice(0, 16) ?: \"\")
    _ <= log.out(f'${size} ${short.finish().hex()} ${long.finish().hex()} ${along.join(\",\")}')
  mut a = hash.sha256(\"ab\".bytes())
  b = a
  now a.update(\"c\".bytes())
  _ <= log.out(a.finish().hex())
  _ <= log.out(b.finish().hex())
  _ <= log.out(a.finish().hex())
  mut c = b
  now c.update(\"x\".bytes())
  _ <= log.out(c.finish().hex())
  _ <= log.out(b.finish().hex())
  mut d = hash.sha512()
  let i = 0
  while i < 40:
    now d.update(run(100, i))
    now i = i + 1
  mut e = d
  f = d
  now d.update(\"left\".bytes())
  now e.update(\"right\".bytes())
  _ <= log.out(d.finish().hex())
  _ <= log.out(e.finish().hex())
  _ <= log.out(f.finish().hex())
  now d.update(\"more\".bytes())
  _ <= log.out(d.finish().hex())
  mut g = hash.sha256()
  let j = 0
  while j < 50:
    now g.update(Bytes.withCapacity(0))
    now j = j + 1
  _ <= log.out(g.finish().hex())
  now g.update(\"abc\".bytes())
  _ <= log.out(g.finish().hex())
  mut buf = run(10, 9)
  mut h = hash.sha256(buf)
  now buf.push(1)
  now h.update(buf)
  now buf.clear()
  now buf.append(run(5, 4))
  now h.update(buf)
  _ <= log.out(h.finish().hex())
  mut held = Held(label: \"s\", h: hash.sha512())
  mut inner = held.h
  now inner.update(\"abc\".bytes())
  now held.h = inner
  _ <= log.out(held.label + \" \" + held.h.finish().hex())
  list = [hash.sha256(), hash.sha256(\"z\".bytes())]
  mut first = list[0]
  now first.update(\"q\".bytes())
  _ <= log.out(first.finish().hex())
  _ <= log.out(list[0].finish().hex())
  _ <= log.out(list[1].finish().hex())
  mut fed = hash.sha256()
  feed(mut fed, run(70, 1), 20)
  _ <= log.out(fed.finish().hex())
  mut base = hash.sha512(run(100, 1))
  now base.update(run(30, 2))
  mut tags: List<str> = []
  let r = 0
  while r < 4:
    mut copy = base
    now copy.update(run(r, 3))
    now tags.push(copy.finish().hex().slice(0, 16) ?: \"\")
    now tags.push(copy.finish().hex().slice(0, 16) ?: \"\")
    now copy.update(run(5, 4))
    now tags.push(copy.finish().hex().slice(0, 16) ?: \"\")
    now r = r + 1
  _ <= log.out(base.finish().hex() + \" \" + tags.join(\",\"))
  later = base
  now base.update(run(70000, 5))
  _ <= log.out(base.finish().hex() + \" \" + later.finish().hex())
  x = either(5)
  if x is hash.Sha256: _ <= log.out(\"hasher \" + x.finish().hex())
  y = either(0)
  if y is Bytes: _ <= log.out(\"bytes \" + y.hex())
  for kn in [0, 1, 31, 32, 63, 64, 65, 127, 128, 129, 200, 1000]:
    key = run(kn, 11)
    for mn in [0, 1, 64, 1000, 100000]:
      message = run(mn, 13)
      _ <= log.out(f'${kn} ${mn} ${hmac.sha256(key, message).hex()} ${hmac.sha512(key, message).hex()}')
    tag = hmac.sha256(key, \"m\".bytes())
    long_tag = hmac.sha512(key, \"m\".bytes())
    _ <= log.out(f'${hmac.verify(key, \"m\".bytes(), tag)} ${hmac.verify(key, \"n\".bytes(), tag)} ${hmac.verify(key, \"m\".bytes(), long_tag)}')
  for length in [1, 32, 33, 64, 8160]:
    if length >= 1 and length <= 8160:
      okm = hkdf.sha256(run(22, 1), Bytes.withCapacity(0), run(10, 2), length)
      head = okm.slice(0, 32) ?: okm
      _ <= log.out(f'${length} ${okm.length()} ${head.hex()} ${hash.sha256(okm).finish().hex()}')
"
}

/// The bytes of `run(n, seed)` in `RUN`.
pub fn run_bytes(n: usize, seed: u32) -> Vec<u8> {
    (0..n as u32).map(|i| i.wrapping_mul(7).wrapping_add(seed) as u8).collect()
}

/// A library whose `digests()` hashes as `EDGES` does, in brief: built
/// for node, it hashes with `node:crypto` on node and with the LightScript
/// of compiler/lsc2/carried/hash.lsc where the host has none, as in a browser. Its
/// `copies()` copies and finishes, again and again, a hasher that took a
/// 200,000-byte piece, and one that holds 10 pieces of 1,000 bytes
/// (`COPIES_FED`). `LIBRARY_MAIN` prints the same natively.
pub fn library() -> String {
    RUN.to_string()
        + "
pub fn digests() -> str:
  mut lines: List<str> = []
  for n in [0, 1, 55, 56, 64, 65, 111, 112, 128, 129, 1000, 65537]:
    b = run(n, 3)
    now lines.push(f'${n} ${hash.sha256(b).finish().hex()} ${hash.sha512(b).finish().hex()}')
  mut h = hash.sha512(\"ab\".bytes())
  copy = h
  let i = 0
  while i < 20:
    now h.update(run(1000, i))
    now i = i + 1
  now lines.push(h.finish().hex() + \" \" + copy.finish().hex())
  for kn in [0, 1, 64, 65, 128, 129]:
    key = run(kn, 11)
    message = run(1000, 13)
    now lines.push(f'${kn} ${hmac.sha256(key, message).hex()} ${hmac.sha512(key, message).hex()}')
  okm = hkdf.sha256(run(22, 1), run(13, 2), run(10, 3), 42)
  now lines.push(okm.hex() + \" \" + hmac.verify(okm, okm, hmac.sha256(okm, okm)).text())
  lines.join(\"\\n\")

pub fn copies() -> str:
  long = hash.sha256(run(200000, 7))
  mut held = hash.sha256()
  let k = 0
  while k < 10:
    now held.update(run(1000, k))
    now k = k + 1
  mut lines: List<str> = []
  let i = 0
  while i < 5:
    mut c = long
    now c.update(run(i, 1))
    mut d = held
    now d.update(run(i + 1, 2))
    now lines.push(c.finish().hex() + \" \" + long.finish().hex() + \" \" + d.finish().hex() + \" \" + held.finish().hex())
    now i = i + 1
  lines.join(\"\\n\")
"
}

/// The bytes `copies()` in `library()` hands to `node:crypto`'s `Hash`
/// objects. The 200,000-byte piece goes into a snapshot at once, and each
/// copy's own bytes, 0 to 4, once. The 10,000 bytes `held` holds go twice,
/// for its first use and at its second, which folds them into the snapshot
/// that each later use copies, and each copy's own bytes, 1 to 5, once.
pub const COPIES_FED: usize = 200_000 + 10 + 2 * 10_000 + 15;

/// `library()` as a program that prints its `digests()` and `copies()`.
pub fn library_main() -> String {
    library()
        + "
fn main[log]():
  _ <= log.out(digests())
  _ <= log.out(copies())
"
}

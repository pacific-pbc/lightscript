// Writes tests/l8_path/corpus.txt, the inputs that tests/l8_path.rs gives
// lsc/path and its two oracles (Node's path.posix, live, and Go's path and
// path/filepath, through go.txt). Deterministic: a fixed seed, so a rerun
// writes the same file. Run from the repository root:
//   node tests/l8_path/corpus.mjs > tests/l8_path/corpus.txt
// A line is `u<TAB>path` for the one-path functions, or `p<TAB>a<TAB>b`
// for `join(a, b)`, `relative(a, b)` and `within(a, b)`. No input holds a
// tab, a line break, `|` (lsc/path's answers join `split`'s elements with
// it) or an element named like `r1` (the oracles' stand-in working
// folder).

let seed = 0x5eed1234;
function next() {
  // mulberry32
  seed = (seed + 0x6d2b79f5) | 0;
  let t = seed;
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
const pick = (xs) => xs[Math.floor(next() * xs.length)];

// Edge cases by hand: roots, dots, extensions, runs of `/`, non-ASCII
// text, and characters that are ordinary in a POSIX path (`\`, `~`, space).
const fixed = [
  "", "/", "//", "///", ".", "..", "...", "./", "../", ".//", "/.", "/..", "/../..",
  "a", "a/", "a//", "/a", "//a", "///a//", "a/b", "a//b", "a/./b", "a/../b", "a/..",
  "../a", "../../a", "a/../..", "a/b/../../..", "/a/b/../../..", "./a", "././a/./",
  ".a", "a.", "..a", "a..", ".a.", ".a.b", "a.b.c", "a.b/", "a.dir/b", "a.dir/", "a.dir/.",
  "/a.b/c", "..../a", "x/.../y", "é", "é/ü.ö", "日本/語.txt", "/日本/", "a\\b", "a\\b.c",
  "~", "~/x", " ", "a b/c d.e", "-", "-/--.-", "a/.b/", "/./", "/a/./", "a/b/c/./../d",
];
const lines = fixed.map((p) => `u\t${p}`);

const elements = ["", ".", "..", "a", "b", "c.d", ".e", "f.", "g.h.i", "é", "..j", "k..", "...", "日"];
function randomPath(alphabet, maxElements, rootedOdds, trailingOdds) {
  const n = Math.floor(next() * (maxElements + 1));
  const parts = [];
  for (let i = 0; i < n; i++) parts.push(pick(alphabet));
  let p = parts.join("/");
  if (next() < rootedOdds) p = "/" + p;
  if (next() < trailingOdds) p = p + "/";
  return p;
}
for (let i = 0; i < 600; i++) lines.push(`u\t${randomPath(elements, 8, 0.4, 0.2)}`);

// Pairs from fewer elements, so that they share prefixes often.
const few = ["", ".", "..", "a", "b", "c"];
for (const a of ["", ".", "..", "/", "a", "/a", "a/b", "/a/b", "../a", "../.."]) {
  for (const b of ["", ".", "..", "/", "a", "/a", "a/b", "/a/b", "a/c", "../a", "../..", "/ab", "ab"]) {
    lines.push(`p\t${a}\t${b}`);
  }
}
for (let i = 0; i < 600; i++) {
  const rooted = next() < 0.5;
  const a = randomPath(few, 5, rooted ? 1 : 0, 0.2);
  // Mostly the same kind, sometimes the other.
  const b = randomPath(few, 5, next() < 0.85 ? (rooted ? 1 : 0) : rooted ? 0 : 1, 0.2);
  lines.push(`p\t${a}\t${b}`);
}
process.stdout.write(lines.join("\n") + "\n");

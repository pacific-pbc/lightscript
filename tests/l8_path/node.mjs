// Node's path.posix as an oracle for lsc/path (docs/l8-path.md): for each
// line of the corpus named on the command line, the answers lsc/path
// should give, in the form tests/l8_path/answers.lsc prints them. Each
// answer is Node's, moved by the differences lsc/path documents:
// 1. `clean`, `join` and `dir` drop a trailing `/` (`normalize` and
//    `join` keep one), and `dir` is cleaned (`dirname` is not);
// 2. `base` and `stem` are `.` for the empty path and `/` for a path of
//    only `/`, where `basename` gives the empty string;
// 3. `relative` of two equal paths is `.`, not the empty string;
// 4. two relative paths are resolved against a stand-in working folder,
//    /r1/.../r16, deeper than any `..` in the corpus. An answer that names
//    one of its folders needed the working folder's name, so lsc/path
//    gives null for it; so it does for an absolute and a relative path;
// 5. Node has no `split` and no `within`: `split` is the elements of the
//    cleaned path, and `within(c, p)` holds when c, resolved, is p or under
//    it.
import { readFileSync } from "node:fs";
import { posix } from "node:path";

const root = Array.from({ length: 16 }, (_, i) => `/r${i + 1}`).join("");
const strip = (s) => (s.length > 1 ? s.replace(/\/+$/, "") || "/" : s);
const clean = (p) => strip(posix.normalize(p));
const named = (p) => (p === "" ? "." : "/");
function split(p) {
  const c = clean(p);
  if (c === "/") return ["/"];
  if (c.startsWith("/")) return ["/", ...c.slice(1).split("/")];
  return c.split("/");
}
function relative(a, b) {
  if (posix.isAbsolute(a) !== posix.isAbsolute(b)) return "<null>";
  const r = posix.isAbsolute(a)
    ? posix.relative(a, b)
    : posix.relative(posix.join(root, a), posix.join(root, b));
  if (r.split("/").some((e) => /^r\d+$/.test(e))) return "<null>";
  return r === "" ? "." : r;
}
function within(c, p) {
  if (posix.isAbsolute(c) !== posix.isAbsolute(p)) return false;
  const rc = posix.resolve(root, c);
  const rp = posix.resolve(root, p);
  return rc === rp || rp === "/" || rc.startsWith(rp + "/");
}

const out = [];
for (const line of readFileSync(process.argv[2], "utf8").split("\n")) {
  if (line === "") continue;
  const [kind, a, b] = line.split("\t");
  if (kind === "u") {
    const ext = posix.extname(a);
    out.push(
      [
        "u",
        a,
        clean(a),
        clean(posix.dirname(a)),
        posix.basename(a) || named(a),
        ext,
        posix.basename(a, ext) || named(a),
        posix.isAbsolute(a),
        split(a).join("|"),
      ].join("\t"),
    );
  } else {
    out.push(["p", a, b, strip(posix.join(a, b)), relative(a, b), within(a, b)].join("\t"));
  }
}
process.stdout.write(out.join("\n") + "\n");

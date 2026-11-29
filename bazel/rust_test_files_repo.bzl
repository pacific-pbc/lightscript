"""A repository rule that lists each tests/*.rs file of the cargo build, for Bazel's Rust test rules.

Bazel can't read a source file to see what it loads, so this rule does,
when Bazel loads the build: it reads tests/ in the main repository and
writes `@lsc_rust_test_files//:rust_test_files.bzl`, whose `TEST_FILES`
says, for each test `<name>` (tests/<name>.rs):
  srcs: the other .rs files it loads as modules (`#[path = "..."] mod x;`
    and `mod x;`, and theirs in turn);
  data: the files it reads with `include_str!`, `include_bytes!` or
    `include!` of a literal path;
  lsc, pkg: whether it uses the lsc library crate (`lsc::`) or lsc-pkg's
    (`lsc_pkg::`), so only those tests rebuild when a library changes.

No list is checked in, so a change that adds, deletes or edits a test file
needs no edit to any .bzl file, and two such changes never conflict. The
rule watches tests/'s listing, every file it reads, and every path it
looks for, so Bazel runs it again when any of them changes
(it replaced the checked-in
list that tools/bazel/rust-test-files.lsc wrote).

To see what it wrote:
  bazel query @lsc_rust_test_files//:all
  cat "$(bazel info output_base)/external/+_repo_rules+lsc_rust_test_files/rust_test_files.bzl"

Starlark has no `while`, so each loop below is a `for` over a range far
larger than it needs, which ends with `break`.
"""

_NAME_CHARS = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_"

# Bounds for the loops that would be `while` loops: a test reaches a few
# dozen module files, and a scan of a text moves forward each turn.
_MAX_FILES = 100000

def _normalized(path):
    """`path` with its `.` and `..` parts resolved, as a relative path."""
    parts = []
    for part in path.split("/"):
        if part == "" or part == ".":
            continue
        if part == ".." and len(parts) > 0 and parts[-1] != "..":
            parts.pop()
            continue
        parts.append(part)
    return "/".join(parts)

def _folder_of(file):
    """The folder of `file`, or "" for a file at the root."""
    at = file.rfind("/")
    if at < 0:
        return ""
    return file[:at]

def _joined(folder, rel):
    if folder == "":
        return _normalized(rel)
    return _normalized(folder + "/" + rel)

def _without_comment(line):
    """`line` without a `//` comment: a `//` with an even count of `"` before it, so not inside a string."""
    start = 0
    for _ in range(len(line) + 1):
        if start >= len(line):
            break
        at = line.find("//", start)
        if at < 0:
            return line
        before = line[:at]
        if before.count("\"") % 2 == 0:
            return before
        start = at + 2
    return line

def _uncommented(source):
    """The text of `source` with its `//` comments dropped."""
    return "\n".join([_without_comment(line) for line in source.split("\n")])

def _leading_string(rest):
    """The quoted text that starts `rest` (after white space), or None when `rest` doesn't start with a string literal."""
    text = rest.lstrip()
    if not text.startswith("\""):
        return None
    body = text[1:]
    end = body.find("\"")
    if end < 0:
        return None
    return body[:end]

def _included_paths(text):
    """The paths of every `include_str!("...")`, `include_bytes!("...")` and `include!("...")` in `text`; an include of a computed path is left out."""
    found = []
    for macro in ["include_str!", "include_bytes!", "include!"]:
        start = 0
        for _ in range(len(text) + 1):
            if start >= len(text):
                break
            at = text.find(macro, start)
            if at < 0:
                break
            start = at + len(macro)
            rest = text[start:].lstrip()
            if not rest.startswith("("):
                continue
            path = _leading_string(rest[1:])
            if path != None:
                found.append(path)
    return found

def _is_name(s):
    """Whether every character of `s` is an ASCII letter, digit or `_`, as in a Rust name."""
    for c in s.elems():
        if c not in _NAME_CHARS:
            return False
    return True

def _uses_crate(text, name):
    """Whether `text` uses the crate `name`: `<name>::` not at the end of a longer name, or a `use <name>;` or `extern crate <name>;` line (with `as` or not)."""
    path = name + "::"
    start = 0
    for _ in range(len(text) + 1):
        if start >= len(text):
            break
        at = text.find(path, start)
        if at < 0:
            break
        if at == 0:
            return True
        if not _is_name(text[at - 1:at]):
            return True
        start = at + len(path)
    for line in text.split("\n"):
        t = line.strip().removeprefix("pub ")
        if not t.endswith(";"):
            continue
        t = t.removesuffix(";")
        if (
            t == "use " + name or
            t.startswith("use " + name + " as ") or
            t == "extern crate " + name or
            t.startswith("extern crate " + name + " as ")
        ):
            return True
    return False

def _mod_name(line):
    """The module name of a `mod x;` line (after attributes and `pub`), or None."""
    t = line.strip()
    for _ in range(len(t) + 1):
        if not t.startswith("#["):
            break
        end = t.find("]")
        if end < 0:
            return None
        t = t[end + 1:].lstrip()
    if t.startswith("pub("):
        end = t.find(")")
        if end < 0:
            return None
        t = t[end + 1:].lstrip()
    t = t.removeprefix("pub ")
    if not t.startswith("mod "):
        return None
    rest = t.removeprefix("mod ")
    if rest == "" or not rest.endswith(";"):
        return None
    name = rest[:-1].strip()
    if name == "" or not _is_name(name):
        return None
    return name

def _path_attribute(line):
    """The path of a `#[path = "..."]` attribute in `line`, or None."""
    at = line.find("#[path")
    if at < 0:
        return None
    rest = line[at + 6:].lstrip()
    if not rest.startswith("="):
        return None
    after = rest.removeprefix("=")
    if after == "":
        return None
    return _leading_string(after)

def _sorted_unique(xs):
    return sorted({x: True for x in xs}.keys())

# The lines of a tests/ file the scan can act on, picked by awk before
# Starlark reads them (`_prefiltered`): a line naming `mod `, `#[path`,
# `include`, or the lsc or lsc_pkg crate (`lsc::`, `lsc;`, `lsc as `, and
# lsc_pkg's). After an `include` line it also keeps each following line up
# to and including the first whose text outside a `//` comment is neither
# blank nor a lone `(`: `_included_paths` skips white space, comments
# (`_uncommented` drops them first) and line ends from an `include` to the
# next character, its path's opening quote or not, and that line holds it.
# The continuation is checked before the first rule, so a comment line
# between an include and its path that names `mod ` or a crate can't end it,
# and a kept line that names `include` again starts a new one. Every other
# line is one the scan ignores: `_mod_name`, `_path_attribute` and
# `_without_comment` look at one line at a time, and `_uses_crate` needs one
# of those crate names on the line. So the kept lines give the scan the same
# entries as the whole file, including when comment lines sit between an
# include and its path (`_prefiltered_check` checks the fixture's cases).
# tests/ holds about 15 MB of Rust in about 350,000 lines, and splitting and
# scanning all of it in Starlark took about 15 s of every cold Bazel start
# (measured Nov 29, 2026, a lane-like cold probe); the kept lines
# are about 1.5% of them. Each file's lines follow a \x01 file-name line.
_PREFILTER_AWK = (
    "FNR == 1 { k = 0; print \"\\001\" FILENAME } " +
    "k { print; t = $0; sub(/\\/\\/.*/, \"\", t); gsub(/[ \\t\\r]/, \"\", t); if (t != \"\" && t != \"(\") k = 0; if (/include/) k = 1; next } " +
    "/mod |#\\[path|include|lsc(_pkg)?(::|;| as )/ { print; if (/include/) k = 1; next }"
)

def _prefiltered(rctx, root):
    """Each tests/**/*.rs file's kept lines (`_PREFILTER_AWK`), by repository path; {} when awk can't run, so every read is a whole read."""
    res = rctx.execute(
        ["sh", "-c", "find tests -type f -name '*.rs' -print0 | LC_ALL=C sort -z | xargs -0 -r awk \"$1\"", "sh", _PREFILTER_AWK],
        working_directory = str(root),
        quiet = True,
    )
    if res.return_code != 0:
        return {}
    kept = {}
    file = None
    lines = []
    for line in res.stdout.split("\n"):
        if line.startswith("\001"):
            if file != None:
                kept[file] = "\n".join(lines)
            file = line[1:]
            lines = []
        elif file != None:
            lines.append(line)
    if file != None:
        kept[file] = "\n".join(lines)
    return kept

def _tree_of(rctx, root):
    """The tree the scan reads: the main repository at `root`, each read, look and listing watched, so Bazel runs the rule again when any changes."""
    kept = _prefiltered(rctx, root)

    def read(rel):
        if rel in kept:
            rctx.watch(root.get_child(rel))
            return kept[rel]
        return rctx.read(root.get_child(rel), watch = "yes")

    def exists(rel):
        path = root.get_child(rel)
        rctx.watch(path)
        return path.exists

    def test_names():
        return [c.basename for c in root.get_child("tests").readdir(watch = "yes")]

    return struct(read = read, exists = exists, test_names = test_names)

def _prefiltered_check(rctx):
    """Fails the load when the scan writes other entries from `_PREFILTER_AWK`'s kept lines of `_FIXTURE` than from its whole files."""
    for rel, text in _FIXTURE.items():
        rctx.file("prefilter-check/" + rel, text + "\n")
    kept = _prefiltered(rctx, rctx.path("prefilter-check"))
    if kept == {}:
        return
    rctx.delete("prefilter-check")
    whole = fixture_tree(_FIXTURE)

    def read(rel):
        if rel in kept:
            return kept[rel]
        return whole.read(rel)

    filtered = struct(read = read, exists = whole.exists, test_names = whole.test_names)
    if entry_lines(filtered) != entry_lines(whole):
        fail("bazel/rust_test_files_repo.bzl: the scan of _PREFILTER_AWK's kept lines wrote\n%s\nnot\n%s" % ("\n".join(entry_lines(filtered)), "\n".join(entry_lines(whole))))

def fixture_tree(files):
    """A tree the scan reads from `files`, a dict from repository path to text, for `scan_self_test` and `_prefiltered_check`."""

    def read(rel):
        return files[rel]

    def exists(rel):
        return rel in files

    def test_names():
        return [p.removeprefix("tests/") for p in files if p.startswith("tests/") and "/" not in p.removeprefix("tests/")]

    return struct(read = read, exists = exists, test_names = test_names)

def _loads_of(tree, test):
    """What `test` (tests/<name>.rs) loads, read from `tree`: a struct of srcs, data, lsc and pkg."""
    files = []
    seen = {}
    data = []
    lsc = False
    pkg = False

    # A module file still to read, and whether its own `mod x;` lines name
    # files beside it (a crate root, a `mod.rs` or a `#[path]` file) rather
    # than in a folder of its name.
    pending = [(test, True)]
    for _ in range(_MAX_FILES):
        if len(pending) == 0:
            break
        file, beside = pending.pop()
        if file in seen:
            continue
        seen[file] = True
        files.append(file)
        text = _uncommented(tree.read(file))
        if _uses_crate(text, "lsc"):
            lsc = True
        if _uses_crate(text, "lsc_pkg"):
            pkg = True
        folder = _folder_of(file)
        path_for_next = None
        for line in text.split("\n"):
            path = _path_attribute(line)
            if path != None:
                path_for_next = path
            name = _mod_name(line)
            if name == None:
                continue
            if path_for_next != None:
                target = _joined(folder, path_for_next)
                path_for_next = None
                if tree.exists(target):
                    pending.append((target, True))
                continue
            if beside:
                base = folder
            else:
                base = _joined(folder, file[len(folder):].removesuffix(".rs"))
            flat = _joined(base, name + ".rs")
            nested = _joined(base, name + "/mod.rs")
            if tree.exists(flat):
                pending.append((flat, False))
            elif tree.exists(nested):
                pending.append((nested, True))
        for rel in _included_paths(text):
            target = _joined(folder, rel)
            if tree.exists(target):
                data.append(target)
    srcs = _sorted_unique(files)
    return struct(
        srcs = srcs,
        data = [d for d in _sorted_unique(data) if d not in seen],
        lsc = lsc,
        pkg = pkg,
    )

def _quoted(xs):
    return "[" + ", ".join(["\"" + x + "\"" for x in xs]) + "]"

_HEADER = """\"\"\"Each tests/*.rs file of the cargo build, for the Rust test rules.

Written by the repository rule in bazel/rust_test_files_repo.bzl when
Bazel loads the build. For each test `<name>` (tests/<name>.rs):
  srcs: the other .rs files it loads as modules (`#[path = ...] mod`, `mod`);
  data: the files it reads with `include_str!`, `include_bytes!` or `include!`;
  lsc:  whether it uses the lsc library crate (`lsc::`);
  pkg:  whether it uses the lsc-pkg library crate (`lsc_pkg::`).
\"\"\"

TEST_FILES = {"""

def entry_lines(tree):
    """TEST_FILES' entries for `tree`, one line per tests/*.rs file, sorted by name."""
    tests = [n.removesuffix(".rs") for n in tree.test_names() if n.endswith(".rs")]
    lines = []
    for stem in sorted(tests):
        file = "tests/" + stem + ".rs"
        found = _loads_of(tree, file)
        fields = []
        others = [s for s in found.srcs if s != file]
        if len(others) > 0:
            fields.append("\"srcs\": " + _quoted(others))
        if len(found.data) > 0:
            fields.append("\"data\": " + _quoted(found.data))
        if found.lsc:
            fields.append("\"lsc\": True")
        if found.pkg:
            fields.append("\"pkg\": True")
        lines.append("    \"" + stem + "\": {" + ", ".join(fields) + "},")
    return lines

def test_files_text(tree):
    """The text of rust_test_files.bzl for `tree`."""
    return "\n".join([_HEADER] + entry_lines(tree) + ["}"]) + "\n"

# The scan's own test (`scan_self_test`): a tree that holds each case, and
# the entries the scan must write for it.
_FIXTURE = {
    # A crate root: a `#[path]` module, a `mod` found as y/mod.rs, an
    # include of a file there, a commented-out include of one that is
    # there too, and the lsc crate.
    "tests/a.rs": "\n".join([
        "#[path = \"support/x.rs\"]",
        "mod x;",
        "mod y;",
        "const S: &str = include_str!(\"data/a.txt\"); // include_str!(\"data/no.txt\")",
        "use lsc::thing;",
    ]),
    # A `#[path]` file: its `mod` names a file beside it.
    "tests/support/x.rs": "mod inner;\n",
    "tests/support/inner.rs": "",
    # A mod.rs: its `mod` names a file beside it; it includes a file
    # outside tests/.
    "tests/y/mod.rs": "mod z;\n",
    "tests/y/z.rs": "pub const B: &[u8] = include_bytes!(\"../../lib/b.bin\");\n",
    "tests/data/a.txt": "",
    "tests/data/no.txt": "",
    "lib/b.bin": "",
    # lsc_pkg by `use ... as`, and a `mod` line in a comment, which loads
    # nothing.
    "tests/b.rs": "use lsc_pkg as p;\n// mod gone;\n",
    # A flat module loaded from a crate root, whose own `mod` names a file
    # in the folder of its name (tests/w/v.rs); tests/w.rs is a test too,
    # whose `mod v;` names tests/v.rs, which is not there.
    "tests/c.rs": "mod w;\n",
    "tests/w.rs": "mod v;\n",
    "tests/w/v.rs": "",
    # A test that loads nothing.
    "tests/d.rs": "#[test]\nfn d() {}\n",
    # An include whose path is two lines on, kept by the prefilter's include
    # rule, and a crate name only in a comment.
    "tests/e.rs": "\n".join([
        "fn e() {}",
        "const T: &str = include_str!(",
        "",
        "    \"data/e.txt\"",
        ");",
        "let x = 1; // lsc::nope",
    ]),
    "tests/data/e.txt": "",
    # Includes with a comment line between `(` and the path: one holding a
    # `"`, one naming `mod `.
    "tests/f.rs": "\n".join([
        "const F: &str = include_str!(",
        "    // see \"notes\"",
        "    \"data/f.txt\"",
        ");",
        "const G: &str = include_str!(",
        "    // the mod fixture",
        "    \"data/g.txt\"",
        ");",
    ]),
    "tests/data/f.txt": "",
    "tests/data/g.txt": "",
}

_FIXTURE_ENTRIES = [
    "    \"a\": {\"srcs\": [\"tests/support/inner.rs\", \"tests/support/x.rs\", \"tests/y/mod.rs\", \"tests/y/z.rs\"], \"data\": [\"lib/b.bin\", \"tests/data/a.txt\"], \"lsc\": True},",
    "    \"b\": {\"pkg\": True},",
    "    \"c\": {\"srcs\": [\"tests/w.rs\", \"tests/w/v.rs\"]},",
    "    \"d\": {},",
    "    \"e\": {\"data\": [\"tests/data/e.txt\"]},",
    "    \"f\": {\"data\": [\"tests/data/f.txt\", \"tests/data/g.txt\"]},",
    "    \"w\": {},",
]

def scan_self_test():
    """Fails the load when the scan writes other entries than `_FIXTURE_ENTRIES` for `_FIXTURE`.

    Each evaluation of the root BUILD.bazel runs it (through Bazel's Rust test rules):
    a build or query of //:..., not a query of @lsc_rust_test_files alone.
    An opted-in CI lane evaluates this check when running its Bazel step.
    """
    got = entry_lines(fixture_tree(_FIXTURE))
    if got != _FIXTURE_ENTRIES:
        fail("bazel/rust_test_files_repo.bzl: the scan's self-test wrote\n%s\nnot\n%s" % ("\n".join(got), "\n".join(_FIXTURE_ENTRIES)))

def _rust_test_files_impl(rctx):
    _prefiltered_check(rctx)
    rctx.file("rust_test_files.bzl", test_files_text(_tree_of(rctx, rctx.workspace_root)))
    rctx.file("BUILD.bazel", "exports_files([\"rust_test_files.bzl\"])\n")

rust_test_files = repository_rule(
    implementation = _rust_test_files_impl,
    doc = "Writes rust_test_files.bzl, TEST_FILES for each tests/*.rs of the main repository.",
)

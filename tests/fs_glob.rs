//! Stdlib S2: `fs.glob(dir, pattern, follow: b)`, written in
//! LightScript over `fs.listInfo` and `fs.info` (compiler/lsc2/carried/
//! fs_glob.lsc), so native and node give the same paths.
//!
//! 1. Patterns: `*`, `?`, sets, escapes, literal segments, `**` in the
//!    middle and at the end, results relative to `dir` and sorted by bytes,
//!    each once; hidden names by the shell's rule; bad patterns are an
//!    `InvalidError`; a missing `dir` is a `NotFoundError`.
//! 2. Links: no link is gone through without `follow: true`; with it a
//!    link to a directory is entered, `**` ends at a link back up, and a
//!    link the glob would go through (a segment after it, or any `**`)
//!    is skipped when its target is missing or a component on the way is
//!    no directory (`dangling/*` gives nothing), and fails the glob when
//!    it fails to resolve any other way (a loop of links too); such a link
//!    as the match of a last segment that is not `**` matches.
//! 3. Under `fs.under`: a link that matches and leads out of the narrowing
//!    (thought experiment 3) makes the whole glob a `SandboxError`, never a
//!    silent skip, and so does any matched link that leads nowhere, its
//!    target inside too; with `follow: true` so does a link the glob would
//!    go through; a glob that touches no such link works as without the
//!    narrowing.
//! 4. The checker: the operand count (a local `fs`'s `glob` method is
//!    tests/errors/fs-local-glob.lsc, run by tests/golden.rs).
//! 5. A match removed after its directory was listed is left out; a
//!    directory below that can't be listed fails the glob; a directory
//!    swapped for a link out of the narrowing mid-glob never shows what is
//!    outside.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fs-glob")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory.canonicalize().unwrap()
}

/// The program: its arguments are the tree's root, then pairs of a mode
/// and a pattern. A mode is `plain`, `follow`, `under` (the glob under
/// `fs.under(root)`) or `underFollow`. Each line is the pattern, then the
/// paths or the error's kind.
const PROGRAM: &str = concat!(
    r#"
fn shown(r: List<str> | IoError) -> str:
  if r is IoError: return "error " + kindOf(r)
  if r.length() == 0: return "(none)"
  r.join(" ")

fn globUnder[fs.read](dir: str, pattern: str, follow: bool) -> List<str> | IoError:
  return fs.glob(dir, pattern, follow: follow).await

fn main[fs.read, args, log]() -> null | IoError:
  all = args.list()
  root = all.get(0) ?: return null
  let at = 1
  while at.add(1, saturate) < all.length():
    mode = all.get(at) ?: ""
    pattern = all.get(at.add(1, saturate)) ?: ""
    now at = at.add(2, saturate)
    let found: List<str> | IoError = []
    if mode == "plain":
      now found = fs.glob(root, pattern).await
    elif mode == "follow":
      now found = fs.glob(root, pattern, follow: true).await
    elif mode == "under":
      now found = globUnder[fs.read.under(root)](root, pattern, false).await
    else:
      now found = globUnder[fs.read.under(root)](root, pattern, true).await
    _ <= log.out(mode + " " + pattern + ": " + shown(found))
  null
"#,
    kind_of!()
);

/// The tree under `root`/t, and a directory beside it, `root`/out, that a
/// link leads to.
fn tree(root: &Path) {
    let t = root.join("t");
    for dir in ["a/b/c", ".hid/x", "deep/one/two"] {
        std::fs::create_dir_all(t.join(dir)).unwrap();
    }
    std::fs::create_dir_all(root.join("out")).unwrap();
    for file in [
        "a/one.log",
        "a/b/two.log",
        "a/b/c/three.log",
        "a/b/c/note.txt",
        "top.log",
        ".dot.log",
        ".hid/x/h.log",
        "a.b",
        "x[1].txt",
        "q1.txt",
        "q22.txt",
        "Q3.txt",
        "deep/one/two/far.log",
    ] {
        std::fs::write(t.join(file), "x").unwrap();
    }
    std::fs::write(root.join("out/secret.log"), "s").unwrap();
    std::os::unix::fs::symlink("a", t.join("inner")).unwrap();
    std::os::unix::fs::symlink("nothing", t.join("dangling")).unwrap();
    std::os::unix::fs::symlink("..", t.join("deep/up")).unwrap();
}

/// `pairs` of a mode and a pattern, run natively and on node over the
/// tree, each printing `want`.
fn check(name: &str, outside: bool, pairs: &[(&str, &str)], want: &str) {
    let root = scratch(name);
    tree(&root);
    if outside {
        std::os::unix::fs::symlink(root.join("out"), root.join("t/escape")).unwrap();
        std::os::unix::fs::symlink(root.join("nowhere"), root.join("t/gone")).unwrap();
    }
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let t = root.join("t");
    let mut arguments: Vec<String> =
        vec!["run".into(), "main.lsc".into(), "--".into(), t.display().to_string()];
    for (mode, pattern) in pairs {
        arguments.push(mode.to_string());
        arguments.push(pattern.to_string());
    }
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let native = succeeded(invoke(&root, &words));
    assert_eq!(native, want, "native");
    if !node_available() {
        return;
    }
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    let node =
        succeeded(Command::new("node").arg(&script).args(&words[3..]).current_dir(&root).output().unwrap());
    assert_eq!(node, want, "node");
}

#[test]
fn patterns_match_and_sort() {
    check(
        "patterns",
        false,
        &[
            ("plain", "*.log"),
            ("plain", "*"),
            ("plain", ".*"),
            ("plain", "**/*.log"),
            ("plain", "a/**"),
            ("plain", "**/c/*"),
            ("plain", "a/*/*.log"),
            ("plain", "q?.txt"),
            ("plain", "q*.txt"),
            ("plain", "[a-c]*"),
            ("plain", "[!a-q]*"),
            ("plain", "[Qq]*"),
            ("plain", "x\\[1\\].txt"),
            ("plain", "x[[]1].txt"),
            ("plain", "a/b/c/three.log"),
            ("plain", "a/b/c/missing.log"),
            ("plain", "missing/*.log"),
            ("plain", ".hid/**/*.log"),
            ("plain", "**/.hid/x/*"),
            ("plain", "*/**/*.log"),
            // Escapes in a set, a range's end too, and before a leading dot.
            ("plain", "[\\-r]1.txt"),
            ("plain", "[a-\\z]1.txt"),
            ("plain", "\\.*"),
            ("plain", "\\.dot.log"),
        ],
        "plain *.log: top.log
plain *: Q3.txt a a.b dangling deep inner q1.txt q22.txt top.log x[1].txt
plain .*: .dot.log .hid
plain **/*.log: a/b/c/three.log a/b/two.log a/one.log deep/one/two/far.log top.log
plain a/**: a/b a/b/c a/b/c/note.txt a/b/c/three.log a/b/two.log a/one.log
plain **/c/*: a/b/c/note.txt a/b/c/three.log
plain a/*/*.log: a/b/two.log
plain q?.txt: q1.txt
plain q*.txt: q1.txt q22.txt
plain [a-c]*: a a.b
plain [!a-q]*: Q3.txt top.log x[1].txt
plain [Qq]*: Q3.txt q1.txt q22.txt
plain x\\[1\\].txt: x[1].txt
plain x[[]1].txt: x[1].txt
plain a/b/c/three.log: a/b/c/three.log
plain a/b/c/missing.log: (none)
plain missing/*.log: (none)
plain .hid/**/*.log: .hid/x/h.log
plain **/.hid/x/*: .hid/x/h.log
plain */**/*.log: a/b/c/three.log a/b/two.log a/one.log deep/one/two/far.log
plain [\\-r]1.txt: (none)
plain [a-\\z]1.txt: q1.txt
plain \\.*: .dot.log .hid
plain \\.dot.log: .dot.log
",
    );
}

#[test]
fn bad_patterns_and_a_missing_directory_are_errors() {
    let root = scratch("bad");
    tree(&root);
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let mut arguments = vec!["run", "main.lsc", "--"];
    let missing = root.join("nope").display().to_string();
    arguments.push(&missing);
    for pattern in ["", "/a", "a//b", "a/", "../x", "\\.\\./x", "a/./b", "a**b", "[ab", "*", "top.log"] {
        arguments.push("plain");
        arguments.push(pattern);
    }
    let native = succeeded(invoke(&root, &arguments));
    assert_eq!(
        native,
        "plain : error invalid
plain /a: error invalid
plain a//b: error invalid
plain a/: error invalid
plain ../x: error invalid
plain \\.\\./x: error invalid
plain a/./b: error invalid
plain a**b: error invalid
plain [ab: error invalid
plain *: error notFound
plain top.log: error notFound
"
    );
    // A file as `dir`, with a literal pattern too, which lists nothing.
    let file = root.join("t/top.log").display().to_string();
    let native = succeeded(invoke(&root, &["run", "main.lsc", "--", &file, "plain", "x", "plain", "*"]));
    assert_eq!(native, "plain x: error notDir\nplain *: error notDir\n");
}

#[test]
fn links_are_gone_through_only_with_follow() {
    check(
        "links",
        false,
        &[
            ("plain", "inner/*.log"),
            ("plain", "**/*.log"),
            ("plain", "in*"),
            ("follow", "inner/*.log"),
            ("follow", "**/one.log"),
            ("follow", "deep/up/top.log"),
        ],
        "plain inner/*.log: (none)
plain **/*.log: a/b/c/three.log a/b/two.log a/one.log deep/one/two/far.log top.log
plain in*: inner
follow inner/*.log: inner/one.log
follow **/one.log: a/one.log inner/one.log
follow deep/up/top.log: deep/up/top.log
",
    );
}

/// Thought experiment 3: `t/escape`, a link to `out`, beside the tree.
#[test]
fn a_link_out_of_the_narrowing_is_a_sandbox_error() {
    check(
        "under",
        true,
        &[
            ("plain", "esc*"),
            ("plain", "gone"),
            ("under", "gone"),
            ("follow", "escape/*.log"),
            ("under", "a/*.log"),
            ("under", "**/*.log"),
            ("under", "esc*"),
            ("under", "*"),
            ("under", "escape/*.log"),
            ("underFollow", "escape/*.log"),
            ("underFollow", "**/*.log"),
            ("underFollow", "inner/*.log"),
            ("under", "deep/*"),
        ],
        "plain esc*: escape
plain gone: gone
under gone: error sandbox
follow escape/*.log: escape/secret.log
under a/*.log: a/one.log
under **/*.log: a/b/c/three.log a/b/two.log a/one.log deep/one/two/far.log top.log
under esc*: error sandbox
under *: error sandbox
under escape/*.log: (none)
underFollow escape/*.log: error sandbox
underFollow **/*.log: error sandbox
underFollow inner/*.log: inner/one.log
under deep/*: deep/one deep/up
",
    );
}

#[test]
fn the_checker_names_the_call() {
    let root = scratch("checker");
    std::fs::write(
        root.join("main.lsc"),
        "fn main[fs.read]() -> null | IoError:\n  found <= fs.glob(\".\")\n  found!\n  null\n",
    )
    .unwrap();
    let out = invoke(&root, &["check", "main.lsc"]);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("`fs.glob` takes 2 arguments"), "{stderr}");
    assert!(stderr.contains("fs.glob(dir, pattern"), "{stderr}");
    std::fs::write(
        root.join("main.lsc"),
        "fn main[fs.read]() -> null | IoError:\n  found <= fs.listStats(\".\")\n  found!\n  null\n",
    )
    .unwrap();
    let out = invoke(&root, &["check", "main.lsc"]);
    assert!(!out.status.success(), "fs.listStats is the hidden module's alone");
}

/// A link that leads nowhere, or through a file, matches without a
/// narrowing, with and without `follow`, as `fs.walk` gives it, and with
/// `follow` is not gone through (`dangling/*`, `through/*`: nothing); under a
/// narrowing it is `fs.info`'s `SandboxError`, which fails the glob, even
/// when it is the only entry and its target would be inside. Native and node.
#[test]
fn a_dangling_link_matches_and_fails_a_narrowed_glob() {
    let root = scratch("dangling");
    let t = root.join("t");
    std::fs::create_dir_all(t.join("only")).unwrap();
    std::fs::write(t.join("file"), "x").unwrap();
    std::os::unix::fs::symlink("nothing", t.join("dangling")).unwrap();
    std::os::unix::fs::symlink("file/below", t.join("through")).unwrap();
    std::os::unix::fs::symlink("inside", t.join("only/broken")).unwrap();
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let shown_t = t.display().to_string();
    let want = "plain *: dangling file only through
follow *: dangling file only through
plain only/*: only/broken
under only/*: error sandbox
underFollow only/*: error sandbox
under file: file
follow dangling/*: (none)
follow through/*: (none)
";
    let arguments = [
        "run",
        "main.lsc",
        "--",
        &shown_t,
        "plain",
        "*",
        "follow",
        "*",
        "plain",
        "only/*",
        "under",
        "only/*",
        "underFollow",
        "only/*",
        "under",
        "file",
        "follow",
        "dangling/*",
        "follow",
        "through/*",
    ];
    assert_eq!(succeeded(invoke(&root, &arguments)), want, "native");
    if node_available() {
        let script = root.join("program.mjs");
        succeeded(invoke(
            &root,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
        let node = succeeded(
            Command::new("node").arg(&script).args(&arguments[3..]).current_dir(&root).output().unwrap(),
        );
        assert_eq!(node, want, "node");
    }
}

/// With `follow`, a link the glob would go through that fails to resolve
/// for a reason other than a missing target or a component on the way
/// that is no directory (those are skipped:
/// `a_dangling_link_matches_and_fails_a_narrowed_glob`) fails the glob, never a
/// silent skip of its subtree: a
/// chain of 45 links that ends at a directory, past the 40 the runtime
/// follows, and a loop of links, which the runtime gives as the same
/// ELOOP, "I/O failed: too many levels of symbolic links (ELOOP)", kind
/// `isLink`; a chain of 6 is entered. The rule is for a link the glob
/// would go through: a loop that is itself the match, the last segment's,
/// matches with `follow` too, as it does without (`*` lists it either
/// way), while `follow **`, which would go through every link, fails.
/// Without `follow` neither is gone through. Native and node.
#[test]
fn a_link_that_fails_to_resolve_fails_the_glob() {
    let root = scratch("chain");
    let t = root.join("t");
    std::fs::create_dir_all(t.join("real")).unwrap();
    std::fs::write(t.join("real/x"), "x").unwrap();
    for i in 0..45 {
        let target = if i == 44 { "real".to_string() } else { format!("chain{}", i + 1) };
        std::os::unix::fs::symlink(target, t.join(format!("chain{i}"))).unwrap();
    }
    std::os::unix::fs::symlink("loop", t.join("loop")).unwrap();
    std::os::unix::fs::symlink("chain40", t.join("short")).unwrap();
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let shown_t = t.display().to_string();
    let arguments = [
        "run", "main.lsc", "--", &shown_t, "plain", "chain0/*", "follow", "chain0/*", "follow", "loop/*",
        "follow", "short/*", "follow", "loop", "follow", "lo*", "plain", "*", "follow", "*", "follow", "**",
    ];
    let want = "plain chain0/*: (none)
follow chain0/*: error isLink
follow loop/*: error isLink
follow short/*: short/x
follow loop: loop
follow lo*: loop
plain *: chain0 chain1 chain10 chain11 chain12 chain13 chain14 chain15 chain16 chain17 chain18 chain19 chain2 chain20 chain21 chain22 chain23 chain24 chain25 chain26 chain27 chain28 chain29 chain3 chain30 chain31 chain32 chain33 chain34 chain35 chain36 chain37 chain38 chain39 chain4 chain40 chain41 chain42 chain43 chain44 chain5 chain6 chain7 chain8 chain9 loop real short
follow *: chain0 chain1 chain10 chain11 chain12 chain13 chain14 chain15 chain16 chain17 chain18 chain19 chain2 chain20 chain21 chain22 chain23 chain24 chain25 chain26 chain27 chain28 chain29 chain3 chain30 chain31 chain32 chain33 chain34 chain35 chain36 chain37 chain38 chain39 chain4 chain40 chain41 chain42 chain43 chain44 chain5 chain6 chain7 chain8 chain9 loop real short
follow **: error isLink
";
    assert_eq!(succeeded(invoke(&root, &arguments)), want, "native");
    if node_available() {
        let script = root.join("program.mjs");
        succeeded(invoke(
            &root,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
        let node = succeeded(
            Command::new("node").arg(&script).args(&arguments[3..]).current_dir(&root).output().unwrap(),
        );
        assert_eq!(node, want, "node");
    }
}

/// Many `**` segments never multiply the work: twenty `**` in a row then `leaf` give two matches, the leaves of
/// the 21-deep chain `d/d0/.../d19` and of the 40-deep chain of `a`, and
/// ten `**/a` pairs apart then `**/leaf` give one, the leaf of the chain
/// of `a`; each match once, natively and on node, within 60 seconds. The
/// first case finishes by the collapse of a run of `**` or by the dedup
/// of states (over 1e11 routes with neither), so it pins only the two
/// together; the second, whose `**` are apart and so not collapsed,
/// finishes only by the dedup of states (about C(40,10), 8.5e8, routes
/// without it). No test fails when the collapse alone is removed.
#[test]
fn many_double_stars_finish_fast() {
    let root = scratch("stars");
    let t = root.join("t");
    let deep: PathBuf = (0..20).fold(t.join("d"), |p, i| p.join(format!("d{i}")));
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("leaf"), "x").unwrap();
    let chain: PathBuf = (0..39).fold(t.join("a"), |p, _| p.join("a"));
    std::fs::create_dir_all(&chain).unwrap();
    std::fs::write(chain.join("leaf"), "x").unwrap();
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let runs = vec!["**"; 20].join("/") + "/leaf";
    let apart = ["**/a"; 10].join("/") + "/**/leaf";
    let deep_rel = format!("d/{}/leaf", (0..20).map(|i| format!("d{i}")).collect::<Vec<_>>().join("/"));
    let chain_rel = format!("{}/leaf", vec!["a"; 40].join("/"));
    let want = format!(
        "plain {runs}: {chain_rel} {deep_rel}\nfollow {runs}: {chain_rel} {deep_rel}\nplain {apart}: {chain_rel}\nfollow {apart}: {chain_rel}\n"
    );
    let shown_t = t.display().to_string();
    let program_args = [
        shown_t.as_str(),
        "plain",
        runs.as_str(),
        "follow",
        runs.as_str(),
        "plain",
        apart.as_str(),
        "follow",
        apart.as_str(),
    ];
    let exe = root.join("stars");
    succeeded(invoke(&root, &["build", "--dev", "main.lsc", "-o", exe.to_str().unwrap()]));
    let mut runners: Vec<(&str, Command)> = Vec::new();
    let mut native = Command::new(&exe);
    native.args(program_args).current_dir(&root);
    runners.push(("native", native));
    if node_available() {
        let script = root.join("program.mjs");
        succeeded(invoke(
            &root,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
        let mut on_node = Command::new("node");
        on_node.arg(&script).args(program_args).current_dir(&root);
        runners.push(("node", on_node));
    }
    for (name, mut command) in runners {
        let started = std::time::Instant::now();
        let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        loop {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            if started.elapsed() > std::time::Duration::from_secs(60) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{name}: still running after 60 s");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let out = child.wait_with_output().unwrap();
        assert_eq!(succeeded(out), want, "{name}");
        eprintln!("{name}: {:?}", started.elapsed());
    }
}

/// `**` inside a segment is refused only as two wildcard stars in a row,
/// read as matching reads them: `\**.txt` is
/// a literal star and then a wildcard, so it finds `*notes.txt`; `[**]` is
/// a set whose members are stars, so it finds the file named `*`; `a**b`
/// is still an `InvalidError`. Native and node.
#[test]
fn stars_escaped_or_in_a_set_are_no_double_star() {
    let root = scratch("stars-escaped");
    let t = root.join("t");
    std::fs::create_dir_all(&t).unwrap();
    for name in ["*notes.txt", "*", "plain.txt", "ab"] {
        std::fs::write(t.join(name), "x").unwrap();
    }
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let shown_t = t.display().to_string();
    let arguments =
        ["run", "main.lsc", "--", &shown_t, "plain", "\\**.txt", "plain", "[**]", "plain", "a**b"];
    let want = "plain \\**.txt: *notes.txt\nplain [**]: *\nplain a**b: error invalid\n";
    assert_eq!(succeeded(invoke(&root, &arguments)), want, "native");
    if node_available() {
        let script = root.join("program.mjs");
        succeeded(invoke(
            &root,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
        let node = succeeded(
            Command::new("node").arg(&script).args(&arguments[3..]).current_dir(&root).output().unwrap(),
        );
        assert_eq!(node, want, "node");
    }
}

/// It prints `go`, globs `*` in its folder argument, and prints how many
/// matches start with `e` and whether `fresh` is among them.
const COUNTER: &str = r#"
fn main[fs.read, log, args]() -> null | IoError:
  dir = args.list().get(0) ?: return null
  _ <= log.out("go")
  found <= fs.glob(dir, "*")
  if found is IoError:
    _ <= log.out("error " + found.message)
    return null
  let old = 0
  for name in found:
    if name.startsWith("e"): now old = old.add(1, saturate)
  _ <= log.out(f'old ${old} fresh ${found.contains("fresh")}')
  null
"#;

/// Whether descriptor `fd` of process `pid` is open on `dir` for reading:
/// its path is `dir` and its fdinfo names flags without O_PATH. The glob
/// opens a directory for reading only to list it (`fs.listInfo`); every
/// other step (`fs.info`, the walk of each path) opens directories with
/// O_PATH. A descriptor whose fdinfo can't be read or names no flags is
/// not one.
fn lists(pid: u32, fd: &str, dir: &Path) -> bool {
    if std::fs::read_link(format!("/proc/{pid}/fd/{fd}")).ok().as_deref() != Some(dir) {
        return false;
    }
    let Ok(info) = std::fs::read_to_string(format!("/proc/{pid}/fdinfo/{fd}")) else {
        return false;
    };
    let Some(flags) = info.lines().find_map(|l| l.strip_prefix("flags:")) else {
        return false;
    };
    let Ok(flags) = u32::from_str_radix(flags.trim(), 8) else {
        return false;
    };
    flags & 0o10000000 == 0
}

/// The descriptor of process `pid` that lists `dir` now (`lists`), if any.
fn listing_descriptor(pid: u32, dir: &Path) -> Option<String> {
    let fds = std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
    for fd in fds.flatten() {
        let name = fd.file_name().into_string().ok()?;
        if lists(pid, &name, dir) {
            return Some(name);
        }
    }
    None
}

/// A match removed after its directory was listed and before the glob
/// checks it is left out. The program globs `*` in `big`, 30,000 files. The test
/// watches its descriptors (/proc) for the one open for reading on `big`,
/// renames `big` away and a directory holding only `fresh` into its
/// place, so every entry is gone at once, and then checks that same
/// descriptor again: still open for reading, now on the renamed
/// directory. Only the listing opens a directory for reading, and the
/// glob checks no match until its listing has returned and closed that
/// descriptor, so such an attempt shows the rename came before every
/// check, and it must give no old name and no `fresh`: the code before
/// the fix gave all 30,000. Any other attempt (the descriptor gone, its
/// number reused, its fdinfo unreadable) decides nothing; if no attempt
/// decides, the test says so and passes, never assuming an order from
/// elapsed time (a busy runner can miss every window). The watch itself is
/// checked first, apart from any race: a shell holds `big` open for
/// reading until the test answers, and the watch must see it. Linux
/// (/proc), native.
#[test]
fn a_match_removed_after_the_listing_is_left_out() {
    if !cfg!(target_os = "linux") {
        eprintln!("skipped: the test watches the listing through /proc");
        return;
    }
    let root = scratch("removed");
    std::fs::write(root.join("counter.lsc"), COUNTER).unwrap();
    let exe = root.join("counter");
    succeeded(invoke(&root, &["build", "--dev", "counter.lsc", "-o", exe.to_str().unwrap()]));
    let total = 30_000;
    let big = root.join("big");
    let parked = root.join("big.old");
    let fresh_dir = root.join("big.new");
    std::fs::create_dir_all(&fresh_dir).unwrap();
    std::fs::write(fresh_dir.join("fresh"), "").unwrap();
    std::fs::create_dir_all(&big).unwrap();
    for i in 0..total {
        std::fs::write(big.join(format!("e{i:05}")), "").unwrap();
    }
    // The watch itself, checked apart from any race: a shell holds `big`
    // open for reading (`exec 3<`) until the test answers, and the watch
    // must find that descriptor, so a broken /proc watch fails here rather
    // than leave the attempts below deciding nothing in silence.
    let mut holder = Command::new("/bin/sh")
        .args(["-c", "exec 3<\"$1\"; echo held; read line", "sh"])
        .arg(&big)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut held = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(holder.stdout.take().unwrap()), &mut held)
        .unwrap();
    assert_eq!(held, "held\n");
    let watched = listing_descriptor(holder.id(), &big);
    std::io::Write::write_all(&mut holder.stdin.take().unwrap(), b"done\n").unwrap();
    assert!(holder.wait().unwrap().success());
    assert!(watched.is_some(), "the /proc watch did not see a descriptor held open for reading on big");
    let mut decided = 0;
    let mut seen = Vec::new();
    for _ in 0..20 {
        let mut child = Command::new(&exe).arg(&big).stdout(Stdio::piped()).spawn().unwrap();
        let pid = child.id();
        let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        std::io::BufRead::read_line(&mut out, &mut line).unwrap();
        assert_eq!(line, "go\n");
        let started = std::time::Instant::now();
        let mut listing = None;
        while listing.is_none() && started.elapsed() < std::time::Duration::from_secs(10) {
            listing = listing_descriptor(pid, &big);
            if child.try_wait().unwrap().is_some() {
                break;
            }
        }
        std::fs::rename(&big, &parked).unwrap();
        std::fs::rename(&fresh_dir, &big).unwrap();
        let during = listing.as_ref().is_some_and(|fd| lists(pid, fd, &parked));
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut out, &mut rest).unwrap();
        assert!(child.wait().unwrap().success(), "{rest}");
        std::fs::rename(&big, &fresh_dir).unwrap();
        std::fs::rename(&parked, &big).unwrap();
        seen.push(format!("during {during}: {}", rest.trim()));
        if !during {
            continue;
        }
        assert_eq!(rest, "old 0 fresh false\n", "renamed while the listing ran: {seen:?}");
        decided += 1;
        if decided >= 3 {
            break;
        }
    }
    if decided == 0 {
        eprintln!("inconclusive: no attempt caught the listing open across the rename: {seen:?}");
        return;
    }
    eprintln!("{decided} attempts decided: {seen:?}");
}

/// A directory below `dir` that the program may not list fails the glob
/// with that `PermissionError`, never a silent skip of its subtree, with
/// and without `follow`, and a link to it under `follow` too. Skipped as root, who may list it. Native and node.
#[test]
fn an_unreadable_directory_below_fails_the_glob() {
    if running_as_root() {
        eprintln!("skipped: root lists a mode-0000 directory");
        return;
    }
    let root = scratch("unreadable");
    let t = root.join("t");
    std::fs::create_dir_all(t.join("a/locked")).unwrap();
    std::fs::write(t.join("a/locked/x.log"), "x").unwrap();
    std::fs::write(t.join("a/ok.log"), "x").unwrap();
    std::fs::create_dir_all(t.join("b")).unwrap();
    std::fs::create_dir_all(t.join("c")).unwrap();
    // `b/to-locked` resolves (to the directory itself) and fails at its
    // listing; `c/in` can't be resolved at all (its target is inside the
    // locked directory), which `globEnter` gives as that PermissionError.
    std::os::unix::fs::symlink("../a/locked", t.join("b/to-locked")).unwrap();
    std::os::unix::fs::symlink("../a/locked/x.log", t.join("c/in")).unwrap();
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    // The node script is built first, so no failure leaves the directory
    // locked behind.
    let script = root.join("program.mjs");
    let node = node_available();
    if node {
        succeeded(invoke(
            &root,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
    }
    let shown_t = t.display().to_string();
    let arguments = [
        "run",
        "main.lsc",
        "--",
        &shown_t,
        "plain",
        "**",
        "follow",
        "**/*.log",
        "under",
        "a/*/*.log",
        "follow",
        "b/*/*",
        "plain",
        "b/*/*",
        "follow",
        "c/*/*",
        "plain",
        "c/*/*",
        "plain",
        "*.log",
    ];
    let want = "plain **: error permission
follow **/*.log: error permission
under a/*/*.log: error permission
follow b/*/*: error permission
plain b/*/*: (none)
follow c/*/*: error permission
plain c/*/*: (none)
plain *.log: (none)
";
    std::fs::set_permissions(t.join("a/locked"), std::os::unix::fs::PermissionsExt::from_mode(0o000))
        .unwrap();
    let native = invoke(&root, &arguments);
    let node_out = if node {
        Some(Command::new("node").arg(&script).args(&arguments[3..]).current_dir(&root).output())
    } else {
        None
    };
    std::fs::set_permissions(t.join("a/locked"), std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .unwrap();
    assert_eq!(succeeded(native), want, "native");
    if let Some(out) = node_out {
        assert_eq!(succeeded(out.unwrap()), want, "node");
    }
}

/// Whether this process runs as root, from `id -u`.
fn running_as_root() -> bool {
    let out = Command::new("id").arg("-u").output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim() == "0"
}

/// Swaps `a` and `b` in one step (renameat2's RENAME_EXCHANGE on Linux,
/// renamex_np's RENAME_SWAP on macOS), so neither name is ever missing.
fn exchange(a: &Path, b: &Path) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from = CString::new(a.as_os_str().as_bytes()).unwrap();
    let to = CString::new(b.as_os_str().as_bytes()).unwrap();
    #[cfg(target_os = "linux")]
    let done = {
        unsafe extern "C" {
            fn renameat2(
                old_dir: i32,
                old: *const std::ffi::c_char,
                new_dir: i32,
                new: *const std::ffi::c_char,
                flags: u32,
            ) -> i32;
        }
        // SAFETY: two NUL-terminated paths that live across the call;
        // AT_FDCWD (-100) and RENAME_EXCHANGE (2).
        unsafe { renameat2(-100, from.as_ptr(), -100, to.as_ptr(), 2) }
    };
    #[cfg(target_os = "macos")]
    let done = {
        unsafe extern "C" {
            fn renamex_np(old: *const std::ffi::c_char, new: *const std::ffi::c_char, flags: u32) -> i32;
        }
        // SAFETY: two NUL-terminated paths that live across the call;
        // RENAME_SWAP (2).
        unsafe { renamex_np(from.as_ptr(), to.as_ptr(), 2) }
    };
    assert_eq!(done, 0, "exchange {a:?} {b:?}: {}", std::io::Error::last_os_error());
}

/// Thought experiment 3 raced: a
/// thread swaps `jail/d` and `jail/link`, a link to `outside`, in one step
/// each time, while the program globs under `fs.read.under(jail)`, with
/// and without `follow`, patterns that reach `d` last (`**`, `d/*`) and in
/// the middle (`d/sub/*`), natively and on node. Each glob gives names
/// from inside, none, or a `SandboxError` (or a `NotFoundError` where a
/// listing found the name gone, and on node at times a
/// `PermissionError`, node's narrowed walk's refusal); nothing from
/// `outside` ever appears.
#[test]
fn a_directory_swapped_for_a_link_mid_glob_never_leaks() {
    let root = scratch("swap");
    let jail = root.join("jail");
    std::fs::create_dir_all(jail.join("d/sub")).unwrap();
    std::fs::write(jail.join("d/f"), "in").unwrap();
    std::fs::write(jail.join("d/sub/x"), "in").unwrap();
    std::fs::create_dir_all(root.join("outside/sub")).unwrap();
    std::fs::write(root.join("outside/secret"), "out").unwrap();
    std::fs::write(root.join("outside/sub/hidden"), "out").unwrap();
    std::os::unix::fs::symlink("../outside", jail.join("link")).unwrap();
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let exe = root.join("swap");
    succeeded(invoke(&root, &["build", "--dev", "main.lsc", "-o", exe.to_str().unwrap()]));
    let script = root.join("program.mjs");
    let node = node_available();
    if node {
        succeeded(invoke(
            &root,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
    }
    let patterns = [
        ("under", "d/*"),
        ("under", "**"),
        ("under", "d/sub/*"),
        ("underFollow", "d/*"),
        ("underFollow", "**"),
        ("underFollow", "d/sub/*"),
    ];
    let mut arguments = vec![jail.display().to_string()];
    for _ in 0..150 {
        for (mode, pattern) in patterns {
            arguments.push(mode.into());
            arguments.push(pattern.into());
        }
    }
    let mut runners: Vec<(&str, Command)> = Vec::new();
    let mut native = Command::new(&exe);
    native.args(&arguments).current_dir(&root);
    runners.push(("native", native));
    if node {
        let mut on_node = Command::new("node");
        on_node.arg(&script).args(&arguments).current_dir(&root);
        runners.push(("node", on_node));
    }
    for (name, mut command) in runners {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let swapper = {
            let (stop, jail) = (stop.clone(), jail.clone());
            std::thread::spawn(move || {
                let mut swaps = 0u64;
                while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                    exchange(&jail.join("d"), &jail.join("link"));
                    swaps += 1;
                    std::thread::sleep(std::time::Duration::from_micros(50));
                }
                if swaps % 2 == 1 {
                    exchange(&jail.join("d"), &jail.join("link"));
                }
                swaps
            })
        };
        let out = command.output().unwrap();
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let swaps = swapper.join().unwrap();
        let stdout = succeeded(out);
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines.len(), 900, "{name}: {stdout}");
        let mut refused = 0;
        for line in &lines {
            let (_, found) = line.split_once(": ").unwrap_or_else(|| panic!("{line}"));
            // node's narrowed `fs.info(path, follow: true)` gives a link
            // swapped in under it as a `PermissionError` at times, its own
            // refusal (an existing node behaviour, not this PR's).
            // On macOS a link swapped into the middle of a path is ELOOP
            // to the walk, which `fs.info` gives as a failed I/O (kind
            // `isLink` since `isLink` was named, `other` where a path comes
            // first), where Linux's ENOTDIR reads as `notFound`: a
            // refusal either way, never a path from outside.
            if found == "error sandbox"
                || found == "error notFound"
                || (name == "node" && found == "error permission")
                || (cfg!(target_os = "macos") && (found == "error other" || found == "error isLink"))
            {
                refused += 1;
                continue;
            }
            assert!(!found.starts_with("error"), "{name}: {line}");
            if found == "(none)" {
                continue;
            }
            for path in found.split(' ') {
                let leaf = path.rsplit('/').next().unwrap_or(path);
                assert!(leaf != "secret" && leaf != "hidden", "{name}: {path} from outside in {line}");
            }
        }
        eprintln!("{name}: 900 globs over {swaps} swaps, {refused} refused");
    }
}

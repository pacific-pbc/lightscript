//! `lsc fix` (compiler/lsc/fix.lsc and fix_sources.lsc), for one file, a
//! program of modules, a folder or several sources.
//!
//! 1. `lsc_fix_stands_aside_where_it_does_not_rewrite_yet` and the
//!    `lsc_fix_stands_aside_at_*` tests: where `lsc fix` did what lsc2
//!    does not do yet, lsc says it stands aside on standard output, exits
//!    2 and changes no file but the source-level rewrites of the named
//!    sources (fix_past_stop.lsc).
//! 2. `lsc_carries_lsc_base64s_last_text`: lsc2's copy of lsc/base64's
//!    last text is tests/fixtures/retired/base64.lsc.
//! 3. A `--dep` folder and the program that import one folder: lsc2 stands
//!    aside where lsc said "named twice", and writes nothing; and a named
//!    folder linked into a dependency's subfolder is the program's.
//!
//! The comparisons with `lsc fix`, which ran the Rust lsc and lsc2 on two
//! copies of each project, went with the Rust lsc's sources.
//!
//! These run lsc as lsc builds itself (stage 2) for this host, the
//! compiler that ships as `lsc`, where a fault in lsc2's own code
//! generation shows (`shipped`).

#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/readable.rs"]
mod readable;
#[path = "support/lsc.rs"]
mod shared_lsc;
#[path = "support/str_spelling.rs"]
mod str_spelling;
#[path = "support/tls_harness.rs"]
mod tls_harness;
#[path = "support/waits_guard.rs"]
mod waits_guard;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc::{cpu_limit::CheckedOutput, lsc_stage_2};
use str_spelling::find_head;
use waits_guard::{
    Contract, collect_lsc_files_recursive, lock_scratch_pkg, run_fix_waits_check, run_parallel_waits_checks,
    target_tmpdir,
};

/// A library built for node, whose task requirement a JS object may meet
/// with a promise that fails.
const FOR_NODE: &str = "// targets: node\ninterface Host:\n  fn fetch[task](self, path: str) -> str\n\nfn shown(r: str | IoError) -> str:\n  if r is IoError: return \"failed\"\n  r\n\npub fn page[task](host: Host, path: str) -> str:\n  r <= host.fetch(path)\n  shown(r)\n";

/// lsc as it ships, built by lsc itself (stage 2), which `lsc_stage_2`
/// builds for this host.
fn shipped() -> &'static Path {
    lsc_stage_2()
}

/// A fresh directory for one case.
fn scratch(name: &str) -> PathBuf {
    let directory = target_tmpdir().join("compiler-lsc-fix").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap_or_else(|e| panic!("making {}: {e}", directory.display()));
    // The logs name the folder a run was in without `..`, as
    // `CARGO_TARGET_TMPDIR` may hold one.
    directory.canonicalize().unwrap_or_else(|e| panic!("resolving {}: {e}", directory.display()))
}

/// A project in `directory`: it holds `.git`, so that it is the root lsc
/// logs in, and `files`.
fn project(directory: &Path, files: &[(&str, String)]) {
    let git = directory.join(".git");
    std::fs::create_dir_all(&git).unwrap_or_else(|e| panic!("making {}: {e}", git.display()));
    for (file, text) in files {
        let path = directory.join(file);
        let folder = path.parent().unwrap();
        std::fs::create_dir_all(folder).unwrap_or_else(|e| panic!("making {}: {e}", folder.display()));
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("writing {}: {e}", path.display()));
    }
}

/// What a command printed, byte for byte, and its exit status.
#[derive(Debug)]
struct Printed {
    status: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// `program` run with `args` in `directory`, with `lsc fix`'s log in the
/// project, which .cargo/config.toml turns off for the tests
/// (`LSC_FIX_LOG`).
fn printed(program: &Path, directory: &Path, args: &[String]) -> Printed {
    let mut command = Command::new(program);
    command.current_dir(directory).env("LSC_DIAGNOSTICS_LOG", "off").env_remove("LSC_FIX_LOG").args(args);
    let output = command
        .output()
        .unwrap_or_else(|e| panic!("starting {} in {}: {e}", program.display(), directory.display()));
    Printed { status: output.status.code(), stdout: output.stdout, stderr: output.stderr }
}

/// Each file under `directory` but `.git`, by its path under it, with its
/// bytes. In the first line of `.lightscript/fix.log` alone, `directory`
/// itself is `<dir>`, as that line names the folder its run was in.
fn files(directory: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, directory: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
        let listed = std::fs::read_dir(directory);
        for entry in listed.unwrap_or_else(|e| panic!("listing {}: {e}", directory.display())) {
            let entry = entry.unwrap_or_else(|e| panic!("listing {}: {e}", directory.display()));
            let path = entry.path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            if entry.file_type().unwrap_or_else(|e| panic!("reading {}: {e}", path.display())).is_dir() {
                walk(root, &path, found);
            } else {
                let bytes =
                    std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
                let shown = match String::from_utf8(bytes) {
                    Ok(text) if name == ".lightscript/fix.log" => {
                        let root = root.display().to_string();
                        match text.split_once('\n') {
                            Some((first, rest)) => {
                                format!("{}\n{rest}", first.replace(&root, "<dir>")).into_bytes()
                            }
                            None => text.replace(&root, "<dir>").into_bytes(),
                        }
                    }
                    Ok(text) => text.into_bytes(),
                    Err(e) => e.into_bytes(),
                };
                found.insert(name, shown);
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(directory, directory, &mut found);
    found
}

/// lsc2 carries lsc/base64's last text, which lsc's fix compiles to
/// rewrite its calls: compiler/lsc/fix_retired.lsc's
/// `fxRetiredBase64` writes tests/fixtures/retired/base64.lsc's lines, each a string.
#[test]
fn lsc_carries_lsc_base64s_last_text() {
    let lsc =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc/fix_retired.lsc"))
            .unwrap();
    // Its head spells the string type `String` or `str` (`lsc fix --str`).
    let (_, start) = find_head(&lsc, "fn fxRetiredBase64() -> str:\n  lines = [\n").expect("fxRetiredBase64");
    let end = start + lsc[start..].find("\n  ]\n").expect("the end of its lines");
    let lines: Vec<String> = lsc[start..end]
        .lines()
        .map(|line| {
            let quoted = line.trim().strip_prefix('"').and_then(|l| l.strip_suffix('"')).expect("a string");
            quoted.replace("\\\"", "\"").replace("\\\\", "\\")
        })
        .collect();
    assert_eq!(format!("{}\n", lines.join("\n")), include_str!("fixtures/retired/base64.lsc"));
}

/// A stand-aside case: its name, the project's files, the arguments of
/// `fix` and what lsc says it stands aside at.
type Aside = (&'static str, Vec<(&'static str, &'static str)>, Vec<&'static str>, &'static str);

/// Where lsc's `fix` does not rewrite yet, it says so on standard output,
/// exits 2, which `lsc fix` never does, prints nothing else and changes no
/// file, but where a named source holds old syntax: that is rewritten and
/// listed first (`rewritten` below). This runs lsc2 alone: what lsc does
/// there is m21_fix*.rs's.
#[test]
fn lsc_fix_stands_aside_where_it_does_not_rewrite_yet() {
    let lsc = shipped();
    let importer = "import words\n\nfn main[log](): print(words.get_text())\n";
    let aside: [Aside; 43] = [
        // A dropped error is placed by the text lsc read too: past the Map
        // pairs, lsc places it in `one`, sets `one` aside, and then passes
        // over the drop, which no function's body holds, for the check
        // after the fix to give. lsc stands aside at such a drop.
        (
            "dropped-error-on-one-line",
            vec![(
                "dropped.lsc",
                "error struct Oops {}\nfn makeError() -> Oops: Oops()\nfn one() -> int { Map([(\"a\", 1)]).length() } fn broken() { makeError() }\nfn main(): pass\n",
            )],
            vec!["dropped.lsc"],
            "a statement outside a function's body that drops an error yet; fix it by hand, and `lsc fix` then does the rest: dropped.lsc:3:",
        ),
        // lsc's loop pass places an error by the text before the renames,
        // where `uuid` becoming `myUuid` moves `broken`: lsc sets `myUuid`
        // aside and never reaches the loop, and lsc2 does not follow it yet.
        (
            "loop-after-a-rename-on-a-shared-line",
            vec![(
                "main.lsc",
                "fn uuid() -> int { 1 } fn broken() -> int { missing_name }\nfn step[clock](n: int in 0..9) -> int in 0..9 | IoError | null:\n  await clock.sleepMs(0)\n  if n == 0: return null\n  if n == 1: return OtherIoError(message: \"x\")\n  n\n\nfn main[clock]():\n  while x <:= step(3):\n    pass\n",
            )],
            vec!["main.lsc"],
            "an error in a function that a built-in name renamed earlier on its line moves, in a program with a loop `lsc migrate` may write yet: main.lsc:1:",
        ),
        // The same where the rename moves `b` onto a `fn` in a string of the
        // text with its Map pairs, which lsc's text does not have there.
        (
            "loop-after-renames-before-a-map-on-a-shared-line",
            vec![(
                "main.lsc",
                "fn uuid() -> int { 1 } fn one() { _ = [uuid(), uuid(), uuid(), uuid(), uuid(), uuid()] } fn b() { Map([(\"fn\", 1)])\n  missing_name\n}\nfn step[clock](n: int in 0..9) -> int in 0..9 | IoError | null:\n  await clock.sleepMs(0)\n  if n == 0: return null\n  if n == 1: return OtherIoError(message: \"x\")\n  n\n\nfn main[clock]():\n  while x <:= step(3):\n    pass\n",
            )],
            vec!["main.lsc"],
            "an error in a function that a built-in name renamed earlier on its line moves, in a program with a loop `lsc migrate` may write yet: main.lsc:2:",
        ),
        // A rename earlier on the loop's own line: lsc reads the loop's
        // tokens in the text before the rename, finds `<:=` where the
        // renamed program has `x`, and holds no loop.
        (
            "loop-after-a-rename-on-its-line",
            vec![(
                "main.lsc",
                "fn step[clock](n: int in 0..9) -> int in 0..9 | IoError | null:\n  await clock.sleepMs(0)\n  if n == 0: return null\n  if n == 1: return OtherIoError(message: \"x\")\n  n\n\nfn uuid() -> int { 1 } fn main[clock](): while x <:= step(3):\n  pass\n",
            )],
            vec!["main.lsc"],
            "a loop that goes round again after an error, after a built-in name renamed earlier on its line yet: main.lsc:7:",
        ),
        // lsc's loop pass renames `uuid` in the text before the Map pairs
        // too, at another column, and counts the rule at two places:
        // with an error
        // that sets a function aside, and without.
        (
            "rename-after-map-pairs-on-its-line",
            vec![(
                "main.lsc",
                "fn one() -> int { Map([(\"a\", 1)]).length() } fn uuid() -> int { 1 }\nfn broken() -> int: missing_name\nfn main(): pass\n",
            )],
            vec!["main.lsc"],
            "a name `lsc fix` renames after an old Map literal on its line yet: main.lsc:1:42",
        ),
        (
            "rename-after-map-pairs-on-its-line-alone",
            vec![(
                "main.lsc",
                "fn one() -> int { Map([(\"a\", 1)]).length() } fn uuid() -> int { 1 }\nfn main(): pass\n",
            )],
            vec!["main.lsc"],
            "a name `lsc fix` renames after an old Map literal on its line yet: main.lsc:1:42",
        ),
        // The same in the later file of a module of two, whose files the
        // loader lays out at line slots of their own: the place is the
        // file's own, read in `lsc fix`'s layout, in a row
        // (compiler/lsc/fix_sources.lsc, `fxSourcesPass`).
        (
            "rename-after-map-pairs-on-its-line-in-a-later-file",
            vec![
                ("main.lsc", "import m\n\nfn main[log](): log(m.two().text())\n"),
                ("m/a.lsc", "pub fn two() -> int:\n  x = 1\n  x + 1\n"),
                ("m/b.lsc", "fn one() -> int { Map([(\"a\", 1)]).length() } fn uuid() -> int { 1 }\n"),
            ],
            vec!["main.lsc"],
            "a name `lsc fix` renames after an old Map literal on its line yet: m/b.lsc:1:42",
        ),
        // lsc's loop pass links the text before the Map pairs and ends the
        // fix with that link's error, at its column there.
        (
            "link-error-after-map-pairs-on-its-line",
            vec![(
                "main.lsc",
                "fn one() -> int { Map([(\"a\", 1)]).length() } fn bad(x: nope.Type): pass\nfn main(): pass\n",
            )],
            vec!["main.lsc"],
            "an error as the program links, after an old Map literal or a renamed name on its line yet: main.lsc:1:52",
        ),
        // The same in a program of one module that lsc2 fixes linked, as a
        // `const` makes it: lsc gives the error at 2:56.
        (
            "link-error-after-map-pairs-on-its-line-linked",
            vec![(
                "main.lsc",
                "const n = 1\nfn one() -> int { Map([(\"a\", 1)]).length() } fn bad(x: nope.Type): pass\nfn main(): pass\n",
            )],
            vec!["main.lsc"],
            "an error as the program links, after an old Map literal or a renamed name on its line yet: main.lsc:2:52",
        ),
        // Stale names in a type and its argument, which lsc's link meets
        // argument first.
        (
            "stale-type-argument",
            vec![
                (
                    "main.lsc",
                    "import m\n\nfn f(x: m.Watch<m.Writer>) -> int: x.v.n\n\nfn main[log](): log(f(m.Watch(v: m.Writer(n: 1))).text())\n",
                ),
                ("m/m.lsc", "pub struct MyWatch<T>:\n  v: T\n\npub struct MyWriter:\n  n: int\n"),
            ],
            vec!["main.lsc"],
            "names an earlier `lsc fix` renamed",
        ),
        // Bare built-in names beside a folder's renamed items, where one
        // is the other's type argument, which lsc's link meets first: lsc
        // weighs them in that order, and lsc2 does not tell it yet.
        (
            "bare-type-argument",
            vec![
                ("app/a.lsc", "struct MyWatch<T>:\n  v: T\n\nstruct MyWriter:\n  n: int\n"),
                ("app/b.lsc", "fn f(x: Watch<Writer>) -> int: 1\n\nfn main[log](): log(\"hi\")\n"),
            ],
            vec!["app"],
            "bare built-in names beside items an earlier `lsc fix` may have renamed from them",
        ),
        // Old syntax that lsc's loader rewrites, then cannot, as it loads the
        // named sources, whose rules have fired by its error.
        (
            "discovery-error",
            vec![("a.lsc", "fn a():\n  ...\nnot_a_declaration\n"), ("b.lsc", "fn b() -> int: 1\n")],
            vec!["a.lsc", "b.lsc"],
            "an error as lsc loads a program for `lsc fix` yet; fix it by hand, and `lsc fix` then does the rest",
        ),
        (
            "discovery-error-missing",
            vec![("bad.lsc", "fn a():\n  ...\nnot_a_declaration\n")],
            vec!["missing.lsc", "bad.lsc"],
            "an error as lsc loads a program for `lsc fix` yet; fix it by hand, and `lsc fix` then does the rest",
        ),
        // Load errors that lsc gives otherwise: a module's code
        // for a migration, which lsc explains, and a source named twice.
        (
            "module-migration",
            vec![
                ("main.lsc", importer),
                (
                    "words/words.lsc",
                    "pub fn get_text() -> str:\n  at = \"a\".indexOf(\"a\", from: -1) ?: 0\n  at.text()\n",
                ),
            ],
            vec!["main.lsc"],
            "an error as lsc loads a program's modules yet; fix it by hand, and `lsc fix` then does the rest",
        ),
        // Paths that start `././`, which lsc shows without either.
        (
            "dot-dot-prefix",
            vec![("a.lsc", "fn main[log](): log(3.bit_and(1).text())\n"), ("b.lsc", "")],
            vec!["--check", "././a.lsc", "././b.lsc"],
            "a path that starts `././` yet: ././a.lsc",
        ),
        // A named source that a module holds, whose imports lsc finds
        // first, so a module's rule fires before another's.
        (
            "folded-module-rules",
            vec![
                (
                    "main.lsc",
                    "import alpha\nimport words\n\nfn main[log](): print(alpha.count().text() + words.get_text())\n",
                ),
                ("alpha/alpha.lsc", "pub fn count() -> int: [1].map(x -> x).length()\n"),
                ("words/words.lsc", "import beta\n\npub fn get_text() -> str:\n  beta.touch()\n  \"x\"\n"),
                ("beta/beta.lsc", "pub fn touch(): ...\n"),
            ],
            vec!["words/words.lsc", "main.lsc"],
            "a named source that a module of the program holds, which `lsc fix` does not fix yet",
        ),
        // A module that parses only file by file, once a rewrite changed
        // one of its files.
        (
            "rewritten-module-parse-error",
            vec![
                ("main.lsc", importer),
                ("words/a.lsc", "pub fn touch(): ...\n"),
                ("words/z.lsc", "#!/usr/bin/env -S lsc run\npub fn get_text() -> str: \"x\"\n"),
            ],
            vec!["main.lsc"],
            "a module that does not parse as one text",
        ),
        // Named sources that parse alone and not joined, where lsc finds
        // each one's imports apart and fails in a module.
        (
            "roots-fail-joined",
            vec![
                ("a.lsc", "fn main(): pass\n"),
                ("b.lsc", "#!/usr/bin/env -S lsc run\nimport words\nfn helper(): pass\n"),
                ("words/x.lsc", "fn bad( {\n"),
            ],
            vec!["a.lsc", "b.lsc"],
            "an error as lsc loads a program's modules yet; fix it by hand, and `lsc fix` then does the rest",
        ),
        // An import that names nothing in a later named source, which lsc
        // places in the first.
        (
            "import-in-later-root",
            vec![
                ("a.lsc", "fn main(): pass\n"),
                ("b.lsc", "import lsc/notthere\n\npub fn n() -> int: notthere.count()\n"),
            ],
            vec!["a.lsc", "b.lsc"],
            "an error as lsc loads a program's modules yet; fix it by hand, and `lsc fix` then does the rest",
        ),
        // Several named sources, one of which imports a module: lsc's rules
        // fire as it reads them, before a module takes one.
        (
            "discovery-order",
            vec![
                (
                    "main.lsc",
                    "import words\n\nfn main[log]():\n  for item in [\"z\"].map(x -> x): print(item)\n  words.later()\n",
                ),
                ("words/words.lsc", "pub fn later(): ...\n"),
            ],
            vec!["words/words.lsc", "main.lsc"],
            "a named source that a module of the program holds, which `lsc fix` does not fix yet",
        ),
        // An error as lsc loads a module: an import that names nothing past
        // a module whose old syntax it rewrites. Old syntax its
        // loader cannot rewrite in a module's file is lsc's
        // error in lsc2 too (main's d5ab0593, whose cases compared lsc2
        // with the Rust lsc and went with it).
        (
            "error-past-old-syntax",
            vec![
                ("main.lsc", importer),
                ("words/words.lsc", "import bad\n\npub fn get_text() -> str: \"x\"\n\nfn unused():\n  ...\n"),
                ("bad/bad.lsc", "import lsc/notthere\n\npub fn n() -> int: notthere.count()\n"),
            ],
            vec!["main.lsc"],
            "an error as lsc loads a program's modules yet; fix it by hand, and `lsc fix` then does the rest",
        ),
        // A program built for node, whose task requirement lsc's fix
        // widens with `IoError`: a folder, and one file.
        (
            "built-for-node",
            vec![("app/library.lsc", FOR_NODE)],
            vec!["--check", "app"],
            "a program built for node or js whose task requirements need widening with `IoError`",
        ),
        // A linked module of several files that may declare a renamed
        // built-in's name, beside a bare use of the built-in:
        // lsc2 links it as lsc does, and stands aside at the error in a
        // function that lsc's fix repairs.
        (
            "linked-renamed-builtin",
            vec![
                ("main.lsc", "import util\nfn main[log](): log(util.answer().text())\n"),
                ("util/a.lsc", "struct MyTimedOut:\n  n: int\n"),
                ("util/b.lsc", "type DeadlineError = TimedOut\npub fn answer() -> int: 1.bit_or(2)\n"),
            ],
            vec!["main.lsc"],
            "an error in a function that `lsc fix` cannot repair or set aside yet, so fix it by hand: util/b.lsc:1:",
        ),
        // A folder named `./.`, whose files lsc shows without `././`.
        (
            "dot-folder",
            vec![("main.lsc", "fn old_name() -> int: 1\nfn main[log](): log(old_name().text())\n")],
            vec!["--check", "./."],
            "a path that starts `././` yet: ",
        ),
        // A file named with a final `/`, whose folder lsc takes as the one
        // above it, where it reads a deps.lsc.
        (
            "slash-file",
            vec![("a.lsc", "fn main(): pass\n"), ("deps.lsc", "0\n")],
            vec!["a.lsc/", "a.lsc/"],
            "a path that ends `/` and names no folder, whose folder lsc takes as the one above it, where it reads a `deps.lsc` or `package.lsc`",
        ),
        // A parameter a generator takes `mut`, which lsc's fix leaves, with
        // its error, where a token of its name in the body is no use of it
        // (src/fix/generator_muts.rs, `uses`): here a closure's parameter.
        (
            "generator-mut-left",
            vec![(
                "gen.lsc",
                "fn grown(mut xs: List<int>) -> Seq<int>:\n  now xs.push(1)\n  sizes = [1].map(xs => xs + 1)\n  yield xs.length() + sizes.length()\n\nfn main[log]():\n  mut ys = [1]\n  for n in grown(mut ys):\n    log(n)\n",
            )],
            vec!["gen.lsc"],
            "an error in a function that `lsc fix` cannot repair or set aside yet, so fix it by hand: gen.lsc:1:14: a generator cannot take a `mut` parameter: its writes to `xs` would not reach the caller",
        ),
        // A generator lsc's fix copies, beside a loop that goes round again
        // after an error, which lsc holds on the text before the copy.
        (
            "generator-copy-loop",
            vec![(
                "main.lsc",
                "fn step[clock](n: int in 0..9) -> int in 0..9 | IoError | null:\n  await clock.sleepMs(0)\n  if n == 0: return null\n  if n == 1: return OtherIoError(message: \"x\")\n  n\n\nfn grown(mut xs: List<int>) -> Seq<int>:\n  now xs.push(1)\n  yield xs.length()\n\nfn main[clock]():\n  while x <:= step(3):\n    pass\n",
            )],
            vec!["main.lsc"],
            "a generator's `mut` parameter beside a loop that may go round again after an error",
        ),
        // A generator in a program with an item of a built-in name, which
        // lsc copies by the places of the program it renamed.
        (
            "generator-copy-builtin-name",
            vec![(
                "main.lsc",
                "struct Watch:\n  n: int\n\nfn grown(mut xs: List<int>) -> Seq<int>:\n  now xs.push(1)\n  yield xs.length()\n\nfn main(): pass\n",
            )],
            vec!["main.lsc"],
            "a generator's `mut` parameter in a program that links only once `lsc fix` renames an item that takes a built-in name",
        ),
        // A generator in a `--dep` folder's file, which lsc copies and
        // names, and does not write.
        (
            "generator-copy-dependency",
            vec![
                (
                    "main.lsc",
                    "import gen\n\nfn main[log]():\n  mut ys = [1]\n  for n in gen.grown(mut ys):\n    log(n)\n",
                ),
                (
                    "vendor/gen.lsc",
                    "pub fn grown(mut xs: List<int>) -> Seq<int>:\n  now xs.push(1)\n  yield xs.length()\n",
                ),
            ],
            vec!["--root-only", "--dep", "gen=vendor", "main.lsc"],
            "a generator's `mut` parameter in a file that is not the program's own yet: ",
        ),
        // A call of an lsc/ui element builder with an attribute List, which
        // lsc's fix writes with labels and a block (src/fix/ui_blocks.rs).
        (
            "ui-receiver-blocks",
            vec![(
                "view.lsc",
                "import lsc/ui as h\n\nfn view() -> h.Node<int>:\n  h.div([h.id(\"a\")], [h.text(\"hi\")])\n\nfn main[log]():\n  log(\"x\")\n",
            )],
            vec!["view.lsc"],
            "a call of an lsc/ui element builder with an attribute List yet: view.lsc",
        ),
        // A built-in a release renamed, in a signature, which lsc's fix
        // renames.
        (
            "renamed-builtin-signature",
            vec![("a.lsc", "fn probe(x: TimedOut) -> int: 1\n"), ("b.lsc", "fn main(): pass\n")],
            vec!["a.lsc", "b.lsc"],
            "an error in a function that `lsc fix` cannot repair or set aside yet, so fix it by hand: a.lsc:1:",
        ),
        // Its lines end in CRLF.
        (
            "built-for-node-crlf",
            vec![(
                "app/library.lsc",
                "// targets: node\r\ninterface Host:\r\n  fn fetch[task](self, path: str) -> str\r\n\r\npub fn page[task](host: Host, path: str) -> str:\r\n  r <= host.fetch(path)\r\n  if r is IoError: return \"failed\"\r\n  r\r\n",
            )],
            vec!["--check", "app"],
            "a program built for node or js whose task requirements need widening with `IoError`",
        ),
        // A load error past a module whose migration lsc holds, which lsc
        // explains.
        (
            "migration-before-load-error",
            vec![
                ("main.lsc", importer),
                (
                    "words/words.lsc",
                    "import bad\n\npub fn get_text() -> str:\n  at = \"a\".indexOf(\"a\", from: -1) ?: 0\n  at.text()\n",
                ),
                ("bad/bad.lsc", "import lsc/notthere\n\npub fn n() -> int: notthere.count()\n"),
            ],
            vec!["main.lsc"],
            "an error as lsc loads a program's modules yet; fix it by hand, and `lsc fix` then does the rest",
        ),
        (
            "named-twice",
            vec![("bad.lsc", "fn broken( {\n")],
            vec!["bad.lsc", "bad.lsc"],
            "an error as lsc loads a program for `lsc fix` yet; fix it by hand, and `lsc fix` then does the rest",
        ),
        // A library, which `lsc fix --fmt` builds as a program to compare
        // its formatting, and refuses.
        (
            "fmt-library",
            vec![("lib.lsc", "pub fn getX() -> int: 1.bit_or(2)\n")],
            vec!["--fmt", "lib.lsc"],
            "`--fmt` on a program that lsc's build of it may refuse",
        ),
        // A receiver that ends in an interpolated string, whose expressions'
        // tokens follow it: the plain call lsc writes before it asks whether
        // it may does not lex, and lsc's fix ends with that error.
        (
            "plain-call-interpolated",
            vec![(
                "main.lsc",
                "fn lines(s: str) -> List<str>: [s]\n\nfn main():\n  n = 1\n  _ = f'${n}'.lines()\n",
            )],
            vec!["main.lsc"],
            "a method call whose plain call `lsc migrate` would write does not read",
        ),
        // A program that binds a name an `IoError` repair writes, where lsc
        // makes none.
        (
            "io-bound",
            vec![(
                "main.lsc",
                "fn g<NotFoundError>(e: IoError, w: NotFoundError) -> bool:\n  e.kind == \"notFound\"\n\nfn main[log]():\n  log(g(OtherIoError(message: \"x\"), 1))\n",
            )],
            vec!["main.lsc"],
            "an `IoError` literal or kind test in a program that binds `NotFoundError`",
        ),
        // A `select` arm's name.
        (
            "io-select",
            vec![(
                "main.lsc",
                "fn f(e: IoError) -> bool:\n  e.kind == \"notFound\"\n\nfn main[task, log]():\n  ch = Channel<int>(capacity: 1)\n  now ch.close()\n  select:\n    NotFoundError <= ch.receive():\n      log(f(OtherIoError(message: \"x\")))\n",
            )],
            vec!["main.lsc"],
            "an `IoError` literal or kind test in a program that binds `NotFoundError`",
        ),
        // A read override, which lsc's fix does not check against its list.
        (
            "override",
            vec![("override.lsc", include_str!("compiler_lsc_n7/catalog/override-unlisted.lsc"))],
            vec!["override.lsc"],
            "a read override, without its list",
        ),
        // A call's list inside another's, both of which lose an item: lsc
        // applies the outer edit from offsets the inner one moved.
        (
            "unused-nested-lists",
            vec![(
                "nested.lsc",
                "fn pick() -> str: \"/tmp\"\nfn show[log]():\n  log(1)\nfn main[fs, clock, log]():\n  _ <= fs.readTextStrict(\"/tmp/x\")\n  await clock.sleepMs(1)\n  await show[log, fs.under(pick[clock]()), clock]()\n",
            )],
            vec!["nested.lsc"],
            "capability lists inside each other that both lose an item, as `lsc fix` removes an unused capability",
        ),
        // A second run after lsc wrote a module's use of a `path` dependency's
        // renamed item, in a module the root does not reach, no longer
        // stands aside: lsc2 leaves that module and fixes the rest
        // (builtin_names.rs, `an_unreached_module_whose_rename_link_fails_is_left`).
        // The rename of built-in names skips its link where no text writes
        // an old name (fix_builtins.lsc, `fxMayNameStale`). Where
        // that link would have failed, the pass fails too, and the rename
        // runs its link again and stands aside with its own words, as when
        // it linked first: a module of a program that imports lsc/json,
        // whose `jsonWriter` a release renamed...
        (
            "rename-skip-retry-modules",
            vec![
                (
                    "app/main.lsc",
                    "import m\nimport lsc/json\n\nfn main():\n  print(m.f())\n  print(json.jsonWriter().text())\n",
                ),
                ("app/m/a.lsc", "pub const a = a\n\npub fn f() -> int: 1\n"),
            ],
            vec!["app"],
            "a name of your own that takes a built-in name, which `lsc fix` cannot rename here yet; rename it by hand to a name that is not built in: app/m/a.lsc:1:5: error: constant `a` is defined through itself: `a` -> `a`",
        ),
        // ...one file with no import, whose own item an earlier fix renamed...
        (
            "rename-skip-retry-lone",
            vec![("main.lsc", "struct MyWatch:\n  n: int\n\nconst a = a\n\nfn main(): print(a)\n")],
            vec!["main.lsc"],
            "a name of your own that takes a built-in name, which `lsc fix` cannot rename here yet; rename it by hand to a name that is not built in: main.lsc:4:1: error: constant `a` is defined through itself: `a` -> `a`",
        ),
        // ...and one file that imports lsc/json.
        (
            "rename-skip-retry-json",
            vec![(
                "main.lsc",
                "import lsc/json\n\nconst a = a\n\nfn main(): print(json.jsonWriter().text())\n",
            )],
            vec!["main.lsc"],
            "a name of your own that takes a built-in name, which `lsc fix` cannot rename here yet; rename it by hand to a name that is not built in: main.lsc:3:1: error: constant `a` is defined through itself: `a` -> `a`",
        ),
    ];
    // Old syntax in the named sources: lsc writes its source-level
    // rewrites there before it stands aside (fix_past_stop.lsc), lists them
    // on standard error and logs them; every other file stays as it was.
    let rewritten: [(&str, &[(&str, &str)]); 3] = [
        ("discovery-error", &[("a.lsc", "fn a():\n  pass\nnot_a_declaration\n")]),
        ("discovery-error-missing", &[("bad.lsc", "fn a():\n  pass\nnot_a_declaration\n")]),
        (
            "discovery-order",
            &[
                (
                    "main.lsc",
                    "import words\n\nfn main[log]():\n  for item in [\"z\"].map(x => x): print(item)\n  words.later()\n",
                ),
                ("words/words.lsc", "pub fn later(): pass\n"),
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (name, given, args, what) in aside {
        let directory = scratch(&format!("aside-{name}"));
        let owned: Vec<(&str, String)> = given.iter().map(|(f, t)| (*f, t.to_string())).collect();
        project(&directory, &owned);
        let mut before = files(&directory);
        let edits = rewritten.iter().find(|(case, _)| *case == name).map(|(_, e)| *e);
        if let Some(edits) = edits {
            for (file, text) in edits {
                before.insert(file.to_string(), text.as_bytes().to_vec());
            }
        }
        let mut all = vec!["fix".to_string()];
        all.extend(args.iter().map(|a| a.to_string()));
        let got = printed(lsc, &directory, &all);
        let line = format!(
            "{}: stands aside: {what}",
            args.iter().find(|a| !a.starts_with('-') && !a.contains('=')).unwrap()
        );
        let stdout = String::from_utf8_lossy(&got.stdout);
        let mut after = files(&directory);
        let listed = if edits.is_some() {
            // Writer locks and their exact ignore file are stable coordination
            // metadata. All source bytes and other nested metadata still compare.
            after.retain(|file, bytes| {
                if file.ends_with("/.lightscript/local-fix.lock") {
                    assert!(bytes.is_empty(), "unexpected lock contents: {file}");
                    return false;
                }
                if file.ends_with("/.lightscript/.gitignore") {
                    assert_eq!(bytes.as_slice(), b"*\n", "unexpected lock ignore file: {file}");
                    return false;
                }
                !file.starts_with(".lightscript/")
            });
            String::from_utf8_lossy(&got.stderr).contains("lsc fix: made ")
        } else {
            got.stderr.is_empty()
        };
        let ok = got.status == Some(2)
            && stdout.starts_with(&line)
            && stdout.lines().count() == 1
            && listed
            && after == before;
        if !ok {
            let stderr = String::from_utf8_lossy(&got.stderr);
            failures.push(format!(
                "{name}: want `{line}...`, exit 2 and no change; got exit {:?}, stdout {stdout:?}, stderr {stderr:?}",
                got.status
            ));
        }
        let _ = std::fs::remove_dir_all(&directory);
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A file with a setuid or sticky bit and a rename that has a note: lsc
/// stands aside before it prints the note, so standard error stays empty.
/// Each bit is tried, as
/// tests/fix_docstrings.rs's `a_setuid_or_sticky_file_is_left_as_it_is`
/// tries them, and a bit the file system drops is skipped with a line. Off
/// macOS the setuid bit must stick, and the case fails if it didn't. On
/// macOS, whose CI sandbox drops set-ID bits, a dropped bit is skipped
/// with a line, and the case fails, as tests/fix_docstrings.rs's does,
/// where neither bit sticks.
#[cfg(unix)]
#[test]
fn lsc_fix_stands_aside_at_a_setuid_or_sticky_file_before_any_note() {
    use std::os::unix::fs::PermissionsExt;
    let text = "fn main[log]():\n  x = float64.parse(\"0\")\n  if x is ParseError: log(\"missing\")\n";
    let mut ran = Vec::new();
    for (label, mode) in [("setuid", 0o4755), ("sticky", 0o1755)] {
        let directory = scratch(&format!("aside-{label}-note"));
        project(&directory, &[("special.lsc", text.to_string())]);
        let path = directory.join("special.lsc");
        // A file system or a sandbox may refuse a bit or drop it (our macOS CI
        // host's sandbox drops setuid); either way the bit is not kept.
        let kept = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).is_ok()
            && std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777 == mode;
        if !kept {
            assert!(
                cfg!(target_os = "macos") || label != "setuid",
                "this host dropped the setuid bit of {}: nothing to stand aside at",
                path.display()
            );
            eprintln!("{label}: this file system drops the bit; skipped");
            let _ = std::fs::remove_dir_all(&directory);
            continue;
        }
        ran.push(label);
        let got = printed(shipped(), &directory, &["fix".to_string(), "special.lsc".to_string()]);
        let stdout = String::from_utf8_lossy(&got.stdout);
        let stderr = String::from_utf8_lossy(&got.stderr);
        assert_eq!(
            (got.status, stdout.as_ref(), stderr.as_ref()),
            (
                Some(2),
                "special.lsc: stands aside: a file with a setuid, setgid or sticky bit, whose mode lsc cannot keep as it writes\n",
                ""
            ),
            "{label}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{label}");
        let _ = std::fs::remove_dir_all(&directory);
    }
    assert!(!ran.is_empty(), "this host kept neither the setuid nor the sticky bit: nothing was tested");
}

/// A setuid or sticky `main.lsc` with old syntax (`'abc'`) and a link error
/// (`json.foo`): lsc stands aside at the link, and its source-level
/// rewrites past that stand-aside (fix_past_stop.lsc) stop at the file's
/// mode, whose bit lsc2's write cannot keep: the file keeps its bytes and
/// its mode, and one line on standard error says why.
/// Bits are tried and skipped as in
/// `lsc_fix_stands_aside_at_a_setuid_or_sticky_file_before_any_note`.
#[cfg(unix)]
#[test]
fn lsc_fix_writes_no_source_level_edit_in_a_setuid_or_sticky_file() {
    use std::os::unix::fs::PermissionsExt;
    let text = "import lsc/json\n\nfn main[log]():\n  log('abc')\n  log(json.foo(1))\n";
    let mut ran = Vec::new();
    for (label, mode) in [("setuid", 0o4755), ("sticky", 0o1755)] {
        let directory = scratch(&format!("past-stop-{label}"));
        project(&directory, &[("main.lsc", text.to_string())]);
        let path = directory.join("main.lsc");
        let kept = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).is_ok()
            && std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777 == mode;
        if !kept {
            assert!(
                cfg!(target_os = "macos") || label != "setuid",
                "this host dropped the setuid bit of {}: nothing to test",
                path.display()
            );
            eprintln!("{label}: this file system drops the bit; skipped");
            let _ = std::fs::remove_dir_all(&directory);
            continue;
        }
        ran.push(label);
        let got = printed(shipped(), &directory, &["fix".to_string(), "main.lsc".to_string()]);
        let stdout = String::from_utf8_lossy(&got.stdout);
        let stderr = String::from_utf8_lossy(&got.stderr);
        assert_eq!(got.status, Some(2), "{label}: {stdout}{stderr}");
        assert!(stdout.starts_with("main.lsc: stands aside: "), "{label}: {stdout}");
        assert_eq!(
            stderr,
            "lsc fix: wrote no source-level edit in main.lsc: a file with a setuid, setgid or sticky bit, whose mode lsc cannot keep as it writes\n",
            "{label}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{label}");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777, mode, "{label}");
        let _ = std::fs::remove_dir_all(&directory);
    }
    assert!(!ran.is_empty(), "this host kept neither the setuid nor the sticky bit: nothing was tested");
}

/// A folder lsc2 cannot read: lsc's write needs no read of it, and lsc2's
/// `fs.writeAtomic` opens it to sync it, so lsc stands aside before it
/// prints or writes anything.
#[cfg(unix)]
#[test]
fn lsc_fix_stands_aside_at_a_folder_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("aside-unread-folder");
    // `x` is 0300 while lsc runs: searchable and listable again if that
    // run panics, as it did on a build host on Nov 8.
    let _readable = readable::Readable::new(&directory);
    // `'abc'` is old syntax, so the source-level rewrites past the
    // stand-aside (fix_past_stop.lsc) meet the same folder and say so.
    let a = "fn old_name() -> int: 1\n\nfn quoted() -> str: 'abc'\n";
    let b = "fn main[log](): log(old_name().text())\n";
    project(&directory, &[("x/a.lsc", a.to_string()), ("x/b.lsc", b.to_string())]);
    let x = directory.join("x");
    std::fs::set_permissions(&x, std::fs::Permissions::from_mode(0o300)).unwrap();
    // Where the folder still reads, as it does for root, there is nothing
    // to test.
    let readable = std::fs::read_dir(&x).is_ok();
    let got = (!readable).then(|| {
        printed(shipped(), &directory, &["fix".to_string(), "x/a.lsc".to_string(), "x/b.lsc".to_string()])
    });
    std::fs::set_permissions(&x, std::fs::Permissions::from_mode(0o755)).unwrap();
    if let Some(got) = got {
        let stdout = String::from_utf8_lossy(&got.stdout);
        let stderr = String::from_utf8_lossy(&got.stderr);
        assert_eq!(
            (got.status, stdout.as_ref(), stderr.as_ref()),
            (
                Some(2),
                "x/a.lsc: stands aside: a file whose folder `lsc fix` cannot read, so `lsc fix` does not write it yet\n",
                "lsc fix: wrote no source-level edit in x/a.lsc: a file whose folder `lsc fix` cannot read, so `lsc fix` does not write it yet\n"
            )
        );
    }
    assert!(!directory.join(".lightscript/fix.log").exists(), "a fix.log was written");
    assert_eq!(std::fs::read_to_string(x.join("a.lsc")).unwrap(), a);
    assert_eq!(std::fs::read_to_string(x.join("b.lsc")).unwrap(), b);
    let _ = std::fs::remove_dir_all(&directory);
}

/// A `.gitignore` in `.lightscript` that is a link to nothing, where the
/// one change is a `path` dependency's file that a module the package's
/// root does not import names: lsc's write of the `.gitignore` follows the
/// link and lsc2's does not, so lsc stands aside before it prints
/// anything, as for a file of its own (`fxLogBlocked`).
#[cfg(unix)]
#[test]
fn lsc_fix_stands_aside_at_a_dangling_log_ignore_for_a_modules_dependency() {
    let directory = scratch("aside-dangling-ignore-dependency");
    let dep = "pub fn getText() -> str: 1.bit_or(2).text()\n";
    project(
        &directory,
        &[
            (
                "app/package.lsc",
                "Package(name: \"demo/app\", version: \"0.1.0\", deps: [Dep(name: \"dep\", path: \"../dep\")])\n"
                    .to_string(),
            ),
            ("app/main.lsc", "fn main(): pass\n".to_string()),
            ("app/extra/extra.lsc", "import dep\n\npub fn extraText() -> str: dep.getText()\n".to_string()),
            ("dep/package.lsc", "Package(name: \"demo/dep\", version: \"0.1.0\")\n".to_string()),
            ("dep/dep.lsc", dep.to_string()),
        ],
    );
    let log = directory.join(".lightscript");
    std::fs::create_dir_all(&log).unwrap();
    std::os::unix::fs::symlink("ignore-target", log.join(".gitignore")).unwrap();
    {
        let args = &["fix", "app"][..];
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let got = printed(shipped(), &directory, &args);
        let stdout = String::from_utf8_lossy(&got.stdout);
        let stderr = String::from_utf8_lossy(&got.stderr);
        assert_eq!(
            (got.status, stdout.as_ref(), stderr.as_ref()),
            (
                Some(2),
                "app: stands aside: a folder for `fix.log` that `lsc fix` cannot read or write a file in\n",
                ""
            ),
            "{args:?}"
        );
        assert!(!log.join("fix.log").exists(), "{args:?}");
        assert!(!log.join("ignore-target").exists(), "{args:?}");
        assert_eq!(std::fs::read_to_string(directory.join("dep/dep.lsc")).unwrap(), dep, "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// A `.lightscript` folder lsc2 cannot read: lsc writes `fix.log` there with
/// write and search permission alone, and lsc2's `fs.writeAtomic` opens it
/// to sync the log, so lsc stands aside before it prints or writes
/// anything (`fxLogBlocked`).
#[cfg(unix)]
#[test]
fn lsc_fix_stands_aside_at_a_log_folder_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("aside-unread-log");
    // `.lightscript` is 0300 while lsc runs: listable again if that run
    // panics, as it did on a build host on Nov 8.
    let _readable = readable::Readable::new(&directory);
    // `'abc'` is old syntax, so the source-level rewrites past the
    // stand-aside (fix_past_stop.lsc) meet the same log folder and say so.
    let a = "fn old_name() -> int: 1\n\nfn quoted() -> str: 'abc'\n";
    let b = "fn main[log](): log(old_name().text())\n";
    project(
        &directory,
        &[
            ("a.lsc", a.to_string()),
            ("b.lsc", b.to_string()),
            (".lightscript/.gitignore", "*\n".to_string()),
            (".lightscript/fix.log", "sentinel\n".to_string()),
        ],
    );
    let log = directory.join(".lightscript");
    std::fs::set_permissions(&log, std::fs::Permissions::from_mode(0o300)).unwrap();
    // Where the folder still reads, as it does for root, there is nothing
    // to test.
    let readable = std::fs::read_dir(&log).is_ok();
    let got = (!readable).then(|| {
        printed(shipped(), &directory, &["fix".to_string(), "a.lsc".to_string(), "b.lsc".to_string()])
    });
    std::fs::set_permissions(&log, std::fs::Permissions::from_mode(0o755)).unwrap();
    if let Some(got) = got {
        let stdout = String::from_utf8_lossy(&got.stdout);
        let stderr = String::from_utf8_lossy(&got.stderr);
        assert_eq!(
            (got.status, stdout.as_ref(), stderr.as_ref()),
            (
                Some(2),
                "a.lsc: stands aside: a folder for `fix.log` that `lsc fix` cannot read or write a file in\n",
                "lsc fix: wrote no source-level edit in a.lsc: a folder for `fix.log` that `lsc fix` cannot read or write a file in\n"
            )
        );
    }
    assert_eq!(std::fs::read_to_string(log.join("fix.log")).unwrap(), "sentinel\n");
    assert_eq!(std::fs::read_to_string(directory.join("a.lsc")).unwrap(), a);
    assert_eq!(std::fs::read_to_string(directory.join("b.lsc")).unwrap(), b);
    let _ = std::fs::remove_dir_all(&directory);
}

/// A folder lsc can read and not write: lock admission refuses the manual
/// fix before any source-level write. The source keeps its bytes and no
/// fix log is written in either the source or initiating root.
#[cfg(unix)]
#[test]
fn lsc_fix_says_why_it_wrote_no_source_level_edit_where_the_write_fails() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("past-stop-unwritable-folder");
    let _readable = readable::Readable::new(&directory);
    // `log.info`, not a bare `log`: a bare `log(x)` links even a lone file
    // (modules.lsc, `linksAlone`), so `lsc fix` would fix it as a program
    // (fix.lsc, `fxFixedAlone`), which stands aside at the unwritable file
    // rather than reach the lone file's lock admission.
    let a = "fn main[log]():\n  log.info('abc')\n";
    project(&directory, &[("x/a.lsc", a.to_string())]);
    let x = directory.join("x");
    std::fs::set_permissions(&x, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Where the folder still takes a file, as it does for root, there is
    // nothing to test.
    let probe = x.join(".probe");
    let writable = std::fs::write(&probe, "").is_ok();
    let _ = std::fs::remove_file(&probe);
    let got =
        (!writable).then(|| printed(shipped(), &directory, &["fix".to_string(), "x/a.lsc".to_string()]));
    std::fs::set_permissions(&x, std::fs::Permissions::from_mode(0o755)).unwrap();
    if let Some(got) = got {
        let stdout = String::from_utf8_lossy(&got.stdout);
        let stderr = String::from_utf8_lossy(&got.stderr);
        assert_eq!(got.status, Some(1), "{stdout}{stderr}");
        assert!(stdout.is_empty(), "{stdout}");
        assert!(stderr.contains("cannot create source lock folder"), "{stderr}");
        assert!(stderr.contains("x/.lightscript; wrote no sources"), "{stderr}");
        assert!(!directory.join(".lightscript/fix.log").exists(), "a fix.log was written");
        assert!(!x.join(".lightscript/fix.log").exists(), "a source fix.log was written");
    } else {
        eprintln!("this folder takes a file though it is 0555 (root?): skipped");
    }
    assert_eq!(std::fs::read_to_string(x.join("a.lsc")).unwrap(), a);
    let _ = std::fs::remove_dir_all(&directory);
}

/// A program named inside a vendored `--dep` folder (one with a `vendor`
/// part below the working directory) stays unwritten with `--root-only`:
/// `lsc fix --root-only --dep foo=vendor/foo
/// vendor/foo/examples/x.lsc` refuses it and writes nothing, rather than
/// rewrite the vendored copy and the modules it imports.
/// A program inside a dependency's own folder elsewhere is still written
/// (tests/m21_fix_modules.rs, `a_named_source_below_a_dependency_folder_is_written`).
/// Before, it rewrote both (the Nov 24 re-run made 4 edits in 2 files), or,
/// where the copy and the program imported one folder, stood aside at the
/// load. A folder linked into the dependency is the
/// program's even under `--root-only` (the test below).
#[test]
fn lsc_fix_root_only_refuses_a_program_named_inside_a_vendored_dependency() {
    let directory = scratch("program-inside-dep");
    project(
        &directory,
        &[
            (
                "vendor/foo/foo.lsc",
                "import examples/words\n\npub fn hello() -> str: words.get_text()\n".into(),
            ),
            ("vendor/foo/examples/words/words.lsc", "pub fn get_text() -> str: 3.bit_and(1).text()\n".into()),
            (
                "vendor/foo/examples/x.lsc",
                "import foo\n\nfn main[log](): log(foo.hello() + 3.bit_and(1).text())\n".into(),
            ),
        ],
    );
    let before = files(&directory);
    for named in ["vendor/foo/examples/x.lsc", "./vendor/foo/examples", "vendor//foo/examples/x.lsc"] {
        let args: Vec<String> =
            ["fix", "--root-only", "--dep", "foo=vendor/foo", named].iter().map(|a| a.to_string()).collect();
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_ne!(got.status, Some(0), "{named}: {said}");
        assert!(
            said.contains("is inside `--dep foo=vendor/foo`, a vendored copy, and lsc fix writes no vendored file with `--root-only`, so it wrote nothing: remove `--root-only` to repair declared local source dependencies"),
            "{named}: {said}"
        );
        assert_eq!(files(&directory), before, "{named}: a refused run wrote a file: {said}");
    }
    // A `--dep` given as an absolute path holds the relative name too.
    let absolute = format!("foo={}", directory.join("vendor/foo").display());
    let args: Vec<String> = ["fix", "--root-only", "--dep", &absolute, "vendor/foo/examples/x.lsc"]
        .iter()
        .map(|a| a.to_string())
        .collect();
    let got = printed(shipped(), &directory, &args);
    let said = format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
    assert!(said.contains("is inside `--dep foo="), "absolute --dep: {said}");
    assert_eq!(files(&directory), before, "absolute --dep: a refused run wrote a file: {said}");
    // Ordinary local scope writes the named source and its declared folder:
    // the old vendored opt-in refusal no longer applies.
    let args: Vec<String> = ["fix", "--dep", "foo=vendor/foo", "vendor/foo/examples/x.lsc"]
        .iter()
        .map(|a| a.to_string())
        .collect();
    let got = printed(shipped(), &directory, &args);
    let said = format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
    assert_eq!(got.status, Some(0), "local default: {said}");
    assert!(!said.contains("is inside `--dep"), "local default: {said}");
    assert!(
        std::fs::read_to_string(directory.join("vendor/foo/examples/x.lsc")).unwrap().contains("bitAnd"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// A checkout inside a folder named `vendor` (as `/srv/vendor/proj`) is
/// not a vendored copy under `--root-only`: only the `--dep` folder's part below the working
/// directory is read for a `vendor` part (fix_sources.lsc, `fxBelowCwd`),
/// so an earlier layout, a program named inside its own dependency's folder,
/// is still written there, while a `vendor/` folder inside the checkout is
/// still refused, as is a sibling vendored copy reached through
/// `--dep foo=../foo`. Before, the
/// whole absolute path was read, and the first case was refused.
#[test]
fn lsc_fix_reads_only_the_dependency_path_below_the_working_directory_for_vendor() {
    let directory = scratch("vendor-above-checkout").join("vendor").join("proj");
    std::fs::create_dir_all(&directory).unwrap_or_else(|e| panic!("making {}: {e}", directory.display()));
    project(
        &directory,
        &[
            ("evals/types.lsc", "pub fn size() -> int: 6.bit_and(2)\n".into()),
            ("evals/cli/main.lsc", "import evals\n\nfn main(): value = evals.size().bit_or(1)\n".into()),
            ("vendor/foo/foo.lsc", "pub fn hello() -> int: 3.bit_and(1)\n".into()),
            ("vendor/foo/examples/x.lsc", "import foo\n\nfn main(): value = foo.hello().bit_or(1)\n".into()),
        ],
    );
    for dep in ["evals=evals".to_string(), format!("evals={}", directory.join("evals").display())] {
        let args: Vec<String> = ["fix", "--root-only", "--dep", &dep, "evals/cli/main.lsc"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert!(!said.contains("a vendored copy"), "--dep {dep}: {said}");
        assert_eq!(got.status, Some(0), "--dep {dep}: {said}");
        let main = std::fs::read_to_string(directory.join("evals/cli/main.lsc")).unwrap();
        assert!(main.contains("evals.size().bitOr(1)"), "--dep {dep}: {main}");
        std::fs::write(
            directory.join("evals/cli/main.lsc"),
            "import evals\n\nfn main(): value = evals.size().bit_or(1)\n",
        )
        .unwrap();
    }
    let before = files(&directory);
    let args: Vec<String> = ["fix", "--root-only", "--dep", "foo=vendor/foo", "vendor/foo/examples/x.lsc"]
        .iter()
        .map(|a| a.to_string())
        .collect();
    let got = printed(shipped(), &directory, &args);
    let said = format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
    assert_ne!(got.status, Some(0), "{said}");
    assert!(said.contains("is inside `--dep foo=vendor/foo`, a vendored copy, and lsc fix writes no vendored file with `--root-only`, so it wrote nothing: remove `--root-only` to repair declared local source dependencies"), "{said}");
    assert_eq!(files(&directory), before, "a refused run wrote a file: {said}");
    // A `--dep` through `..` may reach a folder anywhere above, here the
    // sibling vendored copy `vendor/foo`: the whole path is read, so it is
    // refused as before.
    let sibling = directory.parent().unwrap().join("foo");
    let x = "import foo\n\nfn main(): value = foo.hello().bit_or(1)\n";
    std::fs::create_dir_all(sibling.join("examples")).unwrap();
    std::fs::write(sibling.join("foo.lsc"), "pub fn hello() -> int: 3.bit_and(1)\n").unwrap();
    std::fs::write(sibling.join("examples/x.lsc"), x).unwrap();
    let args: Vec<String> = ["fix", "--root-only", "--dep", "foo=../foo", "../foo/examples/x.lsc"]
        .iter()
        .map(|a| a.to_string())
        .collect();
    let got = printed(shipped(), &directory, &args);
    let said = format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
    assert_ne!(got.status, Some(0), "--dep foo=../foo: {said}");
    assert!(said.contains("is inside `--dep foo=../foo`, a vendored copy"), "--dep foo=../foo: {said}");
    assert_eq!(std::fs::read_to_string(sibling.join("examples/x.lsc")).unwrap(), x);
    assert_eq!(files(&directory), before, "--dep foo=../foo: a refused run wrote a file: {said}");
    let _ = std::fs::remove_dir_all(directory.parent().unwrap().parent().unwrap());
}

/// A named folder that is a link into a `--dep` folder's subfolder: lsc
/// follows the link (fix_sources.lsc, `fxDependencyFiles`), so the folder
/// is below the dependency's and its files are the program's, which the
/// fix writes, while the dependency's own module is named and not written.
#[cfg(unix)]
#[test]
fn lsc_fix_writes_a_named_folder_linked_into_a_dependency() {
    let directory = scratch("named-link-into-dep");
    let foo = "pub fn hello() -> str: 1.bit_or(2).text()\n";
    project(
        &directory,
        &[
            ("vendor/foo/foo.lsc", foo.into()),
            (
                "vendor/foo/examples/main.lsc",
                "import foo\n\nfn main[log](): log(foo.hello() + 3.bit_and(1).text())\n".into(),
            ),
        ],
    );
    std::os::unix::fs::symlink("vendor/foo/examples", directory.join("app")).unwrap();
    let args: Vec<String> =
        ["fix", "--root-only", "--dep", "foo=vendor/foo", "app"].iter().map(|a| a.to_string()).collect();
    let got = printed(shipped(), &directory, &args);
    let said = format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
    let main = std::fs::read_to_string(directory.join("vendor/foo/examples/main.lsc")).unwrap();
    assert!(main.contains("3.bitAnd(1)"), "the named folder's file was not written: {got:?}\n{said}\n{main}");
    assert_eq!(std::fs::read_to_string(directory.join("vendor/foo/foo.lsc")).unwrap(), foo, "{said}");
    assert!(said.contains("foo.lsc"), "the dependency's file is not named: {got:?}\n{said}");
    let _ = std::fs::remove_dir_all(&directory);
}

/// A folder containing only a native variant must not take the lone-own
/// partial-repair writer, even when one repair precedes an untouched error.
#[test]
fn lsc_fix_never_writes_partial_repairs_to_a_skipped_target() {
    let source = "fn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(step(\"a\"))\n\nfn step(mut state: str) -> str:\n  state\n";
    for check in [true, false] {
        let directory = scratch(if check { "target-partial-check" } else { "target-partial-write" });
        project(&directory, &[("app/main.native.lsc", source.into())]);
        let args: Vec<String> = if check { vec!["fix", "--check", "app"] } else { vec!["fix", "app"] }
            .into_iter()
            .map(str::to_string)
            .collect();
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_eq!(std::fs::read_to_string(directory.join("app/main.native.lsc")).unwrap(), source, "{said}");
        assert!(said.contains("skipped `app/main.native.lsc`: target-marked file"), "{said}");
        assert!(!said.contains(": would fix"), "{said}");
        assert!(!said.contains(": fixed"), "{said}");
        assert!(!said.contains("1 file"), "a skipped file counted as an edit: {said}");
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// A folder's target variants are skipped, not a reason to skip
/// the folder. The selected native variant remains context; even a broken
/// non-native variant is never parsed or rewritten. Check and write agree.
#[test]
fn lsc_fix_skips_target_variants_and_fixes_the_folders_other_files() {
    let ordinary = "fn main[log](): log(3.bit_and(1).text())\n";
    let variants = [
        ("app/host.native.lsc", "fn selected() -> int:    1\n"),
        ("app/host.js.lsc", "fn broken( {\n"),
        ("app/page.dom.lsc", "import nonexistent\n"),
        ("app/server.node.lsc", "not_a_declaration\n"),
    ];
    for format in [false, true] {
        let directory = scratch(if format { "target-skips-fmt" } else { "target-skips" });
        let mut source = vec![("app/main.lsc", ordinary.into())];
        source.extend(variants.iter().map(|(file, text)| (*file, (*text).into())));
        project(&directory, &source);
        for check in [true, false] {
            let mut args = vec!["fix".to_string()];
            if check {
                args.push("--check".into());
            }
            if format {
                args.push("--fmt".into());
            }
            args.push("app".into());
            let got = printed(shipped(), &directory, &args);
            let said =
                format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
            assert_eq!(got.status, Some(if check { 3 } else { 0 }), "{said}");
            assert!(!said.contains("stands aside"), "{said}");
            for (file, text) in variants {
                assert_eq!(std::fs::read_to_string(directory.join(file)).unwrap(), text, "{said}");
                let skip = format!("skipped `{file}`: target-marked file; left unchanged");
                assert_eq!(said.matches(&skip).count(), 1, "{said}");
            }
            let actual = std::fs::read_to_string(directory.join("app/main.lsc")).unwrap();
            if check {
                assert_eq!(actual, ordinary, "{said}");
            } else {
                assert!(actual.contains("3.bitAnd(1)"), "{said}\n{actual}");
            }
        }
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// The same skip applies inside an imported folder and a declared local dependency. The
/// native variant supplies an exported function, so simply dropping all
/// variants from the loader could not make this ordinary-file repair.
#[test]
fn lsc_fix_skips_target_variants_in_imports_and_writable_dependencies() {
    for dependency in [false, true] {
        let directory = scratch(if dependency { "target-deps" } else { "target-imports" });
        let root = "import words\n\nfn main[log](): log(words.value().text() + 3.bit_and(1).text())\n";
        let ordinary = "pub fn common() -> int: 3.bit_or(1)\n";
        let native = "pub fn value() -> int: 1\n";
        let broken = "fn broken( {\n";
        let folder = if dependency { "vendor/words" } else { "words" };
        let common_path = format!("{folder}/core.lsc");
        let native_path = format!("{folder}/value.native.lsc");
        let js_path = format!("{folder}/value.js.lsc");
        project(
            &directory,
            &[
                ("main.lsc", root.into()),
                (&common_path, ordinary.into()),
                (&native_path, native.into()),
                (&js_path, broken.into()),
            ],
        );
        for check in [true, false] {
            let mut args = vec!["fix".to_string()];
            if dependency {
                args.extend(["--dep".into(), "words=vendor/words".into()]);
            }
            if check {
                args.push("--check".into());
            }
            args.push("main.lsc".into());
            let got = printed(shipped(), &directory, &args);
            let said =
                format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
            assert_eq!(got.status, Some(if check { 3 } else { 0 }), "{said}");
            assert!(!said.contains("stands aside"), "{said}");
            for (file, text) in [(&native_path, native), (&js_path, broken)] {
                assert_eq!(std::fs::read_to_string(directory.join(file)).unwrap(), text, "{said}");
                assert!(said.contains(&format!("skipped `{file}`: target-marked file")), "{said}");
            }
            let actual = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
            assert_eq!(actual, if check { root.into() } else { root.replace("bit_and", "bitAnd") }, "{said}");
            let common = std::fs::read_to_string(directory.join(&common_path)).unwrap();
            assert_eq!(
                common,
                if check { ordinary.into() } else { ordinary.replace("bit_or", "bitOr") },
                "{said}"
            );
        }
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// Do not publish half a cross-file capability repair. Independent
/// source-level fixes in ordinary files still run past that conservative
/// semantic stop; neither --check nor a write touches the target file.
#[test]
fn lsc_fix_keeps_coordinated_target_edits_atomic_and_makes_independent_source_edits() {
    let root = "fn main():\n  text = 'hello'\n  emit(text)\n";
    let target = "fn emit(text: str):\n  log(text)\n";
    for check in [true, false] {
        let directory = scratch(if check { "target-atomic-check" } else { "target-atomic-write" });
        project(&directory, &[("app/main.lsc", root.into()), ("app/emit.native.lsc", target.into())]);
        let args: Vec<String> = if check { vec!["fix", "--check", "app"] } else { vec!["fix", "app"] }
            .into_iter()
            .map(str::to_string)
            .collect();
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_eq!(got.status, Some(2), "{said}");
        assert!(said.contains("edits that would also change skipped target-marked file"), "{said}");
        assert_eq!(std::fs::read_to_string(directory.join("app/emit.native.lsc")).unwrap(), target, "{said}");
        let actual = std::fs::read_to_string(directory.join("app/main.lsc")).unwrap();
        assert_eq!(actual, if check { root.into() } else { root.replace("'hello'", "\"hello\"") }, "{said}");
        assert!(!actual.contains("main[log]"), "a coordinated caller edit leaked: {actual}");
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// Naming an imported target file skips its linked repairs and formatting.
#[test]
fn lsc_fix_skips_a_named_target_file() {
    let source = "import value\n\npub fn selected() -> int: value.answer()\n";
    for check in [true, false] {
        let directory = scratch(if check { "named-target-check" } else { "named-target-write" });
        project(
            &directory,
            &[
                ("app/broken.native.lsc", source.into()),
                ("app/value.lsc", "pub fn answer() -> int: 1\n".into()),
            ],
        );
        let mut args = vec!["fix".to_string(), "--fmt".into()];
        if check {
            args.push("--check".into());
        }
        args.push("app/broken.native.lsc".into());
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_eq!(got.status, Some(0), "{said}");
        assert_eq!(
            said.matches("skipped `app/broken.native.lsc`: target-marked file; left unchanged").count(),
            1,
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(directory.join("app/broken.native.lsc")).unwrap(),
            source,
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// A failed legacy rewrite has not established lone-file eligibility. In
/// particular an imported target must not write a successful earlier rule.
#[test]
fn lsc_fix_keeps_imported_targets_unchanged_after_a_partial_legacy_rewrite() {
    let source = "import value\nimport stdio\n\nfn main[log]():\n  log(\"hi\")\n  f = (x) => { x }\n";
    for check in [true, false] {
        let directory =
            scratch(if check { "target-partial-legacy-check" } else { "target-partial-legacy-write" });
        project(
            &directory,
            &[
                ("app/main.native.lsc", source.into()),
                ("app/value.lsc", "pub fn answer() -> int: 1\n".into()),
            ],
        );
        let args: Vec<String> = if check {
            vec!["fix", "--check", "app/main.native.lsc"]
        } else {
            vec!["fix", "app/main.native.lsc"]
        }
        .into_iter()
        .map(str::to_string)
        .collect();
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_eq!(got.status, Some(1), "{said}");
        assert_eq!(std::fs::read_to_string(directory.join("app/main.native.lsc")).unwrap(), source, "{said}");
        assert!(!said.contains("lsc fix: capability-imports"), "an unwritten edit was counted: {said}");
        assert!(!said.contains("`import stdio` ->"), "an unwritten edit was reported: {said}");
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// A package's otherwise-unreached module uses the same target write boundary.
#[test]
fn lsc_fix_skips_targets_in_an_unreached_package_module() {
    let ordinary = "pub fn common() -> int: 3.bit_or(1)\n";
    let native = "pub fn selected() -> int: 1\n";
    let broken = "fn broken( {\n";
    let directory = scratch("unreached-target-skips");
    project(
        &directory,
        &[
            ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\")\n".into()),
            ("app/main.lsc", "fn main(): pass\n".into()),
            ("app/extra/core.lsc", ordinary.into()),
            ("app/extra/host.native.lsc", native.into()),
            ("app/extra/host.js.lsc", broken.into()),
        ],
    );
    for check in [true, false] {
        let args: Vec<String> = if check { vec!["fix", "--check", "app"] } else { vec!["fix", "app"] }
            .into_iter()
            .map(str::to_string)
            .collect();
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_eq!(got.status, Some(if check { 3 } else { 0 }), "{said}");
        for (path, text) in [("app/extra/host.native.lsc", native), ("app/extra/host.js.lsc", broken)] {
            assert_eq!(std::fs::read_to_string(directory.join(path)).unwrap(), text, "{said}");
            assert_eq!(
                said.matches(&format!("skipped `{path}`: target-marked file; left unchanged")).count(),
                1,
                "{said}"
            );
        }
        let actual = std::fs::read_to_string(directory.join("app/extra/core.lsc")).unwrap();
        assert_eq!(
            actual,
            if check { ordinary.into() } else { ordinary.replace("bit_or", "bitOr") },
            "{said}"
        );
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// The lone-file failure and its folder retry share already-reported skips.
#[test]
fn lsc_fix_reports_imported_targets_once_across_a_folder_retry() {
    let ready = "import words\n\nfn ready(i: Inbox):\n  i.send(words.value())\n";
    let main = "interface Inbox:\n  fn send[log](self, s: str)\n\nstruct Po impl Inbox:\n  n: int\n\n  fn send[log](self, s: str):\n    log(s)\n\nfn main[log]():\n  ready(Po(n: 1) as Inbox)\n";
    let native = "pub fn value() -> str: \"hi\"\n";
    for check in [true, false] {
        let directory = scratch(if check { "target-retry-check" } else { "target-retry-write" });
        project(
            &directory,
            &[
                ("app/main.lsc", main.into()),
                ("app/ready.lsc", ready.into()),
                ("app/words/value.native.lsc", native.into()),
            ],
        );
        let args: Vec<String> =
            if check { vec!["fix", "--check", "app/ready.lsc"] } else { vec!["fix", "app/ready.lsc"] }
                .into_iter()
                .map(str::to_string)
                .collect();
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_eq!(got.status, Some(if check { 3 } else { 0 }), "{said}");
        assert!(said.contains("needs its folder"), "the retry was not reached: {said}");
        assert_eq!(
            said.matches("skipped `app/words/value.native.lsc`: target-marked file; left unchanged").count(),
            1,
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(directory.join("app/words/value.native.lsc")).unwrap(),
            native,
            "{said}"
        );
        let actual = std::fs::read_to_string(directory.join("app/ready.lsc")).unwrap();
        assert_eq!(
            actual,
            if check { ready.into() } else { ready.replace("fn ready(", "fn ready[log](") },
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// A target's own legacy syntax is left alone and the refusal gives an honest next step.
#[test]
fn lsc_fix_explains_a_skipped_targets_own_legacy_edit() {
    let target = "fn selected() -> str: 'hello'\n";
    for check in [true, false] {
        let directory = scratch(if check { "target-legacy-check" } else { "target-legacy-write" });
        project(
            &directory,
            &[("app/main.lsc", "fn main(): pass\n".into()), ("app/host.native.lsc", target.into())],
        );
        let args: Vec<String> = if check { vec!["fix", "--check", "app"] } else { vec!["fix", "app"] }
            .into_iter()
            .map(str::to_string)
            .collect();
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_eq!(got.status, Some(2), "{said}");
        assert!(
            said.contains("edits that would also change skipped target-marked file `app/host.native.lsc`"),
            "{said}"
        );
        assert!(said.contains("fix that file by hand, then run `lsc fix` again"), "{said}");
        assert!(!said.contains("coordinated edits"), "{said}");
        assert_eq!(std::fs::read_to_string(directory.join("app/host.native.lsc")).unwrap(), target, "{said}");
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// The removed opt-in is a loud upgrade error, not an alias or ignored
/// argument, including when combined with an optional transform.
#[test]
fn lsc_fix_deps_is_a_removed_option_and_writes_nothing() {
    for flags in
        [&["--deps"][..], &["--fluent", "--deps"][..], &["--fmt", "--deps"][..], &["--prod", "--deps"][..]]
    {
        let directory = scratch("removed-deps");
        let source = "fn main(): value = 3.bit_or(1)\n";
        project(&directory, &[("main.lsc", source.into())]);
        let before = files(&directory);
        let mut args = vec!["fix".to_string()];
        args.extend(flags.iter().map(|flag| (*flag).to_string()));
        args.push("main.lsc".to_string());
        let got = printed(shipped(), &directory, &args);
        let said =
            format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        assert_eq!(got.status, Some(1), "{flags:?}: {said}");
        assert!(said.contains("lsc fix: --deps was removed: ordinary fix now repairs declared local --dep and root deps.lsc sources by default; use --root-only to leave dependencies unwritten; package.lsc path dependencies are not included; --fmt and --prod are root-only: format a dependency with lsc fmt --write <folder>, or run lsc fix --prod with that dependency as the named root"), "{flags:?}: {said}");
        assert_eq!(files(&directory), before, "{flags:?}: a removed option wrote files: {said}");
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// Dry runs have no log or metadata writes, so a dangling log ignore is
/// irrelevant: report the source repair without following that link.
#[cfg(unix)]
#[test]
fn lsc_fix_check_ignores_a_dangling_log_ignore_and_writes_nothing() {
    let directory = scratch("check-dangling-log-ignore");
    let source = "fn main(): print(3.bit_or(1))\n";
    project(&directory, &[("main.lsc", source.to_string())]);
    let before = files(&directory);
    let log = directory.join(".lightscript");
    std::fs::create_dir_all(&log).unwrap();
    std::os::unix::fs::symlink("ignore-target", log.join(".gitignore")).unwrap();
    let got =
        printed(shipped(), &directory, &["fix".to_string(), "--check".to_string(), "main.lsc".to_string()]);
    let said = format!("{}{}", String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
    assert_eq!(got.status, Some(3), "{said}");
    assert!(said.contains("bitOr"), "{said}");
    assert!(!log.join("fix.log").exists(), "{said}");
    assert!(!log.join("ignore-target").exists(), "{said}");
    assert_eq!(std::fs::read_link(log.join(".gitignore")).unwrap(), Path::new("ignore-target"));
    assert_eq!(std::fs::read_dir(&log).unwrap().count(), 1, "{said}");
    std::fs::remove_file(log.join(".gitignore")).unwrap();
    assert_eq!(files(&directory), before, "a dry run wrote files: {said}");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn manifest_path_dependencies_are_reported_but_never_written_by_local_default() {
    let directory = scratch("manifest-path-readonly");
    project(&directory, &[
        ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"dep\", path: \"../dep\")])\n".to_string()),
        ("app/main.lsc", "import dep\n\nfn main[log](): log(dep.get_text())\n".to_string()),
        ("dep/package.lsc", "Package(name: \"demo/dep\", version: \"0.1.0\")\n".to_string()),
        ("dep/dep.lsc", "pub fn get_text() -> str: 1.bit_or(2).text()\n".to_string()),
    ]);
    let before = files(&directory);
    let got = printed(shipped(), &directory, &["fix".to_string(), "app".to_string()]);
    let stderr = String::from_utf8_lossy(&got.stderr);
    assert_eq!(got.status, Some(0), "{stderr}");
    assert!(got.stdout.is_empty());
    assert!(stderr.contains("dep/dep.lsc: would fix (dependency; not written)"), "{stderr}");
    assert!(stderr.contains("1 edit in 1 dependency file not written"), "{stderr}");
    let mut after = files(&directory);
    after.retain(|file, _| !file.starts_with(".lightscript/"));
    assert_eq!(after, before, "a package path dependency or root source changed: {stderr}");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn declared_local_generator_sources_are_repaired_by_default() {
    let directory = scratch("generator-copy-local-default");
    let main = "import gen\n\nfn main[log]():\n  mut ys = [1]\n  for n in gen.grown(mut ys):\n    log(n)\n";
    let generator = "pub fn grown(mut xs: List<int>) -> Seq<int>:\n  now xs.push(1)\n  yield xs.length()\n";
    project(&directory, &[("main.lsc", main.to_string()), ("vendor/gen.lsc", generator.to_string())]);
    let got = printed(shipped(), &directory, &["fix", "--dep", "gen=vendor", "main.lsc"].map(str::to_string));
    let stderr = String::from_utf8_lossy(&got.stderr);
    assert_eq!(got.status, Some(0), "{stderr}");
    assert!(stderr.contains("vendor/gen.lsc: fixed (local dependency source)"), "{stderr}");
    let main_fixed = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    assert_eq!(main_fixed, main.replace("gen.grown(mut ys)", "gen.grown(ys)"));
    let generator_fixed = std::fs::read_to_string(directory.join("vendor/gen.lsc")).unwrap();
    assert_eq!(
        generator_fixed,
        "pub fn grown(xs: List<int>) -> Seq<int>:\n  mut xs_copy = xs\n  now xs_copy.push(1)\n  yield xs_copy.length()\n"
    );
    assert!(!directory.join("vendor/.lightscript/fix.log").exists());
    let _ = std::fs::remove_dir_all(&directory);
}

fn collect_packages_and_tests(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();

    let mut is_pkg_or_tests = false;
    let mut subdirs = Vec::new();
    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            subdirs.push(path);
        } else if name == "package.lsc" || name.ends_with(".test.lsc") {
            is_pkg_or_tests = true;
        }
    }
    if is_pkg_or_tests {
        let rel = dir.strip_prefix(base).unwrap().to_str().unwrap().to_string();
        out.push(rel);
    }
    for sub in subdirs {
        collect_packages_and_tests(&sub, base, out);
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap_or_else(|e| panic!("cannot create {}: {e}", dst.display()));
    let mut entries: Vec<PathBuf> = std::fs::read_dir(src)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", src.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let target = dst.join(name);
        if path.is_dir() {
            copy_dir_recursive(&path, &target);
        } else if path.is_file() {
            std::fs::copy(&path, &target)
                .unwrap_or_else(|e| panic!("cannot copy {} to {}: {e}", path.display(), target.display()));
        }
    }
}

fn rewrite_relative_pkg_paths(manifest: &str, src_dir: &Path) -> String {
    let mut out = String::with_capacity(manifest.len());
    let mut rest = manifest;
    while let Some(at) = rest.find("path: \"") {
        let prefix_end = at + "path: \"".len();
        out.push_str(&rest[..prefix_end]);
        let after = &rest[prefix_end..];
        let Some(quote) = after.find('"') else {
            out.push_str(after);
            return out;
        };
        let rel = &after[..quote];
        if Path::new(rel).is_absolute() {
            out.push_str(rel);
        } else {
            let abs = src_dir.join(rel).canonicalize().unwrap_or_else(|e| {
                panic!("cannot resolve dep path `{rel}` from {}: {e}", src_dir.display())
            });
            out.push_str(abs.to_str().unwrap());
        }
        out.push('"');
        rest = &after[quote + 1..];
    }
    out.push_str(rest);
    out
}

fn stage_unlocked_package(lsc: &Path, checkout: &Path, rel: &str, scratch_root: &Path) -> PathBuf {
    let src_dir = checkout.join(rel);
    let dst_dir = scratch_root.join(rel.replace('/', "_"));
    copy_dir_recursive(&src_dir, &dst_dir);
    let manifest_path = dst_dir.join("package.lsc");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", manifest_path.display()));
    std::fs::write(&manifest_path, rewrite_relative_pkg_paths(&manifest, &src_dir)).unwrap();
    lock_scratch_pkg(lsc, &dst_dir);
    dst_dir
}

fn stage_submodule_wrapped_package(lsc: &Path, checkout: &Path, rel: &str, scratch_root: &Path) -> PathBuf {
    let src_dir = checkout.join(rel);
    let dst_dir = scratch_root.join(rel.replace('/', "_"));
    std::fs::create_dir_all(&dst_dir).unwrap();
    match rel {
        "lib/sqlite" => {
            // `lib/sqlite/sqlite.lsc` only exports `sqliteVersion()`; copy every
            // non-package submodule directory (`api`, `btree`, `os`, `pager`,
            // `vm`, `wal`, ...) and import them all from a synthetic root file
            // so `lsc fix --waits` checks the entire engine.
            let manifest = std::fs::read_to_string(src_dir.join("package.lsc")).unwrap();
            std::fs::write(dst_dir.join("package.lsc"), rewrite_relative_pkg_paths(&manifest, &src_dir))
                .unwrap();
            std::fs::copy(src_dir.join("sqlite.lsc"), dst_dir.join("sqlite.lsc")).unwrap();
            let mut entries: Vec<PathBuf> =
                std::fs::read_dir(&src_dir).unwrap().map(|entry| entry.unwrap().path()).collect();
            entries.sort();
            let mut imports = String::new();
            for path in entries {
                if !path.is_dir() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if name.starts_with('.')
                    || name == "tests"
                    || name == "harness"
                    || path.join("package.lsc").is_file()
                {
                    continue;
                }
                let mut sub_files = Vec::new();
                collect_lsc_files_recursive(&path, &mut sub_files);
                // A folder whose sources all sit in a `tests` or `harness`
                // folder below it (`xgate/`, which holds only the test
                // program `xgate/tests`) is no module of the engine.
                sub_files.retain(|f| {
                    !f.strip_prefix(&path)
                        .map(|r| {
                            r.components().any(|c| c.as_os_str() == "tests" || c.as_os_str() == "harness")
                        })
                        .unwrap_or(false)
                });
                if sub_files.is_empty() {
                    continue;
                }
                copy_dir_recursive(&path, &dst_dir.join(name));
                imports.push_str(&format!("import {name}\n"));
            }
            assert!(
                imports.contains("import api\n") && imports.contains("import os\n"),
                "lib/sqlite staging missed expected submodules:\n{imports}"
            );
            imports.push_str("\nfn _touch():\n  _ = sqliteVersion()\n");
            std::fs::write(dst_dir.join("all_submodules.lsc"), imports).unwrap();
        }
        "lib/sqlite_disk" => {
            // Standalone `lsc check --lib lib/sqlite_disk` hits method/function
            // name shadowing on `vacuumInto`; placing `lib/sqlite_disk`'s sources
            // in a submodule of a scratch wrapper keeps them owned while checking
            // them as an imported module.
            let sub_dir = dst_dir.join("disk");
            std::fs::create_dir_all(&sub_dir).unwrap();
            for entry in std::fs::read_dir(&src_dir).unwrap() {
                let path = entry.unwrap().path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if path.is_file() && name.ends_with(".lsc") && name != "package.lsc" {
                    std::fs::copy(&path, sub_dir.join(name)).unwrap();
                }
            }
            let sqlite_abs = checkout.join("lib/sqlite").canonicalize().unwrap();
            std::fs::write(
                dst_dir.join("package.lsc"),
                format!(
                    "Package(\n  name: \"tmp/wrap_disk\"\n  version: \"0.1.0\"\n  capabilities: [fs, random]\n  deps: [Dep(name: \"sqlite\", path: \"{}\")]\n)\n",
                    sqlite_abs.display()
                ),
            )
            .unwrap();
            std::fs::write(dst_dir.join("main.lsc"), "import disk\n\nfn main():\n  _ = disk.options()\n")
                .unwrap();
        }
        "lib/ui" => {
            // Standalone `lsc check --lib lib/ui` treats HTML `pub fn main<M>`
            // as a program entry point; checking `lib/ui` as a submodule of a
            // scratch wrapper verifies all `lib/ui/*.lsc` files directly.
            let sub_dir = dst_dir.join("ui");
            std::fs::create_dir_all(&sub_dir).unwrap();
            for entry in std::fs::read_dir(&src_dir).unwrap() {
                let path = entry.unwrap().path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if path.is_file() && name.ends_with(".lsc") && name != "package.lsc" {
                    std::fs::copy(&path, sub_dir.join(name)).unwrap();
                }
            }
            let json_abs = checkout.join("lib/json").canonicalize().unwrap();
            std::fs::write(
                dst_dir.join("package.lsc"),
                format!(
                    "Package(\n  name: \"tmp/wrap_ui\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: [Dep(name: \"json\", path: \"{}\")]\n)\n",
                    json_abs.display()
                ),
            )
            .unwrap();
            std::fs::write(
                dst_dir.join("main.lsc"),
                "import ui\n\nfn main():\n  _n: ui.Node<int> = ui.text(\"ok\")\n",
            )
            .unwrap();
        }
        other => panic!("unexpected LIB_WAITS_SUBMODULE_WRAPPED_PKGS entry `{other}`"),
    }
    lock_scratch_pkg(lsc, &dst_dir);
    dst_dir
}

/// Stages the 7 synthetic programs covering all 6 non-package TLS harness
/// folders under `lib/tls/harness/` and `lib/tls_client/harness/` using the
/// single shared staging module `tests/support/tls_harness.rs`.
fn stage_tls_harness_programs(
    lsc: &Path,
    checkout: &Path,
    scratch_root: &Path,
) -> Vec<(String, PathBuf, Vec<String>)> {
    let check_args = || vec!["fix".into(), "--waits".into(), "--check".into(), ".".into()];
    tls_harness::stage_all_harness_programs(checkout, scratch_root, |dir| lock_scratch_pkg(lsc, dir))
        .into_iter()
        .map(|(label, dst)| (label, dst, check_args()))
        .collect()
}

/// Every standalone package and test folder under `compiler/` keeps explicit
/// `waits` on all waiting declarations. Hidden runtime modules under
/// `compiler/lsc/carried/` have no `package.lsc`, are not standalone packages,
/// and are checked when the compiler's `waits` error enforcement lands.
#[test]
fn compiler_packages_have_explicit_waits() {
    compiler_packages_have_explicit(Contract::Waits);
}

/// Every standalone package and test folder under `compiler/` keeps an explicit
/// `@inline` on each exported block function and exported generator (`lsc fix
/// --inline-contracts --check` finds none left). Hidden runtime modules under
/// `compiler/lsc/carried/` have no `package.lsc`, are not standalone packages and
/// are not checked here; their one exported generator, `fs.walk` (`fs_walk.lsc`),
/// has no `@inline` yet and is left for the compiler-error enforcement PR that
/// checks the hidden modules directly.
#[test]
fn compiler_packages_have_explicit_inline_contracts() {
    compiler_packages_have_explicit(Contract::InlineContracts);
}

fn compiler_packages_have_explicit(contract: Contract) {
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut packages = Vec::new();
    collect_packages_and_tests(&checkout.join("compiler"), &checkout, &mut packages);
    assert!(
        packages.iter().any(|p| p == "compiler/lsc"),
        "walk of compiler/ missed compiler/lsc: {packages:?}"
    );
    let lsc = shipped();
    for pkg in &packages {
        let args = contract.args(vec![
            "fix".into(),
            "--waits".into(),
            "--tests".into(),
            "--check".into(),
            pkg.clone(),
        ]);
        if let Err(text) = run_fix_waits_check(lsc, contract, &checkout, &args, None) {
            panic!(
                "`{pkg}` has {} (run `lsc {}`):\n{text}",
                contract.what(),
                args[..args.len() - 2].join(" ") + " " + pkg
            );
        }
    }
}

/// Packages under `lib/` that cannot currently be checked by `lsc fix --waits`
/// or `lsc fix --inline-contracts`. Each entry must exist in the walk of `lib/`
/// and carry a non-empty reason so no package can silently evade
/// `lib_packages_have_explicit_waits` or `lib_packages_have_explicit_inline_contracts`.
const LIB_WAITS_EXCLUDED: &[(&str, &str)] = &[(
    "lib/page",
    "targets: [dom] package annotated with explicit waits by hand (it compiles and passes tests/dom_app.rs; no tool checks completeness); standalone lsc fix --waits cannot check it because dom.* ops require the carried lsc::page:: prefix (typer_operations.lsc) and transitive dep lib/outbox pulls in lib/testing (env unavailable on dom); dropped once compiler waits enforcement checks carried lsc/page directly; for --inline-contracts, read by hand when the contracts were added: no pub fn takes a block or returns Seq, and no tool re-checks it",
)];

/// Folders under `lib/` checked one `.lsc` file at a time (recursively,
/// skipping `package.lsc`) by `lsc fix --waits --check <file>`.
const LIB_WAITS_PER_FILE_DIRS: &[(&str, &str)] = &[
    ("lib/web/deadline", "holds multiple standalone test_*.lsc programs sharing one package.lsc"),
    (
        "lib/sqlite/harness/tclx/lib",
        "top-level tclx_lib.lsc is comment-only with code in submodules; each submodule file checks individually",
    ),
];

/// Packages under `lib/` that intentionally keep no `package.lock` in git; each
/// is copied into a scratch directory, locked with `lsc pkg lock .`, and
/// checked by `lsc fix --waits --tests --check`.
const LIB_WAITS_UNLOCKED_PKGS: &[(&str, &str)] = &[
    ("lib/crdt/tests/benchmark", "benchmark harness keeps no package.lock"),
    ("lib/search/harness", "harness keeps no package.lock; locked and built in tests/l4_search.rs"),
    ("lib/sqlite/tests/deps/fault", "test helper dep keeps no package.lock"),
    ("lib/tls_roots/harness", "harness keeps no package.lock; locked and built in tests/l8_tls_roots.rs"),
    ("lib/which/harness", "harness keeps no package.lock; locked and built in tests/l5_which.rs"),
    ("lib/yaml/parity/tests/v02", "parity fixture package keeps no package.lock"),
];

/// Packages under `lib/` checked via a locked scratch wrapper so submodules or
/// root-module name collisions (`main`, `vacuumInto`) do not prevent
/// `lsc fix --waits --check` from checking every file in the package.
const LIB_WAITS_SUBMODULE_WRAPPED_PKGS: &[(&str, &str)] = &[
    (
        "lib/sqlite",
        "root sqlite.lsc only exports sqliteVersion(); wrapper imports every non-package submodule so the full engine is checked",
    ),
    (
        "lib/sqlite_disk",
        "standalone lsc check --lib hits vacuumInto method/function shadowing; wrapper checks disk.lsc as an owned submodule",
    ),
    (
        "lib/ui",
        "standalone lsc check --lib treats HTML pub fn main<M> as entry main; wrapper checks all lib/ui/*.lsc as an owned submodule",
    ),
];

fn validate_special_list<'a>(
    name: &str,
    entries: &[(&'a str, &'a str)],
    found_set: &BTreeSet<&str>,
    claimed: &mut BTreeSet<&'a str>,
) -> BTreeSet<&'a str> {
    let mut set = BTreeSet::new();
    for &(pkg, reason) in entries {
        assert!(!reason.trim().is_empty(), "{name} entry `{pkg}` must have a documented reason");
        assert!(set.insert(pkg), "duplicate {name} entry `{pkg}`");
        assert!(claimed.insert(pkg), "{name} entry `{pkg}` must not overlap another special list");
        assert!(
            found_set.contains(pkg),
            "{name} entry `{pkg}` does not match any package/test folder under lib/"
        );
    }
    set
}

/// Every standalone package, test folder, non-package TLS harness, and
/// top-level test file under `lib/` keeps explicit `waits` on all waiting
/// declarations, apart from the exact documented exclusions in
/// `LIB_WAITS_EXCLUDED`.
#[test]
fn lib_packages_have_explicit_waits() {
    lib_packages_have_explicit(Contract::Waits);
}

/// These nested packages contain genuinely waiting implementations of public
/// callbacks. A root-only library check cannot see those implementations, and
/// the legacy declaration fixer does not establish their interface contracts.
#[test]
fn http_web_callbacks_bind_waits_in_all_modes() {
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let lsc = shipped();
    for target in ["lib/http/tests", "lib/web/tests"] {
        for mode in ["off", "on", "verify"] {
            let output = Command::new(lsc)
                .current_dir(&checkout)
                .args(["check", "--no-fix", target])
                .env("LSC_WAITS_DECLARED_ONLY", mode)
                .env("LSC_CHECK_CACHE", "off")
                .checked_output();
            assert!(
                output.status.success(),
                "{target} mode={mode}: missing callback declaration/body waits or another compile error:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
        }
    }
}

/// Root `--lib` checks leave benchmark bodies out. Keep the SQLite GROUP BY,
/// efficiency-commit and progress workloads checkable with explicit body waits
/// in every declaration mode. Nested tests/harnesses have their own full guard.
#[test]
fn sqlite_group_benchmarks_bind_waits_in_all_modes() {
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let lsc = shipped();
    for target in [
        "bench/sqlite-group",
        "bench/sqlite-group/disk",
        "bench/efficiency/sqlite_commit.lsc",
        "bench/sqlite-progress/main.lsc",
    ] {
        for mode in ["off", "on", "verify"] {
            let output = Command::new(lsc)
                .current_dir(&checkout)
                .args(["check", "--no-fix", target])
                .env("LSC_WAITS_DECLARED_ONLY", mode)
                .env("LSC_CHECK_CACHE", "off")
                .checked_output();
            assert!(
                output.status.success(),
                "{target} mode={mode}: missing explicit body waits or another compile error:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
        }
    }
}

/// Compile the actual first fenced `Use` example, not a separately maintained
/// copy: SQLite's public documentation must bind waits just like its runtime tests.
#[test]
fn sqlite_use_examples_bind_waits_in_all_modes() {
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let lsc = shipped();
    let directory = scratch("sqlite-use-examples");
    for (name, document) in [("api", "lib/sqlite/docs/api.md"), ("readme", "lib/sqlite/README.md")] {
        let text = std::fs::read_to_string(checkout.join(document)).unwrap();
        let (_, use_section) = text.split_once("## Use\n").expect("SQLite Use section");
        let (_, fenced) = use_section.split_once("```\n").expect("SQLite Use code block");
        let (source, _) = fenced.split_once("\n```").expect("closed SQLite Use code block");
        let example = directory.join(format!("{name}.lsc"));
        std::fs::write(&example, source).unwrap();
        for mode in ["off", "on", "verify"] {
            let output = Command::new(lsc)
                .current_dir(&checkout)
                .args(["check", "--no-fix", "--lib"])
                .arg(&example)
                .env("LSC_WAITS_DECLARED_ONLY", mode)
                .env("LSC_CHECK_CACHE", "off")
                .checked_output();
            assert!(
                output.status.success(),
                "{document} Use example mode={mode}: missing waits or another compile error:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
        }
    }
}

/// These nested SQLite packages contain genuinely waiting implementations of public
/// callbacks. A root-only library check cannot see those implementations, and
/// the legacy declaration fixer does not establish their interface contracts.
#[test]
fn sqlite_callbacks_bind_waits_in_all_modes() {
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let lsc = shipped();
    for target in ["lib/sqlite/tests", "lib/sqlite/xgate/tests"] {
        for mode in ["off", "on", "verify"] {
            let output = Command::new(lsc)
                .current_dir(&checkout)
                .args(["check", "--no-fix", target])
                .env("LSC_WAITS_DECLARED_ONLY", mode)
                .env("LSC_CHECK_CACHE", "off")
                .checked_output();
            assert!(
                output.status.success(),
                "{target} mode={mode}: missing callback declaration/body waits or another compile error:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
        }
    }
}

/// The `--inline-contracts` form of `lib_packages_have_explicit_waits`, over
/// the same targets, staging and documented exclusions (`lib/page`, which no
/// tool checks, was read by hand).
#[test]
fn lib_packages_have_explicit_inline_contracts() {
    lib_packages_have_explicit(Contract::InlineContracts);
}

fn lib_packages_have_explicit(contract: Contract) {
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut packages = Vec::new();
    collect_packages_and_tests(&checkout.join("lib"), &checkout, &mut packages);
    let found_set: BTreeSet<&str> = packages.iter().map(String::as_str).collect();
    assert!(
        found_set.contains("lib/http") && found_set.contains("lib/jobs"),
        "walk of lib/ missed expected standard library packages: {packages:?}"
    );

    let mut claimed = BTreeSet::new();
    let excluded = validate_special_list("LIB_WAITS_EXCLUDED", LIB_WAITS_EXCLUDED, &found_set, &mut claimed);
    let per_file_dirs =
        validate_special_list("LIB_WAITS_PER_FILE_DIRS", LIB_WAITS_PER_FILE_DIRS, &found_set, &mut claimed);
    let unlocked_pkgs =
        validate_special_list("LIB_WAITS_UNLOCKED_PKGS", LIB_WAITS_UNLOCKED_PKGS, &found_set, &mut claimed);
    let wrapped_pkgs = validate_special_list(
        "LIB_WAITS_SUBMODULE_WRAPPED_PKGS",
        LIB_WAITS_SUBMODULE_WRAPPED_PKGS,
        &found_set,
        &mut claimed,
    );

    let lsc = shipped();
    let scratch_root = target_tmpdir()
        .join(format!("lib-{}-guard", contract.tag()))
        .join(format!("pid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch_root);
    std::fs::create_dir_all(&scratch_root).unwrap();

    // (label, cwd, args)
    let mut checks: Vec<(String, PathBuf, Vec<String>)> = Vec::new();
    for pkg in &packages {
        if excluded.contains(pkg.as_str()) {
            continue;
        }
        if per_file_dirs.contains(pkg.as_str()) {
            let mut files = Vec::new();
            collect_lsc_files_recursive(&checkout.join(pkg), &mut files);
            assert!(!files.is_empty(), "LIB_WAITS_PER_FILE_DIRS entry `{pkg}` had no .lsc files to check");
            for path in files {
                let rel = path.strip_prefix(&checkout).unwrap().to_str().unwrap().to_string();
                checks.push((
                    rel.clone(),
                    checkout.clone(),
                    vec!["fix".into(), "--waits".into(), "--check".into(), rel],
                ));
            }
            continue;
        }
        if unlocked_pkgs.contains(pkg.as_str()) {
            let staged = stage_unlocked_package(lsc, &checkout, pkg, &scratch_root);
            checks.push((
                pkg.clone(),
                staged,
                vec!["fix".into(), "--waits".into(), "--tests".into(), "--check".into(), ".".into()],
            ));
            continue;
        }
        if wrapped_pkgs.contains(pkg.as_str()) {
            let staged = stage_submodule_wrapped_package(lsc, &checkout, pkg, &scratch_root);
            checks.push((
                pkg.clone(),
                staged,
                vec!["fix".into(), "--waits".into(), "--check".into(), ".".into()],
            ));
            continue;
        }
        checks.push((
            pkg.clone(),
            checkout.clone(),
            vec!["fix".into(), "--waits".into(), "--tests".into(), "--check".into(), pkg.clone()],
        ));
    }

    // Non-package TLS harnesses under `lib/tls/harness/` and `lib/tls_client/harness/`.
    checks.extend(stage_tls_harness_programs(lsc, &checkout, &scratch_root));

    // Top-level standalone `.lsc` files directly under `lib/` (such as
    // `lib/test_every_package_lowers.lsc`).
    let mut top_files: Vec<PathBuf> =
        std::fs::read_dir(checkout.join("lib")).unwrap().map(|entry| entry.unwrap().path()).collect();
    top_files.sort();
    for path in top_files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_file() && name.ends_with(".lsc") && name != "package.lsc" {
            let rel = path.strip_prefix(&checkout).unwrap().to_str().unwrap().to_string();
            checks.push((
                rel.clone(),
                checkout.clone(),
                vec!["fix".into(), "--waits".into(), "--check".into(), rel],
            ));
        }
    }

    let checks = contract.checks(checks);
    let failed = run_parallel_waits_checks(lsc, contract, "lib_packages_have_explicit", &checks);
    let _ = std::fs::remove_dir_all(&scratch_root);
    assert!(
        failed.is_empty(),
        "{} under lib/ ({} target(s)):\n{}",
        contract.what(),
        failed.len(),
        failed
            .iter()
            .map(|(target, text)| format!("--- {target} ---\n{text}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

//! The friction log's toolchain items 5, 6, 12 and 13 (November 2026), each
//! repro as an app met it, in small: a program `clip/messages_main.lsc`
//! that imports the module `clip/messages/`, whose files use each other's
//! types, and tests of that module, some beside it and some in its own
//! `tests/` folder, which import it as the dependency `messages`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("toolchain-friction").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env_remove("LSC_NODE_GAPS")
        .args(args)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

/// The module `messages`: `Message` in one file, used in another.
const MODEL: &str = "pub struct Message:\n  title: str\n  unread: bool\n";
const VIEW: &str = "pub fn label(m: Message) -> str:\n  if m.unread: \"* \" + m.title else: m.title\n";
const MAIN: &str = "import messages\n\nfn main[log]():\n  _ <= log.out(messages.label(messages.Message(title: \"hi\", unread: true)))\n";
/// A test of the module from inside it: `messages` is a dependency here.
const INNER_TEST: &str = "import messages\n\nfn main[log]():\n  m = messages.Message(title: \"a\", unread: false)\n  _ <= log.out(messages.label(m) + \" ok\")\n";
/// The folder's dependencies, as `--dep messages=clip/messages` gives them.
const FOLDER_DEPS: &str =
    "// The module these tests import.\n[\n  Dep(name: \"messages\", path: \"..\")\n]\n";

fn program(name: &str) -> PathBuf {
    workspace(
        name,
        &[
            ("clip/messages_main.lsc", MAIN),
            ("clip/messages/model.lsc", MODEL),
            ("clip/messages/view.lsc", VIEW),
            ("clip/messages/tests/deps.lsc", FOLDER_DEPS),
            ("clip/messages/tests/test_label.lsc", INNER_TEST),
            // Beside the module, `messages` is the folder: `--dep messages=...`
            // would clash with it.
            ("clip/test_messages.lsc", MAIN.replace("log.out(", "log.out(\"main: \" + ").as_str()),
        ],
    )
}

/// Toolchain 12: `lsc fmt --write` formats each file on its own, as
/// `--check` does, and compiles no program: a module file that uses a
/// sibling's type, a test that needs a dependency, and a folder of them are
/// all written. It takes no `--dep`.
#[test]
fn fmt_write_formats_each_named_file_on_its_own() {
    let dir = program("fmt");
    let messy = |text: &str| text.replace("-> str:", "->str:").replace("(m: Message)", "( m : Message )");
    std::fs::write(dir.join("clip/messages/view.lsc"), messy(VIEW)).unwrap();
    std::fs::write(dir.join("clip/messages/model.lsc"), MODEL.replace("title: str", "title :str")).unwrap();
    std::fs::write(dir.join("clip/messages/tests/test_label.lsc"), INNER_TEST.replace(" + ", "+")).unwrap();
    for path in ["clip/messages/view.lsc", "clip/messages/model.lsc", "clip/messages/tests/test_label.lsc"] {
        let check = lsc(&dir, &["fmt", "--check", path]);
        assert!(!check.status.success(), "{path} starts unformatted");
        let said = stderr(&check);
        assert!(said.starts_with(&format!("{path}: not formatted\n  ")), "{said}");
        assert!(said.ends_with(&format!("; to format it in place: lsc fmt --write {path}\n")), "{said}");
        assert_eq!(said.lines().count(), 2, "{said}");
    }
    // One module file, which alone names a type it does not declare.
    let write = lsc(&dir, &["fmt", "--write", "clip/messages/view.lsc"]);
    assert!(write.status.success(), "{}", stderr(&write));
    assert_eq!(read(&dir, "clip/messages/view.lsc"), VIEW);
    // A test that builds only with its dependency, and the module's folder
    // (deps.lsc is data, not source), named together.
    let write = lsc(&dir, &["fmt", "--write", "clip/messages/tests/test_label.lsc", "clip/messages"]);
    assert!(write.status.success(), "{}", stderr(&write));
    assert_eq!(read(&dir, "clip/messages/tests/test_label.lsc"), INNER_TEST);
    assert_eq!(read(&dir, "clip/messages/model.lsc"), MODEL);
    assert_eq!(read(&dir, "clip/messages/tests/deps.lsc"), FOLDER_DEPS);
    let check = lsc(&dir, &["fmt", "--check", "clip"]);
    assert!(check.status.success(), "{}", stderr(&check));
    // `--dep` is refused, as an error line.
    let dep = lsc(&dir, &["fmt", "--write", "--dep", "messages=clip/messages", "clip/messages/view.lsc"]);
    assert!(!dep.status.success());
    assert_eq!(
        stderr(&dep),
        "error: `lsc fmt` formats each file on its own and reads no dependency: remove `--dep`\n"
    );
    // A file that does not parse is reported; the others are still written.
    std::fs::write(dir.join("clip/broken.lsc"), "fn broken(:\n").unwrap();
    std::fs::write(dir.join("clip/messages/view.lsc"), messy(VIEW)).unwrap();
    let write = lsc(&dir, &["fmt", "--write", "clip/broken.lsc", "clip/messages/view.lsc"]);
    assert!(!write.status.success());
    assert!(stderr(&write).starts_with("clip/broken.lsc:1:"), "{}", stderr(&write));
    assert_eq!(read(&dir, "clip/messages/view.lsc"), VIEW);
    assert_eq!(read(&dir, "clip/broken.lsc"), "fn broken(:\n");
}

/// A folder's test file, `x.test.lsc`, is formatted with its folder, as
/// `lsc test` builds them together (docs/l10-test-tool.md). `--write`
/// compares syntax trees, in which the places of `describe` and `it`
/// blocks are layout, so a test file is written and its tests still run.
#[test]
fn fmt_write_formats_a_folders_test_files() {
    let tests = "import lsc/testing.{expectEqual}\n\ndescribe \"two\":\n  it \"adds\":\n    expectEqual(1+1, two())!\n\nit \"stands alone\":\n  expectEqual(two(), 1+1)!\n";
    let dir = workspace(
        "fmt-test-files",
        &[("kit/kit.lsc", "fn two() -> int:\n  2\n"), ("kit/kit.test.lsc", tests)],
    );
    let check = lsc(&dir, &["fmt", "--check", "kit"]);
    assert!(!check.status.success(), "the test file starts unformatted");
    assert!(stderr(&check).contains("kit/kit.test.lsc: not formatted\n"), "{}", stderr(&check));
    let write = lsc(&dir, &["fmt", "--write", "kit"]);
    assert!(write.status.success(), "{}", stderr(&write));
    let written = read(&dir, "kit/kit.test.lsc");
    assert!(written.contains("expectEqual(1 + 1, two())!"), "{written}");
    assert!(written.contains("describe \"two\"") && written.contains("it \"stands alone\""), "{written}");
    let check = lsc(&dir, &["fmt", "--check", "kit"]);
    assert!(check.status.success(), "{}", stderr(&check));
    let test = lsc(&dir, &["test", "kit"]);
    let stdout = String::from_utf8_lossy(&test.stdout);
    assert!(test.status.success(), "{stdout}\n{}", stderr(&test));
    assert!(stdout.contains("2 passed, 0 failed"), "{stdout}");
}

/// Toolchain 13: `lsc check` of an entry and its module's files, as a glob
/// names them, checks the program once: a file the entry's imports reach is
/// not also part of the root module. An error in a module file is found at
/// its place, and every refusal is an `error:` line with exit status 1.
#[test]
fn check_takes_an_entry_with_the_files_of_the_modules_it_imports() {
    let dir = program("check");
    let entry_and_files =
        ["check", "clip/messages_main.lsc", "clip/messages/model.lsc", "clip/messages/view.lsc"];
    let check = lsc(&dir, &entry_and_files);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(stderr(&check), "");
    let run =
        lsc(&dir, &["run", "clip/messages_main.lsc", "clip/messages/model.lsc", "clip/messages/view.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(run.stdout, b"* hi\n");
    // A broken call in a module file is that file's error.
    std::fs::write(dir.join("clip/messages/view.lsc"), VIEW.replace("m.title else", "m.title.length() else"))
        .unwrap();
    let check = lsc(&dir, &entry_and_files);
    assert!(!check.status.success());
    assert!(stderr(&check).starts_with("clip/messages/view.lsc:2:"), "{}", stderr(&check));
    assert!(stderr(&check).lines().next().unwrap().contains(": error: "), "{}", stderr(&check));
    // A file named twice, and a missing one, are refusals: `error:` lines.
    let twice = lsc(&dir, &["check", "clip/messages_main.lsc", "clip/messages_main.lsc"]);
    assert!(!twice.status.success());
    assert_eq!(stderr(&twice), "error: `clip/messages_main.lsc` is named twice\n");
    let missing = lsc(&dir, &["check", "clip/no_such.lsc"]);
    assert!(!missing.status.success());
    assert!(stderr(&missing).starts_with("error: cannot read clip/no_such.lsc: "), "{}", stderr(&missing));
    assert!(!stderr(&missing).contains("did you mean"), "{}", stderr(&missing));
    // A mistyped path gets a correction of its first missing component,
    // offered only when the complete corrected path resolves with symbolic
    // links followed (check_tool.lsc, `nearestPath`; Nov
    // 15 2026): a file, a folder on the way, through `lsc fmt` too, and an
    // absolute path. A closer name that is a file where a folder is needed
    // is never the guess: `clip/message` is a file, so
    // `clip/mesage/view.lsc` means `clip/messages/view.lsc`. Nor is a
    // closer dangling link: `clip/message_main.lsc` links to
    // nothing, so `clip/mesage_main.lsc` means `clip/messages_main.lsc`.
    std::fs::write(dir.join("clip/message"), "not a folder\n").unwrap();
    // A bare name in the folder lsc runs in.
    std::fs::write(dir.join("entry_point.lsc"), "fn main(): pass\n").unwrap();
    std::os::unix::fs::symlink("nowhere.lsc", dir.join("clip/message_main.lsc")).unwrap();
    std::os::unix::fs::symlink("nowhere.lsc", dir.join("clip/messages/dangling.lsc")).unwrap();
    let absolute = dir.join("clip/mesages_main.lsc").to_str().unwrap().to_string();
    let absolute_meant = dir.join("clip/messages_main.lsc").to_str().unwrap().to_string();
    for (args, meant) in [
        (vec!["check", "clip/mesages_main.lsc"], "clip/messages_main.lsc"),
        (vec!["check", "clip/mesages/view.lsc"], "clip/messages/view.lsc"),
        (vec!["check", "clip/mesage/view.lsc"], "clip/messages/view.lsc"),
        (vec!["check", "clip/mesage_main.lsc"], "clip/messages_main.lsc"),
        (vec!["fmt", "--check", "clip/messages/veiw.lsc"], "clip/messages/view.lsc"),
        (vec!["check", absolute.as_str()], absolute_meant.as_str()),
        (vec!["check", "entry_piont.lsc"], "entry_point.lsc"),
    ] {
        let out = lsc(&dir, &args);
        assert!(!out.status.success());
        let said = stderr(&out);
        assert!(said.starts_with(&format!("error: cannot read {}: ", args.last().unwrap())), "{said}");
        assert!(said.contains(&format!("\n  help: did you mean `{meant}`?")), "{said}");
    }
    // No name makes the path resolve: no guess, also where the only one
    // that would ends in a dangling link.
    for path in ["clip/mesages/nope.lsc", "clip/mesages/dangling.lsc"] {
        let none = lsc(&dir, &["check", path]);
        assert!(!none.status.success());
        assert!(!stderr(&none).contains("did you mean"), "{path}: {}", stderr(&none));
    }
    // The scan budget is 4,096 names: a directory of exactly that many
    // gets its guess, and one with more gets none, even
    // when its unique close match sorts inside the first 4,096 entries:
    // `big/aaaa.lsc` sorts first, so a scan cut at
    // 4,096 names would offer it for `big/aaab.lsc`.
    std::fs::create_dir(dir.join("big")).unwrap();
    for i in 0..4095 {
        std::fs::write(dir.join(format!("big/m{i:04}.lsc")), "").unwrap();
    }
    std::fs::write(dir.join("big/aaaa.lsc"), "").unwrap();
    let at = lsc(&dir, &["check", "big/aaab.lsc"]);
    assert!(stderr(&at).contains("help: did you mean `big/aaaa.lsc`?"), "{}", stderr(&at));
    std::fs::write(dir.join("big/m4095.lsc"), "").unwrap();
    let over = lsc(&dir, &["check", "big/aaab.lsc"]);
    assert!(!over.status.success());
    assert!(!stderr(&over).contains("did you mean"), "{}", stderr(&over));
}

/// Toolchain 6: a `// allow: naming` line turns the naming warnings off for
/// its own file, and only there; a name on such a line that is no lint is
/// a warning of its own.
#[test]
fn allow_naming_quiets_one_file() {
    let dir = workspace(
        "allow",
        &[
            (
                "app/wire.lsc",
                "// allow: naming\n// Fields as the wire spells them.\nstruct Wire:\n  messageId: int\n",
            ),
            (
                "app/main.lsc",
                "fn main[log]():\n  w = Wire(messageId: 1)\n  myCount = w.messageId\n  _ <= log.out(myCount)\n",
            ),
            (
                "loose.lsc",
                "// allow: naming, nameing\nfn main[log]():\n  myCount = 3\n  _ <= log.out(myCount)\n",
            ),
        ],
    );
    let check = lsc(&dir, &["check", "app"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(
        stderr(&check),
        "app/main.lsc:3:3: warning: variable names are snake_case: write `my_count`\n"
    );
    let run = lsc(&dir, &["run", "app"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(stderr(&run), "app/main.lsc:3:3: warning: variable names are snake_case: write `my_count`\n");
    let check = lsc(&dir, &["check", "loose.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(
        stderr(&check),
        "loose.lsc:1:1: warning: `// allow:` names `nameing`, which is no lint: the lints are `naming` and `redundant-coalesce`\n"
    );
    // A CRLF file's line counts as well.
    std::fs::write(
        dir.join("crlf.lsc"),
        "// allow: naming\r\nfn main[log]():\r\n  myCount = 3\r\n  _ <= log.out(myCount)\r\n",
    )
    .unwrap();
    let check = lsc(&dir, &["check", "crlf.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(stderr(&check), "");
    // `# allow:` is the same line in the `#` spelling.
    std::fs::write(
        dir.join("hash.lsc"),
        "# allow: naming\nfn main[log]():\n  myCount = 3\n  _ <= log.out(myCount)\n",
    )
    .unwrap();
    let check = lsc(&dir, &["check", "hash.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(stderr(&check), "");
    // A comment that names a lint after `allow:` but does not start its
    // line as `// allow:` turns nothing off, and says so.
    std::fs::write(
        dir.join("near.lsc"),
        "//allow: naming\nfn main[log]():\n  // allow: naming\n  myCount = 3\n  // allow the caller: a prose comment\n  _ <= log.out(myCount)\n",
    )
    .unwrap();
    let check = lsc(&dir, &["check", "near.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    let near = "warning: this comment turns no lint off: an `// allow:` line starts at column 1, as `// allow: naming`";
    assert_eq!(
        stderr(&check),
        format!(
            "near.lsc:1:1: {near}\nnear.lsc:3:3: {near}\nnear.lsc:4:3: warning: variable names are snake_case: write `my_count`\n"
        )
    );
    // Allow lines are comments: a line of a multiline string is none, at
    // column 1 or not, and a comment after code on its line is no allow
    // line either.
    std::fs::write(
        dir.join("strings.lsc"),
        "fn main[log]():\n  myCount = 3\n  text = \"\n// allow: naming\n    // allow: naming\n\"\n  _ <= log.out(text + myCount.text()) // allow: naming\n",
    )
    .unwrap();
    let check = lsc(&dir, &["check", "strings.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(
        stderr(&check),
        format!(
            "strings.lsc:7:39: {near}\nstrings.lsc:2:3: warning: variable names are snake_case: write `my_count`\n"
        )
    );
    // Without the line, the warnings are back.
    std::fs::write(dir.join("app/wire.lsc"), "struct Wire:\n  messageId: int\n").unwrap();
    let check = lsc(&dir, &["check", "app"]);
    assert!(stderr(&check).starts_with("app/main.lsc:3:3: warning: "), "{}", stderr(&check));
    assert!(
        stderr(&check).contains("app/wire.lsc:2:3: warning: field names are snake_case"),
        "{}",
        stderr(&check)
    );
}

/// `// allow: redundant-coalesce` turns off the warning on a `?:` whose
/// value is never null (compiler/lsc2/redundant_coalesce.lsc) for the code
/// in its own file, and only there, as `// allow: naming` does its lint.
#[test]
fn allow_redundant_coalesce_quiets_one_file() {
    let dir = workspace(
        "allow-coalesce",
        &[
            ("app/kept.lsc", "// allow: redundant-coalesce\nfn kept(x: str) -> str:\n  x ?: \"none\"\n"),
            ("app/main.lsc", "fn main[log]():\n  s = \"a\"\n  _ <= log.out(kept(s) + (s ?: \"b\"))\n"),
        ],
    );
    let check = lsc(&dir, &["check", "app"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(
        stderr(&check),
        "app/main.lsc:3:29: warning: `?:` never uses its fallback here: the value before it is `str`, which is never null; remove `?:` and its fallback\n"
    );
}

/// Toolchain 5: one command runs every test. A deps.lsc beside a test's
/// sources gives the dependencies that `--dep` gave, so the tests inside
/// the module, which need `messages` as a dependency, and the test beside
/// it, which finds `messages/` as a folder and so refuses that dependency,
/// run together, and `lsc run` of either needs no flag.
#[test]
fn deps_lsc_lets_one_command_run_every_test() {
    let dir = program("deps");
    let test = lsc(&dir, &["test", "clip"]);
    assert!(test.status.success(), "{}{}", String::from_utf8_lossy(&test.stdout), stderr(&test));
    let out = String::from_utf8_lossy(&test.stdout);
    assert!(out.contains("PASS clip/messages/tests"), "{out}");
    assert!(out.contains("PASS clip/test_messages.lsc"), "{out}");
    assert!(out.ends_with("2 passed, 0 failed\n") || out.contains("2 passed, 0 failed"), "{out}");
    let run = lsc(&dir, &["run", "--dev", "clip/messages/tests/test_label.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(run.stdout, b"a ok\n");
    let run = lsc(&dir, &["run", "--dev", "clip/messages/tests"]);
    assert!(run.status.success(), "{}", stderr(&run));
    // The node target reads the list as native does (C7).
    if node_available() {
        let test = lsc(&dir, &["test", "--target", "node", "clip"]);
        let out = String::from_utf8_lossy(&test.stdout);
        assert!(test.status.success(), "{out}{}", stderr(&test));
        assert!(out.contains("PASS clip/messages/tests"), "{out}");
        assert!(out.contains("2 passed, 0 failed"), "{out}");
        let run = lsc(&dir, &["run", "--dev", "--target", "node", "clip/messages/tests/test_label.lsc"]);
        assert!(run.status.success(), "{}", stderr(&run));
        assert_eq!(run.stdout, b"a ok\n");
    }
    // The same flag again is no conflict; another directory is.
    let same = lsc(&dir, &["check", "--dep", "messages=clip/messages", "clip/messages/tests"]);
    assert!(same.status.success(), "{}", stderr(&same));
    let other = lsc(&dir, &["check", "--dep", "messages=clip", "clip/messages/tests"]);
    assert!(!other.status.success());
    assert_eq!(
        stderr(&other).lines().next().unwrap(),
        "clip/messages/tests/deps.lsc:3:3: error: the dependency `messages` is `clip/messages` here and `clip` in `--dep`: give it once"
    );
}

/// deps.lsc's refusals, each at its place: a path that is no directory, a
/// name listed twice, a registry package with no deps.lock, a grant,
/// anything but a list, and a deps.lsc beside a package.lsc, which lists
/// its own dependencies.
#[test]
fn deps_lsc_refuses_what_it_cannot_mean() {
    let dir = program("deps-refusals");
    let deps = dir.join("clip/messages/tests/deps.lsc");
    let refused = |text: &str| {
        std::fs::write(&deps, text).unwrap();
        let check = lsc(&dir, &["check", "clip/messages/tests"]);
        assert!(!check.status.success(), "{text}");
        stderr(&check).lines().next().unwrap().to_string()
    };
    assert_eq!(
        refused("[\n  Dep(name: \"messages\", path: \"../nope\")\n]\n"),
        "clip/messages/tests/deps.lsc:2:3: error: the dependency `messages` names `../nope`, which is not a directory: a path in deps.lsc is relative to its folder"
    );
    assert_eq!(
        refused("[\n  Dep(name: \"messages\", path: \"..\")\n  Dep(name: \"messages\", path: \"..\")\n]\n"),
        "clip/messages/tests/deps.lsc:3:3: error: the dependency `messages` is listed twice: list it once"
    );
    let registry_row = refused("[Dep(name: \"http\", pkg: \"lsc/http\", version: \"1.0.0\")]\n");
    assert!(
        registry_row.contains(
            "clip/messages/tests/deps.lock does not exist: run `lsc pkg lock clip/messages/tests` and review the diff"
        ),
        "{registry_row}"
    );
    assert!(
        refused("[\n  Dep(name: \"messages\", path: \"..\", grant: [net])\n]\n")
            .ends_with("error: a dependency in deps.lsc takes no `grant`: each function names the capabilities it takes; a grant needs a package.lsc")
    );
    assert!(
        refused("Dep(name: \"messages\", path: \"..\")\n").contains("error: deps.lsc is a list of `Dep(")
    );
    std::fs::write(&deps, FOLDER_DEPS).unwrap();
    std::fs::write(
        dir.join("clip/messages/tests/package.lsc"),
        "Package(name: \"tests\", version: \"0.1.0\")\n",
    )
    .unwrap();
    let check = lsc(&dir, &["check", "clip/messages/tests"]);
    assert!(!check.status.success());
    assert!(
        stderr(&check).starts_with("error: `clip/messages/tests/deps.lsc` and package.lsc do not mix"),
        "{}",
        stderr(&check)
    );
    // The refusal names both files and the merge,
    // for a path row (here) and, below, for a registry row.
    let refusal = stderr(&check);
    assert!(
        refusal.contains("`clip/messages/tests/deps.lsc` and `clip/messages/tests/package.lsc` are both here, and a folder takes one"),
        "{refusal}"
    );
    assert!(
        refusal.contains("list each `Dep(...)` row of deps.lsc in the `deps: [...]` of package.lsc")
            && refusal.contains("a path row as `Dep(name: \"...\", path: \"...\")`"),
        "{refusal}"
    );
    std::fs::write(&deps, "[Dep(name: \"http\", pkg: \"lsc/http\", version: \"1.0.0\")]\n").unwrap();
    let registry_row = lsc(&dir, &["check", "clip/messages/tests"]);
    assert!(!registry_row.status.success());
    assert!(
        stderr(&registry_row).contains("`clip/messages/tests/package.lsc` are both here"),
        "{}",
        stderr(&registry_row)
    );
    // The advice fits a registry row too: its row form, the registry field
    // (the default registry here: the row has no `Registry(at:)` entry), the
    // `lsc/...` row's new import name, the lock to rewrite and the publish limit.
    let advice = stderr(&registry_row);
    assert!(
        advice.contains("a registry row as `Dep(name: \"...\", pkg: \"...\", version: \"...\")`")
            && advice.contains("for a registry row set the `registry:` of package.lsc to the `at:` of the `Registry(at: ...)` entry of deps.lsc, or to \"https://pkg.lightscript.org\" where it has none")
            && advice.contains("takes the place of the `lsc/json` built into lsc, and `import lsc/json` names it")
            && advice.contains("then delete deps.lsc and deps.lock and run `lsc pkg lock clip/messages/tests`")
            && advice
                .trim_end()
                .ends_with("so a library to publish keeps its publish manifest (`pkg:` rows only, no `registry:`) in a folder of its own"),
        "{advice}"
    );
}

/// Toolchains 13 and 5 together: a test named with the files of the module
/// it imports, as `lsc check tests/test_render.lsc view/*.lsc` names them in
/// an app, is checked from the test's own folder, whose deps.lsc makes
/// the module a dependency, as `lsc check` of the test alone checks it.
/// The module's files are that dependency's, wherever they stand in the
/// command line, and `args.script()` is the test.
#[test]
fn a_test_named_with_its_dependency_files_reads_its_own_deps_lsc() {
    let dir = workspace(
        "test-and-dependency",
        &[
            ("clip/messages/model.lsc", MODEL),
            ("clip/messages/view/types.lsc", "pub struct Row:\n  title: str\n"),
            (
                "clip/messages/view/render.lsc",
                "pub fn row(title: str, unread: bool) -> Row:\n  shown = if unread: \"* \" + title else: title\n  Row(title: shown)\n",
            ),
            ("clip/messages/view/tests/deps.lsc", "[\n  Dep(name: \"messages\", path: \"../..\")\n]\n"),
            (
                "clip/messages/view/tests/test_render.lsc",
                "import messages\nimport messages/view\n\nfn main[log, args]():\n  m = messages.Message(title: \"a\", unread: true)\n  _ <= log.out(view.row(m.title, m.unread).title)\n  _ <= log.out(args.script() ?: \"none\")\n",
            ),
        ],
    );
    let test = "clip/messages/view/tests/test_render.lsc";
    let alone = lsc(&dir, &["check", test]);
    assert!(alone.status.success(), "{}", stderr(&alone));
    let files = ["clip/messages/view/render.lsc", "clip/messages/view/types.lsc"];
    for args in [
        vec!["check", test, files[0], files[1]],
        vec!["check", files[0], files[1], test],
        vec!["check", "--dep", "messages=clip/messages", test, files[0], files[1]],
    ] {
        let check = lsc(&dir, &args);
        assert!(check.status.success(), "{args:?}: {}", stderr(&check));
        assert_eq!(stderr(&check), "", "{args:?}");
    }
    let run = lsc(&dir, &["run", "--dev", files[1], test, files[0]]);
    assert!(run.status.success(), "{}", stderr(&run));
    let script = std::fs::canonicalize(dir.join(test)).unwrap();
    assert_eq!(String::from_utf8_lossy(&run.stdout), format!("* a\n{}\n", script.display()));
    // A `--dep` names the dependency outside the test's folder: the root
    // folder is still the test's, where its own `util/` module is.
    std::fs::remove_file(dir.join("clip/messages/view/tests/deps.lsc")).unwrap();
    std::fs::create_dir_all(dir.join("clip/messages/view/tests/util")).unwrap();
    std::fs::write(dir.join("clip/messages/view/tests/util/u.lsc"), "pub fn n() -> int: 3\n").unwrap();
    std::fs::write(
        dir.join("clip/messages/view/tests/test_util.lsc"),
        "import messages/view\nimport util\n\nfn main[log]():\n  _ <= log.out(util.n())\n",
    )
    .unwrap();
    let flagged = lsc(
        &dir,
        &[
            "check",
            "--dep",
            "messages=clip/messages",
            "clip/messages/view/tests/test_util.lsc",
            files[0],
            files[1],
        ],
    );
    assert!(flagged.status.success(), "{}", stderr(&flagged));
}

/// Toolchain 13: an error in a test named with its dependency's files, or
/// in its folder's deps.lsc, is the error a check of the test alone gives,
/// in whatever order the files are named, never a deps.lsc that is not
/// read.
#[test]
fn an_error_in_a_test_named_with_its_dependency_files_is_its_own() {
    let deps = "[\n  Dep(name: \"messages\", path: \"../..\")\n]\n";
    let render = "import messages\n\npub fn row(m: messages.Message) -> str:\n  \"* \" + m.title\n";
    let test = "import messages\nimport messages/view\n\nfn main[log]():\n  _ <= log.out(view.row(messages.Message(title: \"a\", unread: true)))\n";
    let dir = workspace(
        "errors-with-dependency-files",
        &[
            ("clip/messages/model.lsc", MODEL),
            ("clip/messages/view/render.lsc", render),
            ("clip/messages/view/types.lsc", "pub struct Row:\n  title: str\n"),
            ("clip/messages/view/tests/deps.lsc", deps),
            ("clip/messages/view/tests/helper.lsc", "fn twice(s: str) -> str:\n  s + s\n"),
            ("clip/messages/view/tests/test_render.lsc", test),
        ],
    );
    let (t, h, v) = (
        "clip/messages/view/tests/test_render.lsc",
        "clip/messages/view/tests/helper.lsc",
        "clip/messages/view/render.lsc",
    );
    let first = |output: &Output| stderr(output).lines().next().unwrap_or("").to_string();
    // `want` starts the first line of every check's error.
    let expect = |case: &str, file: &str, text: &str, want: &str| {
        std::fs::write(dir.join(file), text).unwrap();
        let alone = lsc(&dir, &["check", t, h]);
        assert!(!alone.status.success(), "{case}");
        let want_line = first(&alone);
        assert!(want_line.starts_with(want), "{case}: {want_line}");
        let want = want_line.as_str();
        for args in [
            vec!["check", t, h, v],
            vec!["check", v, t, h],
            vec!["check", "--dep", "messages=clip/messages", t, h, v],
            vec!["run", "--dev", t, h, v],
        ] {
            let output = lsc(&dir, &args);
            assert!(!output.status.success(), "{case}: {args:?}");
            assert_eq!(first(&output), want, "{case}: {args:?}");
        }
    };
    let clean = lsc(&dir, &["check", t, h, v]);
    assert!(clean.status.success(), "{}", stderr(&clean));
    expect(
        "a syntax error in the test",
        t,
        &test.replace("unread: true)))", "unread: true))"),
        "clip/messages/view/tests/test_render.lsc:6:1: error: expected an expression, found end of file",
    );
    std::fs::write(dir.join(t), test).unwrap();
    expect(
        "a syntax error in the dependency's file",
        v,
        &render.replace("(m: messages.Message)", "(m: messages.Message"),
        "clip/messages/view/render.lsc:3:32: error: expected `,` or a new line, found `->`",
    );
    // Cut short, the file's error is its own, not the next file's.
    expect(
        "a dependency's file cut short",
        v,
        &render.replace("+ m.title", "+ (m.title"),
        "clip/messages/view/render.lsc:",
    );
    std::fs::write(dir.join(v), render).unwrap();
    // A malformed or wrong deps.lsc: `--dep` names the same folder, so the
    // list is read either way, and the run with `--dep` gives its error too.
    expect(
        "a bad path in deps.lsc",
        "clip/messages/view/tests/deps.lsc",
        &deps.replace("../..", "../nope"),
        "clip/messages/view/tests/deps.lsc:2:3: error: the dependency `messages` names `../nope`, which is not a directory: a path in deps.lsc is relative to its folder",
    );
    expect(
        "a malformed deps.lsc",
        "clip/messages/view/tests/deps.lsc",
        &deps.replace("\", path", "\" path"),
        "clip/messages/view/tests/deps.lsc:2:24: error: expected `,` or a new line, found `path`",
    );
}

/// deps.lsc is a folder's list of dependencies, never a source: named, as
/// a shell glob over the folder names it, it is left out of the program
/// and of `lsc fmt`, and named alone it is an error. A dependency's own
/// deps.lsc is not read, and the help under its import says where the
/// line goes. Its paths are relative to the folder the file system finds,
/// through a symbolic link too, and absolute and relative paths mix.
#[test]
fn deps_lsc_is_a_list_wherever_it_is_named() {
    let dir = workspace(
        "deps-lsc-named",
        &[
            ("m/m.lsc", "pub fn n() -> int: 1\n"),
            ("t/deps.lsc", "[\n  Dep(name: \"m\", path: \"../m\")\n]\n"),
            ("t/test_a.lsc", "import m\n\nfn main[log]():\n  _ <= log.out(m.n())\n"),
            ("cal/cal.lsc", "pub fn day() -> int: 3\n"),
            ("lib1/l.lsc", "import cal\n\npub fn n() -> int: cal.day()\n"),
            ("lib1/deps.lsc", "[\n  Dep(name: \"cal\", path: \"../cal\")\n]\n"),
            ("app/deps.lsc", "[\n  Dep(name: \"lib1\", path: \"../lib1\")\n]\n"),
            ("app/main.lsc", "import lib1\n\nfn main[log]():\n  _ <= log.out(lib1.n())\n"),
        ],
    );
    for args in [
        vec!["check", "t/deps.lsc", "t/test_a.lsc"],
        vec!["check", "t/test_a.lsc", "t/deps.lsc"],
        vec!["fmt", "--check", "t/deps.lsc", "t/test_a.lsc"],
    ] {
        let output = lsc(&dir, &args);
        assert!(output.status.success(), "{args:?}: {}", stderr(&output));
        assert_eq!(stderr(&output), "", "{args:?}");
    }
    let list = "error: `t/deps.lsc` is a folder's list of dependencies, not a source: name the sources, and lsc reads the list from their folder\n";
    for args in [vec!["check", "t/deps.lsc"], vec!["fmt", "t/deps.lsc"]] {
        let output = lsc(&dir, &args);
        assert!(!output.status.success(), "{args:?}");
        assert_eq!(stderr(&output), list, "{args:?}");
    }
    // Only the root folder's list is read, so the help names it.
    let check = lsc(&dir, &["check", "app/main.lsc"]);
    assert!(!check.status.success());
    assert_eq!(
        stderr(&check).lines().take(3).collect::<Vec<_>>(),
        [
            "lib1/l.lsc:1:1: error: `import cal` names no module: add the directory, or a dependency named `cal`",
            "  help: `lib1/deps.lsc` lists `cal`, but lsc reads only the deps.lsc of the program's root folder, `app`: add `Dep(name: \"cal\", path: \"../cal\")` to `app/deps.lsc`",
            "  help: or give `--dep cal=cal` on the `lsc` command line",
        ]
    );
    std::fs::remove_file(dir.join("lib1/deps.lsc")).unwrap();
    let check = lsc(&dir, &["check", "app/main.lsc"]);
    assert_eq!(
        stderr(&check).lines().nth(1),
        Some(
            "  help: `lib1/l.lsc` is a file of the dependency in `lib1`, whose imports resolve as the program's do: add `Dep(name: \"cal\", path: \"<dir>\")` to `app/deps.lsc`, the list of the program's root folder"
        )
    );
    std::fs::write(
        dir.join("app/deps.lsc"),
        "[\n  Dep(name: \"lib1\", path: \"../lib1\")\n  Dep(name: \"cal\", path: \"../cal\")\n]\n",
    )
    .unwrap();
    let run = lsc(&dir, &["run", "app/main.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "3\n");
    // Through a link to the test folder, `../m` is beside its target.
    std::fs::create_dir_all(dir.join("links")).unwrap();
    std::os::unix::fs::symlink("../t", dir.join("links/t")).unwrap();
    let run = lsc(&dir, &["run", "links/t/test_a.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n");
    // An absolute path beside a relative one.
    std::fs::write(dir.join("t/helper.lsc"), "fn twice(n: int in 0..10) -> int: n * 2\n").unwrap();
    let absolute = dir.join("t/test_a.lsc");
    let check = lsc(&dir, &["check", absolute.to_str().unwrap(), "t/helper.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
}

/// deps.lsc is read only in a program's root folder, and is never source,
/// so neither a list lsc does not read nor a file of that name in a
/// module's folder that is no list passes in silence (toolchain 5).
#[test]
fn a_deps_lsc_lsc_does_not_read_is_an_error() {
    let dir = workspace(
        "unread-deps",
        &[
            ("main.lsc", "fn main[log]():\n  _ <= log.out(helper())\n"),
            ("other/helper.lsc", "fn helper() -> int: 1\n"),
            ("other/deps.lsc", "[]\n"),
            ("app/main.lsc", "import util\n\nfn main[log]():\n  _ <= log.out(util.n())\n"),
            ("app/util/u.lsc", "pub fn n() -> int: 2\n"),
            // Source from before the name was taken.
            ("app/util/deps.lsc", "pub fn helper() -> int: 1\n"),
        ],
    );
    let check = lsc(&dir, &["check", "main.lsc", "other/helper.lsc"]);
    assert!(!check.status.success());
    assert_eq!(
        stderr(&check),
        "error: `other/deps.lsc` lists the dependencies of the programs whose root sources are in `other`, and this program's root folder is `.`, so lsc does not read it: name the sources of one folder, or list the dependencies in `deps.lsc`\n"
    );
    let check = lsc(&dir, &["check", "app/main.lsc"]);
    assert!(!check.status.success());
    assert_eq!(
        stderr(&check),
        "error: `app/util/deps.lsc` is no list of dependencies, and lsc reads a file named deps.lsc as one, never as source: rename it\n"
    );
    // A list there is the list of a program whose root is that folder.
    std::fs::write(dir.join("app/util/deps.lsc"), "[]\n").unwrap();
    let check = lsc(&dir, &["check", "app/main.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
}

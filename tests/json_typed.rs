//! `json.encode<T>(value)` and `json.decode<T>(text)` (docs/l1-json.md "Typed decode and encode"):
//! lsc writes each type's codec when it links the program. The programs in `tests/json_typed/` run
//! natively here, and on node in `tests/node_json_typed.rs`, which holds
//! node to this output.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `files`.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("json_typed")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // A project of its own: `lsc migrate` looks for no record above it.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, body) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

/// The fixtures that write JSON by hand as a case's input or as the text
/// encode must equal, where the hand-json check (on by default) is not the
/// case's subject, run with it off.
const HAND_JSON_OFF: &[(&str, &str)] = &[("LSC_HAND_JSON", "off")];

/// Runs `source` as `main.lsc` and gives its standard output; it must
/// build with no warning and exit 0.
fn run(name: &str, source: &str) -> String {
    run_with(name, source, &[])
}

/// `run`, with `vars` set for lsc.
fn run_with(name: &str, source: &str, vars: &[(&str, &str)]) -> String {
    let dir = workspace(name, &[("main.lsc", source)]);
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["run", "main.lsc"])
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    assert!(out.status.success(), "{name}: {}\n{}", text(&out.stderr), text(&out.stdout));
    assert_eq!(text(&out.stderr), "", "{name}: standard error");
    text(&out.stdout)
}

/// Each type's `json.codec<T>()` is one
/// codec, however many calls ask for it (`codecValueRequest`), and both
/// calls of `P` give it.
#[test]
fn calls_of_one_type_share_one_codec_value() {
    let source = "import lsc/json\n\nstruct P:\n  x: int\n\nstruct Q:\n  y: int\n\nfn load<T>(codec: json.Codec<T>, text: str) -> T | json.DecodeError:\n  codec.decode(text)\n\nfn main[log]() -> null | json.DecodeError | json.JsonError:\n  a = load(json.codec<P>(), \"{\\\"x\\\": 1}\")!\n  b = load(json.codec<P>(), \"{\\\"x\\\": 2}\")!\n  q = load(json.codec<Q>(), \"{\\\"y\\\": 3}\")!\n  qs = json.codec<Q>()\n  log(f'${a.x} ${b.x} ${qs.encode(q)!}')\n  null\n";
    assert_eq!(run("one_codec_value", source), "1 2 {\"y\":3}\n");
    let dir = workspace("one_codec_value_codecs", &[("main.lsc", source)]);
    let out = lsc(&dir, &["expand", "main.lsc", "--target", "wire"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let codecs = text(&out.stdout);
    let structs: Vec<&str> = codecs.lines().filter(|l| l.starts_with("struct TypedCodec")).collect();
    assert_eq!(structs.len(), 2, "{codecs}");
    let functions = codecs.lines().filter(|l| l.starts_with("fn typedCodec")).count();
    assert_eq!(functions, 2, "{codecs}");
}

/// A `json.codec<T>()` called at once, as `json.codec<P>().decode(text)`, is
/// a warning at the module's name, under any import name and inside an
/// `f'...'` string's `${...}` too, in the order of
/// the program's files, that names the
/// direct call; a codec bound to a name or handed on is not
/// (compiler/lsc/codec_direct.lsc). `lsc check` passes, and `lsc fix`
/// rewrites it (tests/lsc_tune_fix_rules.rs).
#[test]
fn a_codec_called_at_once_warns_of_the_direct_call() {
    let main = "import lsc/json\nimport helper\n\nstruct P:\n  x: int\n\nfn load<T>(codec: json.Codec<T>, text: str) -> T | json.DecodeError:\n  codec.decode(text)\n\nfn main[log]() -> null | json.DecodeError | json.JsonError:\n  a = json.codec<P>().decode(\"{\\\"x\\\": 1}\")!\n  ps = json.codec<P>()\n  b = load(ps, \"{\\\"x\\\": 2}\")!\n  c = load(json.codec<P>(), \"{\\\"x\\\": 3}\")!\n  log(f'${a.x} ${b.x} ${c.x} ${ps.encode(a)!} ${helper.shown()}')\n  log(f'${json.codec<P>().encode(b)!}')\n  null\n";
    let helper = "import lsc/json as j\n\npub struct Q:\n  y: int\n\npub fn shown() -> str:\n  j.codec<Q>().encode(Q(y: 4)) catch \"!\"\n";
    let dir = workspace("codec_direct", &[("main.lsc", main), ("helper/helper.lsc", helper)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let warnings: Vec<String> =
        text(&out.stderr).lines().filter(|l| l.contains("warning:")).map(str::to_string).collect();
    assert_eq!(
        warnings,
        vec![
            "main.lsc:11:7: warning: `json.codec<P>().decode(...)` is `json.decode<P>(...)` where the type is known: a codec is for handing to generic code, and `lsc fix` rewrites it".to_string(),
            "main.lsc:16:11: warning: `json.codec<P>().encode(...)` is `json.encode<P>(...)` where the type is known: a codec is for handing to generic code, and `lsc fix` rewrites it".to_string(),
            "helper/helper.lsc:7:3: warning: `j.codec<Q>().encode(...)` is `j.encode<Q>(...)` where the type is known: a codec is for handing to generic code, and `lsc fix` rewrites it".to_string(),
        ],
        "{}",
        text(&out.stderr)
    );
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "1 2 3 {\"x\":1} {\"y\":4}\n{\"x\":2}\n");
}

/// A library of ours that names its hand part with `@prefer`, as lib/json
/// will name `quote` once a release knows the annotation.
const HAND_LIB: &str = "@prefer(\"proto.encode<T> (a @wire struct)\", rule: \"hand-json\")\npub fn frame(s: str) -> str:\n  \"[\" + s + \"]\"\n";

/// A workspace with `files` and the `proto` library.
fn hand_workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let mut all = files.to_vec();
    all.push(("proto/proto.lsc", HAND_LIB));
    workspace(name, &all)
}

/// `lsc check file` in `dir`, with `LSC_HAND_JSON` set to `switch` (the
/// check is on by default: compiler/lsc/lsc_switches.lsc).
fn hand_check_with(dir: &Path, file: &str, switch: &str) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("LSC_HAND_JSON", switch)
        .args(["check", file])
        .output()
        .unwrap()
}

fn hand_check(dir: &Path, file: &str) -> Output {
    hand_check_with(dir, file, "on")
}

/// A program that uses a codec and builds `body` as `case` says (line 11).
fn hand_program(case: &str) -> String {
    format!(
        "import lsc/json\nimport proto\n\nstruct P:\n  x: int\n\nfn main[log]():\n  p = P(x: 1)\n  log(json.encode<P>(p))\n  name = \"n\"\n{case}\n  log(body)\n"
    )
}

/// A program with no codec in it.
fn plain_program(case: &str) -> String {
    format!("fn main[log]():\n  name = \"n\"\n{case}\n  log(body)\n")
}

fn hand_errors(out: &Output) -> Vec<String> {
    text(&out.stderr).lines().filter(|l| l.contains(": error: ")).map(str::to_string).collect()
}

const HAND_SITE: &str = "  body = \"{\\\"name\\\":\" + proto.frame(name) + \"}\"";
const HAND_PROTO: &str = "hand-json: main.lsc has 1 sites; lsc-baselines.txt allows 0; hand-built JSON: use proto.encode<T> (a @wire struct); a deliberate hand writer takes `// allow: hand-json: <reason>` on the line above";
const HAND_DEFAULT: &str = "hand-json: main.lsc has 1 sites; lsc-baselines.txt allows 0; hand-built JSON: use json.encode<T> (a @wire struct); a deliberate hand writer takes `// allow: hand-json: <reason>` on the line above";

/// A `+` chain with a JSON key
/// literal, or a template with a key and an interpolation, is an error at
/// its first token, in a file that calls a codec or none, and the message
/// names the called `@prefer` function's replacement, else the rule's.
/// (These are workspace programs, not tests/errors files: a path under
/// `tests/` is exempt.)
#[test]
fn hand_built_json_is_an_error_in_any_file() {
    let cases = [
        ("hand_quote", hand_program(HAND_SITE), HAND_PROTO, 10),
        ("hand_built", hand_program("  body = \"{\" + \"\\\"id\\\":\" + \"1\" + \"}\""), HAND_DEFAULT, 10),
        ("hand_template", hand_program("  body = f'\"id\":${json.quote(name)}'"), HAND_DEFAULT, 10),
        ("hand_after_comma", hand_program("  body = \"x,\\\"a\\\":\" + json.quote(name)"), HAND_DEFAULT, 10),
        ("hand_array", hand_program("  body = \"[{\\\"a\\\":\" + name"), HAND_DEFAULT, 10),
        ("hand_after_bracket", hand_program("  body = \"[\\\"a\\\":\" + name"), HAND_DEFAULT, 10),
        ("hand_after_escapes", hand_program("  body = \"{ \\n\\t\\\"a\\\":\" + name"), HAND_DEFAULT, 10),
        ("hand_multiline", hand_program("  body = f'\n    \\{\n      \"a\": ${name}\n  '"), HAND_DEFAULT, 10),
        ("hand_pretty", hand_program("  body = \"{\\n  \\\"version\\\": \" + name"), HAND_DEFAULT, 10),
        ("hand_plain", plain_program("  body = \"{\\\"id\\\":\" + name + \"}\""), HAND_DEFAULT, 10),
    ];
    for (name, source, message, col) in cases {
        let dir = hand_workspace(name, &[("main.lsc", &source)]);
        let out = hand_check(&dir, "main.lsc");
        assert!(!out.status.success(), "{name}: {}", text(&out.stderr));
        let line = if name == "hand_plain" { 3 } else { 11 };
        assert_eq!(
            hand_errors(&out),
            vec![format!("main.lsc:{line}:{col}: error: {message}")],
            "{name}: {}",
            text(&out.stderr)
        );
        // On by default, the same errors with `LSC_HAND_JSON` unset; and off
        // when said so (the kill switch).
        let unset = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .env_remove("LSC_HAND_JSON")
            .args(["check", "main.lsc"])
            .output()
            .unwrap();
        assert!(!unset.status.success(), "{name}: unset: {}", text(&unset.stderr));
        assert_eq!(hand_errors(&unset), hand_errors(&out), "{name}: unset: {}", text(&unset.stderr));
        let said = hand_check_with(&dir, "main.lsc", "off");
        assert!(said.status.success(), "{name}: {}", text(&said.stderr));
    }
}

/// `LSC_HAND_JSON` takes `on` and `off`, as every lsc switch takes its
/// values: any other is refused before any work.
#[test]
fn the_hand_json_switch_refuses_a_bad_value() {
    let dir = hand_workspace("hand_switch", &[("main.lsc", &hand_program(HAND_SITE))]);
    let out = hand_check_with(&dir, "main.lsc", "maybe");
    assert!(!out.status.success());
    assert!(
        text(&out.stderr)
            .contains("LSC_HAND_JSON=maybe is not a mode of lsc's hand-built JSON check: write off or on"),
        "{}",
        text(&out.stderr)
    );
}

/// What the check leaves alone: a constant, a literal that reads or matches
/// JSON, a `@prefer` call with no key literal, and a file on one of the test paths
/// test paths; a production file whose name only holds "test" or "bench"
/// is checked.
#[test]
fn hand_json_that_is_no_write_is_left_alone() {
    let constant = hand_program("  body = \"{\\\"name\\\":1}\"");
    let dir = hand_workspace("hand_constant", &[("main.lsc", &constant)]);
    let out = hand_check(&dir, "main.lsc");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "");
    // Quoted words in a message are no key: a key starts a literal or follows `{`, `,` or `[`.
    // And a key is JSON only where a literal of the expression opens an object
    // or the expression calls json.quote: a grep needle, a member written
    // after another text, or a template of a key alone, are none.
    for case in [
        "  body = \"no folder is \\\"shared\\\": set it \" + name",
        "  body = \"is not \\\"replace\\\" or \\\"if_absent\\\": \" + name",
        "  body = \"say \\\"a\\\": hi \" + name",
        "  body = \"x,\\\"a\\\":\" + name",
        "  body = \"\\\"op\\\":\\\"\" + name",
        "  body = f'\"id\":${name}'",
        "  body = f'see {\"id\": ${name}} in the README'",
    ] {
        let dir = hand_workspace("hand_message", &[("main.lsc", &hand_program(case))]);
        let out = hand_check(&dir, "main.lsc");
        assert!(out.status.success(), "{case}: {}", text(&out.stderr));
    }
    let plain = hand_program("  body = \"say \" + proto.frame(name)");
    let dir = hand_workspace("hand_say", &[("main.lsc", &plain)]);
    let out = hand_check(&dir, "main.lsc");
    assert!(out.status.success(), "{}", text(&out.stderr));
    let reads = hand_program(
        "  body = \"x\"\n  if body.startsWith(\"{\\\"name\\\":\" + name): log(\"starts\")\n  q = json.decode<P>(\"{\\\"x\\\":\" + \"1}\") catch P(x: 0)\n  log(q.x)",
    );
    let dir = hand_workspace("hand_reads", &[("main.lsc", &reads)]);
    let out = hand_check(&dir, "main.lsc");
    assert!(out.status.success(), "{}", text(&out.stderr));
    let hand = plain_program("  body = \"{\\\"name\\\":\" + name + \"}\"");
    for path in [
        "tests/a.lsc",
        "x/test/a.lsc",
        "testdata/a.lsc",
        "testkit/a.lsc",
        "fixtures/a.lsc",
        "e2e/a.lsc",
        "bench/a.lsc",
        "x/benches/a.lsc",
        "test_a.lsc",
        "test-a.lsc",
        "a_test.lsc",
    ] {
        let dir = workspace("hand_test_path", &[(path, &hand)]);
        let out = hand_check(&dir, path);
        assert!(out.status.success(), "{path}: {}", text(&out.stderr));
    }
    for path in ["bench_hookentry.lsc", "testchrome_check.lsc", "tools/latest/a.lsc"] {
        let dir = workspace("hand_prod_path", &[(path, &hand)]);
        let out = hand_check(&dir, path);
        assert!(!out.status.success(), "{path}: {}", text(&out.stderr));
    }
}

/// The per-line allow: read at any column, its reason taken whole; a bare
/// allow, an empty reason, `hand-json` in a column-1 list and an allow with
/// no hand-built JSON below it are each an error.
#[test]
fn the_hand_json_allow_is_per_line_with_a_reason() {
    let allowed = hand_program(&format!(
        "  // allow: hand-json: the heartbeat path, kept by hand, for speed\n{HAND_SITE}"
    ));
    let dir = hand_workspace("hand_allowed", &[("main.lsc", &allowed)]);
    let out = hand_check(&dir, "main.lsc");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "");
    let first_col = hand_program(&format!("// allow: hand-json: at column 1 too\n{HAND_SITE}"));
    let dir = hand_workspace("hand_allowed_col1", &[("main.lsc", &first_col)]);
    let out = hand_check(&dir, "main.lsc");
    assert!(out.status.success(), "{}", text(&out.stderr));
    for (name, comment) in
        [("hand_bare", "  // allow: hand-json"), ("hand_empty", "  // allow: hand-json:  ")]
    {
        let bare = hand_program(&format!("{comment}\n{HAND_SITE}"));
        let dir = hand_workspace(name, &[("main.lsc", &bare)]);
        let out = hand_check(&dir, "main.lsc");
        let errors = hand_errors(&out);
        assert_eq!(errors.len(), 2, "{name}: {}", text(&out.stderr));
        assert!(
            errors[0].starts_with("main.lsc:11:3: error: `// allow: hand-json` needs a reason"),
            "{errors:?}"
        );
        assert!(
            errors[1].starts_with("main.lsc:12:10: error: hand-json: main.lsc has 1 sites"),
            "{errors:?}"
        );
    }
    let listed = hand_program("// allow: naming, hand-json\n  body = \"x\"");
    let dir = hand_workspace("hand_list", &[("main.lsc", &listed)]);
    let out = hand_check(&dir, "main.lsc");
    let errors = hand_errors(&out);
    assert_eq!(errors.len(), 1, "{}", text(&out.stderr));
    assert!(
        errors[0].starts_with(
            "main.lsc:11:1: error: hand-json is per line: write `// allow: hand-json: <reason>`"
        ),
        "{errors:?}"
    );
    let stale = hand_program("  // allow: hand-json: nothing is built here\n  body = \"x\"");
    let dir = hand_workspace("hand_stale", &[("main.lsc", &stale)]);
    let out = hand_check(&dir, "main.lsc");
    let errors = hand_errors(&out);
    assert_eq!(errors.len(), 1, "{}", text(&out.stderr));
    assert!(errors[0].starts_with("main.lsc:11:3: error: nothing to allow here"), "{errors:?}");
}

/// The shape is the checker's and the message is the library's: a second
/// library's `@prefer` fires its own text where its function is the one
/// the chain calls.
#[test]
fn a_prefer_on_another_librarys_function_fires_its_own_message() {
    let other = "@prefer(\"other.encode<T> (a @wire struct)\", rule: \"hand-json\")\npub fn wrap(s: str) -> str:\n  \"<\" + s + \">\"\n";
    let main = hand_program("  body = \"{\\\"name\\\":\" + other.wrap(name) + \"}\"")
        .replace("import proto\n", "import proto\nimport other\n");
    let dir = hand_workspace("hand_prefer", &[("main.lsc", &main), ("other/other.lsc", other)]);
    let out = hand_check(&dir, "main.lsc");
    assert!(!out.status.success(), "{}", text(&out.stderr));
    let errors = hand_errors(&out);
    assert_eq!(errors.len(), 1, "{}", text(&out.stderr));
    assert!(
        errors[0].contains("use other.encode<T> (a @wire struct); a deliberate hand writer"),
        "{errors:?}"
    );
}

/// A repo's `lsc-baselines.txt` holds each file's count
/// of existing sites, found by walking up from the file to the folder that
/// holds it (or `.git`). More sites than the line, or no line, is an error
/// at each; fewer is one error at line 1, which says to lower it.
#[test]
fn a_baseline_file_carries_the_existing_sites() {
    let two = hand_program(&format!("{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""));
    let dir = workspace(
        "hand_baseline",
        &[
            ("sub/main.lsc", &two),
            ("sub/proto/proto.lsc", HAND_LIB),
            ("lsc-baselines.txt", "hand-json sub/main.lsc 2\n"),
        ],
    );
    let out = hand_check(&dir, "sub/main.lsc");
    assert!(out.status.success(), "{}", text(&out.stderr));
    let dir = workspace(
        "hand_baseline_over",
        &[
            ("sub/main.lsc", &two),
            ("sub/proto/proto.lsc", HAND_LIB),
            ("lsc-baselines.txt", "hand-json sub/main.lsc 1\n"),
        ],
    );
    let errors = hand_errors(&hand_check(&dir, "sub/main.lsc"));
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(
        errors.iter().all(|e| e.contains("hand-json: sub/main.lsc has 2 sites; lsc-baselines.txt allows 1")),
        "{errors:?}"
    );
    let dir = workspace(
        "hand_baseline_stale",
        &[
            ("sub/main.lsc", &two),
            ("sub/proto/proto.lsc", HAND_LIB),
            ("lsc-baselines.txt", "hand-json sub/main.lsc 3\n"),
        ],
    );
    let errors = hand_errors(&hand_check(&dir, "sub/main.lsc"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("sub/main.lsc:1:1: error: hand-json: stale baseline: sub/main.lsc now has 2 sites; run lsc fix --write-baseline hand-json to lower it"),
        "{errors:?}"
    );
    assert!(errors[0].contains("lsc fix --write-baseline hand-json"), "{errors:?}");
}

/// `lsc fix --write-baseline hand-json --initial` writes the lines from the
/// tree the first time, then it only lowers or removes them; `--check` fails
/// on a line for a missing file or a count above the tree's; `--sites`
/// lists each site.
#[test]
fn lsc_fix_writes_and_lowers_the_hand_json_baseline() {
    let two = hand_program(&format!("{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""));
    let one = hand_program(HAND_SITE);
    let dir = hand_workspace("hand_fix", &[("a.lsc", &two), ("sub/b.lsc", &one), ("tests/c.lsc", &two)]);
    let sites = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--sites"]);
    assert_eq!(text(&sites.stdout), "a.lsc:11:10\na.lsc:12:11\nsub/b.lsc:11:10\n", "{}", text(&sites.stderr));
    let wrote = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--initial"]);
    assert!(wrote.status.success(), "{}{}", text(&wrote.stderr), text(&wrote.stdout));
    let file = dir.join("lsc-baselines.txt");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "hand-json a.lsc 2\nhand-json sub/b.lsc 1\n");
    assert!(lsc(&dir, &["fix", "--write-baseline", "hand-json", "--check"]).status.success());
    // A site moved to a codec: the line goes down, never up.
    std::fs::write(dir.join("a.lsc"), &one).unwrap();
    std::fs::write(dir.join("sub/b.lsc"), &two).unwrap();
    let stale = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--check"]);
    assert!(!stale.status.success());
    assert!(
        text(&stale.stderr).contains("hand-json a.lsc: stale: lower its count from 2 to 1"),
        "{}",
        text(&stale.stderr)
    );
    // sub/b.lsc gained a site: the write keeps its line, names it as the
    // check does, and fails.
    let lowered = lsc(&dir, &["fix", "--write-baseline", "hand-json"]);
    assert!(
        !lowered.status.success()
            && text(&lowered.stderr).contains("hand-json sub/b.lsc: has 2 sites; lsc-baselines.txt allows 1"),
        "{}",
        text(&lowered.stderr)
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "hand-json a.lsc 1\nhand-json sub/b.lsc 1\n");
    // A file gone: its line goes.
    std::fs::remove_file(dir.join("sub/b.lsc")).unwrap();
    let missing = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--check"]);
    assert!(text(&missing.stderr).contains("hand-json sub/b.lsc: no such file"), "{}", text(&missing.stderr));
    assert!(lsc(&dir, &["fix", "--write-baseline", "hand-json"]).status.success());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "hand-json a.lsc 1\n");
}

/// The baseline walk leaves out hidden folders, `target` and `node_modules`
/// at any depth, as `lsc fmt` does: copies of the tree that other tests write
/// under target/tmp while the source tree's `--check` runs are not counted
/// (hand_json_baseline under load, Nov 28 2026).
#[test]
fn the_baseline_walk_skips_target_node_modules_and_hidden_folders() {
    let one = hand_program(HAND_SITE);
    let dir = hand_workspace(
        "hand_skip_build",
        &[
            ("a.lsc", &one),
            ("target/tmp/copy/a.lsc", &one),
            ("sub/target/b.lsc", &one),
            ("node_modules/pkg/c.lsc", &one),
            (".cache/d.lsc", &one),
            ("sub/.hidden/e.lsc", &one),
        ],
    );
    let sites = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--sites"]);
    assert_eq!(text(&sites.stdout), "a.lsc:11:10\n", "{}", text(&sites.stderr));
    let wrote = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--initial"]);
    assert!(wrote.status.success(), "{}{}", text(&wrote.stderr), text(&wrote.stdout));
    assert_eq!(std::fs::read_to_string(dir.join("lsc-baselines.txt")).unwrap(), "hand-json a.lsc 1\n");
    let check = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--check"]);
    assert!(check.status.success(), "{}{}", text(&check.stderr), text(&check.stdout));
}

/// A program under a checkout's `target` or `node_modules` folder is build
/// output or a copy, not the checkout's source: the walk up from it finds no
/// root, so the checkout's baseline doesn't judge it, while the same program
/// in the source is judged. With target/ inside the checkout, dom_membrane's
/// and dom_layers' scene programs copied under target/tmp failed to build on
/// "allows 0".
#[test]
fn a_program_under_target_or_node_modules_is_not_judged_by_the_baseline() {
    let one = hand_program(HAND_SITE);
    let dir = hand_workspace(
        "hand_under_target",
        &[
            ("lsc-baselines.txt", ""),
            ("main.lsc", &one),
            ("target/tmp/copy/scenes/main.lsc", &one),
            ("target/tmp/copy/scenes/proto/proto.lsc", HAND_LIB),
            ("node_modules/pkg/main.lsc", &one),
            ("node_modules/pkg/proto/proto.lsc", HAND_LIB),
        ],
    );
    let errors = hand_errors(&hand_check(&dir, "main.lsc"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains(HAND_PROTO), "{errors:?}");
    for folder in ["target/tmp/copy/scenes", "node_modules/pkg"] {
        let out = hand_check(&dir.join(folder), "main.lsc");
        assert!(out.status.success(), "{folder}: {}", text(&out.stderr));
        assert!(hand_errors(&out).is_empty(), "{folder}: {}", text(&out.stderr));
    }
}

/// Which files the baseline reaches: the walk up from a file stops at
/// a folder that holds `.git`, a folder or a worktree's `gitdir:` file, and
/// the baseline of an outer folder is not its own; a tree with no `.git`
/// finds the baseline in its folder; a module in no checkout (scratch, an
/// installed lib/) is not checked, and one inside a checkout is.
#[test]
fn the_baseline_walk_stops_at_a_checkout_and_skips_code_outside_one() {
    let two = hand_program(&format!("{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""));
    // Stops at `.git`, a folder and a `gitdir:` file: the outer baseline isn't the inner repo's.
    for (name, git) in [("hand_git_dir", None), ("hand_git_file", Some("gitdir: /nowhere\n"))] {
        let dir = workspace(
            name,
            &[
                ("lsc-baselines.txt", "hand-json inner/main.lsc 2\n"),
                ("inner/main.lsc", &two),
                ("inner/proto/proto.lsc", HAND_LIB),
            ],
        );
        match git {
            None => std::fs::create_dir_all(dir.join("inner/.git")).unwrap(),
            Some(text) => std::fs::write(dir.join("inner/.git"), text).unwrap(),
        }
        let inner = dir.join("inner");
        let errors = hand_errors(&hand_check(&inner, "main.lsc"));
        assert_eq!(errors.len(), 2, "{name}: {errors:?}");
        assert!(errors[0].contains("has 2 sites; lsc-baselines.txt allows 0"), "{errors:?}");
    }
    // A tree copied without `.git` finds the baseline in its own folder.
    let bare = std::env::temp_dir().join(format!("hand_json_bare-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&bare);
    std::fs::create_dir_all(bare.join("proto")).unwrap();
    std::fs::write(bare.join("main.lsc"), &two).unwrap();
    std::fs::write(bare.join("proto/proto.lsc"), HAND_LIB).unwrap();
    // Scratch code, in no checkout: not checked.
    let out = hand_check(&bare, "main.lsc");
    assert!(out.status.success(), "{}", text(&out.stderr));
    std::fs::write(bare.join("lsc-baselines.txt"), "hand-json main.lsc 1\n").unwrap();
    let errors = hand_errors(&hand_check(&bare, "main.lsc"));
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].contains("hand-json: main.lsc has 2 sites; lsc-baselines.txt allows 1"), "{errors:?}");
    std::fs::write(bare.join("lsc-baselines.txt"), "hand-json main.lsc 2\n").unwrap();
    assert!(hand_check(&bare, "main.lsc").status.success());
    let _ = std::fs::remove_dir_all(&bare);
    // A library module with a site: unchecked in no checkout, checked in one.
    let lib = "pub fn framed(s: str) -> str:\n  \"{\\\"k\\\":\" + s + \"}\"\n";
    let main = "import lib\n\nfn main[log]():\n  log(lib.framed(\"x\"))\n";
    let scratch = std::env::temp_dir().join(format!("hand_json_lib-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(scratch.join("lib")).unwrap();
    std::fs::write(scratch.join("main.lsc"), main).unwrap();
    std::fs::write(scratch.join("lib/lib.lsc"), lib).unwrap();
    assert!(hand_check(&scratch, "main.lsc").status.success());
    let _ = std::fs::remove_dir_all(&scratch);
    // In a checkout it is judged: a warning for the program that imports it
    // (an imported file off its line is no error of its importers), an error
    // of a check of its own folder.
    let dir = workspace("hand_lib_in_checkout", &[("main.lsc", main), ("lib/lib.lsc", lib)]);
    let importer = hand_check(&dir, "main.lsc");
    assert!(importer.status.success(), "{}", text(&importer.stderr));
    assert!(
        text(&importer.stderr).contains("lib/lib.lsc:2:3: warning: hand-json: lib/lib.lsc has 1 sites"),
        "{}",
        text(&importer.stderr)
    );
    // A library has no `main`: `--lib` checks it as one.
    let errors = hand_errors(&hand_command(&dir, &["check", "--lib", "lib"], "on"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("lib/lib.lsc:2:3: error: hand-json: lib/lib.lsc has 1 sites"),
        "{errors:?}"
    );
}

/// The hand-json warnings `out` printed, on either stream (`lsc test`
/// reports a test's build on standard output).
fn hand_warnings(out: &Output) -> Vec<String> {
    format!("{}{}", text(&out.stdout), text(&out.stderr))
        .lines()
        .filter(|l| l.contains(": warning: hand-json: "))
        .map(str::to_string)
        .collect()
}

/// The language team's call (Nov 28 2026): with the check on, a
/// file off its baseline line is an error only where it is the program's
/// own (its root module's folder: a check of its folder or file, its
/// folder's tests) and in `lsc fix --write-baseline hand-json --check`;
/// for a program that imports it, a warning naming the file, on `check`,
/// `build`, `run` and `test`, a run cache hit included. One miss on main
/// (one file over its line, in the CI run that turned the check on)
/// failed about 90 tests that imported it. A stale line in an imported file is a warning
/// too; an allow line's own error stays an error everywhere.
#[test]
fn a_file_off_its_line_is_a_warning_where_it_is_imported() {
    let lib = "pub fn framed(s: str) -> str:\n  \"{\\\"k\\\":\" + s + \"}\"\n";
    let main = "import lib\n\nfn main[log]():\n  log(lib.framed(\"x\"))\n";
    // A test of the root folder, which imports lib as main.lsc does.
    let test = "import lib\n\nerror struct FrameCheck:\n  message: str\n\nfn framed() -> null | FrameCheck:\n  if lib.framed(\"a\") == \"{\\\"k\\\":a}\": return null\n  FrameCheck(message: \"frame\")\n\ndescribe \"frame\":\n  it \"frames\":\n    framed()!\n";
    // lib's own test, which calls lib's `framed` unqualified.
    let own_test = "error struct FrameCheck:\n  message: str\n\nfn frameCheck() -> null | FrameCheck:\n  if framed(\"a\") == \"{\\\"k\\\":a}\": return null\n  FrameCheck(message: \"frame\")\n\ndescribe \"frame\":\n  it \"frames\":\n    frameCheck()!\n";
    let dir = workspace(
        "hand_imported_over",
        &[
            ("main.lsc", main),
            ("lib/lib.lsc", lib),
            ("lib/lib.test.lsc", own_test),
            ("frame.test.lsc", test),
            ("lsc-baselines.txt", ""),
        ],
    );
    let want = "lib/lib.lsc:2:3: warning: hand-json: lib/lib.lsc has 1 sites; lsc-baselines.txt allows 0";
    // A hidden folder, so the tree's own `--check` below walks none of it.
    let cache = dir.join(".cache");
    let with_cache = |args: &[&str]| {
        Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .env("LSC_HAND_JSON", "on")
            .env("XDG_CACHE_HOME", &cache)
            .args(args)
            .output()
            .unwrap()
    };
    // The importer: `check`, `build`, and `run` twice (the second a hit of
    // the run cache, whose kept warnings leave the gate's out, so the gate
    // says it afresh), each passing with one warning naming the file.
    for (what, args) in [
        ("check", vec!["check", "main.lsc"]),
        ("build", vec!["build", "main.lsc", "-o", "out"]),
        ("build node", vec!["build", "--target", "node", "main.lsc", "-o", "out.mjs"]),
        ("run", vec!["run", "main.lsc"]),
        ("run again", vec!["run", "main.lsc"]),
        // `--verbose`: `lsc test` shows a passing test's warnings only then.
        ("test", vec!["test", "--verbose", "frame.test.lsc"]),
    ] {
        let out = with_cache(&args);
        let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
        assert!(out.status.success(), "{what}: {said}");
        assert!(hand_errors(&out).is_empty(), "{what}: {said}");
        // Once: never both a check's and a build's copy.
        let warned = hand_warnings(&out);
        assert!(warned.len() == 1 && warned[0].starts_with(want), "{what}: {said}");
    }
    // The file's own folder, the file itself and its folder's own test: an
    // error.
    for (own, args) in [
        ("folder", vec!["check", "--lib", "lib"]),
        ("file", vec!["check", "--lib", "lib/lib.lsc"]),
        ("own test", vec!["test", "lib/lib.test.lsc"]),
    ] {
        let out = with_cache(&args);
        // `lsc test` reports a failed build on either stream.
        let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
        assert!(!out.status.success(), "{own}: {said}");
        assert!(said.contains("lib/lib.lsc:2:3: error: hand-json: lib/lib.lsc has 1 sites"), "{own}: {said}");
        assert!(hand_warnings(&out).is_empty(), "{own}: {said}");
    }
    // The tree's own check still fails on it.
    let tree = with_cache(&["fix", "--write-baseline", "hand-json", "--check"]);
    assert!(!tree.status.success(), "--check: {}{}", text(&tree.stdout), text(&tree.stderr));
    // Once the line covers it, nothing is said; a hit after the baseline
    // changed says nothing either (no kept warning comes back).
    std::fs::write(dir.join("lsc-baselines.txt"), "hand-json lib/lib.lsc 1\n").unwrap();
    // lib's own test passes too, now that the gate finds nothing.
    for args in [vec!["check", "main.lsc"], vec!["run", "main.lsc"], vec!["test", "lib/lib.test.lsc"]] {
        let out = with_cache(&args);
        assert!(out.status.success(), "{args:?} covered: {}{}", text(&out.stdout), text(&out.stderr));
        assert!(hand_warnings(&out).is_empty(), "{args:?} covered: {}", text(&out.stderr));
    }
    // A stale line in the imported file: a warning for the importer, an
    // error for its own folder.
    std::fs::write(dir.join("lsc-baselines.txt"), "hand-json lib/lib.lsc 2\n").unwrap();
    let importer = with_cache(&["check", "main.lsc"]);
    assert!(importer.status.success(), "stale, importer: {}", text(&importer.stderr));
    assert!(
        text(&importer.stderr).contains("lib/lib.lsc:1:1: warning: hand-json: stale baseline: lib/lib.lsc"),
        "stale, importer: {}",
        text(&importer.stderr)
    );
    let own = with_cache(&["check", "--lib", "lib"]);
    assert!(!own.status.success(), "stale, own: {}", text(&own.stderr));
    // An allow line's own error stays an error for the importer.
    std::fs::write(dir.join("lsc-baselines.txt"), "hand-json lib/lib.lsc 1\n").unwrap();
    std::fs::write(
        dir.join("lib/lib.lsc"),
        format!("{lib}\npub fn plain() -> str:\n  // allow: hand-json\n  \"x\"\n"),
    )
    .unwrap();
    let bare = with_cache(&["check", "main.lsc"]);
    assert!(!bare.status.success(), "bare allow, importer: {}", text(&bare.stderr));
    assert!(
        hand_errors(&bare).iter().any(|e| e.starts_with("lib/lib.lsc:") && e.contains("needs a reason")),
        "bare allow, importer: {}",
        text(&bare.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An allow above a site the baseline also counts passes, and that site
/// leaves the file's count: with one of two sites allowed, the baseline of
/// 1 holds and the baseline of 2 is stale. A column-1 per-line allow draws
/// no unknown-lint warning from the per-file reader.
#[test]
fn an_allowed_site_leaves_the_files_baseline_count() {
    let allowed_one = hand_program(&format!(
        "// allow: hand-json: the heartbeat path\n{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""
    ));
    let dir = workspace(
        "hand_allowed_count",
        &[
            ("main.lsc", &allowed_one),
            ("proto/proto.lsc", HAND_LIB),
            ("lsc-baselines.txt", "hand-json main.lsc 1\n"),
        ],
    );
    let out = hand_check(&dir, "main.lsc");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "", "no unknown-lint warning");
    std::fs::write(dir.join("lsc-baselines.txt"), "hand-json main.lsc 2\n").unwrap();
    let errors = hand_errors(&hand_check(&dir, "main.lsc"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("hand-json: stale baseline: main.lsc now has 1 sites"), "{errors:?}");
}

/// `lsc fix --write-baseline hand-json` never raises a count, adds a line
/// only with `--initial`, and leaves other checks' lines and the comments
/// alone; `--check` also fails on a line for a file on the check's test
/// paths, on a count over its line and on a file with sites and no line.
#[test]
fn lsc_fix_only_lowers_an_existing_baseline() {
    let two = hand_program(&format!("{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""));
    let one = hand_program(HAND_SITE);
    let dir = workspace(
        "hand_fix_lowers",
        &[
            ("a.lsc", &one),
            (
                "lsc-baselines.txt",
                "# header\nother-check x.lsc 5\nhand-json a.lsc 1\nhand-json tests/t.lsc 1\n",
            ),
        ],
    );
    std::fs::create_dir_all(dir.join("tests")).unwrap();
    std::fs::write(dir.join("tests/t.lsc"), &one).unwrap();
    let uncounted = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--check"]);
    assert!(!uncounted.status.success());
    assert!(
        text(&uncounted.stderr).contains("hand-json tests/t.lsc: is on the check's test paths"),
        "{}",
        text(&uncounted.stderr)
    );
    // More sites, and a new file with sites: the written file stays as it was but for lines that go.
    std::fs::write(dir.join("a.lsc"), &two).unwrap();
    std::fs::write(dir.join("b.lsc"), &two).unwrap();
    // `--check` fails on each: a count over its line, and a file with no line.
    let over = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--check"]);
    assert!(!over.status.success());
    let said = text(&over.stderr);
    assert!(said.contains("hand-json a.lsc: has 2 sites; lsc-baselines.txt allows 1"), "{said}");
    assert!(said.contains("hand-json b.lsc: has 2 sites; lsc-baselines.txt allows 0"), "{said}");
    // The `--sites` command it names works from where it ran: the file's full path, and the
    // `--baselines` file where one was given.
    let real = std::fs::canonicalize(&dir).unwrap();
    let b_full = real.join("b.lsc");
    assert!(
        said.contains(&format!("lsc fix --write-baseline hand-json --sites {}", b_full.display())),
        "{said}"
    );
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("sub/c.lsc"), &one).unwrap();
    let from_sub = lsc(&dir.join("sub"), &["fix", "--write-baseline", "hand-json", "--check", "."]);
    let said_sub = text(&from_sub.stderr);
    assert!(!from_sub.status.success(), "{said_sub}");
    let c_full = real.join("sub/c.lsc");
    assert!(said_sub.contains(&format!("--sites {}", c_full.display())), "{said_sub}");
    let given = lsc(
        &dir,
        &["fix", "--write-baseline", "hand-json", "--check", "--baselines", "lsc-baselines.txt", "sub"],
    );
    let said_given = text(&given.stderr);
    let file_full = real.join("lsc-baselines.txt");
    assert!(
        said_given.contains(&format!("--baselines {} --sites {}", file_full.display(), c_full.display())),
        "{said_given}"
    );
    std::fs::remove_file(dir.join("sub/c.lsc")).unwrap();
    // The write lowers and drops lines only, and fails naming a.lsc and
    // b.lsc, over their lines, as `--check` does.
    let wrote = lsc(&dir, &["fix", "--write-baseline", "hand-json"]);
    let said = text(&wrote.stderr);
    assert!(!wrote.status.success(), "{said}");
    assert!(said.contains("hand-json a.lsc: has 2 sites; lsc-baselines.txt allows 1"), "{said}");
    assert!(said.contains("hand-json b.lsc: has 2 sites; lsc-baselines.txt allows 0"), "{said}");
    let file = dir.join("lsc-baselines.txt");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# header\nhand-json a.lsc 1\nother-check x.lsc 5\n");
    // `--initial` refuses where the check has lines already.
    let again = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--initial"]);
    assert!(!again.status.success());
    assert!(text(&again.stderr).contains("has hand-json lines already"), "{}", text(&again.stderr));
    // With none, it writes the first lines in their place, and keeps the rest.
    let first = hand_workspace(
        "hand_fix_initial",
        &[
            ("a.lsc", &two),
            ("b.lsc", &one),
            ("lsc-baselines.txt", "# header\nother-check x.lsc 5\n\n# last\n"),
        ],
    );
    assert!(lsc(&first, &["fix", "--write-baseline", "hand-json", "--initial"]).status.success());
    assert_eq!(
        std::fs::read_to_string(first.join("lsc-baselines.txt")).unwrap(),
        "# header\nhand-json a.lsc 2\nhand-json b.lsc 1\nother-check x.lsc 5\n\n# last\n"
    );
    // A malformed line is an error naming it; a check this lsc does not know is left alone.
    std::fs::write(first.join("lsc-baselines.txt"), "mystery x.lsc 1\nhand-json a.lsc 2\n").unwrap();
    assert!(hand_check(&first, "a.lsc").status.success());
    // b.lsc's site lost its line: the write names it and fails, and keeps
    // the rest.
    let kept = lsc(&first, &["fix", "--write-baseline", "hand-json"]);
    assert!(
        !kept.status.success()
            && text(&kept.stderr).contains("hand-json b.lsc: has 1 sites; lsc-baselines.txt allows 0"),
        "{}",
        text(&kept.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(first.join("lsc-baselines.txt")).unwrap(),
        "hand-json a.lsc 2\nmystery x.lsc 1\n"
    );
    for (name, bad) in [
        ("two fields", "hand-json a.lsc\n"),
        ("a bad count", "hand-json a.lsc many\n"),
        ("a duplicate", "hand-json a.lsc 1\nhand-json a.lsc 1\n"),
    ] {
        std::fs::write(first.join("lsc-baselines.txt"), bad).unwrap();
        let out = hand_check(&first, "a.lsc");
        assert!(!out.status.success(), "{name}");
        assert!(text(&out.stderr).contains("lsc-baselines.txt:"), "{name}: {}", text(&out.stderr));
        let n = if name == "a duplicate" { ":2: error" } else { ":1: error" };
        assert!(text(&out.stderr).contains(n), "{name}: {}", text(&out.stderr));
    }
}

/// `lsc fix --write-baseline --check --counts counts.txt` in `dir`, with `LSC_HAND_JSON`
/// set to `switch`.
fn fix_counts(dir: &Path, switch: &str) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("LSC_HAND_JSON", switch)
        .env("LSC_FLAG_CATCH", "off")
        .args(["fix", "--write-baseline", "--check", "--counts", "counts.txt"])
        .output()
        .unwrap()
}

/// `lsc check --site-counts <out>` writes each checked file's count and
/// judges nothing; `lsc fix --write-baseline --check --counts <out>` judges
/// those counts against the baseline with the same messages (Bazel, where
/// the baseline is no action input). With the switch off, neither reads a
/// baseline, and a bad `--baselines` path is no error.
#[test]
fn site_counts_are_written_by_check_and_judged_by_fix() {
    let two = hand_program(&format!("{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""));
    let dir =
        hand_workspace("hand_counts", &[("main.lsc", &two), ("lsc-baselines.txt", "hand-json main.lsc 1\n")]);
    let run = |args: &[&str], switch: &str| {
        Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .env("LSC_HAND_JSON", switch)
            // hand-json's counts alone (flag-catch is on by default).
            .env("LSC_FLAG_CATCH", "off")
            .args(["check"])
            .args(args)
            .output()
            .unwrap()
    };
    // Counting judges nothing, so a baseline below the count is no error here.
    let counted = run(&["--site-counts", "counts.txt", "main.lsc"], "on");
    assert!(counted.status.success(), "{}", text(&counted.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("counts.txt")).unwrap(),
        "hand-json main.lsc 2\nhand-json proto/proto.lsc 0\n"
    );
    let judged = fix_counts(&dir, "on");
    assert!(!judged.status.success());
    assert!(
        text(&judged.stderr)
            .contains("main.lsc: error: hand-json: main.lsc has 2 sites; lsc-baselines.txt allows 1"),
        "{}",
        text(&judged.stderr)
    );
    std::fs::write(dir.join("lsc-baselines.txt"), "hand-json main.lsc 2\n").unwrap();
    assert!(fix_counts(&dir, "on").status.success());
    std::fs::write(dir.join("lsc-baselines.txt"), "hand-json main.lsc 3\n").unwrap();
    let stale = fix_counts(&dir, "on");
    assert!(
        text(&stale.stderr).contains("hand-json: stale baseline: main.lsc now has 2 sites; run lsc fix --write-baseline hand-json to lower it"),
        "{}",
        text(&stale.stderr)
    );
    // Switch off: no baseline is read, nothing is written, and a bad path is no error.
    let off =
        run(&["--baselines", "nowhere/lsc-baselines.txt", "--site-counts", "off.txt", "main.lsc"], "off");
    assert!(off.status.success(), "{}", text(&off.stderr));
    // The file is still written, empty, where Bazel declares it; `--check --counts` passes.
    assert_eq!(std::fs::read_to_string(dir.join("off.txt")).unwrap(), "");
    std::fs::write(dir.join("lsc-baselines.txt"), "hand-json main.lsc 1\n").unwrap();
    let off_judged = fix_counts(&dir, "off");
    assert!(off_judged.status.success(), "{}", text(&off_judged.stderr));
}

/// A key literal that does not read as JSON is no site, but a baseline line
/// still counts it, so a line a seed release wrote is not stale (hand_json.lsc,
/// `hjAllowAccepted`): `--sites` lists the JSON site and the literal,
/// marked; `--initial`, `--check` and `lsc check --site-counts` count both, so
/// a line of 1 fails `--check`; `lsc check` finds a
/// line at that count not stale, judges "over" by the sites alone, and a line
/// above both stale.
#[test]
fn a_baseline_line_counts_key_literals_that_do_not_read_as_json() {
    let mixed = hand_program(&format!("{HAND_SITE}\n  other = \"\\\"op\\\":\\\"\" + name"));
    let dir = hand_workspace("hand_kept", &[("main.lsc", &mixed)]);
    // `--sites` lists the JSON site, and the counted literal marked.
    let listed = "main.lsc:11:10\nmain.lsc:12:11 (no JSON; counted until the seed release reads the shape)\n";
    let sites = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--sites"]);
    assert_eq!(text(&sites.stdout), listed, "{}", text(&sites.stderr));
    let wrote = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--initial"]);
    assert!(wrote.status.success(), "{}{}", text(&wrote.stderr), text(&wrote.stdout));
    let file = dir.join("lsc-baselines.txt");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "hand-json main.lsc 2\n");
    // A line of 1 fails `--check`, which counts both, and its `--sites` hint
    // names the literal.
    std::fs::write(&file, "hand-json main.lsc 1\n").unwrap();
    let over = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--check"]);
    assert!(!over.status.success());
    assert!(text(&over.stderr).contains("hand-json main.lsc: has 2 sites"), "{}", text(&over.stderr));
    let sites = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--sites", "main.lsc"]);
    assert_eq!(text(&sites.stdout), listed, "{}", text(&sites.stderr));
    std::fs::write(&file, "hand-json main.lsc 2\n").unwrap();
    let check = lsc(&dir, &["fix", "--write-baseline", "hand-json", "--check"]);
    assert!(check.status.success(), "{}{}", text(&check.stderr), text(&check.stdout));
    // At 2 the line is not stale; at 1 its one site is not over it.
    for count in [2, 1] {
        std::fs::write(&file, format!("hand-json main.lsc {count}\n")).unwrap();
        let out = hand_check(&dir, "main.lsc");
        assert!(out.status.success(), "{count}: {}", text(&out.stderr));
    }
    std::fs::write(&file, "hand-json main.lsc 3\n").unwrap();
    let errors = hand_errors(&hand_check(&dir, "main.lsc"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("hand-json: stale baseline: main.lsc now has 2 sites"), "{errors:?}");
    let counted = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .env("LSC_HAND_JSON", "on")
        .env("LSC_FLAG_CATCH", "off")
        .args(["check", "--site-counts", "counts.txt", "main.lsc"])
        .output()
        .unwrap();
    assert!(counted.status.success(), "{}", text(&counted.stderr));
    let counts = std::fs::read_to_string(dir.join("counts.txt")).unwrap();
    assert!(counts.contains("hand-json main.lsc 2\n"), "{counts}");
}

/// `--baselines <path>` gives the file for every module under its folder, with
/// no walk (a Bazel sandbox has no `.git`); a path that cannot be read is an
/// error; a module outside that folder is found by the walk (here, in no
/// checkout, so not checked). There is no environment variable for it.
#[test]
fn an_explicit_baselines_file_replaces_the_walk() {
    let two = hand_program(&format!("{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""));
    let bare = std::env::temp_dir().join(format!("hand_json_explicit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&bare);
    for dir in ["ci", "other"] {
        std::fs::create_dir_all(bare.join(dir).join("proto")).unwrap();
        std::fs::write(bare.join(dir).join("main.lsc"), &two).unwrap();
        std::fs::write(bare.join(dir).join("proto/proto.lsc"), HAND_LIB).unwrap();
    }
    std::fs::write(bare.join("ci/lsc-baselines.txt"), "hand-json main.lsc 2\n").unwrap();
    let run = |args: &[&str], _unused: Option<&str>| {
        Command::new(lsc_test_compiler::path())
            .current_dir(&bare)
            .env("LSC_HAND_JSON", "on")
            .args(["check"])
            .args(args)
            .output()
            .unwrap()
    };
    // No walk finds a baseline here, and no checkout holds the files: not checked.
    assert!(run(&["ci/main.lsc"], None).status.success());
    // The flag: the file's folder is the root, so ci/main.lsc is counted against `main.lsc 2`.
    assert!(run(&["--baselines", "ci/lsc-baselines.txt", "ci/main.lsc"], None).status.success());
    // A count below the sites errors at each.
    std::fs::write(bare.join("ci/lsc-baselines.txt"), "hand-json main.lsc 1\n").unwrap();
    let errors = hand_errors(&run(&["--baselines", "ci/lsc-baselines.txt", "ci/main.lsc"], None));
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].contains("hand-json: main.lsc has 2 sites; lsc-baselines.txt allows 1"), "{errors:?}");
    // A module outside the file's folder is not checked.
    assert!(run(&["--baselines", "ci/lsc-baselines.txt", "other/main.lsc"], None).status.success());
    // A path that cannot be read is an error.
    let bad = run(&["--baselines", "nowhere/lsc-baselines.txt", "ci/main.lsc"], None);
    assert!(!bad.status.success());
    assert!(text(&bad.stderr).contains("cannot be read"), "{}", text(&bad.stderr));
    let _ = std::fs::remove_dir_all(&bare);
}

/// fmt indents a per-line `hand-json` allow with its expression's block, and
/// keeps a per-file `// allow: naming` at column 1.
#[test]
fn fmt_indents_a_hand_json_allow_and_keeps_a_per_file_one() {
    let source = "// allow: naming\nfn main[log]():\n  name = \"n\"\n// allow: hand-json: because it is a deliberate writer\n  body = \"{\\\"a\\\":\" + name\n  log(body)\n";
    let dir = workspace("hand_fmt", &[("main.lsc", source)]);
    let out = lsc(&dir, &["fmt", "main.lsc"]);
    let formatted = text(&out.stdout);
    assert!(
        formatted.contains("\n  // allow: hand-json: because it is a deliberate writer\n  body = "),
        "{formatted}\n{}",
        text(&out.stderr)
    );
    assert!(formatted.starts_with("// allow: naming\nfn main"), "{formatted}");
}

/// Regression test: `lsc fmt` wrapping a long single-line assignment
/// annotated with `// allow: hand-json: <reason>` into
/// `members = (\n  f'...' \n  + ...\n)` must keep `lsc check` passing, while
/// an unused `// allow: hand-json: <reason>` above a wrapped non-JSON
/// assignment still fails with `nothing to allow here`.
#[test]
fn fmt_wrapping_an_allowed_hand_json_assignment_keeps_check_green() {
    let source = concat!(
        "import lsc/json\n\n",
        "fn audit(prefix: str, encoded: List<str>, bytes: int) -> str:\n",
        "  // allow: hand-json: numbers and internally serialized allowlisted observations only\n",
        "  members = prefix + f',\"request_provider_attempts\":${encoded.length()},\"request_response_body_bytes\":${bytes},\"provider_attempts\":[' + encoded.join(\",\") + \"]}\"\n",
        "  members\n\n",
        "fn main[log]():\n",
        "  log(audit(\"{\", [\"1\"], 42))\n",
    );
    let dir = workspace("hand_fmt_wrap", &[("main.lsc", source)]);
    // Passes `lsc check` before `lsc fmt`.
    let before = hand_check(&dir, "main.lsc");
    assert!(before.status.success(), "before fmt: {}", text(&before.stderr));
    // `lsc fmt` wraps the RHS into `members = (\n  ...\n)`.
    let fmt1 = lsc(&dir, &["fmt", "main.lsc"]);
    assert!(fmt1.status.success(), "fmt: {}", text(&fmt1.stderr));
    let formatted = text(&fmt1.stdout);
    assert!(
        formatted.contains("  // allow: hand-json: numbers and internally serialized allowlisted observations only\n  members = (\n"),
        "expected fmt to wrap RHS into parens:\n{formatted}"
    );
    // `lsc fmt` is idempotent on the wrapped output.
    std::fs::write(dir.join("main.lsc"), &formatted).unwrap();
    let fmt2 = lsc(&dir, &["fmt", "main.lsc"]);
    assert!(fmt2.status.success(), "fmt2: {}", text(&fmt2.stderr));
    assert_eq!(text(&fmt2.stdout), formatted, "fmt must be idempotent");
    // `lsc check` still passes on the formatted output.
    let after = hand_check(&dir, "main.lsc");
    assert!(after.status.success(), "after fmt: {}", text(&after.stderr));
    assert_eq!(text(&after.stderr), "");

    // Negative case: unused `// allow: hand-json` above a wrapped non-JSON
    // assignment still errors with `nothing to allow here`.
    let unused = concat!(
        "fn render(a: str, b: str) -> str:\n",
        "  // allow: hand-json: nothing built here\n",
        "  members = (\n",
        "    a\n",
        "    + b\n",
        "  )\n",
        "  members\n\n",
        "fn main[log]():\n",
        "  log(render(\"hi \", \"there\"))\n",
    );
    let neg_dir = workspace("hand_fmt_wrap_unused", &[("main.lsc", unused)]);
    let neg = hand_check(&neg_dir, "main.lsc");
    let errors = hand_errors(&neg);
    assert_eq!(errors.len(), 1, "{}", text(&neg.stderr));
    assert!(errors[0].starts_with("main.lsc:2:3: error: nothing to allow here"), "{errors:?}");
}

/// A
/// struct whose parameters take bounds decodes and encodes with arguments
/// that meet them; tests/errors/f4b-struct-bound-json.lsc is one that does
/// not.
#[test]
fn a_bounded_structs_type_decodes_and_encodes() {
    let source = "import lsc/json\n\nstruct Tagged<T: Equal>:\n  value: T\n  tag: str\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  t = json.decode<Tagged<int>>(\"{\\\"value\\\": 3, \\\"tag\\\": \\\"a\\\"}\")!\n  log(json.encode<Tagged<int>>(t))\n  log(t == Tagged(value: 3, tag: \"a\"))\n  null\n";
    assert_eq!(run("bounded", source), "{\"value\":3,\"tag\":\"a\"}\ntrue\n");
}

/// `lsc check` of `source`: its standard error, which must hold one error.
fn refused(source: &str) -> String {
    let dir = workspace("refused", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "accepted:\n{source}");
    text(&out.stderr)
}

const SHAPES: &str = r#"{"label":"r","kids":[{"label":"a","kids":[]}]}
{}
{"type":"t","if":3}
{"first":"x","second":"y"}
{"a":127,"b":32767,"c":2147483647,"d":9223372036854775807,"e":170141183460469231731687303715884105727,"f":255,"g":65535,"h":4294967295,"i":18446744073709551615,"j":340282366920938463463374607431768211455,"k":5}
{"a":-128,"b":-32768,"c":-2147483648,"d":-9223372036854775808,"e":-170141183460469231731687303715884105728,"f":0,"g":0,"h":0,"i":0,"j":0,"k":-5}
{"note":null,"count":null,"nested":null}
{"note":"n","count":null,"nested":[1,null]}
{"short":"é","ratio":-0,"single":0.1,"data":"AP8D","done":false}
3 bytes, the last 3
["a","é","😀"]
{"z":[1.5,1e300,5e-324],"a b":[]}
{"abc":1,"de":2}
null
"quote \" backslash \\ line\n tab\t nul \u0000 😀"
["","aGk="]
[0,-0,5e-324]
[0,-0,1e-45]
[1,-0,100,2.5]
"#;

/// Every shape: structs (generic, recursive, empty, with keyword field
/// names), each integer type at both ends of its range, `T | null` absent
/// and present, floats, Bytes as base64, Maps in order, and aliases.
#[test]
fn every_shape_decodes_and_encodes() {
    assert_eq!(run("shapes", include_str!("json_typed/shapes.lsc")), SHAPES);
}

const ERRORS: &str = r#"{"items": [], "counts": {}, "data": "", "ratio": 0}
  decoded
{"items": [{"name": "a", "qty": 1}, {"name": "b", "qty": 101}], "counts": {}, "data": "", "ratio": 0}
  57 /items/1/qty out_of_range [number]: $.items[1].qty: expected an int in 0..100, found a number out of range
{"items": [{"name": 7, "qty": 1}], "counts": {}, "data": "", "ratio": 0}
  20 /items/0/name wrong_type [number]: $.items[0].name: expected a string, found a number
{"items": [{"name": "a"}], "counts": {}, "data": "", "ratio": 0}
  11 /items/0/qty missing_field []: $.items[0].qty: missing field `qty` of `Item`
{"items": [{"name": "a", "qty": 1, "price": 2}], "counts": {}, "data": "", "ratio": 0}
  decoded
{"items": [{"name": "a", "qty": 1.5}], "counts": {}, "data": "", "ratio": 0}
  32 /items/0/qty wrong_type [number]: $.items[0].qty: expected an int in 0..100, found a number
{"items": [{"name": "a", "qty": 1e1}], "counts": {}, "data": "", "ratio": 0}
  32 /items/0/qty wrong_type [number]: $.items[0].qty: expected an int in 0..100, found a number
{"items": [{"qty": 200}, 3, {"name": "b", "qty": 1, "price": 2}], "counts": {"x": -1}, "ratio": "1"}
  0 /data missing_field []: $.data: missing field `data` of `Purchase`
  11 /items/0/name missing_field []: $.items[0].name: missing field `name` of `Item`
  19 /items/0/qty out_of_range [number]: $.items[0].qty: expected an int in 0..100, found a number out of range
  25 /items/1 wrong_type [number]: $.items[1]: expected an object, found a number
  82 /counts/x out_of_range [number]: $.counts.x: expected a uint8, found a number out of range
  96 /ratio wrong_type [string]: $.ratio: expected a number, found a string
{"items": [], "counts": {"a b": 256}, "data": "", "ratio": 0}
  32 /counts/a b out_of_range [number]: $.counts["a b"]: expected a uint8, found a number out of range
{"items": [], "counts": {"x": -1}, "data": "", "ratio": 0}
  30 /counts/x out_of_range [number]: $.counts.x: expected a uint8, found a number out of range
{"items": [], "counts": {}, "data": "a", "ratio": 0}
  36 /data invalid_format [string]: $.data: expected base64 (RFC 4648, with `=` padding): the length is not a multiple of 4 at byte 1
{"items": [], "counts": {}, "data": "", "ratio": 1e39}
  49 /ratio out_of_range [number]: $.ratio: expected a finite float32, found a number out of range
{"items": [], "counts": {}, "data": "", "ratio": null}
  49 /ratio wrong_type [null]: $.ratio: expected a number, found null
{"items": null, "counts": {}, "data": "", "ratio": 0}
  10 /items wrong_type [null]: $.items: expected a list, found null
{"items": {}, "counts": [], "data": "", "ratio": 0}
  10 /items wrong_type [object]: $.items: expected a list, found an object
  24 /counts wrong_type [list]: $.counts: expected an object, found a list
{"items": [], "items": [], "counts": {}, "data": "", "ratio": 0}
  14 /items duplicate_key []: $.items: duplicate object key: "items"
{"items": [{"name": "a", "name": "b", "qty": 1}], "items": [], "counts": {}, "counts": {}, "data": "", "ratio": 0}
  25 /items/0/name duplicate_key []: $.items[0].name: duplicate object key: "name"
  50 /items duplicate_key []: $.items: duplicate object key: "items"
{"items": [{"name": "a", "qty": 1,}]}
  34 /items/0 invalid_json []: $.items[0]: expected an object key string
[]
  0  wrong_type [list]: $: expected an object, found a list

  0  invalid_json []: $: expected a JSON value
strict
  58 /sku unknown_field []: $.sku: unknown field "sku": `Strict` has `name` and `items`
strict, missing a field too
  0 /name missing_field []: $.name: missing field `name` of `Strict`
  14 /sku unknown_field []: $.sku: unknown field "sku": `Strict` has `name` and `items`
  24 /Name unknown_field []: $.Name: unknown field "Name": `Strict` has `name` and `items`
closed
  1 /a unknown_field []: $.a: unknown field "a": `Closed` has no fields
  9 /b unknown_field []: $.b: unknown field "b": `Closed` has no fields
150 problems
  100 kept, 50 more, the last kept at /99
  $[0]: expected an int, found a string (and 149 more problems)
repeats past the cap
  100 kept, 20 more, the first at /x/k
a missing field past the cap
  100 kept, 51 more, the first at /name
100 bad items: 100 kept, 0 more, the last at /99
101 bad items: 100 kept, 1 more, the last at /99
int overflow
  22 /1 out_of_range [number]: $[1]: expected an int, found a number out of range
int8 -129
  0  out_of_range [number]: $: expected an int8, found a number out of range
int8 128
  0  out_of_range [number]: $: expected an int8, found a number out of range
int16 -32769
  0  out_of_range [number]: $: expected an int16, found a number out of range
int16 32768
  0  out_of_range [number]: $: expected an int16, found a number out of range
int32 -2147483649
  0  out_of_range [number]: $: expected an int32, found a number out of range
int32 2147483648
  0  out_of_range [number]: $: expected an int32, found a number out of range
int -9223372036854775809
  0  out_of_range [number]: $: expected an int, found a number out of range
int 10000000000000000000
  0  out_of_range [number]: $: expected an int, found a number out of range
int128 -170141183460469231731687303715884105729
  0  out_of_range [number]: $: expected an int128, found a number out of range
int128 170141183460469231731687303715884105728
  0  out_of_range [number]: $: expected an int128, found a number out of range
int128 1000000000000000000000000000000000000000
  0  out_of_range [number]: $: expected an int128, found a number out of range
uint8 256
  0  out_of_range [number]: $: expected a uint8, found a number out of range
uint8 -1
  0  out_of_range [number]: $: expected a uint8, found a number out of range
uint16 65536
  0  out_of_range [number]: $: expected a uint16, found a number out of range
uint16 -1
  0  out_of_range [number]: $: expected a uint16, found a number out of range
uint32 4294967296
  0  out_of_range [number]: $: expected a uint32, found a number out of range
uint32 -1
  0  out_of_range [number]: $: expected a uint32, found a number out of range
uint64 18446744073709551616
  0  out_of_range [number]: $: expected a uint64, found a number out of range
uint64 100000000000000000000
  0  out_of_range [number]: $: expected a uint64, found a number out of range
uint64 -1
  0  out_of_range [number]: $: expected a uint64, found a number out of range
uint128 340282366920938463463374607431768211456
  0  out_of_range [number]: $: expected a uint128, found a number out of range
uint128 1000000000000000000000000000000000000000
  0  out_of_range [number]: $: expected a uint128, found a number out of range
uint128 -1
  0  out_of_range [number]: $: expected a uint128, found a number out of range
uint128 -0
  decoded 0
int in 0..100 -1
  0  out_of_range [number]: $: expected an int in 0..100, found a number out of range
int in 0..100 101
  0  out_of_range [number]: $: expected an int in 0..100, found a number out of range
uint8 in 10..20 9
  0  out_of_range [number]: $: expected a uint8 in 10..20, found a number out of range
uint8 in 10..20 21
  0  out_of_range [number]: $: expected a uint8 in 10..20, found a number out of range
uint8 in 10..20 256
  0  out_of_range [number]: $: expected a uint8 in 10..20, found a number out of range
a key of 7 bytes
  11 /toolong out_of_range [string]: $.toolong: expected a key of 1..5 bytes, found 7 bytes
a key of 0 bytes
  1 / out_of_range [string]: $[""]: expected a key of 1..5 bytes, found 0 bytes
float64 1e400
  0  out_of_range [number]: $: expected a finite float64, found a number out of range
float64 -1e400
  0  out_of_range [number]: $: expected a finite float64, found a number out of range
a float for an int
  4 /1 wrong_type [number]: $[1]: expected an int, found a number
problemsJson
  [{"path":"/data","code":"missing_field","expected":"a base64 string"},{"path":"/ratio","code":"missing_field","expected":"a number"},{"path":"/items/0/qty","code":"missing_field","expected":"an int in 0..100"},{"path":"/counts/~0","code":"wrong_type","expected":"a uint8","got":"number"},{"path":"/counts/a~1b","code":"out_of_range","expected":"a uint8","got":"number"}]
  status 422
not JSON
  status 400
NaN
  3 $[1]: a JSON number is finite, and this float is NaN
an infinite float32
  7 $.big: a JSON number is finite, and this float is inf
nested
  2304 $ and 256 steps of .kids[0]: nesting depth exceeds 512
"#;

/// Each decode problem: its byte offset, its JSON Pointer, its code, and a
/// message that starts with its JSONPath; every problem of a text, each
/// repeated key among them, the first 100 of many, a member that names no
/// field ignored unless the struct says `@wire(unknown: reject)`, and
/// `problemsJson`. Integer overflow and a float for an integer are
/// problems: each integer type is tried one past each end, and an unsigned
/// one at `-1`, as is each end of a range type. An encode error is a
/// `JsonError`, with its path.
#[test]
fn errors_carry_the_path_and_the_offset() {
    assert_eq!(run("errors", include_str!("json_typed/errors.lsc")), ERRORS);
}

/// What `secret.lsc` prints: decode wraps each secret, encode leaves out
/// a field that holds one unless the struct says `@wire(secrets: send)`,
/// and the first problem inside a secret, in the text, is told at the
/// secret, by its kind: no length, key, member name, index or offset
/// inside it, and no count of the rest, in a union's member too. Text that
/// is not JSON, for a type that holds a secret, is told with no place, and
/// so is a repeated key in an object the decode did not read.
const SECRET: &str = r#"SignUp(email: "ada@example.com", password: (secret), keys: [(secret), (secret)], tokens: {"a": (secret)}, pin: (secret))
password (secret)
pin (secret)
correct horse battery
1234
2 keys, the first k-1
{"email":"ada@example.com"}
{"userName":"ada","password":"hunter2-hunter2","profile":null}
the same after a round trip
{"userName":"ada","password":"p","profile":{"email":"ada@example.com"}}
  /password missing_field: $.password: missing field `password` of `SignUp`
  /keys missing_field: $.keys: missing field `keys` of `SignUp`
  /tokens missing_field: $.tokens: missing field `tokens` of `SignUp`
$.password: expected a String of 12..256 bytes, found a string out of range (and 3 more problems)
  /password out_of_range got string: $.password: expected a String of 12..256 bytes, found a string out of range
  /keys/0 wrong_type got number: $.keys[0]: expected a string, found a number
  /tokens/a invalid_format got string: $.tokens.a: expected base64 (RFC 4648, with `=` padding), found a string in another form
  /pin out_of_range got number: $.pin: expected an int in 0..9999, found a number out of range
$.a: expected a String of 12..256 bytes, found 5 bytes
$.keys: inside it, expected a key of 1..3 bytes, found a string out of range (and 1 more problem)
  /keys at 9 out_of_range got string: $.keys: inside it, expected a key of 1..3 bytes, found a string out of range
  /card at 58 wrong_type got number: $.card: inside it, expected a string, found a number
  [] at 0 invalid_json: $: the text is not JSON (its type holds a secret, so no place in it is told)
$.value: inside it, expected an int, found a string
  [/value] at 27 wrong_type: $.value: inside it, expected an int, found a string
$.value: inside it, an object repeats a key
  [/value] at 27 duplicate_key: $.value: inside it, an object repeats a key
$: the text is not JSON (its type holds a secret, so no place in it is told)
  [] at 0 invalid_json: $: the text is not JSON (its type holds a secret, so no place in it is told)
$.type: missing field `type` of `Auth`
  [/type] at 0 missing_field: $.type: missing field `type` of `Auth`
$.type: expected one of `token`, `guest`, found another string
  [/type] at 9 out_of_range: $.type: expected one of `token`, `guest`, found another string
$.name: duplicate object key: "name"
  [/name] at 31 duplicate_key: $.name: duplicate object key: "name"
2 kept, 0 more: $.s: inside it, an object repeats a key (and 1 more problem)
  [/s] at 6 duplicate_key: $.s: inside it, an object repeats a key
1 kept, 0 more: $: inside it, expected an int, found a string
"#;

#[test]
fn secrets_are_wrapped_and_left_out() {
    let out = run("secret", include_str!("json_typed/secret.lsc"));
    assert_eq!(out, SECRET);
    // No line shows a secret but the ones `reveal()` and `secrets: send`
    // write on purpose.
    for line in out.lines().filter(|l| !l.starts_with("{\"userName\"")) {
        assert!(!line.contains("horse") || line == "correct horse battery", "{line}");
        assert!(
            !line.contains("short") && !line.contains("not base64") && !line.contains("123456"),
            "{line}"
        );
        // A key, a member name or an index inside a secret.
        assert!(!line.contains("hunter-key") && !line.contains("cvv") && !line.contains("\"b\""), "{line}");
        assert!(!line.contains("/card/") && !line.contains("/keys/b") && !line.contains("[1]"), "{line}");
    }
}

/// A program that names `Secret` only in a call's type arguments loads
/// the hidden module that declares it.
#[test]
fn a_secret_in_a_calls_type_arguments_alone_loads_secret() {
    let source = "import lsc/json\n\nfn main[log]() -> null | json.DecodeError:\n  s = json.decode<Secret<str>>(\"\\\"hunter2\\\"\")!\n  log(f'${s} ${s.reveal().length()}')\n  null\n";
    assert_eq!(run("secret_type_argument", source), "(secret) 7\n");
}

/// A secret is no member of a union, whose object holds its member's
/// fields: the call is refused, as for any member that is not a struct.
/// Only the call's type arguments name `Secret`.
#[test]
fn a_secret_is_no_member_of_a_union() {
    let err = refused(
        "import lsc/json\n\nstruct Card:\n  number: str\n\nstruct Cash:\n  cents: int\n\nfn main[log]():\n  r = json.decode<Secret<Card> | Cash>(\"{}\")\n  if r is Cash: log(\"cash\")\n",
    );
    assert!(
        err.contains("has no JSON form: a union's members are structs, told apart by a tag, and `Secret<Card>` is not a struct"),
        "{err}"
    );
    assert!(err.contains("put `Secret<Card>` in a struct of its own, as a member of the union"), "{err}");
}

/// A tagged union's member follows its own `@wire(secrets:)`, as the
/// struct does alone: its secret is left out unless it says `send`, and
/// decode wraps it.
#[test]
fn a_union_member_leaves_its_secret_out_unless_it_sends_it() {
    let source = "import lsc/json\n\nstruct Card:\n  number: Secret<str>\n  last4: str\n\n@wire(secrets: send)\nstruct Login:\n  password: Secret<str>\n\ntype Auth = Card | Login\n\nfn main[log, stdio.output]() -> null | json.JsonError | json.DecodeError:\n  card: Auth = Card(number: Secret(\"4242424242424242\"), last4: \"4242\")\n  login: Auth = Login(password: Secret(\"hunter2\"))\n  log(json.encode<List<Auth>>([card, login]))\n  back = json.decode<Auth>(\"{\\\"type\\\": \\\"login\\\", \\\"password\\\": \\\"p\\\"}\")!\n  if back is Login: _ <= stdio.output.writeSecret(Secret((f'${back.password} ${back.password.reveal()}' + \"\\n\").bytes()))\n  null\n";
    let out = run("union_secret", source);
    assert_eq!(
        out,
        "[{\"type\":\"card\",\"last4\":\"4242\"},{\"type\":\"login\",\"password\":\"hunter2\"}]\n(secret) p\n"
    );
}

/// What `wire.lsc` prints: each member by its JSON name, from a field's
/// `@wire("...")` or the struct's `@wire(case: camel)`, in a decode, an
/// encode and a problem; a name that JSON escapes, control characters
/// too, round-trips; `case:` does not reach a struct a field holds; and
/// camelCase at its edges.
const WIRE: &str = r#"{"displayName":"Ada","id":1}
{"orderId":7,"lineItems":[{"skuCode":"p-1","unitCount":2}],"total-cents":450,"note":null}
{"a \"quoted\" \\ name\n":3,"é":true,"cr\r tab\t one\u0001":5}
the same after a round trip
{"innerPart":{"some_field":1},"snakePart":{"order_id":2}}
{"_a":1,"aB":2,"a1":3,"c":4}
$.orderId: missing field `orderId` of `Purchase` (and 3 more problems)
  /orderId missing_field: $.orderId: missing field `orderId` of `Purchase`
  /total-cents missing_field: $["total-cents"]: missing field `total-cents` of `Purchase`
  /lineItems/0/unitCount missing_field: $.lineItems[0].unitCount: missing field `unitCount` of `Line`
  /lineItems/0/skuCode wrong_type: $.lineItems[0].skuCode: expected a string, found a number
$.first_name: unknown field "first_name": `Strict` has `firstName`
  /first_name unknown_field: $.first_name: unknown field "first_name": `Strict` has `firstName`
  missing_field: $["cr\r tab\t one\u0001"]: missing field `cr\r tab\t one\u0001` of `OddStrict`
  unknown_field: $.x: unknown field "x": `OddStrict` has `cr\r tab\t one\u0001`
"#;

#[test]
fn wire_names_name_each_member() {
    assert_eq!(run("wire", include_str!("json_typed/wire.lsc")), WIRE);
}

/// What `unions.lsc` prints: a union of structs is an object whose tag
/// names the member, in a field, `U | null`, a List, a Map and at the
/// top; a union that holds a union, one written in place, a generic
/// member, and a union that holds itself;
/// `@wire(unknown: reject)` on a member, which does not count the tag;
/// each problem of a tag, with the problems inside a member; and a tag
/// value's control character, escaped in a message.
const UNIONS: &str = r#"{"kind":"visa","number":"4242","expiryMonth":12}
{"kind":"cash"}
{"id":1,"payment":{"kind":"bank_account","routingNumber":"011"},"refund":null,"history":[{"kind":"cash"},{"kind":"visa","number":"1","expiryMonth":1}]}
the same after a round trip
{"id":2,"payment":{"kind":"cash"},"refund":{"kind":"cash"},"history":[]}
null
[{"kind":"cash"},null]
[null,{"kind":"visa","number":"2","expiryMonth":2}]
{"number":"5","expiryMonth":3}
{"kind":"voucher","code":"v-1"}
{"kind":"visa","number":"6","expiryMonth":6}
{"type":"voucher","code":"v-2"}
{"type":"box","value":3}
the same after a round trip
{"type":"folder","name":"/","children":[{"type":"file","name":"a","size":1},{"type":"folder","name":"b","children":[]}]}
{"a":{"kind":"cash"}}
decoded
$.extra: unknown field "extra": `Strict` has `id`
  28 /extra unknown_field [] no field of this name
    $.extra: unknown field "extra": `Strict` has `id`
  [{"path":"/extra","code":"unknown_field","expected":"no field of this name"}]
decoded
$.payment.kind: missing field `kind` of `Payment` (and 7 more problems)
  21 /payment/kind missing_field [] one of `visa`, `bank_account`, `cash`
    $.payment.kind: missing field `kind` of `Payment`
  76 /refund/kind wrong_type [number] one of `visa`, `bank_account`, `cash`
    $.refund.kind: expected one of `visa`, `bank_account`, `cash`, found a number
  101 /history/0/kind out_of_range [string] one of `visa`, `bank_account`, `cash`
    $.history[0].kind: expected one of `visa`, `bank_account`, `cash`, found another string
  112 /history/1 wrong_type [number] an object
    $.history[1]: expected an object, found a number
  115 /history/2/number missing_field [] a string
    $.history[2].number: missing field `number` of `Card`
  115 /history/2/expiryMonth missing_field [] an int in 1..12
    $.history[2].expiryMonth: missing field `expiryMonth` of `Card`
  160 /history/3/number wrong_type [number] a string
    $.history[3].number: expected a string, found a number
  178 /history/3/expiryMonth out_of_range [number] an int in 1..12
    $.history[3].expiryMonth: expected an int in 1..12, found a number out of range
  [{"path":"/payment/kind","code":"missing_field","expected":"one of `visa`, `bank_account`, `cash`"},{"path":"/refund/kind","code":"wrong_type","expected":"one of `visa`, `bank_account`, `cash`","got":"number"},{"path":"/history/0/kind","code":"out_of_range","expected":"one of `visa`, `bank_account`, `cash`","got":"string"},{"path":"/history/1","code":"wrong_type","expected":"an object","got":"number"},{"path":"/history/2/number","code":"missing_field","expected":"a string"},{"path":"/history/2/expiryMonth","code":"missing_field","expected":"an int in 1..12"},{"path":"/history/3/number","code":"wrong_type","expected":"a string","got":"number"},{"path":"/history/3/expiryMonth","code":"out_of_range","expected":"an int in 1..12","got":"number"}]
$: expected an object, found a list
  0  wrong_type [list] an object
    $: expected an object, found a list
  [{"path":"","code":"wrong_type","expected":"an object","got":"list"}]
  out_of_range expected one of `a\rb`, `plain`: $.type: expected one of `a\rb`, `plain`, found another string
"#;

#[test]
fn a_union_of_structs_is_an_object_with_a_tag() {
    assert_eq!(run("unions", include_str!("json_typed/unions.lsc")), UNIONS);
}

/// A union that gives no tag takes the tag of the unions it holds through
/// every alias of the program: here `Outer` reaches `Inner`'s `kind`
/// through `Mid`, the program's only other alias.
#[test]
fn a_tag_reaches_through_every_alias_of_the_program() {
    let source = "import lsc/json\n\nstruct A:\n  n: int\n\nstruct B {}\n\nstruct C {}\n\n@wire(tag: \"kind\")\ntype Inner = A | B\n\ntype Mid = Inner | C\n\ntype Outer = Mid | null\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  a: Outer = A(n: 1)\n  log(json.encode<Outer>(a))\n  c = json.decode<Outer>(\"{\\\"kind\\\": \\\"c\\\"}\")!\n  log(json.encode<Outer>(c))\n  log(json.encode<Mid>(B()))\n  null\n";
    assert_eq!(
        run("tag-through-aliases", source),
        "{\"kind\":\"a\",\"n\":1}\n{\"kind\":\"c\"}\n{\"kind\":\"b\"}\n"
    );
}

/// A union that has no JSON form is refused at the call, each with what to
/// write instead: a member that is not a struct, two members with one tag
/// value (two instances of one generic struct too), a tag that a member's
/// field also names, and two unions with two tags in one.
/// A union declared with `@wire(tag:)` is checked where it is declared
/// too (tests/errors/wire-tag-*.lsc).
#[test]
fn a_union_without_a_json_form_is_refused_at_the_call() {
    let structs = "import lsc/json\n\nstruct Card:\n  number: str\n\n@wire(\"card\")\nstruct Visa:\n  number: str\n\nstruct Box<T>:\n  value: T\n\nstruct Typed:\n  type: str\n\nstruct Voucher:\n  code: str\n\n@wire(tag: \"kind\")\ntype Payment = Card | Voucher\n\n@wire(tag: \"type\")\ntype Wrapped = Box<int> | Visa\n\n";
    let cases: &[(&str, &str, &str)] = &[
        (
            "fn main[log]():\n  r = json.decode<Card | int | null>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:26:11: error: `json.decode<Card | int | null>`: `Card | int` has no JSON form: a union's members are structs, told apart by a tag, and `int` is not a struct",
            "  help: put `int` in a struct of its own, as a member of the union",
        ),
        (
            "fn main[log]():\n  r = json.decode<Card | Visa>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:26:11: error: `json.decode<Card | Visa>`: members `Card` and `Visa` of `Card | Visa` both have the tag value \"card\"",
            "  help: give one its own with `@wire(\"...\")` on its struct",
        ),
        (
            "fn main[log]():\n  r = json.decode<List<Box<int> | Box<str>>>(\"[]\")\n  log(\"x\")\n",
            "main.lsc:26:11: error: `json.decode<List<Box<int> | Box<str>>>`: members `Box<int>` and `Box<str>` of `Box<int> | Box<str>` both have the tag value \"box\"",
            "  help: give one its own with `@wire(\"...\")` on its struct",
        ),
        (
            "fn main[log]():\n  r = json.encode<Typed | Card>(Card(number: \"1\"))\n  log(\"x\")\n",
            "main.lsc:26:11: error: `json.encode<Typed | Card>`: the tag \"type\" of `Typed | Card` is also the JSON name of field `type` of `Typed`",
            "  help: give the union another tag with `@wire(tag: \"...\")`, or the field another name with `@wire(\"...\")`",
        ),
        (
            "fn main[log]():\n  r = json.decode<Payment | Wrapped>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:26:11: error: `json.decode<Payment | Wrapped>`: `Payment | Wrapped` has two tags: `Payment` gives \"kind\", and `Wrapped` gives \"type\"",
            "  help: give the unions one tag with `@wire(tag: \"...\")`, so that each member reads the same in each",
        ),
    ];
    for (main, error, help) in cases {
        let source = format!("{structs}{main}");
        let stderr = refused(&source);
        let mut lines = stderr.lines();
        assert_eq!(lines.next(), Some(*error), "{source}\n{stderr}");
        assert_eq!(lines.next(), Some(*help), "{source}\n{stderr}");
    }
}

/// A union and its members in another module: each tag value is the
/// struct's name without its module, and a problem names the union as the
/// program writes it.
#[test]
fn a_union_from_another_module_has_its_members_names() {
    let dir = workspace(
        "union-module",
        &[
            (
                "main.lsc",
                "import lsc/json\nimport pay\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  p = json.decode<pay.Payment>(\"{\\\"type\\\": \\\"bank_account\\\", \\\"iban\\\": \\\"DE89\\\"}\")!\n  ps: List<pay.Payment> = [pay.HTTPCard(number: \"1\"), p]\n  log(json.encode<List<pay.Payment>>(ps))\n  bad = json.decode<pay.Payment>(\"{}\")\n  if bad is json.DecodeError: log(bad.message)\n  null\n",
            ),
            (
                "pay/pay.lsc",
                "pub struct HTTPCard:\n  number: str\n\npub struct BankAccount:\n  iban: str\n\npub type Payment = HTTPCard | BankAccount\n",
            ),
        ],
    );
    let out = lsc(&dir, &["run", "."]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "[{\"type\":\"http_card\",\"number\":\"1\"},{\"type\":\"bank_account\",\"iban\":\"DE89\"}]\n$.type: missing field `type` of `pay.Payment`\n"
    );
}

/// What `cases.lsc` prints: a case is its name, in a field, `T | null`, a
/// List, a Map's values and at the top, as is the case of a type of one;
/// each problem of a name the type does not have, which never shows the
/// name.
const CASES: &str = r#"{"path":"/a","effect":"destructive","undo":null,"steps":["read","write"],"by_path":{"/b":"read"},"only":"one"}
true
{"path":"/c","effect":"write","undo":"read","steps":[],"by_path":{},"only":"one"}
"write"
["read",null]
destructive
out_of_range /effect: $.effect: expected one of `read`, `write`, `destructive`, found another string
wrong_type /undo: $.undo: expected one of `read`, `write`, `destructive`, found a number
out_of_range /steps/1: $.steps[1]: expected one of `read`, `write`, `destructive`, found another string
out_of_range /by_path/x: $.by_path.x: expected one of `read`, `write`, `destructive`, found another string
$: expected one of `read`, `write`, `destructive`, found a number
"#;

/// What `tag_refusals.lsc` prints: a tagged union's tag found by its key,
/// escaped or not, before or after the other members, and each refusal of
/// the tag with the values it names (the `expected` text `typedTag`
/// builds only when it refuses).
const TAG_REFUSALS: &str = r#"{"kind":"visa","number":"4242"}
{"kind":"bank_account","iban":"DE89"}
{"kind":"visa","number":"1"}
/kind out_of_range [one of `visa`, `bank_account`] $.kind: expected one of `visa`, `bank_account`, found another string
/kind wrong_type [one of `visa`, `bank_account`] $.kind: expected one of `visa`, `bank_account`, found a number
/kind missing_field [one of `visa`, `bank_account`] $.kind: missing field `kind` of `Payment`
/kind missing_field [one of `visa`, `bank_account`] $.kind: missing field `kind` of `Payment`
 wrong_type [an object] $: expected an object, found a list
"#;

#[test]
fn a_tag_and_its_refusals() {
    assert_eq!(run("tag-refusals", include_str!("json_typed/tag_refusals.lsc")), TAG_REFUSALS);
}

#[test]
fn a_case_is_its_name() {
    assert_eq!(run("cases", include_str!("json_typed/cases.lsc")), CASES);
}

/// What `case_unions.lsc` prints: in a union of types of cases, a case is
/// its name too, which says its type, since no name is a case of two.
const CASE_UNIONS: &str = r#"{"what":"admin","maybe":"write"}
true
{"what":"read","maybe":"guest"}
$: expected one of `read`, `write`, `admin`, `guest`, found another string
["yes",null,"no"]
["no",null]
$: expected one of `yes`, `no`, found another string
"#;

#[test]
fn a_case_in_a_union_of_types_of_cases_is_its_name() {
    assert_eq!(run("case-unions", include_str!("json_typed/case_unions.lsc")), CASE_UNIONS);
}

/// A type of cases declared in a module other than the root, held by a
/// struct field nested in another struct, a List, a `T | null` and a union
/// of types of cases, decodes and encodes as the root's do: each case is
/// its name. Called from the root and from the module itself. Before the
/// fix, the codecs read the holder as a struct with a field `case`, and the
/// check refused them at a line of lsc/json (a front-end rules module,
/// `HeaderHow` in `HeaderRule` in `FrontRules`); and where the root declared
/// a type of cases of the same name, `Rank`, the module's cases stood for
/// the root's, so `"a"` decoded to the root's `.b`.
const CASE_MODULE_OUT: &str = r#"true
{"site":"a","headers":[{"name":"x","how":"if_absent","undo":null,"mode":"high"}],"levels":["low"]}
{"site":"a","headers":[{"name":"x","how":"if_absent","undo":null,"mode":"high"}],"levels":["low"]}
"replace"
true
{"mine":"b","theirs":"b"}
$.how: expected one of `replace`, `if_absent`, found another string
"#;

#[test]
fn a_case_of_another_module_is_its_name() {
    let dir = workspace(
        "case-module",
        &[
            ("main.lsc", include_str!("json_typed/case_module/main.lsc")),
            ("front/caddy.lsc", include_str!("json_typed/case_module/front/caddy.lsc")),
        ],
    );
    for args in [&["run", "main.lsc"][..], &["run", "--target", "node", "main.lsc"][..]] {
        if args.contains(&"node") && Command::new("node").arg("--version").output().is_err() {
            continue;
        }
        let out = lsc(&dir, args);
        assert!(out.status.success(), "{args:?}: {}\n{}", text(&out.stderr), text(&out.stdout));
        assert_eq!(text(&out.stdout), CASE_MODULE_OUT, "{args:?}");
    }
}

/// The root's type of cases decodes by its own cases where another module
/// declares a type of cases of the same name with its cases the other way
/// round; the codecs once took the module's, so `"a"` decoded to
/// the root's `.b`, silently.
#[test]
fn a_case_of_the_roots_type_is_its_own() {
    let dir = workspace(
        "case-same-name",
        &[
            ("main.lsc", include_str!("json_typed/case_same_name/main.lsc")),
            ("front/rank.lsc", include_str!("json_typed/case_same_name/front/rank.lsc")),
        ],
    );
    let out = lsc(&dir, &["run", "main.lsc"]);
    assert!(out.status.success(), "{}\n{}", text(&out.stderr), text(&out.stdout));
    assert_eq!(text(&out.stdout), "a true a\n[\"b\",\"a\"]\n");
}

/// What `case_wire.lsc` prints: a case that says `@wire("pr-merged")` is
/// that name on the wire, beside cases that are their own names, in each
/// place a case travels and through a `json.Codec`; its own name is
/// `out_of_range`, with `expected` listing the JSON names; and a union of
/// two types that share a case's own name, `.open`, but not its JSON name
/// reads and writes each.
const CASE_WIRE: &str = r#"{"status":"pr-merged","reason":"missing top item","history":["open","pr-merged","closed"],"by_pr":{"1":"pr-merged","2":"open"},"either":"Other"}
true
{"status":"pr-merged","reason":"Other","history":["closed","pr-merged"],"by_pr":{"3":"pr-merged"},"either":"missing top item"}
"open" open true
"pr-merged" pr_merged true
"closed" closed true
["pr-merged","stale","Other"]
pr_merged
out_of_range $: expected one of `open`, `pr-merged`, `closed`, found another string
out_of_range /reason: $.reason: expected one of `missing top item`, `stale`, `Other`, found another string
out_of_range /history/0: $.history[0]: expected one of `open`, `pr-merged`, `closed`, found another string
out_of_range /either: $.either: expected one of `open`, `pr-merged`, `closed`, `missing top item`, `stale`, `Other`, found another string
Lead,Plain,Plain
["Open","open","b"]
"#;

#[test]
fn a_case_wire_name_is_its_json_name() {
    assert_eq!(run("case-wire", include_str!("json_typed/case_wire.lsc")), CASE_WIRE);
}

/// What `codec_tags.lsc` prints: each codec's tag key (`-` for none) and
/// its members' names and tag values, then whether `encode` writes each
/// member's reported tag value.
const CODEC_TAGS: &str = "type [Add=add, Remove=rm, ListAll=list_all]
kind [Circle=circle, Square=sq]
- [open=open, pr_merged=pr-merged, closed=closed]
- [read=read, write=write]
- [open=open, pr_merged=pr-merged, closed=closed, read=read, write=write]
- []
- []
- []
- []
Cmd agrees true
Shape agrees true
Status agrees true
Plain agrees true
Either agrees true
";

/// A `json.Codec<T>` reports a tagged union's tag key and its members' tag
/// values, from the shape its encoder is written from: the default `type`
/// key and `@wire(tag: "kind")`, members with and without `@wire`, a type
/// of cases with and without case `@wire`, a union of them, and none for a
/// plain struct, a nullable union, a list and an int. Each reported tag
/// value is what `json.encode` writes for that member.
#[test]
fn a_codec_reports_its_tag_key_and_tag_values() {
    assert_eq!(run("codec-tags", include_str!("json_typed/codec_tags.lsc")), CODEC_TAGS);
}

/// A tagged union whose members another module declares, one of them
/// generic, reports each member by its struct's own name, without its
/// module or type arguments, and its tag value, which `encode` writes: on
/// native and node.
#[test]
fn a_codec_names_members_of_another_module_without_module_or_type_arguments() {
    let dir = workspace(
        "codec-tags-module",
        &[
            ("main.lsc", include_str!("json_typed/codec_tags_module/main.lsc")),
            ("cmds/cmds.lsc", include_str!("json_typed/codec_tags_module/cmds/cmds.lsc")),
        ],
    );
    for args in [&["run", "main.lsc"][..], &["run", "--target", "node", "main.lsc"][..]] {
        if args.contains(&"node") && Command::new("node").arg("--version").output().is_err() {
            continue;
        }
        let out = lsc(&dir, args);
        assert!(out.status.success(), "{args:?}: {}\n{}", text(&out.stderr), text(&out.stdout));
        assert_eq!(
            text(&out.stdout),
            "type [Deploy=deploy, RollBack=rb, Box=box, Local=local]\nOp agrees true\n",
            "{args:?}"
        );
    }
}

/// A type of cases with `@wire` names, declared over several lines in a
/// module other than the root, is its JSON names from the root and from
/// the module itself, on native and node: the codecs read the names from
/// the holder `declareCases` gives the module's type.
#[test]
fn a_case_wire_name_of_another_module_is_its_json_name() {
    let dir = workspace(
        "case-wire-module",
        &[
            ("main.lsc", include_str!("json_typed/case_wire_module/main.lsc")),
            ("front/status.lsc", include_str!("json_typed/case_wire_module/front/status.lsc")),
        ],
    );
    for args in [&["run", "main.lsc"][..], &["run", "--target", "node", "main.lsc"][..]] {
        if args.contains(&"node") && Command::new("node").arg("--version").output().is_err() {
            continue;
        }
        let out = lsc(&dir, args);
        assert!(out.status.success(), "{args:?}: {}\n{}", text(&out.stderr), text(&out.stdout));
        assert_eq!(
            text(&out.stdout),
            "{\"status\":\"pr-merged\"}\nmissing_top_item\n\"pr-merged\"\n",
            "{args:?}"
        );
    }
}

/// A struct built by a `fn new` whose parameter does not take its field's
/// type, `T | null` or `json.Raw | null` cannot be decoded: the error is
/// at the `json.decode` call, names the field, the parameter and the
/// forms `new` may take it as, and does not call it lsc's bug. Before, it was
/// at a line of lsc/json.
#[test]
fn a_new_that_does_not_take_its_fields_type_is_refused_at_the_call() {
    let source = "import lsc/json\n\nstruct Id:\n  value: int\n\n  fn new(value: str) -> Id:\n    Self(value: value.length())\n\nfn main[log]():\n  r = json.decode<Id>(\"{\\\"value\\\": 3}\")\n  log(r is Id)\n";
    let err = refused(source);
    assert!(
        err.starts_with(
            "main.lsc:10:11: error: `Id.new` takes `value` as `str`, and the field is `int`: `json.decode` reads a field as `new` takes it"
        ),
        "{err}"
    );
    assert!(
        err.contains("as `int | null` (null where the member is absent), or as `json.Raw | null`"),
        "{err}"
    );
    assert!(!err.contains("not at fault") && !err.contains("lsc/json/"), "{err}");
}

/// The same `fn new`, with a field default that runs when the program
/// runs: the decoder's copy of the default has a place of its own, so the
/// error on the `new` call's argument is still `fn new`'s.
#[test]
fn a_new_that_does_not_take_a_defaulted_fields_type_is_refused_at_the_call() {
    let source = "import lsc/json\n\nfn defaultValue() -> int:\n  7\n\nstruct Id:\n  value: int = defaultValue()\n\n  fn new(value: str) -> Id:\n    Self(value: value.length())\n\nfn main[log]():\n  r = json.decode<Id>(\"{\\\"value\\\": 3}\")\n  log(r is Id)\n";
    let err = refused(source);
    assert!(
        err.starts_with(
            "main.lsc:13:11: error: `Id.new` takes `value` as `str`, and the field is `int`: `json.decode` reads a field as `new` takes it"
        ),
        "{err}"
    );
    assert!(!err.contains("not at fault") && !err.contains("lsc/json/"), "{err}");
}

/// A `new` that can fail but gives no `Id` back, `-> int | TooBig`: the
/// decoder's test of what it gave fails, and that is `fn new`'s too, at the
/// call.
#[test]
fn a_new_that_gives_another_type_is_refused_at_the_call() {
    let source = "import lsc/json\n\nerror struct TooBig:\n  limit: int\n\nstruct Id:\n  value: int\n\n  fn new(value: int) -> int | TooBig:\n    if value > 9: return TooBig(limit: 9)\n    value\n\nfn main[log]():\n  r = json.decode<Id>(\"{\\\"value\\\": 3}\")\n  log(r is Id)\n";
    let err = refused(source);
    assert!(
        err.starts_with("main.lsc:14:19: error: `json.decode` cannot build `Id` with its `fn new`: "),
        "{err}"
    );
    assert!(err.contains("needs the struct, or an error, back"), "{err}");
    assert!(!err.contains("not at fault") && !err.contains("lsc/json/"), "{err}");
}

/// The cases that have no JSON form are refused at the call, each with
/// what to write instead: a union of two types that share a case's name,
/// or a JSON name through `@wire`,
/// a union that mixes cases with other types, and a Map keyed by a case
/// (section 6, items 5.1 and 5.2).
#[test]
fn cases_without_a_json_form_are_refused_at_the_call() {
    let types = "import lsc/json\n\ntype Effect = .read | .write\n\ntype Access = .read | .admin\n\ntype Status = .open | .pr_merged @wire(\"pr-merged\")\n\ntype Other = .x @wire(\"pr-merged\")\n\nstruct Circle:\n  radius: int\n\ntype Shape = Circle | .empty\n\n";
    let cases: &[(&str, &str, &str)] = &[
        (
            "json.decode<Effect | Access>(\"\\\"read\\\"\")",
            "`Effect | Access` has no JSON form: `.read` is a case of both `Access` and `Effect`, so its name could not say which",
            "rename one of the two cases, or put each type in a struct field of its own",
        ),
        (
            "json.encode<List<Shape | null>>([])",
            "`Shape` has no JSON form yet: it mixes cases with other types",
            "write a struct in place of each case",
        ),
        (
            "json.decode<Status | Other>(\"\\\"pr-merged\\\"\")",
            "`Status | Other` has no JSON form: the JSON name `pr-merged` is given by a case of both `Other` and `Status`, so it could not say which",
            "rename one of the two cases, or give one another `@wire` name, or put each type in a struct field of its own",
        ),
        (
            "json.encode<Map<Effect, int>>(Map(Effect.write: 1))",
            "`Map<Effect, int>` has no JSON form: a JSON object's keys are strings",
            "convert each key with `.text()`",
        ),
    ];
    for (call, message, help) in cases {
        let err = refused(&format!("{types}fn main[log]():\n  x = {call}\n  log(x is str)\n"));
        assert!(err.contains(message), "{call}:\n{err}");
        assert!(err.contains(help), "{call}:\n{err}");
    }
}

/// The line `round_trip.lsc` prints: every check held, and the digest of
/// the texts, which node must print too.
const ROUND_TRIPS: &str = "200 round trips, 0 failures, digest 5549290059603246310\n";

/// 200 random values, from a fixed generator: each decodes back equal,
/// re-encodes to the same text, reads with `parseStrict`, decodes without
/// its `null` fields, fails as `invalid_json` when cut short, and decodes
/// the same with an unknown member.
#[test]
fn random_values_round_trip() {
    assert_eq!(run("round-trip", include_str!("json_typed/round_trip.lsc")), ROUND_TRIPS);
}

/// The break: code written for the `json.JsonError` that `json.decode<T>` gave
/// stops compiling, with help that names the change, and `lsc fix`
/// rewrites a return type that `!` passes it up to, an `is` test and a
/// `| is` case; the program then runs, and ignores the member `host`.
#[test]
fn code_for_the_old_decode_error_is_refused_and_lsc_fix_rewrites_it() {
    let old = "import lsc/json\n\nstruct Config:\n  port: int\n\nfn load(text: str) -> Config | json.JsonError:\n  json.decode<Config>(text)!\n\nfn kind(text: str) -> str:\n  r = json.decode<Config>(text)\n  if r:\n    | is Config: \"config\"\n    | is json.JsonError: \"error\"\n\nfn main[log]() -> null | json.JsonError:\n  c = load(\"{\\\"port\\\": 1, \\\"host\\\": \\\"a\\\"}\")!\n  r = json.decode<Config>(\"{}\")\n  if r is json.JsonError: log(r.message)\n  log(c.port.text() + \" \" + kind(\"[]\"))\n  null\n";
    let help = "  help: `json.decode<T>` gives `json.DecodeError`, with every problem, where it gave `json.JsonError`; it also ignores a member that names no field, unless the struct says `@wire(unknown: reject)` (`lsc doc json`)\n";
    assert_eq!(
        refused(old),
        format!(
            "main.lsc:7:28: error: the function cannot return `lsc/json.DecodeError` from `json.decode<Config>(text)!`; add it to the return type\n  help: make the function's return type hold `lsc/json.DecodeError`\n{help}the language reference on this error: `lsc doc json`; all topics: `lsc doc`\n"
        )
    );
    let dir = workspace("migrate", &[("main.lsc", old)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}", text(&fix.stderr));
    let fixed = old
        .replace("-> Config | json.JsonError:", "-> Config | json.JsonError | json.DecodeError:")
        .replace("-> null | json.JsonError:", "-> null | json.JsonError | json.DecodeError:")
        .replace("is json.JsonError", "is json.DecodeError");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), fixed);
    let out = lsc(&dir, &["run", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "$.port: missing field `port` of `Config`\n1 error\n");
    // What `lsc fix` leaves: a parameter written for the old error, and
    // the old error's `path`.
    let param = "import lsc/json\n\nstruct Config:\n  port: int\n\nfn show(r: Config | json.JsonError) -> str:\n  if r is json.JsonError: r.message else: \"ok\"\n\nfn main[log]():\n  log(show(json.decode<Config>(\"{}\")))\n";
    assert_eq!(
        refused(param),
        format!(
            "main.lsc:10:16: error: expected `Config | lsc/json.JsonError`, found `Config | lsc/json.DecodeError`\n  help: write `json.DecodeError` where the expected type has `json.JsonError`\n{help}the language reference on this error: `lsc doc optional`; all topics: `lsc doc`\n"
        )
    );
    let path = "import lsc/json\n\nstruct Config:\n  port: int\n\nfn main[log]():\n  r = json.decode<Config>(\"{}\")\n  if r is json.DecodeError: log(r.path)\n";
    assert_eq!(
        refused(path),
        "main.lsc:8:33: error: `lsc/json.DecodeError` has no field `path`\n  help: each of its `problems` has a `path`, a JSON Pointer, as in `e.problems.get(0)?.path`; its `message` starts with the first problem's JSONPath\nthe language reference: `lsc doc`, and one topic of it: `lsc doc <topic>`\n"
    );
}

/// `lsc fix` adds `json.DecodeError` only to the return type of the
/// function that holds the `!`. A `pub fn` or a `fn` with no `->` has
/// none to add it to, so the functions around it, whose return types name
/// `json.JsonError`, keep theirs; the error stays for the programmer. A
/// `pub fn` with a one-line body that names `json.JsonError` gains it.
#[test]
fn lsc_fix_edits_only_the_declaration_of_the_function_with_the_decode() {
    let source = "import lsc/json\n\nstruct Config:\n  port: int\n\nfn before(text: str) -> str | json.JsonError:\n  json.encode<Config>(Config(port: 1))\n\npub fn exported[log]():\n  c = json.decode<Config>(\"{}\")!\n  log(c.port.text())\n\nfn plain[log]():\n  c = json.decode<Config>(\"{}\")!\n  log(c.port.text())\n\nfn after(text: str) -> str | json.JsonError:\n  json.encode<Config>(Config(port: 2))\n\npub fn load(text: str) -> Config | json.JsonError: json.decode<Config>(text)!\n\nfn main[log]():\n  await exported()\n  await plain()\n";
    let dir = workspace("fix-bounds", &[("main.lsc", source)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(
        text(&fix.stderr).contains("main.lsc:10:32: error: the function cannot return"),
        "{}",
        text(&fix.stderr)
    );
    let fixed = source.replace(
        "-> Config | json.JsonError: json.decode",
        "-> Config | json.JsonError | json.DecodeError: json.decode",
    );
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), fixed);
}

/// The forms that lsc refuses, each with what to write instead, and the
/// language reference's topic.
#[test]
fn misuse_is_a_compile_error_that_says_what_to_write() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "import lsc/json\n\nfn main[log]():\n  r = json.decode(\"[1]\")\n  log(\"x\")\n",
            "main.lsc:4:11: error: `json.decode` needs the type to read: write `json.decode<T>(text)`, as in `json.decode<Config>(text)`",
            "",
        ),
        // `json.decodeDoc<T>(doc, i)`'s own errors (its `warnings:` is the third argument).
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  doc = json.parse(\"{}\")\n  r = json.decodeDoc<P>(doc, 0, dropped)\n  log(\"x\")\n",
            "main.lsc:8:33: error: `decodeDoc<T>` takes the list its warnings go to after the label `warnings:`, as in `json.decodeDoc<State>(doc, 0, warnings: mut dropped)`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  doc = json.parse(\"{}\")\n  r = json.decodeDoc<P>(doc)\n  log(\"x\")\n",
            "main.lsc:8:11: error: `json.decodeDoc<T>` takes two arguments, the `json.Doc` and the index of the node to read, as in `json.decodeDoc<Config>(doc, 0)`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  doc = json.parse(\"{}\")\n  dropped: List<json.Problem> = []\n  r = json.decodeDoc<P>(doc, 0, warnings: dropped)\n  log(\"x\")\n",
            "main.lsc:9:43: error: `json.decodeDoc<T>`'s `warnings:` takes a list it adds to, written `mut`, as in `json.decodeDoc<State>(doc, 0, warnings: mut dropped)`, where `mut dropped: List<json.Problem> = []`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.decodeDoc<P>\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.decodeDoc<...>` is a call: write `json.decodeDoc<T>(doc, 0)`, as in `json.decodeDoc<Config>(doc, 0)`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  doc = json.parse(\"{}\")\n  r = json.decodeDoc(doc, 0)\n  log(\"x\")\n",
            "main.lsc:8:11: error: `json.decodeDoc` needs the type to read: write `json.decodeDoc<T>(doc, 0)`, as in `json.decodeDoc<Config>(doc, 0)`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.encodeRaw<P>\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.encodeRaw<...>` is a call: write `json.encodeRaw<T>(value)`, as in `json.encodeRaw<Config>(config)`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  p = P(x: 1)\n  r = json.encodeRaw(p)\n  log(\"x\")\n",
            "main.lsc:8:11: error: `json.encodeRaw` needs the type of the value: write `json.encodeRaw<T>(value)`, as in `json.encodeRaw<Config>(config)`",
            "",
        ),
        (
            "import lsc/json\n\n@wire(max_bytes: 100)\nstruct P:\n  x: int\n\nfn main[log]():\n  doc = json.parse(\"{}\")\n  r = json.decodeDoc<P>(doc, 0)\n  log(\"x\")\n",
            "main.lsc:3:7: error: `@wire(max_bytes:)` and `max_depth:` limit a text, and `json.decodeDoc<T>` reads a parsed Doc, so they would never apply to `P`, which this program reads that way",
            "  help: read it with `json.decode<T>(text)`, or take the caps off",
        ),
        (
            "import lsc/json\n\nfn main[log]():\n  r = json.encode(1)\n  log(\"x\")\n",
            "main.lsc:4:11: error: `json.encode` needs the type of the value: write `json.encode<T>(value)`, as in `json.encode<Config>(config)`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int | str\n\nfn main[log]():\n  r = json.decode<P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.decode<P>`: field `x` of `P`: `int | str` has no JSON form: a union's members are structs, told apart by a tag, and `int` is not a struct",
            "  help: put `int` in a struct of its own, as a member of the union",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: Map<int, str>\n\nfn main[log]():\n  r = json.encode<P>(P(x: Map<int, str>()))\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.encode<P>`: field `x` of `P`: `Map<int, str>` has no JSON form: a JSON object's keys are strings",
            "  help: use `Map<str, str>`, and convert each key with `.text()`",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: (int, int)\n\nfn main[log]():\n  r = json.decode<P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.decode<P>`: field `x` of `P`: `(int, int)` has no JSON form: a tuple has none yet",
            "  help: use a struct, whose fields name the parts, or `@wire(shape: array)` on it for a fixed-length array of mixed types",
        ),
        (
            "import lsc/json\n\nfn read<T>(text: str) -> T | json.DecodeError:\n  json.decode<T>(text)\n\nfn main[log]():\n  log(\"x\")\n",
            "main.lsc:4:15: error: `json.decode<...>` needs a type it can see the fields of, and `T` is a type parameter here",
            "  help: call `json.decode` where the type is known, as in `json.decode<Config>(text)`, and pass the result in, or take a `json.Codec<T>` parameter and call its `.decode(text)`",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int | str\n\nfn main[log]():\n  c = json.codec<P>()\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.codec<P>`: field `x` of `P`: `int | str` has no JSON form: a union's members are structs, told apart by a tag, and `int` is not a struct",
            "  help: put `int` in a struct of its own, as a member of the union",
        ),
        (
            "import lsc/json\n\nfn main[log]():\n  c = json.codec<Secret<str>>()\n  log(\"x\")\n",
            "main.lsc:4:11: error: `json.codec<Secret<str>>` would write a secret when it encodes, which only a struct that says `@wire(secrets: send)` sends",
            "  help: hand generic code the codec of a struct that holds the secret and says `@wire(secrets: send)`, or read it where the type is known, as `json.decode<Secret<str>>(text)`",
        ),
        (
            "import lsc/json\n\nfn read<T>(text: str) -> T | json.DecodeError:\n  json.codec<T>().decode(text)\n\nfn main[log]():\n  log(\"x\")\n",
            "main.lsc:4:14: error: `json.codec<...>` needs a type it can see the fields of, and `T` is a type parameter here",
            "  help: take a `json.Codec<T>` parameter, and call `json.codec<Config>()` where the type is known to pass one in",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  c = json.codec<P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.codec<T>` takes no arguments, as in `json.codec<Config>()`: call `.decode(text)` or `.encode(value)` on the codec it gives",
            "",
        ),
        (
            "struct P:\n  x: int\n\nfn main[log]():\n  r = json.decode<P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:5:11: error: `json` in `json.decode<...>` is not an imported module: add `import lsc/json`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.parse<P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.parse` takes no type arguments: of lsc/json's functions, only `encode<T>`, `encodeRaw<T>`, `decode<T>`, `decodeDoc<T>`, `codec<T>`, `fields<T>`, `schema<T>` and `assertFieldsCovered<Source, Projection>` take types",
            "",
        ),
        (
            "fn main[log]():\n  xs = [1, 2]\n  ys = xs.map<int>(x => x)\n  log(\"x\")\n",
            "main.lsc:3:10: error: `map` takes no type arguments: only `json.encode<T>(value)`, `json.encodeRaw<T>(value)`, `json.decode<T>(text)`, `json.decodeDoc<T>(doc, i)`, `json.codec<T>()`, `json.fields<T>()`, `json.schema<T>()` and `json.assertFieldsCovered<Source, Projection>()` of `lsc/json` take types",
            "  help: write `.map(...)` without `<...>`",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.decode<P, P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.decode` takes one type, as in `json.decode<Config>(text)`, and this call names 2",
            "",
        ),
        (
            "import lsc/json\n\nfn main[log]():\n  r = json.decode<Nope>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:4:11: error: `json.decode<Nope>`: unknown type `Nope`",
            "  help: check the name, and the module that declares it",
        ),
        (
            "import lsc/json\n\nfn main[log]():\n  r = json.decode<Task<int>>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:4:11: error: `json.decode<Task<int>>`: `Task<int>` has no JSON form: it is a task",
            "  help: leave it out of the type, and read or write the data it holds",
        ),
        (
            "import lsc/json\n\nfn main[log]():\n  r = json.decode<null>(\"null\")\n  log(\"x\")\n",
            "main.lsc:4:11: error: `json.decode<null>`: `null` alone has no JSON form to read or write",
            "  help: use `T | null` for a value that may be null",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: Map<str in 1..5, int | str>\n\nfn main[log]():\n  r = json.decode<P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.decode<P>`: field `x` of `P`: `int | str` has no JSON form: a union's members are structs, told apart by a tag, and `int` is not a struct",
            "  help: put `int` in a struct of its own, as a member of the union",
        ),
        // M28: money has no JSON form until it travels as a string.
        (
            "import lsc/json\n\nstruct P:\n  price: Money<usd>\n\nfn main[log]():\n  r = json.encode<P>(P(price: 5.00_usd))\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.encode<P>`: field `price` of `P`: `Money<usd>` has no JSON form yet: money will travel as a string, as in \"100000.00\"",
            "  help: until then, keep its count of minor units, `x.minor()`, in an `int` field, and make it money again with `n * 0.01_usd`",
        ),
        // Set<T> (set-collections): a refusal that names the List to use.
        (
            "import lsc/json\n\nstruct P:\n  tags: Set<str>\n\nfn main[log]():\n  r = json.decode<P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.decode<P>`: field `tags` of `P`: `Set<str>` has no JSON form yet: a JSON list may repeat an element",
            "  help: use `List<str>`, then `Set(list)` after `decode`, or `s.toList()` before `encode`",
        ),
        (
            "import lsc/json\n\nfn main[log]():\n  r = json.encode<Set<int>>(Set([1, 2]))\n  log(\"x\")\n",
            "main.lsc:4:11: error: `json.encode<Set<int>>`: `Set<int>` has no JSON form yet: a JSON list may repeat an element",
            "  help: use `List<int>`, then `Set(list)` after `decode`, or `s.toList()` before `encode`",
        ),
        // A struct that holds a larger instance of itself: the checker's
        // message, not a stack overflow.
        (
            "import lsc/json\n\nstruct Grow<T>:\n  value: T\n  kids: List<Grow<List<T>>> | null\n\nfn main[log]():\n  g: Grow<int> = Grow(value: 1, kids: null)\n  log(json.encode<Grow<int>>(g) ?: \"\")\n",
            "main.lsc:9:11: error: `json.encode<Grow<int>>`: field `kids` of `Grow<int>`: struct `Grow` needs unbounded instances: `Grow<int>` holds `Grow<List<int>>`",
            "",
        ),
        // A typed call with no argument list, or with no module.
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.decode<P>\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.decode<...>` is a call: write `json.decode<T>(text)`, as in `json.decode<Config>(text)`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.encode<List<P>>\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.encode<...>` is a call: write `json.encode<T>(value)`, as in `json.encode<Config>(config)`",
            "",
        ),
        (
            "import lsc/json.{decode}\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = decode<P>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:7: error: `decode<...>` needs lsc/json's module name: write `json.decode<T>(text)` after `import lsc/json`, as in `json.decode<Config>(text)`",
            "",
        ),
        // `json.codec<T>()` takes no argument, so its help writes none.
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.codec<P>\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.codec<...>` is a call: write `json.codec<T>()`, as in `json.codec<Config>()`",
            "",
        ),
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = codec<P>()\n  log(\"x\")\n",
            "main.lsc:7:7: error: `codec<...>` needs lsc/json's module name: write `json.codec<T>()` after `import lsc/json`, as in `json.codec<Config>()`",
            "",
        ),
        // `json.fields<T>()` takes no argument
        // either; a bare `fields<...>` is a name of the program's own.
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.fields<P>\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.fields<...>` is a call: write `json.fields<T>()`, as in `json.fields<Config>()`",
            "",
        ),
        // A Stream's Reader is a handle, whose fields the program cannot see:
        // the error names it alone, not its hidden field `stream`.
        (
            "import lsc/json\n\nstruct S:\n  r: Reader\n\nfn main[stdio, log]():\n  r = json.encode<S>(S(r: stdio.input.reader()))\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.encode<S>`: field `r` of `S`: `Reader` has no JSON form: it is a handle",
            "  help: leave it out of the type, and read or write the data it holds",
        ),
        (
            "import lsc/json\n\nstruct S:\n  rs: List<Reader | null>\n\nfn main[log]():\n  r = json.decode<S>(\"{}\")\n  log(\"x\")\n",
            "main.lsc:7:11: error: `json.decode<S>`: field `rs` of `S`: `Reader` has no JSON form: it is a handle",
            "  help: leave it out of the type, and read or write the data it holds",
        ),
        // A secret on its own, or in a list, says nothing about sending
        // it: only a struct's `@wire(secrets: send)` does.
        (
            "import lsc/json\n\nfn main[log]():\n  s: Secret<str> = Secret(\"k\")\n  r = json.encode<Secret<str>>(s)\n  log(\"x\")\n",
            "main.lsc:5:11: error: `json.encode<Secret<str>>` would write a secret, which only a struct that says `@wire(secrets: send)` sends",
            "  help: encode the value itself, as `json.encode<str>(s.reveal())`, or a struct that holds the secret and says `@wire(secrets: send)`",
        ),
        (
            "import lsc/json\n\nfn main[log]():\n  s: Secret<str> = Secret(\"k\")\n  r = json.encode<List<Secret<str>>>([s])\n  log(\"x\")\n",
            "main.lsc:5:11: error: `json.encode<List<Secret<str>>>` would write a secret, which only a struct that says `@wire(secrets: send)` sends",
            "  help: encode the value itself, as `json.encode<str>(s.reveal())`, or a struct that holds the secret and says `@wire(secrets: send)`",
        ),
        // The codec's argument is checked as any call's is.
        (
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]():\n  r = json.decode<P>(3)\n  log(\"x\")\n",
            "main.lsc:7:22: error: expected `str`, found `int`",
            "",
        ),
    ];
    for (source, error, help) in cases {
        let stderr = refused(source);
        let mut lines = stderr.lines();
        assert_eq!(lines.next(), Some(*error), "{source}\n{stderr}");
        if !help.is_empty() {
            assert_eq!(lines.next(), Some(*help), "{source}\n{stderr}");
        }
        if error.contains("json") || error.contains("type arguments") {
            assert!(stderr.contains("`lsc doc json`"), "{source}\n{stderr}");
        }
    }
}

/// A program's own struct named `MyReader`, as `lsc fix` renames a
/// `Reader`, is an ordinary struct to the codecs, beside the
/// Stream's Reader, which is a handle.
#[test]
fn a_struct_named_reader_has_a_json_form() {
    let source = "import lsc/json\n\nstruct MyReader:\n  name: str\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  r = json.decode<MyReader>(\"{\\\"name\\\": \\\"ada\\\"}\")!\n  log(json.encode<List<MyReader>>([r]))\n  null\n";
    assert_eq!(run("own-reader", source), "[{\"name\":\"ada\"}]\n");
}

/// The built-in `Port` (L7.4) is its number on the wire, as an `int in
/// 0..65535` field was before it, so a document that held a port still
/// decodes; a number out of range or an object is refused with the path.
/// A program's own struct that `lsc fix` renamed from `Port`, `MyPort`,
/// is an ordinary struct.
#[test]
fn a_port_is_its_number_in_json() {
    let source = "import lsc/json\n\nstruct Service:\n  name: str\n  port: Port\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  text = json.encode<Service>(Service(name: \"web\", port: Port(8080)))\n  log(text)\n  back = json.decode<Service>(text)!\n  log(back.port.number)\n  zero = json.decode<Service>(\"{\\\"name\\\": \\\"x\\\", \\\"port\\\": 0}\")!\n  log(zero.port == Port(0))\n  for bad in [\"70000\", \"-1\", \"{\\\"number\\\": 1}\"]:\n    got = json.decode<Service>(\"{\\\"name\\\": \\\"x\\\", \\\"port\\\": \" + bad + \"}\")\n    if got is json.DecodeError: log(got.message)\n  null\n";
    assert_eq!(
        run("port", source),
        "{\"name\":\"web\",\"port\":8080}\n8080\ntrue\n\
         $.port: expected a port, an int in 0..65535, found a number out of range\n\
         $.port: expected a port, an int in 0..65535, found a number out of range\n\
         $.port: expected a port, an int in 0..65535, found an object\n"
    );
    let own = "import lsc/json\n\nstruct MyPort:\n  host: str\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<MyPort>(MyPort(host: \"h\")))\n  null\n";
    assert_eq!(run("own-port", own), "{\"host\":\"h\"}\n");
}

/// `json.JsonError(at: a, message: m)`, written before RC2 gave the error
/// `path`, which RC3 gave `path: ""` by default, is refused with a help
/// line, through an alias too; `lsc fix` writes `path: ""` at the end of
/// each such literal, and the program prints what it printed with RC3.
/// `path:` given and `...e` work as before.
#[test]
fn a_json_error_literal_needs_path_and_lsc_fix_leaves_it() {
    let fixed = include_str!("json_typed/literals.lsc");
    let rc3 = fixed.replace(", path: \"\")", ")");
    let refusal = refused(&rc3);
    assert!(refusal.contains("` needs field `path`\n  help: add `path: \"\"`"), "{refusal}");
    let dir = workspace("literals-fix-only", &[("main.lsc", &rc3)]);
    // `path: ""` keeps what code written before it was required meant, a
    // guess on code written since: `lsc fix` leaves it for `lsc migrate`.
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success());
    assert!(text(&fix.stderr).contains("json-error-path"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), rc3);
}

/// lib/json writes and reads `Bytes` with the built-ins `b.base64()` and
/// `Bytes.fromBase64(s)`: it matches `b.base64()` on random bytes
/// of every length to 64, decodes them back, and refuses each text
/// `Bytes.fromBase64` refuses, with its reason and byte, the messages and
/// offsets lib/json's own copy of lib/base64 gave before.
#[test]
fn bytes_are_the_builtin_base64() {
    assert_eq!(run("bytes", include_str!("json_typed/bytes.lsc")), BYTES);
}

/// Typed encode writes a `str` field as `json.quote` does and an `int` or
/// a `bool` as `.text()`, under a `@wire` key too, for every code point to
/// U+00FF and the int extremes: what `lsc fix --hand-json`'s rewrites rest on.
#[test]
fn typed_encode_writes_what_quote_and_text_write() {
    assert_eq!(run("quote_same", include_str!("json_typed/quote_same.lsc")), "258 cases, 0 differ\n");
}

const BYTES: &str = r#"520 random values, 0 failures
"a": $: expected base64 (RFC 4648, with `=` padding): the length is not a multiple of 4 at byte 1
"abcde": $: expected base64 (RFC 4648, with `=` padding): the length is not a multiple of 4 at byte 5
"a===": $: expected base64 (RFC 4648, with `=` padding): `=` is padding, allowed only at the end at byte 1
"ab=c": $: expected base64 (RFC 4648, with `=` padding): `=` is padding, allowed only at the end at byte 2
"=abc": $: expected base64 (RFC 4648, with `=` padding): `=` is padding, allowed only at the end at byte 0
"ab-_": $: expected base64 (RFC 4648, with `=` padding): not a base64 character at byte 2
"ab c": $: expected base64 (RFC 4648, with `=` padding): not a base64 character at byte 2
"QQ==": 1 bytes
"QR==": $: expected base64 (RFC 4648, with `=` padding): the last character has bits set past the data at byte 1
"QUI=": 2 bytes
"QUJ=": $: expected base64 (RFC 4648, with `=` padding): the last character has bits set past the data at byte 2
"QUJD": 3 bytes
"QUJD\n": $: expected base64 (RFC 4648, with `=` padding): the length is not a multiple of 4 at byte 5
"Zm9v YmFy": $: expected base64 (RFC 4648, with `=` padding): the length is not a multiple of 4 at byte 9
"Zm9vYmFy====": $: expected base64 (RFC 4648, with `=` padding): `=` is padding, allowed only at the end at byte 8
"#;

/// A vendored lib/json is one folder: a copy of it alone, as note vendors
/// it, locks and builds as a manifest dependency, with typed `Bytes`,
/// whose base64 is built in, and a `JsonError` literal. Its manifest names
/// no dependency, so a lock through it records lsc/json alone.
#[test]
fn a_vendored_lib_json_needs_no_other_package() {
    let manifest = "Package(\n  name: \"me/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"json\", path: \"../lib/json\")]\n)\n";
    let main = "import json\n\nstruct Blob:\n  data: Bytes\n\nfn check(b: Blob) -> null | json.JsonError:\n  if b.data.length() == 0: return json.JsonError(at: 0, message: \"empty\", path: \"\")\n  null\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  b = json.decode<Blob>(\"{\\\"data\\\": \\\"aGk=\\\"}\")!\n  check(b)!\n  log(json.encode<Blob>(b))\n  e = check(Blob(data: Bytes.withCapacity(0)))\n  if e is json.JsonError: log(e.message + \" [\" + e.path + \"]\")\n  null\n";
    let dir = workspace("vendored", &[("app/package.lsc", manifest), ("app/main.lsc", main)]);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    let vendored = dir.join("lib/json");
    std::fs::create_dir_all(&vendored).unwrap();
    for entry in std::fs::read_dir(&source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            std::fs::copy(entry.path(), vendored.join(entry.file_name())).unwrap();
        }
    }
    let manifest = std::fs::read_to_string(vendored.join("package.lsc")).unwrap();
    assert!(manifest.contains("deps: []"), "lib/json names a dependency:\n{manifest}");
    let lock = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    let locked = std::fs::read_to_string(dir.join("app/package.lock")).unwrap();
    let packages: Vec<&str> = locked.lines().filter(|l| l.contains(" path ")).collect();
    assert_eq!(packages, ["lsc/json path ../lib/json"], "{locked}");
    for target in [&["run", "app"][..], &["run", "--target", "node", "app"][..]] {
        if target.contains(&"node") && Command::new("node").arg("--version").output().is_err() {
            continue;
        }
        let out = lsc(&dir, target);
        assert!(out.status.success(), "{target:?}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "{\"data\":\"aGk=\"}\nempty []\n", "{target:?}");
    }
}

/// RC3 final review, minor 5 (probe j3): the program's own `JsonError`,
/// with lsc/json's three fields, in the root module or in a module of
/// another name than `json`, needs its `path` with no help about lsc/json,
/// which the program does not use.
#[test]
fn the_programs_own_json_error_gets_no_help_about_lsc_json() {
    let own = "error struct JsonError:\n  at: int\n  message: str\n  path: str\n";
    let root = format!("{own}\nfn main():\n  e = JsonError(at: 1, message: \"m\")\n  print(e)\n");
    let module = "import errs\n\nfn main():\n  print(errs.JsonError(at: 1, message: \"m\"))\n";
    let errs = format!("pub {own}");
    for (label, files, want) in [
        (
            "own-root",
            vec![("main.lsc", root.as_str())],
            "main.lsc:7:7: error: `JsonError` needs field `path`\n",
        ),
        (
            "own-module",
            vec![("main.lsc", module), ("errs/errs.lsc", errs.as_str())],
            "main.lsc:4:9: error: `errs.JsonError` needs field `path`\n",
        ),
    ] {
        let dir = workspace(label, &files);
        for args in
            [&["check", "--dev", "main.lsc"][..], &["check", "--dev", "--target", "node", "main.lsc"][..]]
        {
            let out = lsc(&dir, args);
            assert!(!out.status.success(), "{label} {args:?}: accepted");
            let stderr = text(&out.stderr);
            assert!(stderr.starts_with(want) && !stderr.contains("help:"), "{label} {args:?}: {stderr}");
        }
    }
}

/// RC3 review: a `JsonError | null` where a `JsonError` goes is told to
/// narrow its `null`, and not to pass up the `JsonError` it expects. The
/// narrowing names no type: `json.JsonError` is how only a file that
/// imports `lsc/json` with no alias writes it.
#[test]
fn a_json_error_or_null_is_told_to_narrow_the_null() {
    let source = "import lsc/json\n\nstruct Holder:\n  err: json.JsonError | null\n\nfn show(e: json.JsonError) -> str: e.message\n\nfn main[log]():\n  h = Holder(err: json.JsonError(at: 2, message: \"held\", path: \"\"))\n  log(show(h.err))\n";
    let dir = workspace("narrow-null", &[("main.lsc", source)]);
    for args in [&["check", "main.lsc"][..], &["check", "--target", "node", "main.lsc"][..]] {
        let out = lsc(&dir, args);
        assert!(!out.status.success(), "{args:?}: accepted");
        let stderr = text(&out.stderr);
        let help: Vec<&str> = stderr.lines().filter(|l| l.starts_with("  help: ")).collect();
        assert_eq!(
            help,
            [
                "  help: the value may be `null`: give a fallback, as in `(v ?: <default>)`, or narrow first, as in `if v != null:`"
            ],
            "{args:?}: {stderr}"
        );
    }
}

/// `<` and `>` after `.name` are type arguments only where they hold
/// types: two comparisons in one argument list, with an integer or a
/// snake_case name between them, parse as they did before typed calls.
/// Names with a type's shape there read as type arguments; the error says
/// how to keep the comparisons.
#[test]
fn comparisons_in_an_argument_list_are_not_type_arguments() {
    let source = "struct T:\n  n: int\n\nfn both(a: bool, b: bool) -> bool:\n  a and b\n\nfn main[log]():\n  t = T(n: 1)\n  limit = 3\n  most = 4\n  log(both(t.n < 3, 4 > (1)))\n  log(both(t.n < limit, most > (1)))\n  log(both(t.n < 3, 4 > (5)))\n";
    assert_eq!(run("comparisons", source), "true\ntrue\nfalse\n");
    let typed = "struct T:\n  n: int\n\nfn both(a: bool, b: bool) -> bool:\n  a and b\n\nfn main[log]():\n  t = T(n: 1)\n  log(both(t.n < Limit, Most > (1)))\n";
    let stderr = refused(typed);
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(
        lines.first().copied(),
        Some(
            "main.lsc:9:13: error: `n` takes no type arguments: only `json.encode<T>(value)`, `json.encodeRaw<T>(value)`, `json.decode<T>(text)`, `json.decodeDoc<T>(doc, i)`, `json.codec<T>()`, `json.fields<T>()`, `json.schema<T>()` and `json.assertFieldsCovered<Source, Projection>()` of `lsc/json` take types"
        ),
        "{stderr}"
    );
    assert_eq!(lines.get(1).copied(), Some("  help: write `.n(...)` without `<...>`"), "{stderr}");
    assert_eq!(
        lines.get(2).copied(),
        Some(
            "  help: if `<` and `>` here are comparisons, put the first in parentheses, as in `f((x.n < MAX), LIMIT > (y))`"
        ),
        "{stderr}"
    );
}

/// lsc/json as a manifest dependency named `json`, as an application
/// imports it, rather than the package built into lsc.
#[test]
fn a_manifest_dependency_named_json_takes_typed_calls() {
    let json = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    let manifest = format!(
        "Package(\n  name: \"pacific/typed\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"json\", path: \"{}\")]\n)\n",
        json.display()
    );
    let main = "import json\n\nstruct Point:\n  x: int\n  y: int | null\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  p = json.decode<Point>(\"{\\\"x\\\": 1}\")!\n  log(json.encode<List<Point>>([p, Point(x: 2, y: 3)]))\n  bad = json.decode<Point>(\"{\\\"y\\\": 1, \\\"z\\\": 2}\")\n  if bad is json.DecodeError: log(bad.message)\n  null\n";
    let dir = workspace("dependency", &[("app/package.lsc", &manifest), ("app/main.lsc", main)]);
    let lock = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    let out = lsc(&dir, &["run", "app"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "[{\"x\":1,\"y\":null},{\"x\":2,\"y\":3}]\n$.x: missing field `x` of `Point`\n"
    );
}

/// Each type gets one decoder however many calls name it, through an
/// alias or not: only the entry, a two-line wrapper, is written once per
/// spelling of the type.
#[test]
fn calls_of_one_type_share_one_codec() {
    let one = "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  log(json.encode<P>(json.decode<P>(\"{\\\"x\\\": 1}\")!))\n  null\n";
    let three = "import lsc/json\n\nstruct P:\n  x: int\n\ntype Q = P\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  a = json.decode<P>(\"{\\\"x\\\": 1}\")!\n  b = json.decode<Q>(\"{\\\"x\\\": 2}\")!\n  log(json.encode<P>(a) + json.encode<Q>(b))\n  null\n";
    assert_eq!(run("one", one), "{\"x\":1}\n");
    assert_eq!(run("three", three), "{\"x\":1}{\"x\":2}\n");
    for (name, source, spellings) in [("one", one, 1), ("three", three, 2)] {
        let dir = workspace(name, &[("main.lsc", source)]);
        // A program build: a library build of a file with no `pub fn`
        // leaves out every function, as nothing it exports reaches one.
        let out = lsc(&dir, &["build", "--dev", "--target", "node", "--main", "main.lsc", "-o", "out.mjs"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let js = std::fs::read_to_string(dir.join("out.mjs")).unwrap();
        let entries = js.matches("function $f_lsc_mjson_mtypedDecodeText").count();
        assert_eq!(entries, spellings, "{name}: one decode entry per spelling of the type");
        let decoders = js.matches("function $f_lsc_mjson_mtypedDecode").count() - entries;
        assert_eq!(decoders, 2, "{name}: one decoder for `P`, and one for its `int`");
    }
}

/// `lsc fmt` keeps a typed call on its line, and breaks a long one in its
/// arguments, not between `<` and `>`.
#[test]
fn fmt_keeps_the_type_arguments_together() {
    let short = "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  p = json.decode<P>(\"{}\")!\n  log(json.encode<List<P | null>>([p])!)\n  null\n";
    let dir = workspace("fmt", &[("main.lsc", short)]);
    let out = lsc(&dir, &["fmt", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), short);
    let long = format!(
        "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError | json.DecodeError:\n  p = json.decode<P>(\"{}\")!\n  log(p.x.text())\n  null\n",
        "x".repeat(100)
    );
    let dir = workspace("fmt-long", &[("main.lsc", &long)]);
    let out = lsc(&dir, &["fmt", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let expected = format!("  p = json.decode<P>(\n    \"{}\"\n  )!\n", "x".repeat(100));
    assert!(text(&out.stdout).contains(&expected), "{}", text(&out.stdout));
}

/// A field's default: `decode` gives a member
/// the text leaves out its default, and `encode` writes every field.
#[test]
fn a_field_default_fills_a_missing_member() {
    let out = run("defaults", include_str!("json_typed/defaults.lsc"));
    assert_eq!(
        out,
        "h 8080 0 n -0.5\nh 9 1 null\n$.host: missing field `host` of `Config`\n\
         {\"host\":\"z\",\"port\":8080,\"archive_path\":\"\",\"raw\":null,\"tags\":[],\"verbose\":false,\"note\":\"n\",\"ratio\":-0.5,\"counts\":{}}\n"
    );
}

/// A member the text leaves out takes its field's default and is no
/// `missing_field` problem; one whose field has no default still is; a
/// `T | null` member given as `null` stays `null`; and every problem is
/// still collected, bad values in defaulted fields too. The same holds
/// under `@wire` names (B4), where a problem names the JSON member.
#[test]
fn a_defaulted_field_left_out_is_no_problem_and_every_other_problem_is_kept() {
    assert_eq!(
        run("default-problems", include_str!("json_typed/default_problems.lsc")),
        "10 a n 0 null\n7 a null 0 o\n/name missing_field\n\
         /name missing_field, /max out_of_range, /tags/0 wrong_type, /owner wrong_type\n\
         20 x id 3\n5 y null 3\n/q missing_field\n\
         /q missing_field, /pageSize out_of_range, /sortKey wrong_type\n\
         20 v id 4\n20 w id 3\n/lim out_of_range\n"
    );
}

/// A field's default that builds a struct, `tls: Tls = Tls()` or
/// `w: json.Writer = json.Writer()`, with that struct's defaults inside,
/// and a tagged
/// union's member that fills a missing member from its default.
#[test]
fn a_field_default_builds_a_struct() {
    assert_eq!(
        run("struct-defaults", include_str!("json_typed/struct_defaults.lsc")),
        "443 3 100 80\n{}\n5 100\nx 443 false\nstep 7 100\n"
    );
}

/// A struct whose defaults are all plain literals:
/// json.decode fills each member the text leaves out.
#[test]
fn plain_defaults_fill_absent_members() {
    assert_eq!(
        run("plain-defaults", include_str!("json_typed/plain_defaults.lsc")),
        "h 8080 false web\nh 1 true null\n/host missing_field\n\
         {\"host\":\"e\",\"port\":8080,\"tls\":false,\"tag\":\"web\"}\n"
    );
}

/// `json.JsonWriter` names the writer's type, so a helper takes one as a
/// `mut` parameter, and `json.jsonWriter()` is an empty one.
#[test]
fn a_helper_takes_a_json_writer() {
    assert_eq!(
        run("writer-type", include_str!("json_typed/writer_type.lsc")),
        "[{\"name\":\"a\"},{\"name\":\"b\"}]\n"
    );
}

/// A model's wire rules:
/// `@wire(absent: reject)` requires every member but an `omit:` field's;
/// `@wire(omit: default)` and `omit: null` leave a member out at its value
/// (a literal, a negative int, a constant's string, `[]`, an empty Map,
/// `false`, `null`) and refuse one written out at it (`written_default`);
/// `@wire(group:)` leaves its members out together and refuses a group
/// partly there (`partial_group`) or written whole at its values; a
/// union's member takes the rules after its tag. Each value read back
/// writes the same bytes. Node holds to this in tests/node_json_typed.rs.
#[test]
fn absent_omit_and_group_give_each_value_one_byte_form() {
    assert_eq!(
        run("model-omit", include_str!("json_typed/model_omit.lsc")),
        include_str!("json_typed/model_omit.out")
    );
}

/// A model's checks and caps:
/// `@check` on fields and on the struct run in `json.decode` after the
/// value is built, every refusal a `check_failed` problem at its path with
/// the check's `expected` text, nested in a list too; in `json.encode`
/// first, the first refusal a `JsonError` at its path whose message starts
/// `check_failed: `; `@wire(max_bytes:, max_depth:)` on the type a decode
/// reads, a struct or a tagged union, refuse a text too large
/// (`too_large`, at `""`) or too deep (`too_deep`) before it is parsed,
/// and not where the type is read nested.
#[test]
fn checks_and_caps_refuse_with_their_codes_and_paths() {
    assert_eq!(
        run_with("model-check", include_str!("json_typed/model_check.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/model_check.out")
    );
}

/// A model in a module other than the
/// root, as a service's schema module is, with `@check`
/// functions of that module that are not `pub`: the codecs, written in
/// lsc/json, call them by their linked names, for a decode in the root and
/// one in the module itself, and its caps and `omit:` apply too. A capped
/// model the program only encodes, as a shared model's client does, is
/// no error, since encode reads no caps.
#[test]
fn a_models_checks_in_another_module_run() {
    let dir = workspace(
        "model-module",
        &[
            ("main.lsc", include_str!("json_typed/model_module/main.lsc")),
            ("models/models.lsc", include_str!("json_typed/model_module/models/models.lsc")),
        ],
    );
    let out = lsc(&dir, &["run", "main.lsc"]);
    assert!(out.status.success(), "{}\n{}", text(&out.stderr), text(&out.stdout));
    assert_eq!(
        text(&out.stdout),
        "{\"id\":\"ab\",\"start_ms\":1,\"end_ms\":2}\n\
         {\"id\":\"ab\",\"start_ms\":1,\"end_ms\":2}\n\
         /id check_failed: lowercase hex, /end_ms check_failed: an end at or after the start\n\
         /id check_failed: lowercase hex, /end_ms check_failed: an end at or after the start\n\
         \x20too_large: at most 200 bytes\n\
         {\"note\":\"hi\"}\n"
    );
}

/// A `--dev` build names each model rule's attribute and where it is
/// written in the problem's message; a prod build's message names no source, so a response never
/// does.
#[test]
fn a_dev_build_names_each_rules_attribute() {
    let source = "import lsc/json\n\nfn isHex(s: str) -> bool:\n  s.length() > 1\n\n@wire(absent: reject, max_bytes: 200)\nstruct Release:\n  @check(isHex, \"lowercase hex\")\n  id: str\n  @wire(omit: default)\n  attempt: int = 1\n  @wire(omit: null, group: \"span\")\n  start_ms: int | null = null\n  @wire(omit: null, group: \"span\")\n  end_ms: int | null = null\n  tags: List<str> = []\n\n@wire(max_depth: 2)\nstruct Vault:\n  key: Secret<List<List<int>>>\n\nfn show[log](text: str):\n  r = json.decode<Release>(text)\n  if r is json.DecodeError:\n    for p in r.problems:\n      log(p.message)\n\nfn main[log]():\n  show(\"{\\\"id\\\":\\\"a\\\",\\\"attempt\\\":1,\\\"start_ms\\\":3}\")\n  show(\"{\\\"id\\\":\\\"a\\\",\\\"tags\\\":[]}\")\n  show(\"{\\\"id\\\":\\\"\" + \"a\".repeat(200) + \"\\\"}\")\n  v = json.decode<Vault>(\"{\\\"key\\\":[[1]]}\")\n  if v is json.DecodeError: log(v.message)\n";
    let dir = workspace("dev-rules", &[("main.lsc", source)]);
    // The decode input it builds with `+` is no JSON the program writes out.
    let dev = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["run", "--dev", "main.lsc"])
        .envs(HAND_JSON_OFF.iter().copied())
        .output()
        .unwrap();
    assert!(dev.status.success(), "{}", text(&dev.stderr));
    assert_eq!(
        text(&dev.stdout),
        "$.tags: missing field `tags` of `Release` (@wire(absent: reject) at main.lsc:6)\n\
         $.end_ms: is missing, and other members of group `span` are there: the group is written whole or left out (@wire(group: \"span\") at main.lsc:14)\n\
         $.attempt: is written out at the value it is left out at (@wire(omit: default) at main.lsc:10)\n\
         $.id: expected lowercase hex, which its check refused (@check(isHex) at main.lsc:8)\n\
         $: is 209 bytes, over its limit of 200 (@wire(max_bytes: 200) at main.lsc:6)\n\
         $: nests deeper than 2 (its type holds a secret, so no place in it is told) (@wire(max_depth: 2) at main.lsc:18)\n"
    );
    let prod = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["run", "main.lsc"])
        .envs(HAND_JSON_OFF.iter().copied())
        .output()
        .unwrap();
    assert!(prod.status.success(), "{}", text(&prod.stderr));
    assert!(!text(&prod.stdout).contains("main.lsc"), "a prod build names a source: {}", text(&prod.stdout));
}

/// A model's caps and checks keep a `Secret`'s shape hidden.
/// `too_deep` on a type that holds a secret has no path, offset or key,
/// and a struct check's refusal inside a secret is told at the secret, in
/// the secret's form, the first problem inside it only, the rest not
/// counted. Node holds to this in tests/node_json_typed.rs.
#[test]
fn caps_and_checks_tell_nothing_inside_a_secret() {
    assert_eq!(
        run("model-secret", include_str!("json_typed/model_secret.lsc")),
        include_str!("json_typed/model_secret.out")
    );
}

/// One struct read under two rules:
/// a service's `Health`, strict where it is stored alone, refuses an
/// absent member (`absent: reject`), a member at its omit value and a
/// partly present group; inside `Derived`, whose fields say
/// `@wire(nested: lenient)`, the same texts read, a `T | null` or
/// defaulted member taking its value, and encode writes the one byte
/// form. A member with neither is still refused. Node holds to this in
/// tests/node_json_typed.rs.
#[test]
fn a_nested_lenient_field_reads_a_strict_struct_leniently() {
    assert_eq!(
        run("model-nested", include_str!("json_typed/model_nested.lsc")),
        include_str!("json_typed/model_nested.out")
    );
}

/// `@wire(nested: lenient)` is deep and reaches every shape: a struct under the lenient
/// one with rules of its own, a map, a ranged-key map, a secret, a tagged
/// union, a type that holds itself (its root strict, each kid lenient),
/// and a lenient field on a tagged union's member where only the union is
/// decoded. An encode-only holder's label is no error. Node holds to this
/// in tests/node_json_typed.rs.
#[test]
fn a_nested_lenient_read_is_deep_through_every_shape() {
    assert_eq!(
        run("model-nested-deep", include_str!("json_typed/model_nested_deep.lsc")),
        include_str!("json_typed/model_nested_deep.out")
    );
}

/// Encode keeps a `Secret`'s shape
/// and value hidden as decode does. A check that fails while a secret is
/// written is a `JsonError` at the secret, with no inner path, offset or
/// key; a struct check's refusal into the struct's own secret field is
/// told at that field; and inside a secret neither decode nor encode
/// repeats a check's `expected` text, here one that holds the secret's
/// value. A value that can't be written inside a secret, a non-finite
/// float, names no value, and a failure at the secret's own value, a
/// refusal at `""` or at a path that is no JSON Pointer, is told at it,
/// not "inside it", as decode tells it. Node holds to this in
/// tests/node_json_typed.rs.
#[test]
fn encode_tells_nothing_inside_a_secret() {
    let out = run("model-secret-encode", include_str!("json_typed/model_secret_encode.lsc"));
    assert!(!out.contains("hunter2"), "{out}");
    assert!(!out.contains("this float is"), "{out}");
    assert_eq!(out, include_str!("json_typed/model_secret_encode.out"));
}

/// A struct written as a JSON array:
/// a watch state's `Mark`, its members by position in the order declared,
/// read by the object rules applied to positions (a short list's trailing
/// positions take their initializers or are `missing_field` at their
/// index, extra items are ignored or under `unknown: reject` refused),
/// problems at an index that name the field, checks at positions, and a
/// secret sent under `secrets: send`. Node holds to this in
/// tests/node_json_typed.rs.
#[test]
fn a_shape_array_struct_reads_and_writes_by_position() {
    assert_eq!(
        run("model-array", include_str!("json_typed/model_array.lsc")),
        include_str!("json_typed/model_array.out")
    );
}

/// `@wire(omit:)` on a `shape: array` struct's trailing fields: encode
/// leaves out the longest trailing run at its omit values and writes a
/// middle one to hold a later position; decode's `written_default` is the
/// last item at its omit value, not under a lenient read; beeper's mixed
/// 2- and 3-item cursor rows go back byte for byte. Node holds to this in
/// tests/node_json_typed.rs.
#[test]
fn a_shape_array_struct_leaves_out_trailing_omit_positions() {
    assert_eq!(
        run("model-array-omit", include_str!("json_typed/model_array_omit.lsc")),
        include_str!("json_typed/model_array_omit.out")
    );
}

/// A list or map whose bad items are dropped: `@wire(items: lenient)` keeps the items that
/// read, each dropped one an `item_dropped` warning in `decode`'s
/// `warnings:` list; a failed decode's error holds errors only, and its
/// warnings still reach the list; without the list the drop is silent.
#[test]
fn an_items_lenient_field_drops_bad_items_as_warnings() {
    assert_eq!(
        run("model-items", include_str!("json_typed/model_items.lsc")),
        include_str!("json_typed/model_items.out")
    );
}

/// A root struct written strictly and read leniently: `@wire(read: lenient)` reads it and its
/// subtree as `nested: lenient` reads a held value, and encode writes
/// the one byte form.
#[test]
fn a_read_lenient_root_struct_reads_leniently() {
    assert_eq!(
        run("model-read", include_str!("json_typed/model_read.lsc")),
        include_str!("json_typed/model_read.out")
    );
}

/// A struct check's refusal path is told only as far as it names a
/// declared field or a place in the text read: a path built from a value at the
/// struct, an absent declared field at that field, a decode refusal past
/// what the text holds at the deepest place it holds, an encode refusal at
/// its first step, and a malformed path with nothing of it quoted.
#[test]
fn a_struct_checks_refusal_path_names_only_declared_or_read_places() {
    let out =
        run_with("model-refusal-path", include_str!("json_typed/model_refusal_path.lsc"), HAND_JSON_OFF);
    assert_eq!(out, include_str!("json_typed/model_refusal_path.out"));
    assert!(!out.contains("hunter2"), "{out}");
}

/// A struct's wire field list:
/// `json.fields<T>()` gives each member in the order declared with its
/// JSON name, field name, `omit:`, `group:`, whether the strict read
/// refuses it absent and whether it holds a secret; a `shape: array`
/// struct's members are named by position. Node holds to this in
/// tests/node_json_typed.rs.
#[test]
fn json_fields_lists_a_structs_members() {
    assert_eq!(
        run("model-fields", include_str!("json_typed/model_fields.lsc")),
        include_str!("json_typed/model_fields.out")
    );
}

/// `json.schema<T>(...)` writes a type's schema in place: with `inline: true`, `type`,
/// `additionalProperties`, `required`, `properties` on each object, a plain
/// `int` with no bounds, a range's own, defaults and `///` descriptions;
/// with `strict: anthropic` or `strict: openai`, every object closed and
/// every member required, no default, and a bound the provider doesn't
/// take carried into the `description`. The notedb gate's model review
/// schema comes out byte for byte (`MODEL_REVIEW_SCHEMA`). Node holds to
/// this in tests/node_json_typed.rs.
#[test]
fn json_schema_writes_a_types_schema_in_place() {
    let out = run("schema-call", include_str!("json_typed/schema_call.lsc"));
    assert_eq!(out, include_str!("json_typed/schema_call.out"));
    assert!(out.lines().any(|line| line == MODEL_REVIEW_SCHEMA), "{out}");
}

/// The schema the notedb gate's model review sends with every review, as
/// it was written before `json.schema<T>()` (its golden test's
/// `schemaText`):
/// `reviewKey` hashes each request, schema included, so the move onto
/// `json.schema<WireVerdict>(strict: anthropic)` must give these bytes.
const MODEL_REVIEW_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["verdict","summary","findings"],"properties":{"verdict":{"type":"string","enum":["approve","block"]},"summary":{"type":"string"},"findings":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["path","line","reason","problem"],"properties":{"path":{"type":"string"},"line":{"type":"integer"},"reason":{"type":"integer"},"problem":{"type":"string"}}}}}}"#;

/// What `json.schema<T>(...)` refuses at the call, each with its message:
/// a type that holds itself written in place; under `strict:`, a root that
/// is not a struct, each shape the provider's structured outputs can't
/// express and a schema past the provider's caps; a schema written in
/// place past `schemaPlaceBudget` (compiler/lsc/schema.lsc), in either
/// mode; and arguments that are not a literal after `inline:` or `strict:`.
#[test]
fn json_schema_refuses_at_the_call() {
    let types = "import lsc/json\n\nstruct Inner:\n  at: int\n\nstruct Node:\n  kids: List<Node>\n\nstruct Card:\n  number: str\n\nstruct Cash:\n  amount: int\n\n@wire(tag: \"kind\")\ntype Payment = Card | Cash\n\nstruct Mapped:\n  m: Map<str, int>\n\nstruct Paid:\n  p: Payment\n\nstruct Keyed:\n  key: Secret<str>\n\nstruct Loose:\n  r: json.Raw\n\nstruct Narrow:\n  f: float32\n\nstruct Blob:\n  b: Bytes\n\n@wire(shape: array)\nstruct Pair:\n  a: int\n  b: int\n\nstruct HasPair:\n  p: Pair\n\nstruct Open:\n  name: str\n  @extra\n  rest: Map<str, int>\n\n";
    let many: String = (0..17).map(|i| format!("  f{i}: str | null\n")).collect();
    let deep: String = (0..11)
        .map(|i| {
            if i < 10 {
                format!("struct D{i}:\n  d: D{}\n\n", i + 1)
            } else {
                format!("struct D{i}:\n  x: int\n\n")
            }
        })
        .collect();
    // An enum of 251 values of 61 characters each, past OpenAI's 15,000,
    // after a small one.
    let big: Vec<String> = (0..251).map(|i| format!(".c{i:03}_{}", "x".repeat(56))).collect();
    let enums = format!(
        "type Small = .a | .b\n\ntype Big = {}\n\nstruct Enums:\n  small: Small\n  big: Big\n\n",
        big.join(" | ")
    );
    // OpenAI's other caps: 5100 properties (50 fields, each written 100
    // times in place, and the 100 that hold them); 1010 enum values (an
    // enum of 10 in 101 fields); and 121,020 characters of property names
    // (100 names of 121 characters, written 10 times in place, and the 10
    // of 2 that hold them).
    let fifty: String = (0..50).map(|i| format!("  p{i}: int\n")).collect();
    let hundred: String = (0..100).map(|i| format!("  q{i}: Fifty\n")).collect();
    let tens: String = (0..101).map(|i| format!("  e{i}: Ten\n")).collect();
    let long: String = (0..100).map(|i| format!("  n{i:03}_{}: int\n", "x".repeat(116))).collect();
    let wide: String = (0..10).map(|i| format!("  w{i}: Long\n")).collect();
    let caps = format!(
        "struct Fifty:\n{fifty}\nstruct Hundred:\n{hundred}\ntype Ten = .a | .b | .c | .d | .e | .f | .g | .h | .i | .j\n\nstruct Tens:\n{tens}\nstruct Long:\n{long}\nstruct Wide:\n{wide}\n"
    );
    // Two types that `lsc schema` would give one `$defs` name, and a
    // default it does not write.
    let named = "struct Page<T>:\n  items: List<T>\n\nstruct PageInner:\n  n: int\n\nstruct Both:\n  a: Page<Inner>\n  b: PageInner\n\nstruct Tiny:\n  epsilon: float64 = 0.00001\n\n";
    // Ten fields of the next struct, six structs deep: written in place,
    // 211,111 schemas (111,111 structs and 100,000 `int`s), refused once
    // the count passes the bound (50000), before the rest is written and
    // before OpenAI's caps, which its 211,110 properties are past, are
    // checked.
    let fan: String = (0..6)
        .map(|i| {
            if i < 5 {
                let fields: String = (0..10).map(|f| format!("  f{f}: Fan{}\n", i + 1)).collect();
                format!("struct Fan{i}:\n{fields}\n")
            } else {
                format!("struct Fan{i}:\n  x: int\n\n")
            }
        })
        .collect();
    let extra = format!("struct Many:\n{many}\n{deep}{enums}{caps}{named}{fan}");
    let cases: &[(&str, &str)] = &[
        ("json.schema<Node>(inline: true)", "`Node` holds itself"),
        ("json.schema<Node>(strict: openai)", "`Node` holds itself"),
        ("json.schema<List<Inner>>(strict: anthropic)", "`strict: anthropic` takes a struct"),
        ("json.schema<Inner | null>(strict: openai)", "`strict: openai` takes a struct"),
        ("json.schema<Mapped>(strict: anthropic)", "a `Map`, an object of any keys, has no form there"),
        ("json.schema<Paid>(strict: openai)", "a tagged union, `oneOf` its members, has no form there"),
        (
            "json.schema<Keyed>(strict: anthropic)",
            "a `Secret`, which a schema marks `writeOnly`, has no form there",
        ),
        ("json.schema<Loose>(strict: anthropic)", "a `json.Raw`, any JSON value (`{}`), has no form there"),
        ("json.schema<Narrow>(strict: openai)", "a `float32`'s bounds has no form there"),
        (
            "json.schema<Blob>(strict: anthropic)",
            "`Bytes`, a base64 `pattern` and `contentEncoding`, has no form there",
        ),
        (
            "json.schema<HasPair>(strict: anthropic)",
            "`Pair`, a `shape: array` struct (`prefixItems`), has no form there",
        ),
        (
            "json.schema<Open>(strict: openai)",
            "the `@extra` field `rest` of `Open`, members of any name, has no form there",
        ),
        ("json.schema<Many>(strict: anthropic)", "the schema has 17 members whose type is a list"),
        ("json.schema<D0>(strict: openai)", "the schema nests objects 11 deep, past the 10 levels"),
        ("json.schema<Enums>(strict: openai)", "an enum of 251 values has 15311 characters, past the 15,000"),
        ("json.schema<Hundred>(strict: openai)", "the schema has 5100 object properties, past the 5000"),
        ("json.schema<Tens>(strict: openai)", "the schema has 1010 enum values, past the 1000"),
        ("json.schema<Wide>(strict: openai)", "have 121020 characters, past the 120,000"),
        ("json.schema<Fan0>(inline: true)", "`Fan0` written in place takes more than 50000 schemas"),
        ("json.schema<Fan0>(strict: openai)", "`Fan0` written in place takes more than 50000 schemas"),
        ("json.schema<Both>()", "take the one `$defs` name `PageInner`"),
        (
            "json.schema<Tiny>()",
            "the default of the field `epsilon` of `Tiny` has no JSON Schema `default` lsc writes",
        ),
        (
            "json.schema<Tiny>(inline: true)",
            "the default of the field `epsilon` of `Tiny` has no JSON Schema `default` lsc writes",
        ),
        ("json.schema<Inner>(inline: true, inline: true)", "takes `inline:` once"),
        ("json.schema<Inner>(strict: openai, strict: anthropic)", "takes `strict:` once"),
        ("json.schema<Inner>(input: true)", "unexpected argument label `input`"),
        (
            "json.schema<Inner>(strict: gemini)",
            "names the provider the schema goes to, `anthropic` or `openai`",
        ),
        ("json.schema<Inner>(inline: yes)", "takes `true` or `false` as written"),
        ("json.schema<Inner>(true)", "takes no value but `inline:` and `strict:`"),
        ("json.schema<Inner>(strict: openai, inline: false)", "takes no `inline: false`"),
    ];
    for (call, message) in cases {
        let err = refused(&format!("{types}{extra}fn main[log]():\n  log({call}.text())\n"));
        assert!(err.contains(message), "{call}:\n{err}");
        assert!(err.contains("json.schema<"), "{call}:\n{err}");
    }
    // A type parameter has no fields to see: the help says where to call it.
    let err = refused(
        "import lsc/json\n\nstruct Inner:\n  at: int\n\nfn of<T>(value: T) -> json.Raw:\n  json.schema<T>()\n\nfn main[log]():\n  log(of(Inner(at: 1)).text())\n",
    );
    assert!(err.contains("a `json.Codec<T>` carries no schema"), "{err}");
}

/// A field holding raw JSON, kept as its bytes: decode keeps the value's bytes, any kind,
/// encode writes them unchanged within the depth left, `json.Raw.of`
/// trims and refuses without quoting, `omit: null` and `max_bytes` apply,
/// and a `Secret<json.Raw>` is a secret.
#[test]
fn a_json_raw_field_keeps_its_bytes() {
    let out = run("model-raw", include_str!("json_typed/model_raw.lsc"));
    assert_eq!(out, include_str!("json_typed/model_raw.out"));
    assert!(!out.contains("1234"), "{out}");
}

/// A struct decoded through its `fn new` reads each member as `new` takes
/// it (design rule 1): a `T | null` parameter gets null where the member
/// is absent or `null`, so `new` computes a default from another field;
/// a `json.Raw | null` parameter gets the member's own bytes, so `new`
/// tells a bad value from an absent one; encode writes the fields, and
/// what it writes decodes to the same value.
#[test]
fn a_struct_decoded_through_new_reads_members_as_new_takes_them() {
    assert_eq!(
        run("model-new-reads", include_str!("json_typed/model_new_reads.lsc")),
        include_str!("json_typed/model_new_reads.out")
    );
}

/// A union's members compare in any order at every depth: `fn new` takes
/// `List<null | int>` for a field of `List<int | null>`.
#[test]
fn new_reads_unions_nested_in_type_arguments_in_any_order() {
    assert_eq!(
        run("model-new-reads-nested-union", include_str!("json_typed/model_new_reads_nested_union.lsc")),
        include_str!("json_typed/model_new_reads_nested_union.out")
    );
}

/// The same on a decoder's other paths: a generic struct, a tagged
/// union's member, a `shape: array` struct and a `nested: lenient` read.
#[test]
fn members_read_as_new_takes_them_on_every_decoder_path() {
    assert_eq!(
        run("model-new-reads-paths", include_str!("json_typed/model_new_reads_paths.lsc")),
        include_str!("json_typed/model_new_reads_paths.out")
    );
}

/// A member read as absent when its value is of another JSON type: `@wire(bad: absent)` reads a
/// member whose own value is `wrong_type` as absent, a `member_ignored`
/// warning, and still refuses a check's problem, one inside the value and
/// one of an unlabelled field.
#[test]
fn a_bad_absent_member_reads_as_absent_with_a_warning() {
    let out = run("model-bad", include_str!("json_typed/model_bad.lsc"));
    assert_eq!(out, include_str!("json_typed/model_bad.out"));
    for secret in ["12345", "hunter2", "67890"] {
        assert!(!out.contains(secret), "{secret} in:\n{out}");
    }
}

/// A member written as `null` read as absent: `@wire(bad: null)` reads a `null` member as
/// its initializer with a `member_ignored` warning, and still refuses a
/// number, a bool, a list or an object, as without the label.
#[test]
fn a_bad_null_member_reads_null_as_absent_with_a_warning() {
    let out = run("model-bad-null", include_str!("json_typed/model_bad_null.lsc"));
    assert_eq!(out, include_str!("json_typed/model_bad_null.out"));
}

/// `json.encode<T>(value, spaced: true)` (Nov 24 2026): a
/// space after each `,` and `:` outside a string, nothing else; strings
/// keep theirs and their escaped quotes; `json.Codec<T>.encodeSpaced`
/// gives the same; and the text equals the hand-written lines of
/// two of our tools byte for byte.
#[test]
fn encode_spaced_writes_the_hand_written_separators() {
    assert_eq!(
        run("encode-spaced", include_str!("json_typed/encode_spaced.lsc")),
        include_str!("json_typed/encode_spaced.out")
    );
}

/// `json.encode<T>` of a flat struct (json_codec.lsc,
/// `codecFlatDepth`) builds its text as one interpolation. Each of the 41
/// fixtures prints one line, `same` only where the flat entries
/// (`json.encode<T>`, the codec's, `json.encodeRaw<T>`) equal the type's
/// sure encoder (`spaced: false`, a `List` of one); the .out pins the bytes.
/// `Login` and `Many` (past `codec_flat_leaves_most`) keep the sure
/// encoder, as the derived code shows.
#[test]
fn encode_flat_writes_what_the_sure_encoder_writes() {
    let out = run("encode-flat", include_str!("json_typed/encode_flat.lsc"));
    assert_eq!(out.lines().count(), 41, "{out}");
    assert_eq!(out.matches(" same, depth ").count(), 41, "{out}");
    assert!(!out.contains(" differs: "), "{out}");
    assert_eq!(out, include_str!("json_typed/encode_flat.out"));
    let dir = workspace("encode-flat-codecs", &[("main.lsc", include_str!("json_typed/encode_flat.lsc"))]);
    let expanded = lsc(&dir, &["expand", "main.lsc", "--target", "wire"]);
    assert!(expanded.status.success(), "{}", text(&expanded.stderr));
    let codecs = text(&expanded.stdout);
    // Each entry's body, by the type it encodes (its `TypedJsonH…` alias
    // in the header): a flat one is one interpolation, with no
    // `typedSureOut`.
    let entry = |ty: &str| -> String {
        let named = format!(" = {ty}\n");
        let line = codecs
            .lines()
            .find(|line| line.starts_with("// type TypedJsonH") && line.ends_with(&named[..named.len() - 1]))
            .unwrap_or_else(|| panic!("no alias of {ty}:\n{codecs}"));
        let alias = line["// type ".len()..line.find(" = ").unwrap()].to_string();
        let head = format!("(value: {alias}) -> str:\n");
        let at = codecs.find(&head).unwrap_or_else(|| panic!("no str entry of {ty}:\n{codecs}"));
        let body = &codecs[at + head.len()..];
        body[..body.find("\n\n").unwrap_or(body.len())].to_string()
    };
    for flat in ["Word", "Plain", "Outer", "Deep", "Kept", "Ints", "Wide"] {
        let body = entry(flat);
        assert!(!body.contains("typedSureOut") && body.contains("f'"), "{flat}:\n{body}");
    }
    for kept in ["Login", "Many"] {
        let body = entry(kept);
        assert!(body.contains("typedSureOut()"), "{kept}:\n{body}");
    }
}

/// `json.encode<T>`'s text sits in a block of its own length, not the
/// doubled buffer its encoder grew (lib/json/typed.lsc, `outFinish`):
/// 4,000 kept texts take about what the same bytes written with `+` take,
/// as `mem.taken()` compares them in one run. Native only: on node it
/// counts V8's heap.
#[test]
fn encode_gives_a_text_in_a_block_of_its_own_length() {
    assert_eq!(
        run_with("encode-fits", include_str!("json_typed/encode_fits.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/encode_fits.out")
    );
}

/// `spaced:` is `encode`'s alone, and only as a label.
#[test]
fn encode_spaced_takes_its_label() {
    let source = "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: 1), true)!)\n  null\n";
    let dir = workspace("encode-spaced-label", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("takes its second argument after the label `spaced:` or `indent:`"),
        "{}",
        text(&out.stderr)
    );
}

/// `json.encode<T>(value, indent: n)` lays the text out as Python's
/// `json.dumps(value, indent=n)` does: the .out file is json.dumps's own
/// output for the same values, so strings with braces, commas, colons and
/// escapes come out untouched, empty `[]` and `{}` stay on one line, and a
/// spaced json.Raw is laid out like the rest.
#[test]
fn encode_indent_writes_json_dumps_layout() {
    assert_eq!(
        run("encode-indent", include_str!("json_typed/encode_indent.lsc")),
        include_str!("json_typed/encode_indent.out")
    );
}

/// `json.encode<T>(value, indent: n, inline_leaves: true)` lays the text out
/// as `indent:` does, with each list or object of scalars on one line,
/// spaced: the .out file is a reference writer's output for the same values
/// (json.dumps(indent=n), and json.dumps(separators=(", ", ": ")) for a
/// list or object of scalars). Strings holding brackets, commas, colons and
/// escaped quotes are untouched, a json.Raw member compact or spaced comes
/// out the same, empty `[]` and `{}` stay as they are and keep their parent
/// laid out, and `inline_leaves: false` gives `indent:`'s bytes.
#[test]
fn encode_inline_leaves_keeps_scalar_containers_on_one_line() {
    assert_eq!(
        run("encode-leaves", include_str!("json_typed/encode_leaves.lsc")),
        include_str!("json_typed/encode_leaves.out")
    );
}

/// Open ranges and a list's length range: `str in 1..` refuses only the
/// empty string, `List<T> in 1..3` a list of 0 or 4 items, with the problem
/// at the list, and `List<int in 0..9> in 1..` holds an element range
/// beside a length range. `str in 1.. | null = null` is a nullable ranged
/// string, `int in 0..` ends at `int`'s largest value, and under `items:
/// lenient` the range holds for the items written and the items that read.
#[test]
fn open_ranges_and_list_lengths_decode() {
    assert_eq!(
        run("open-ranges", include_str!("json_typed/open_ranges.lsc")),
        include_str!("json_typed/open_ranges.out")
    );
}

/// `inline_leaves:` says how an indented text is laid out, so it goes only
/// after `indent:`: alone, after `spaced:` or before `indent:` it is a
/// compile error that shows the call to write.
#[test]
fn encode_inline_leaves_goes_after_indent() {
    for (name, call) in [
        ("alone", "inline_leaves: true"),
        ("spaced", "spaced: true, inline_leaves: true"),
        ("before-indent", "inline_leaves: true, indent: 2"),
    ] {
        let source = format!(
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: 1), {call}))\n  null\n"
        );
        let dir = workspace(&format!("encode-leaves-{name}"), &[("main.lsc", &source)]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success(), "{call}");
        assert!(
            text(&out.stderr).contains(
                "takes `inline_leaves:` only after `indent:`: it keeps each list or object of scalars on one line of an indented text, as in `json.encode<Config>(config, indent: 2, inline_leaves: true)`"
            ),
            "{call}: {}",
            text(&out.stderr)
        );
    }
    let source = "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: 1), indent: 2, inline_leaves: true))\n  null\n";
    let dir = workspace("encode-leaves-after-indent", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

/// `json.encode<T>(value, indent: n, keep_verbatim: true)` writes each
/// `json.Raw.verbatim` member's bytes as they are and lays out the rest as
/// `indent:` does: byte pins for a member with whitespace and a repeated
/// key, a decode of the output giving the member's bytes back, a registry
/// of one verbatim target a line, `inline_leaves:` with it, a `Raw.of`
/// member laid out as before, a `@wire(layout:)` type and a sure type;
/// `keep_verbatim: false` gives `indent:`'s bytes.
#[test]
fn encode_keep_verbatim_keeps_raw_verbatim_bytes() {
    assert_eq!(
        run_with("encode-keep-verbatim", include_str!("json_typed/encode_keep_verbatim.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/encode_keep_verbatim.out")
    );
}

/// `keep_verbatim:` goes last, after `indent:`, or after `indent:` and
/// `inline_leaves:` or `compact_items:`: alone, after `spaced:`, before
/// `indent:` or before `inline_leaves:` it is a compile error that shows the
/// call to write. So is `keep_verbatim:` before `compact_items:`; that case
/// and the call after `compact_items:` are pinned in
/// `encode_compact_items_goes_after_indent`.
#[test]
fn encode_keep_verbatim_goes_last_after_indent() {
    for (name, call) in [
        ("alone", "keep_verbatim: true"),
        ("spaced", "spaced: true, keep_verbatim: true"),
        ("before-indent", "keep_verbatim: true, indent: 2"),
        ("before-leaves", "indent: 2, keep_verbatim: true, inline_leaves: true"),
    ] {
        let source = format!(
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: 1), {call}))\n  null\n"
        );
        let dir = workspace(&format!("encode-keep-verbatim-{name}"), &[("main.lsc", &source)]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success(), "{call}");
        assert!(
            text(&out.stderr).contains(
                "takes `keep_verbatim:` only last, after `indent:` (and `inline_leaves:` or `compact_items:`, where the call passes one)"
            ),
            "{call}: {}",
            text(&out.stderr)
        );
        assert!(
            !text(&out.stderr).contains("takes `inline_leaves:` only after"),
            "{call}: {}",
            text(&out.stderr)
        );
    }
    // A typo of the label after `indent:` and `inline_leaves:` is an
    // unexpected label, not an `inline_leaves:` error.
    let source = "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: 1), indent: 2, inline_leaves: true, keep_verbatm: true))\n  null\n";
    let dir = workspace("encode-keep-verbatim-typo", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("unexpected argument label `keep_verbatm`"), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("takes `inline_leaves:` only after"), "{}", text(&out.stderr));
    for (name, call) in [
        ("indent", "indent: 2, keep_verbatim: true"),
        ("leaves", "indent: 2, inline_leaves: true, keep_verbatim: true"),
    ] {
        let source = format!(
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: 1), {call}))\n  null\n"
        );
        let dir = workspace(&format!("encode-keep-verbatim-ok-{name}"), &[("main.lsc", &source)]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(out.status.success(), "{call}: {}", text(&out.stderr));
    }
}

/// `json.encode<T>(value, indent: n, compact_items: true)`: each list's items
/// one a line, each compact; an empty list stays `[]`; a field's
/// `@wire(layout:)` kept; `json.Raw` items compact, and as they are with
/// `keep_verbatim: true` after it; `compact_items: false` gives `indent:`'s
/// bytes.
#[test]
fn encode_compact_items_puts_each_list_item_on_its_own_line() {
    assert_eq!(
        run_with("encode-compact-items", include_str!("json_typed/encode_compact_items.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/encode_compact_items.out")
    );
}

/// `compact_items:` goes after `indent:`, in place of `inline_leaves:`, and
/// before `keep_verbatim:`: anywhere else, or beside `inline_leaves:`, it is
/// a compile error that shows the call to write; a typo after it is an
/// unexpected argument label.
#[test]
fn encode_compact_items_goes_after_indent() {
    let program = |call: &str| {
        format!(
            "import lsc/json\n\nstruct P:\n  x: List<int>\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: [1]), {call}))\n  null\n"
        )
    };
    for (name, call) in [
        ("alone", "compact_items: true"),
        ("spaced", "spaced: true, compact_items: true"),
        ("before-indent", "compact_items: true, indent: 2"),
        ("after-leaves", "indent: 2, inline_leaves: true, compact_items: true"),
        ("before-leaves", "indent: 2, compact_items: true, inline_leaves: true"),
    ] {
        let dir = workspace(&format!("encode-compact-items-{name}"), &[("main.lsc", &program(call))]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success(), "{call}");
        assert!(
            text(&out.stderr)
                .contains("takes `compact_items:` only after `indent:`, in place of `inline_leaves:`"),
            "{call}: {}",
            text(&out.stderr)
        );
    }
    let dir = workspace(
        "encode-compact-items-typo",
        &[("main.lsc", &program("indent: 2, compact_items: true, keep_verbatm: true"))],
    );
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("unexpected argument label `keep_verbatm`"), "{}", text(&out.stderr));
    let dir = workspace(
        "encode-compact-items-verbatim-first",
        &[("main.lsc", &program("indent: 2, keep_verbatim: true, compact_items: true"))],
    );
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("takes `keep_verbatim:` only last"), "{}", text(&out.stderr));
    for (name, call) in [
        ("indent", "indent: 2, compact_items: true"),
        ("kept", "indent: 2, compact_items: true, keep_verbatim: true"),
    ] {
        let dir = workspace(&format!("encode-compact-items-ok-{name}"), &[("main.lsc", &program(call))]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(out.status.success(), "{call}: {}", text(&out.stderr));
    }
}

/// `json.Codec<T>`'s five layout methods (`encodeInlineLeaves`,
/// `encodeCompactItems`, `encodeKeepVerbatim`,
/// `encodeInlineLeavesKeepVerbatim`, `encodeCompactItemsKeepVerbatim`) give
/// the exact same bytes as their corresponding `json.encode<T>(...)` call
/// forms through generic code, on sure and fallible types, with and without
/// `@wire(layout:)`, with `Raw.verbatim` (non-ASCII before it and
/// `encodeRaw<T>` holding one included), negative and zero indents, and
/// identical `JsonError` propagation.
#[test]
fn codec_layout_methods_match_encode_calls() {
    assert_eq!(
        run_with("codec-layout", include_str!("json_typed/codec_layout.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/codec_layout.out")
    );
}

/// `@wire(layout: compact | spaced)` on a struct or a field writes that
/// value on one line in that form, whatever the call's mode, and so
/// everything inside it that says nothing itself: a compact and a spaced
/// member in an indent call and under `inline_leaves`, a struct's own and a
/// field's layout (the field's wins), a nested type inheriting and one
/// setting its own, lists and maps of laid structs, a union member, a
/// `shape: array` pair, a json.Raw inside a laid member, the compact and
/// spaced calls, json.Codec<T>'s methods, one struct laid in one type and
/// not another, and a plan that reaches no value writing the call's own
/// bytes.
#[test]
fn layout_lays_a_member_out_on_one_line_over_the_calls_mode() {
    assert_eq!(
        run("encode-layout", include_str!("json_typed/encode_layout.lsc")),
        include_str!("json_typed/encode_layout.out")
    );
}

/// Every recorded release manifest comes back byte for byte from a copy of
/// the release tool's manifest structs with `@wire(layout: spaced)` on the
/// members its hand pass (`manifestText`) keeps on one line, encoded with
/// `indent: 2`: the hand pass's format, said by the types. A staged
/// manifest's `seed` stays on its line too.
#[test]
fn layout_writes_every_recorded_release_manifest_byte_for_byte() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // The recorded manifests stay out of the public copy, which the export
    // marks with .public-copy; here missing ones still fail the test.
    if root.join(".public-copy").exists() {
        eprintln!("skipped: the recorded release manifests are not in the public copy");
        return;
    }
    let releases = root.join("release-hashes/releases");
    let total = std::fs::read_dir(&releases)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".json"))
        .count();
    assert!(total > 3000, "{total} manifests");
    let dir = workspace("manifests", &[("main.lsc", include_str!("json_typed/manifests.lsc"))]);
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["run", "main.lsc", "--", releases.to_str().unwrap()])
        .output()
        .unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{}\n{stdout}", text(&out.stderr));
    assert!(stdout.ends_with(&format!("{total} of {total} manifests came back byte for byte\n")), "{stdout}");
    assert!(
        stdout.contains(
            "  \"seed\": {\"release\": \"lsc-1\", \"commit\": \"c1\", \"target\": \"x86_64-unknown-linux-gnu\", \"sha256\": \"cd\"}\n}\n"
        ),
        "{stdout}"
    );
}

/// `@extra` on a struct's field, a `Map<str, T>` or a `json.Raw`: encode
/// writes its entries as the struct's own members at the field's place (an
/// empty one nothing), a key a named member has (a union's tag too) and a
/// Raw that is no object failing the encode; decode reads every member no
/// field names into it, a member that is no `T` a problem at its path,
/// dropped with a warning under `@wire(items: lenient)`, and a second
/// member of one name refused.
#[test]
fn extra_writes_and_reads_the_members_no_field_names() {
    assert_eq!(
        run("model-extra", include_str!("json_typed/model_extra.lsc")),
        include_str!("json_typed/model_extra.out")
    );
}

/// A struct with an `@extra` field can fail to encode, on a key it names,
/// so its `json.encode` gives `str | JsonError`, as a "can't fail" type's
/// `str` would hide the failure.
#[test]
fn extra_makes_encode_fallible() {
    let source = "import lsc/json\n\nstruct P:\n  x: int\n  @extra\n  rest: Map<str, int>\n\nfn main[log]():\n  e = json.encode<P>(P(x: 1, rest: Map<str, int>()))\n  if e is str: log(e)\n";
    let dir = workspace("extra-fallible", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let sure = source.replace("e = json.encode<P>", "e: str = json.encode<P>");
    let dir = workspace("extra-fallible-str", &[("main.lsc", &sure)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "a str from an @extra struct's encode");
}

/// A route with `reply:` and `paged:` reads a bare reply and a page through
/// its either-codec (tests/compiler_lsc_codecs.rs reads its `decodeDoc`).
#[test]
fn a_paged_route_reads_its_reply_either_way() {
    assert_eq!(
        run("route-either", include_str!("json_typed/route_either.lsc")),
        include_str!("json_typed/route_either.out")
    );
}

/// A struct's decoder compares a member's key with a field's name by the
/// key's source bytes: an escaped key names its field, a key longer or
/// shorter than a name is another key, and the output is what it was when
/// each key was decoded to a string first (key_compare.out was written by
/// lsc before the change).
#[test]
fn a_key_compares_with_a_field_by_its_source_bytes() {
    assert_eq!(
        run("key-compare", include_str!("json_typed/key_compare.lsc")),
        include_str!("json_typed/key_compare.out")
    );
}

/// A repeated key, by the rule set on Nov
/// 26 2026: a struct that says `@wire(unknown: reject)` or `@wire(absent:
/// reject)` refuses any repeated key; any other refuses a repeated field it
/// names and reads no more of its object, and ignores a repeat of a key it
/// does not name; a `Map` and a `json.Raw` refuse every repeat.
#[test]
fn a_repeated_key_is_refused_by_the_struct_rule() {
    assert_eq!(
        run("duplicate-keys", include_str!("json_typed/duplicate_keys.lsc")),
        include_str!("json_typed/duplicate_keys.out")
    );
}

/// `@wire(repeats: reject)`: a repeated key anywhere in the struct's
/// object is refused, a member that names no field and the values under it
/// included, an escaped spelling counting as the same key, each repeat told
/// once; without the label only a repeat of a field is refused (NoteDB's
/// record codec, which keeps json.parseStrict's refusals).
#[test]
fn repeats_reject_refuses_any_repeated_key() {
    assert_eq!(
        run("repeats", include_str!("json_typed/repeats.lsc")),
        include_str!("json_typed/repeats.out")
    );
}

/// `json.encodeRaw<T>(value)`: encode's text as a `json.Raw` that carries
/// what the encoder proved, so a field that holds it is written with no
/// scan. A sure type gives `Raw` with its static depth bound; a type with
/// a float, or one that holds itself, gives `Raw | JsonError` by `Raw.of`.
/// Each gives encode's bytes, alone and as a member, and a 600-deep tree
/// is refused as encode refuses it.
#[test]
fn encode_raw_gives_a_proven_raw() {
    assert_eq!(
        run_with("encode-raw", include_str!("json_typed/encode_raw.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/encode_raw.out")
    );
}

/// `json.jcsRaw(doc, i)`: `json.jcs`'s text as a `json.Raw` that carries a
/// proof with the node's real depth, so a member that holds it is written
/// with no scan: the bytes of the hand splice and of `Raw.of`, written
/// where its depth fits near 512 and refused where it does not, with
/// `jcs`'s refusals unchanged.
#[test]
fn jcs_raw_gives_a_proven_raw() {
    assert_eq!(
        run_with("jcs-raw", include_str!("json_typed/jcs_raw.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/jcs_raw.out")
    );
}

/// `json.jsonRawWriter()`: a writer whose `finishRaw()` gives its text as a
/// `json.Raw` that carries a proof (one value, no key repeated, the
/// deepest its containers nested), so a member that holds it is written
/// with no scan: the bytes of the hand splice and of `Raw.of`, written
/// where its depth fits near 512 and refused where it does not; a key
/// written twice refused; `rawValue` of a proven `Raw` in both writers.
#[test]
fn writer_raw_gives_a_proven_raw() {
    assert_eq!(
        run_with("writer-raw", include_str!("json_typed/writer_raw.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/writer_raw.out")
    );
}

/// `json.Raw.verbatim(text)`: a member's bytes written as they came,
/// whitespace and repeated keys included; `spaced:` and `indent:` laying
/// them out; an `encodeRaw<T>` result holding one carrying no proof, so
/// `jsonRawWriter` refuses its repeat; a decode of the output refusing it;
/// and `Raw.verbatim`'s own refusals, with an offset and none of the text.
#[test]
fn raw_verbatim_keeps_its_bytes() {
    assert_eq!(
        run_with("raw-verbatim", include_str!("json_typed/raw_verbatim.lsc"), HAND_JSON_OFF),
        include_str!("json_typed/raw_verbatim.out")
    );
}

/// `json.decodeDoc<T>(doc, i)` reads node `i` of a `Doc` the caller parsed by
/// the decoder `json.decode<T>(text)` runs after it parses: the same value
/// and the same problems both ways, a nested node's paths and offsets from
/// the `Doc`'s root, and a `json.Codec<T>`'s `decodeDoc` the same.
#[test]
fn decode_doc_reads_a_parsed_document() {
    assert_eq!(
        run("decode-doc", include_str!("json_typed/decode_doc.lsc")),
        include_str!("json_typed/decode_doc.out")
    );
}

/// `spaced:` and `indent:` together, in either order, are a compile error,
/// not a pick; any other third argument gets the errors it had before.
#[test]
fn encode_takes_spaced_or_indent_not_both() {
    for (name, call) in
        [("indent-spaced", "indent: 2, spaced: true"), ("spaced-indent", "spaced: true, indent: 2")]
    {
        let source = format!(
            "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: 1), {call})!)\n  null\n"
        );
        let dir = workspace(&format!("encode-both-{name}"), &[("main.lsc", &source)]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success());
        assert!(
            text(&out.stderr).contains("takes `spaced:` or `indent:`, not both"),
            "{call}: {}",
            text(&out.stderr)
        );
    }
    let source = "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.JsonError:\n  log(json.encode<P>(P(x: 1), spaced: true, foo: 1)!)\n  null\n";
    let dir = workspace("encode-spaced-foo", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success());
    assert!(!text(&out.stderr).contains("not both"), "{}", text(&out.stderr));
}

/// A struct encoder writes a key's comma as a literal where it is known
/// and keeps `comma` only after a member that may be left out
/// (json_codec.lsc, `codecFieldWrites`): optional members first, between
/// and last, each present or left out, write the same bytes a hand writer
/// would, and they read back. Node holds to this in
/// tests/node_json_typed.rs.
#[test]
fn struct_encoders_place_each_comma_with_optional_members_anywhere() {
    assert_eq!(
        run("struct-commas", include_str!("json_typed/struct_commas.lsc")),
        include_str!("json_typed/struct_commas.out")
    );
}

/// `json.encode<T>` of a type
/// that can't fail gives `str`, used with no fallback, for a struct of
/// every kind that can't fail (strings, a Map, `T | null`, an omitted
/// member, Bytes, a Port, a case, a tagged union), `spaced:` and
/// `indent:`, a `Secret` sent and one left out, and a List; and its sure
/// encoders write exactly the fallible encoders' bytes (`json.codec<T>()`
/// keeps those): every line says `same`.
#[test]
fn a_sure_encode_gives_str_and_the_fallible_encoders_bytes() {
    let out = run("encode-sure", include_str!("json_typed/encode_sure.lsc"));
    assert_eq!(out, include_str!("json_typed/encode_sure.out"));
    assert!(!out.contains("differs"), "{out}");
}

/// `lsc expand --target wire` of `dir`'s main.lsc, with the codecs named
/// by type (`LSC_CODEC_NAMES` unset, the default) or by count
/// (`LSC_CODEC_NAMES=count`).
fn expand_codecs(dir: &Path, counted: bool) -> String {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).args(["expand", "main.lsc", "--target", "wire"]);
    if counted {
        command.env("LSC_CODEC_NAMES", "count");
    } else {
        command.env_remove("LSC_CODEC_NAMES");
    }
    let out = command.output().unwrap();
    assert!(out.status.success(), "counted {counted}: {}", text(&out.stderr));
    text(&out.stdout)
}

/// Whether `id`, the part of a codec name after `typedEncode`,
/// `typedEncodeSure` or `TypedJson`, is a type's id by type, `H` and 16
/// lowercase hex digits.
fn by_type_id(id: &str) -> bool {
    id.strip_prefix('H')
        .is_some_and(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// Whether `id` is a type's id by count, digits alone.
fn by_count_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

/// Codec size: a type that can't fail has one
/// encode body, its sure one. A `json.codec<T>()` of it encodes with that
/// body too (its entry keeps `str | JsonError`), so neither it nor a type
/// under it that only it holds has a `typedEncode{n}`; only a route's
/// request body calls a thin form of the sure one. A type that can fail,
/// and every type it holds, keeps its own body. So no type has two encode
/// bodies, apart from a scalar's one-line one, and the codec writes the
/// sure encoder's bytes. By type every body is `typedEncodeH<hex>` and
/// none is counted; under `LSC_CODEC_NAMES=count` every one is
/// `typedEncode<digits>` and none is by type.
#[test]
fn a_type_that_cant_fail_has_one_encode_body() {
    let source = "import lsc/json\n\nstruct Item:\n  name: str\n  tags: List<str>\n  count: int\n\nstruct Part:\n  label: str\n  sizes: List<int>\n\nstruct Doc:\n  parts: List<Part>\n  ratio: float64\n\nfn main[log]() -> null | json.JsonError:\n  item = Item(name: \"a\", tags: [\"x\", \"y\"], count: 2)\n  codec = json.codec<Item>()\n  log(json.encode<Item>(item))\n  log(codec.encode(item)!)\n  doc = Doc(parts: [Part(label: \"p\", sizes: [1, 2])], ratio: 0.5)\n  log(json.encode<Doc>(doc)!)\n  null\n";
    let item = "{\"name\":\"a\",\"tags\":[\"x\",\"y\"],\"count\":2}";
    assert_eq!(
        run("one_encode_body", source),
        format!("{item}\n{item}\n{{\"parts\":[{{\"label\":\"p\",\"sizes\":[1,2]}}],\"ratio\":0.5}}\n")
    );
    let dir = workspace("one_encode_body_codecs", &[("main.lsc", source)]);
    for counted in [false, true] {
        let codecs = expand_codecs(&dir, counted);
        let own: fn(&str) -> bool = if counted { by_count_id } else { by_type_id };
        let other: fn(&str) -> bool = if counted { by_type_id } else { by_count_id };
        // Each function's lines, by name.
        let mut bodies: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        let mut current: Option<String> = None;
        for line in codecs.lines() {
            if let Some(rest) = line.strip_prefix("fn ") {
                let name = rest.split('(').next().unwrap().to_string();
                bodies.insert(name.clone(), Vec::new());
                current = Some(name);
            } else if line.is_empty() {
                current = None;
            } else if let Some(name) = &current {
                bodies.get_mut(name).unwrap().push(line.to_string());
            }
        }
        // No body or sure body named the other way.
        for name in bodies.keys() {
            let id = name.strip_prefix("typedEncodeSure").or_else(|| name.strip_prefix("typedEncode"));
            assert!(!id.is_some_and(other), "counted {counted}: `{name}` is named the other way:\n{codecs}");
        }
        // No route here, so no thin form: by type no `typedEncodeThin`, and
        // by count no `typedEncode{n}` that only calls `typedEncodeSure{n}`.
        let thin_name = |n: &str| {
            if counted { format!("typedEncode{n}") } else { format!("typedEncodeThin{n}") }
        };
        for name in bodies.keys() {
            let Some(n) = name.strip_prefix("typedEncodeSure") else { continue };
            assert!(own(n), "counted {counted}: `{name}`:\n{codecs}");
            let thin = bodies.get(&thin_name(n)).is_some_and(|b| {
                b.iter().any(|l| l.trim() == format!("typedEncodeSure{n}(mut sure, value)"))
            });
            assert!(!thin, "counted {counted}: a thin form of `{name}` with no route:\n{codecs}");
            let Some(body) = bodies.get(&format!("typedEncode{n}")) else { continue };
            assert!(
                body.len() <= 1,
                "counted {counted}: typedEncode{n} and typedEncodeSure{n} are both whole bodies:\n{codecs}"
            );
        }
        assert!(
            counted || !codecs.contains("typedEncodeThin"),
            "a thin form by type with no route:\n{codecs}"
        );
        // Item's two entries, `json.encode`'s and its codec's, both write
        // with its sure encoder.
        assert_eq!(codecs.matches("mut out = typedSureOut()").count(), 2, "counted {counted}:\n{codecs}");
        // Doc can fail: it and each type it holds keep a body against a TypedOut.
        let whole = bodies.iter().filter(|(k, v)| {
            k.strip_prefix("typedEncode").is_some_and(own) && v.iter().any(|l| l.contains("out.depth"))
        });
        assert_eq!(whole.count(), 4, "counted {counted}: Doc, List<Part>, Part and List<int>:\n{codecs}");
    }
}

/// Codec size: a route's request body of a type that can't fail
/// goes through the thin form of `typedEncodeSure{n}`,
/// in both body forms (the whole struct, and the one whose path holds a
/// member), and writes `json.encode<T>`'s text, less the members its
/// path holds; a union that can fail keeps a `TypedOut` encoder for a
/// type only its other member holds (tests/json_typed/route_body.lsc).
/// By type the thin form is `typedEncodeThin{n}`, a name apart from the
/// full body's `typedEncode{n}`; under `LSC_CODEC_NAMES=count` it is
/// `typedEncode{n}`, as before.
#[test]
fn a_route_body_of_a_sure_type_is_the_thin_form() {
    let source = include_str!("json_typed/route_body.lsc");
    assert_eq!(run("route-body", source), include_str!("json_typed/route_body.out"));
    let dir = workspace("route_body_codecs", &[("main.lsc", source)]);
    for counted in [false, true] {
        let codecs = expand_codecs(&dir, counted);
        let named = |ty: &str| -> String {
            let line = codecs
                .lines()
                .find(|l| l.starts_with("// type TypedJson") && l.ends_with(&format!(" = {ty}")))
                .unwrap_or_else(|| panic!("counted {counted}: no alias for {ty}:\n{codecs}"));
            let n = line["// type TypedJson".len()..].split(' ').next().unwrap().to_string();
            let own = if counted { by_count_id(&n) } else { by_type_id(&n) };
            assert!(own, "counted {counted}: {ty} is `TypedJson{n}`");
            n
        };
        // The function `head` opens, to its blank line.
        fn block_of<'a>(codecs: &'a str, head: &str) -> Option<&'a str> {
            let start = codecs.find(head)?;
            Some(codecs[start..].split("\n\n").next().unwrap())
        }
        for ty in ["AckAsk", "PostAsk"] {
            let n = named(ty);
            let call = format!("typedEncodeSure{n}(mut sure, value)");
            let thin = if counted { format!("typedEncode{n}") } else { format!("typedEncodeThin{n}") };
            let block = block_of(&codecs, &format!("fn {thin}(mut out: TypedOut,"))
                .unwrap_or_else(|| panic!("counted {counted}: {ty}: no {thin}:\n{codecs}"));
            assert!(block.contains(&call), "counted {counted}: {ty}: {thin} is not the thin form:\n{block}");
            if !counted {
                // The full body's name is never the thin form's.
                if let Some(full) = block_of(&codecs, &format!("fn typedEncode{n}(")) {
                    assert!(!full.contains(&call), "{ty}: typedEncode{n} is the thin form:\n{full}");
                }
            }
        }
        assert!(
            counted != codecs.contains("typedEncodeThin"),
            "counted {counted}: `typedEncodeThin` named the wrong way:\n{codecs}"
        );
        let tags = named("List<str>");
        assert!(
            codecs.contains(&format!("fn typedEncode{tags}(mut out: TypedOut,")),
            "counted {counted}: List<str>, held by the union's sure member, has no TypedOut encoder:\n{codecs}"
        );
    }
}

/// Codec size: the routes of one struct whose decoders are the same
/// text share one function (three POST routes of one body struct; a DELETE
/// and a POST that fill the same path field), and two POST routes that
/// differ by a path field keep one each; every route still reads as its
/// own (tests/json_typed/route_shared.lsc).
#[test]
fn routes_with_the_same_decoder_share_one_function() {
    let source = include_str!("json_typed/route_shared.lsc");
    assert_eq!(run("route-shared", source), include_str!("json_typed/route_shared.out"));
    let dir = workspace("route_shared_codecs", &[("main.lsc", source)]);
    let out = lsc(&dir, &["expand", "main.lsc", "--target", "wire"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let codecs = text(&out.stdout);
    let arm = |name: &str| -> String {
        let line = codecs
            .lines()
            .find(|l| l.contains(&format!("if name == \"{name}\": return ")))
            .unwrap_or_else(|| panic!("no arm for {name}:\n{codecs}"));
        line.split("return ").nth(1).unwrap().split('(').next().unwrap().to_string()
    };
    let one = arm("Same.one");
    assert_eq!(arm("Same.two"), one, "{codecs}");
    assert_eq!(arm("Same.three"), one, "{codecs}");
    assert_eq!(arm("Dropped.drop"), arm("Dropped.post"), "{codecs}");
    assert_ne!(arm("Paths.keyed"), arm("Paths.plain"), "{codecs}");
    // The routes' functions, `typedRoutes{n}m{m}r{r}`: Same's one, Dropped'
    // one and Paths' two.
    let functions = codecs
        .lines()
        .filter(|l| l.starts_with("fn typedRoutes") && l.split('(').next().unwrap().contains('m'))
        .count();
    assert_eq!(functions, 4, "{codecs}");
}

/// Each kind that can fail
/// keeps `str | JsonError`, so returning it as `str` is refused: a
/// `float64`, a `float32`, a `json.Raw`, a `@check`, and a type that holds
/// itself; and a `json.codec<T>()`'s `encode` of a type that can't fail
/// keeps its error too.
#[test]
fn each_kind_that_can_fail_keeps_its_error() {
    let cases = [
        ("float64", "struct V:\n  x: float64\n", "json.encode<V>(v)"),
        ("float32", "struct V:\n  x: float32\n", "json.encode<V>(v)"),
        ("raw", "struct V:\n  x: json.Raw\n", "json.encode<V>(v)"),
        (
            "check",
            "fn isPos(n: int) -> bool:\n  n > 0\n\nstruct V:\n  @check(isPos, \"a positive int\")\n  x: int\n",
            "json.encode<V>(v)",
        ),
        ("recursive", "struct V:\n  kids: List<V>\n", "json.encode<V>(v)"),
        ("codec", "struct V:\n  x: int\n", "json.codec<V>().encode(v)"),
    ];
    for (name, decl, call) in cases {
        let source =
            format!("import lsc/json\n\n{decl}\nfn text(v: V) -> str:\n  {call}\n\nfn main():\n  pass\n");
        let dir = workspace(&format!("encode-fallible-{name}"), &[("main.lsc", &source)]);
        let out = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
        assert!(!out.status.success(), "{name}: built as `str`\n{source}");
        assert!(text(&out.stderr).contains("JsonError"), "{name}: {}", text(&out.stderr));
    }
}

/// A `!`, a `catch`, an `is
/// json.JsonError` and an `is not json.JsonError` on a sure
/// `json.encode<T>`, the call or a name bound to it, are the check's
/// errors (the bridge of phases 1 to 3 is gone): `lsc check` refuses the
/// program with `lsc fix`'s help, and a run refuses it too; `lsc
/// fix` takes each out, after which the program checks with no warning and
/// prints what the bridge's build printed.
#[test]
fn a_dead_check_on_a_sure_encode_is_an_error_and_lsc_fix_takes_it_out() {
    let source = include_str!("json_typed/encode_bridge.lsc");
    let dir = workspace("encode-bridge", &[("main.lsc", source)]);
    let refused = lsc(&dir, &["run", "--no-fix", "main.lsc"]);
    assert!(!refused.status.success(), "ran: {}", text(&refused.stdout));
    let checked = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(!checked.status.success(), "checked");
    let stderr = text(&checked.stderr);
    // The check reports the first error it meets; each of the four is one.
    assert!(stderr.contains("error: nothing to bubble"), "{stderr}");
    assert!(stderr.contains("`lsc fix <file>` makes this edit"), "{stderr}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}", text(&fix.stderr));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    for gone in ["))!", "catch \"fallback\"", "if t is json.JsonError", "if t is not json.JsonError"] {
        assert!(!fixed.contains(gone), "{gone} left:\n{fixed}");
    }
    let after = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(after.status.success(), "{}", text(&after.stderr));
    assert_eq!(text(&after.stderr), "", "after lsc fix");
    let again = lsc(&dir, &["run", "--no-fix", "main.lsc"]);
    assert_eq!(
        text(&again.stdout),
        "{\"x\":1,\"name\":\"bang\"}\n{\"x\":2,\"name\":\"catch\"}\n{\"x\":3,\"name\":\"is\"}\n{\"x\": 4, \"name\": \"is not\"}\n"
    );
}

/// A test file for `lib.lsc`'s `frame`.
const HAND_FRAME_TEST: &str = "error struct FrameCheck:\n  message: str\n\nfn framed() -> null | FrameCheck:\n  if frame(\"a\") == \"{\\\"name\\\":a}\": return null\n  FrameCheck(message: \"frame\")\n\ndescribe \"frame\":\n  it \"frames\":\n    framed()!\n";

/// `lsc <args>` in `dir` with `LSC_HAND_JSON` set to `switch`.
fn hand_command(dir: &Path, args: &[&str], switch: &str) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("LSC_HAND_JSON", switch)
        // hand-json's counts alone: flag-catch, on by default, would add its
        // own lines to a `--site-counts` file.
        .env("LSC_FLAG_CATCH", "off")
        .args(args)
        .output()
        .unwrap()
}

/// The error
/// stops `lsc run`, `lsc build` and `lsc test` as it stops `lsc check`,
/// with the same line, and the switch turns it off in each.
#[test]
fn hand_built_json_stops_run_build_and_test() {
    let source = hand_program(HAND_SITE);
    let dir = hand_workspace("hand_cover", &[("main.lsc", &source)]);
    let tests_dir = workspace(
        "hand_cover_test",
        &[
            ("lib.lsc", "pub fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n"),
            ("lib.test.lsc", HAND_FRAME_TEST),
        ],
    );
    let line = "main.lsc:11:10: error: ";
    for args in [vec!["run", "main.lsc"], vec!["build", "main.lsc", "-o", "out"], vec!["check", "main.lsc"]] {
        let on = hand_command(&dir, &args, "on");
        assert!(!on.status.success(), "{args:?}: {}", text(&on.stderr));
        assert_eq!(hand_errors(&on), vec![format!("{line}{HAND_PROTO}")], "{args:?}: {}", text(&on.stderr));
        let off = hand_command(&dir, &args, "off");
        assert!(off.status.success(), "{args:?} off: {}", text(&off.stderr));
    }
    let on = hand_command(&tests_dir, &["test", "."], "on");
    assert!(!on.status.success(), "test: {}{}", text(&on.stdout), text(&on.stderr));
    let said = format!("{}{}", text(&on.stdout), text(&on.stderr));
    assert!(said.contains("lib.lsc:2:3: error: hand-json: lib.lsc has 1 sites"), "{said}");
    let off = hand_command(&tests_dir, &["test", "."], "off");
    assert!(off.status.success(), "test off: {}{}", text(&off.stdout), text(&off.stderr));
}

/// A program `lsc test` kept in the run cache with the check off is not
/// taken by a test the check stops: the baseline checks run before the
/// entry's hit, as `lsc run`'s do (compiler/lsc/tester.lsc,
/// `testLoadPhase`). The cache key holds neither LSC_HAND_JSON nor the
/// baseline file, and since keys are shared across folders a
/// kept pass reached the next run's check-on test on main (Nov 27 2026).
#[test]
fn a_test_kept_with_the_check_off_is_not_taken_with_it_on() {
    let dir = workspace(
        "hand_test_kept",
        &[
            ("lib.lsc", "pub fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n"),
            ("lib.test.lsc", HAND_FRAME_TEST),
        ],
    );
    // A cache home of its own, so the run cache is on whatever the host's
    // home allows, and the kept pass is this test's.
    let cached = |switch: &str| {
        Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .env("LSC_HAND_JSON", switch)
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .args(["test", "."])
            .output()
            .unwrap()
    };
    let off = cached("off");
    assert!(off.status.success(), "test off: {}{}", text(&off.stdout), text(&off.stderr));
    let again = cached("off");
    let kept = text(&again.stdout);
    assert!(
        again.status.success() && !kept.contains("built in"),
        "the second run off takes the kept program: {kept}"
    );
    let on = cached("on");
    let said = format!("{}{}", text(&on.stdout), text(&on.stderr));
    assert!(!on.status.success(), "test on, after a kept pass: {said}");
    assert!(said.contains("lib.lsc:2:3: error: hand-json"), "{said}");
}

/// `--baselines` is a flag of `run`, `build` and `test`, and `--site-counts`
/// of `run` and `build` (`lsc test` refuses it: each test program would
/// overwrite the file). The given file has a name the walk never finds, so
/// each run without the flag fails and each with it passes: the flag reaches
/// the build and check children, a relative path too. `--site-counts` writes
/// the count instead of judging.
#[test]
fn run_build_and_test_take_baselines_and_run_and_build_site_counts() {
    let source = hand_program(HAND_SITE);
    let dir = hand_workspace("hand_cover_flags", &[("main.lsc", &source)]);
    std::fs::write(dir.join("given-baselines.txt"), "hand-json main.lsc 1\n").unwrap();
    let base = dir.join("given-baselines.txt");
    let base = base.to_str().unwrap();
    for args in [vec!["run", "main.lsc"], vec!["build", "main.lsc", "-o", "out"]] {
        let out = hand_command(&dir, &args, "on");
        assert!(!out.status.success(), "{args:?} without the flag: {}", text(&out.stderr));
    }
    for args in [
        vec!["run", "--baselines", base, "main.lsc"],
        vec!["run", "--baselines", "given-baselines.txt", "main.lsc"],
        vec!["build", "--baselines", base, "main.lsc", "-o", "out"],
        vec!["build", "--baselines", "given-baselines.txt", "main.lsc", "-o", "out"],
    ] {
        let out = hand_command(&dir, &args, "on");
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
    }
    let counts = dir.join("counts.txt");
    let counts = counts.to_str().unwrap();
    for args in [
        vec!["run", "--site-counts", counts, "main.lsc"],
        vec!["build", "--site-counts", counts, "main.lsc", "-o", "out"],
    ] {
        let _ = std::fs::remove_file(counts);
        let out = hand_command(&dir, &args, "on");
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
        let written = std::fs::read_to_string(counts).unwrap_or_else(|e| {
            format!("no file: {e}; stdout {} stderr {}", text(&out.stdout), text(&out.stderr))
        });
        assert_eq!(written, "hand-json main.lsc 1\nhand-json proto/proto.lsc 0\n", "{args:?}");
    }
    let tests_dir = workspace(
        "hand_cover_test_flags",
        &[
            ("lib.lsc", "pub fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n"),
            ("lib.test.lsc", HAND_FRAME_TEST),
            ("given-baselines.txt", "hand-json lib.lsc 1\n"),
        ],
    );
    let without = hand_command(&tests_dir, &["test", "."], "on");
    assert!(!without.status.success(), "test without the flag");
    let unreadable = hand_command(&tests_dir, &["test", "--baselines", "nowhere.txt", "."], "on");
    assert!(!unreadable.status.success(), "an unreadable --baselines path is an error");
    let given = hand_command(&tests_dir, &["test", "--baselines", "given-baselines.txt", "."], "on");
    assert!(given.status.success(), "test --baselines: {}{}", text(&given.stdout), text(&given.stderr));
    let refused = hand_command(&tests_dir, &["test", "--site-counts", "c.txt", "."], "on");
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("`--site-counts` is for `lsc check`"),
        "{}",
        text(&refused.stderr)
    );
    // Node `run` hands both flags to its build child too.
    if Command::new("node").arg("--version").output().is_ok() {
        let out = hand_command(
            &dir,
            &["run", "--target", "node", "--baselines", "given-baselines.txt", "main.lsc"],
            "on",
        );
        assert!(out.status.success(), "node run --baselines: {}", text(&out.stderr));
        let _ = std::fs::remove_file(counts);
        let out = hand_command(&dir, &["run", "--target", "node", "--site-counts", counts, "main.lsc"], "on");
        assert!(out.status.success(), "node run --site-counts: {}", text(&out.stderr));
        assert_eq!(
            std::fs::read_to_string(counts).unwrap(),
            "hand-json main.lsc 1\nhand-json proto/proto.lsc 0\n"
        );
    }
    // Off, `--site-counts` still writes its (empty) file.
    let _ = std::fs::remove_file(counts);
    let out = hand_command(&dir, &["build", "--site-counts", counts, "main.lsc", "-o", "out"], "off");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(counts).unwrap(), "");
}

/// `--baselines` names the file of the checkout that holds its folder: a
/// module of another checkout (a `--dep`) is judged by that checkout's own
/// lsc-baselines.txt, not by the given file.
#[test]
fn a_baselines_file_does_not_judge_another_checkouts_module() {
    let base = std::env::temp_dir().join(format!("hand_json_dep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for dir in ["app/.git", "lib/.git"] {
        std::fs::create_dir_all(base.join(dir)).unwrap();
    }
    std::fs::write(
        base.join("app/main.lsc"),
        "import frames\n\nfn main[log]():\n  log(frames.frame(\"a\"))\n",
    )
    .unwrap();
    std::fs::create_dir_all(base.join("lib/frames")).unwrap();
    std::fs::write(
        base.join("lib/frames/frames.lsc"),
        "pub fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n",
    )
    .unwrap();
    std::fs::write(base.join("lib/lsc-baselines.txt"), "hand-json frames/frames.lsc 1\n").unwrap();
    std::fs::write(base.join("app/given-baselines.txt"), "# no sites of the app's own\n").unwrap();
    let app = base.join("app");
    let args = ["check", "--dep", "frames=../lib/frames", "--baselines", "given-baselines.txt", "main.lsc"];
    let out = hand_command(&app, &args, "on");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("hand-json"), "{}", text(&out.stderr));
    // The dependency's count is the dependency's: lower it and the site is
    // off its line, a warning for the app that imports it and an error of
    // the dependency's own check.
    std::fs::write(base.join("lib/lsc-baselines.txt"), "hand-json frames/frames.lsc 0\n").unwrap();
    let low = hand_command(&app, &args, "on");
    assert!(low.status.success(), "{}", text(&low.stderr));
    assert!(
        text(&low.stderr).contains("frames.lsc:2:3: warning: hand-json: frames/frames.lsc has 1 sites"),
        "{}",
        text(&low.stderr)
    );
    let own = hand_command(&base.join("lib"), &["check", "--lib", "frames"], "on");
    assert!(!own.status.success(), "{}", text(&own.stderr));
    assert!(
        text(&own.stderr).contains("frames.lsc:2:3: error: hand-json: frames/frames.lsc has 1 sites"),
        "{}",
        text(&own.stderr)
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// The facts a check keeps per module (compiler/lsc/hand_json_facts.lsc):
/// a second check reads them, gives the same errors, and an edit to the text
/// is scanned again.
#[test]
fn hand_json_facts_are_kept_and_follow_the_text() {
    let source = hand_program(HAND_SITE);
    let dir = hand_workspace("hand_facts", &[("main.lsc", &source)]);
    let cache = dir.join("cache");
    let run = |file: &str| {
        Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .env("LSC_HAND_JSON", "on")
            .env("XDG_CACHE_HOME", &cache)
            .args(["check", file])
            .output()
            .unwrap()
    };
    let cold = run("main.lsc");
    let warm = run("main.lsc");
    assert_eq!(hand_errors(&cold), vec![format!("main.lsc:11:10: error: {HAND_PROTO}")]);
    assert_eq!(hand_errors(&warm), hand_errors(&cold), "{}", text(&warm.stderr));
    let folder = cache.join("lsc/hand-json");
    assert!(folder.is_dir(), "no facts file was written");
    // The warm check reads the kept entry: move its site in the file, and the
    // error moves with it, which a re-scan of the text would not do.
    let file = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
    let kept = std::fs::read_to_string(&file).unwrap();
    assert!(kept.contains("\nS 11 10 "), "{kept}");
    std::fs::write(&file, kept.replace("\nS 11 10 ", "\nS 11 11 ")).unwrap();
    let planted = run("main.lsc");
    assert_eq!(hand_errors(&planted), vec![format!("main.lsc:11:11: error: {HAND_PROTO}")]);
    // A file that does not read is a miss: the text is scanned again.
    std::fs::write(&file, "garbage\n").unwrap();
    assert_eq!(hand_errors(&run("main.lsc")), hand_errors(&cold));
    // An edit moves the site; the kept fact of the old text is not read.
    std::fs::write(dir.join("main.lsc"), hand_program(&format!("\n{HAND_SITE}"))).unwrap();
    let moved = run("main.lsc");
    assert_eq!(hand_errors(&moved), vec![format!("main.lsc:12:10: error: {HAND_PROTO}")]);
}

/// A checkout (a `.git`) with no lsc-baselines.txt and a site: the error is
/// followed by one line that says where the file goes and how to write it.
#[test]
fn a_checkout_with_no_baseline_file_points_at_how_to_write_one() {
    let dir = hand_workspace("hand_pointer", &[("main.lsc", &hand_program(HAND_SITE))]);
    let out = hand_check(&dir, "main.lsc");
    let said = text(&out.stderr);
    assert_eq!(said.matches("help: no lsc-baselines.txt in ").count(), 1, "{said}");
    assert!(said.contains("; run `lsc fix --write-baseline hand-json --initial` there"), "{said}");
    std::fs::write(dir.join("lsc-baselines.txt"), "# none yet\n").unwrap();
    assert!(!text(&hand_check(&dir, "main.lsc").stderr).contains("help: no lsc-baselines.txt"));
}

/// The kept program of a `lsc run` holds no error: with the switch off a run
/// keeps one, and the same run with it on is still stopped (`runTool`'s gate before `runHitFor` and `builtEntry`).
/// `lsc build` of a node target and of several sources is stopped too.
#[test]
fn a_kept_program_and_the_node_and_several_source_builds_are_stopped() {
    let source = hand_program(HAND_SITE);
    let dir = hand_workspace("hand_kept", &[("main.lsc", &source)]);
    let cache = dir.join("cache");
    let with = |switch: &str, args: &[&str]| {
        Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .env("LSC_HAND_JSON", switch)
            .env("XDG_CACHE_HOME", &cache)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(with("off", &["run", "main.lsc"]).status.success());
    assert!(with("off", &["run", "main.lsc"]).status.success());
    let on = with("on", &["run", "main.lsc"]);
    assert!(!on.status.success(), "{}", text(&on.stderr));
    assert_eq!(hand_errors(&on), vec![format!("main.lsc:11:10: error: {HAND_PROTO}")]);
    // `build --target node`, and several sources.
    let node = with("on", &["build", "--target", "node", "--main", "main.lsc", "-o", "out"]);
    assert!(!node.status.success(), "{}", text(&node.stderr));
    assert_eq!(hand_errors(&node), vec![format!("main.lsc:11:10: error: {HAND_PROTO}")]);
    let two = hand_workspace(
        "hand_two",
        &[
            ("a.lsc", "fn main[log]():\n  log(other())\n"),
            ("b.lsc", "fn other() -> str:\n  \"{\\\"id\\\":\" + \"1\" + \"}\"\n"),
        ],
    );
    // Node `run` and `test` (where node is installed): the kept-program path
    // and the node build child gate too.
    if Command::new("node").arg("--version").output().is_ok() {
        let node_run = with("on", &["run", "--target", "node", "main.lsc"]);
        assert!(!node_run.status.success(), "{}", text(&node_run.stderr));
        assert_eq!(hand_errors(&node_run), vec![format!("main.lsc:11:10: error: {HAND_PROTO}")]);
        assert!(with("off", &["run", "--target", "node", "main.lsc"]).status.success());
        let tests_dir = workspace(
            "hand_node_test",
            &[
                ("lib.lsc", "pub fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n"),
                ("lib.test.lsc", HAND_FRAME_TEST),
            ],
        );
        let on = hand_command(&tests_dir, &["test", "--target", "node", "."], "on");
        assert!(!on.status.success(), "{}{}", text(&on.stdout), text(&on.stderr));
        assert!(hand_command(&tests_dir, &["test", "--target", "node", "."], "off").status.success());
    }
    let several = hand_command(&two, &["build", "a.lsc", "b.lsc", "-o", "out"], "on");
    assert!(!several.status.success(), "{}", text(&several.stderr));
    assert!(
        text(&several.stderr).contains("b.lsc:2:3: error: hand-json: b.lsc has 1 sites"),
        "{}",
        text(&several.stderr)
    );
    assert!(hand_command(&two, &["build", "a.lsc", "b.lsc", "-o", "out"], "off").status.success());
}

/// `--baselines` in `lsc fix --write-baseline`: the given file's folder is the
/// root wherever the command runs. Counts are judged against the given file
/// from the parent folder, and a path outside the folder is refused, leaving
/// the file as it was (a write would drop its lines).
#[test]
fn fix_write_baseline_takes_its_root_from_the_given_baselines_file() {
    let bare = std::env::temp_dir().join(format!("hand_json_fix_explicit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&bare);
    let two = hand_program(&format!("{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""));
    for dir in ["ci", "other"] {
        std::fs::create_dir_all(bare.join(dir).join("proto")).unwrap();
        std::fs::write(bare.join(dir).join("main.lsc"), &two).unwrap();
        std::fs::write(bare.join(dir).join("proto/proto.lsc"), HAND_LIB).unwrap();
    }
    let given = bare.join("ci/lsc-baselines.txt");
    std::fs::write(&given, "hand-json main.lsc 2\n").unwrap();
    std::fs::write(bare.join("counts.txt"), "hand-json main.lsc 2\n").unwrap();
    let fix = |args: &[&str]| {
        Command::new(lsc_test_compiler::path())
            .current_dir(&bare)
            .env("LSC_HAND_JSON", "on")
            .args(["fix", "--write-baseline"])
            .args(args)
            .output()
            .unwrap()
    };
    let counts = ["--check", "--counts", "counts.txt", "--baselines", "ci/lsc-baselines.txt"];
    let ok = fix(&counts);
    assert!(ok.status.success(), "{}", text(&ok.stderr));
    std::fs::write(&given, "hand-json main.lsc 1\n").unwrap();
    let over = fix(&counts);
    assert!(!over.status.success());
    assert!(
        text(&over.stderr).contains("main.lsc has 2 sites; lsc-baselines.txt allows 1"),
        "{}",
        text(&over.stderr)
    );
    // A path outside the given file's folder is refused, and the file is kept.
    let refused = fix(&["hand-json", "--baselines", "ci/lsc-baselines.txt", "other"]);
    assert!(!refused.status.success(), "{}", text(&refused.stderr));
    assert!(
        text(&refused.stderr).contains("outside the folder of the given lsc-baselines.txt"),
        "{}",
        text(&refused.stderr)
    );
    let refused_check = fix(&["hand-json", "--check", "--baselines", "ci/lsc-baselines.txt", "other"]);
    assert!(!refused_check.status.success());
    assert_eq!(std::fs::read_to_string(&given).unwrap(), "hand-json main.lsc 1\n");
    // A path under the folder is taken, not refused; the file stays as it was (a write only lowers, and the count is already below the sites), and the write names main.lsc over its line and fails, as the check does.
    let kept = fix(&["hand-json", "--baselines", "ci/lsc-baselines.txt", "ci"]);
    assert!(
        !kept.status.success()
            && text(&kept.stderr).contains("hand-json main.lsc: has 2 sites; lsc-baselines.txt allows 1"),
        "{}",
        text(&kept.stderr)
    );
    assert_eq!(std::fs::read_to_string(&given).unwrap(), "hand-json main.lsc 1\n");
    let _ = std::fs::remove_dir_all(&bare);
}

/// A module of several files takes its `@prefer`s from its files' facts, with
/// no second scan of their joined text: a site in one file that calls a
/// `@prefer` function of another file of the folder names its replacement.
#[test]
fn a_prefer_in_another_file_of_the_same_module_names_its_replacement() {
    let helper = "@prefer(\"folder.encode<T> (a @wire struct)\", rule: \"hand-json\")\npub fn frame(s: str) -> str:\n  \"[\" + s + \"]\"\n";
    let main =
        "fn main[log]():\n  name = \"n\"\n  body = \"{\\\"name\\\":\" + frame(name) + \"}\"\n  log(body)\n";
    let dir = workspace("hand_same_module", &[("main.lsc", main), ("helper.lsc", helper)]);
    let cache = dir.join("cache");
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .env("LSC_HAND_JSON", "on")
        .env("XDG_CACHE_HOME", &cache)
        .args(["check", "."])
        .output()
        .unwrap();
    assert!(!out.status.success(), "{}", text(&out.stderr));
    let errors = hand_errors(&out);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("use folder.encode<T> (a @wire struct)"), "{errors:?}");
    // One fact for each file, and none for the module's joined text: the
    // module is not scanned a second time.
    let folder = cache.join("lsc/hand-json");
    let file = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
    let kept = std::fs::read_to_string(&file).unwrap();
    assert_eq!(kept.lines().filter(|l| l.starts_with("F ")).count(), 2, "{kept}");
}

/// `lsc fix --write-baseline --check --counts` takes one count for a file that
/// two counts files both name (a library two programs load).
#[test]
fn counts_files_that_name_one_file_count_it_once() {
    let two = hand_program(&format!("{HAND_SITE}\n  other = \"{{\\\"b\\\":\" + name + \"}}\""));
    let dir = hand_workspace(
        "hand_counts_twice",
        &[
            ("main.lsc", &two),
            ("lsc-baselines.txt", "hand-json main.lsc 2\n"),
            ("a.txt", "hand-json main.lsc 2\n"),
            ("b.txt", "hand-json main.lsc 2\n"),
        ],
    );
    let out = hand_command(&dir, &["fix", "--write-baseline", "--check", "--counts", "a.txt", "b.txt"], "on");
    assert!(out.status.success(), "{}", text(&out.stderr));
}

/// A page build's named libraries are the program's own, and a module one
/// of them imports is not: a page whose library `p2` imports `frames`,
/// off its line, builds with one warning naming it; so does a `--target
/// dom --callable` build of a source that imports it.
#[test]
fn a_page_or_callable_build_warns_of_an_imported_file_off_its_line() {
    let frames = "pub fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n";
    let callable = format!(
        "import frames\n\n{}\nfn framed(name: str) -> str:\n  frames.frame(name)\n",
        include_str!("callable_target/counter.dom.lsc")
    );
    let dir = workspace(
        "hand_page_import",
        &[
            ("p1/p1.lsc", "pub fn one() -> int:\n  1\n"),
            ("p2/p2.lsc", "import frames\n\npub fn two(name: str) -> str:\n  frames.frame(name)\n"),
            ("p2/frames/frames.lsc", frames),
            ("c/counter.dom.lsc", &callable),
            ("c/frames/frames.lsc", frames),
            ("lsc-baselines.txt", ""),
        ],
    );
    let builds: [(&str, Vec<&str>, &str); 3] = [
        ("js page", vec!["build", "--target", "js", "--page", "out", "p1", "p2"], "p2/frames/frames.lsc"),
        ("node page", vec!["build", "--target", "node", "--page", "out", "p1", "p2"], "p2/frames/frames.lsc"),
        (
            "callable",
            vec!["build", "--target", "dom", "--callable", "c/counter.dom.lsc", "-o", "obs"],
            "c/frames/frames.lsc",
        ),
    ];
    for (what, args, file) in builds {
        let out = hand_command(&dir, &args, "on");
        let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
        assert!(out.status.success(), "{what}: {said}");
        let warned = hand_warnings(&out);
        assert!(
            warned.len() == 1
                && warned[0].starts_with(&format!("{file}:2:3: warning: hand-json: {file} has 1 sites")),
            "{what}: {said}"
        );
    }
}

/// A `--target dom` page whose `main` holds a hand-built site (line 3).
const HAND_PAGE: &str =
    "fn main[dom]():\n  name = \"n\"\n  body = \"{\\\"name\\\":\" + name + \"}\"\n  dom.writeText(body)\n";

/// The callable fixture with a hand-built site in a helper function.
fn hand_callable() -> String {
    format!(
        "{}\nfn framed(name: str) -> str:\n  \"{{\\\"name\\\":\" + name + \"}}\"\n",
        include_str!("callable_target/counter.dom.lsc")
    )
}

/// Departure 1 of the dom page design: the page and callable builds of
/// `--target dom`, by `lsc build` and by lsc2's own form, run the hand-json
/// gate as the other builds do: a site with no baseline stops each with
/// `LSC_HAND_JSON=on` and passes with it off, a baselined site (the
/// checkout's lsc-baselines.txt, or `--baselines`) passes, `--site-counts` counts instead of judging, and a build kept
/// in the cache home with the switch off is not taken with it on.
#[test]
fn dom_page_and_callable_builds_run_the_hand_json_gate() {
    let dir = workspace("hand_dom", &[("main.dom.lsc", HAND_PAGE), ("counter.dom.lsc", &hand_callable())]);
    let page_count = "hand-json main.dom.lsc 1\n";
    let callable_count = "hand-json counter.dom.lsc 1\n";
    std::fs::write(dir.join("given-baselines.txt"), format!("{page_count}{callable_count}")).unwrap();
    let forms: [(&str, Vec<&str>); 4] = [
        ("page", vec!["build", "--target", "dom", "-o", "page.mjs", "main.dom.lsc"]),
        ("page, lsc's form", vec!["--target", "dom", "-o", "page2.mjs", "main.dom.lsc"]),
        ("callable", vec!["build", "--target", "dom", "--callable", "counter.dom.lsc", "-o", "obs"]),
        ("callable, lsc's form", vec!["--target", "dom", "--callable", "counter.dom.lsc", "-o", "obs2"]),
    ];
    for (what, args) in &forms {
        let file = if what.starts_with("page") { "main.dom.lsc" } else { "counter.dom.lsc" };
        let on = hand_command(&dir, args, "on");
        assert!(!on.status.success(), "{what} on: {}{}", text(&on.stdout), text(&on.stderr));
        let said = hand_errors(&on);
        assert!(
            said.len() == 1
                && said[0]
                    .contains(&format!("error: hand-json: {file} has 1 sites; lsc-baselines.txt allows 0")),
            "{what} on: {said:?}: {}",
            text(&on.stderr)
        );
        let off = hand_command(&dir, args, "off");
        assert!(off.status.success(), "{what} off: {}{}", text(&off.stdout), text(&off.stderr));
        // The given file carries the site, as `--baselines` does for the other builds.
        let mut given = args.clone();
        // lsc's own form reads `--target dom` first.
        let at = if given[0] == "build" { 1 } else { 2 };
        given.splice(at..at, ["--baselines", "given-baselines.txt"]);
        let carried = hand_command(&dir, &given, "on");
        assert!(
            carried.status.success(),
            "{what} --baselines: {}{}",
            text(&carried.stdout),
            text(&carried.stderr)
        );
    }
    // `--site-counts` writes the count instead of judging (the callable's is
    // of its own file, not of the text with its dispatcher added), and an
    // empty file with the switch off.
    let counts = dir.join("counts.txt");
    let counts = counts.to_str().unwrap();
    for (what, args) in &forms {
        let file = if what.starts_with("page") { "main.dom.lsc" } else { "counter.dom.lsc" };
        let mut counted = args.clone();
        let at = if counted[0] == "build" { 1 } else { 2 };
        counted.splice(at..at, ["--site-counts", counts]);
        let _ = std::fs::remove_file(counts);
        let on = hand_command(&dir, &counted, "on");
        assert!(on.status.success(), "{what} --site-counts: {}{}", text(&on.stdout), text(&on.stderr));
        let written = std::fs::read_to_string(counts).unwrap_or_else(|e| format!("no file: {e}"));
        assert_eq!(written, format!("hand-json {file} 1\n"), "{what} --site-counts");
        let _ = std::fs::remove_file(counts);
        let off = hand_command(&dir, &counted, "off");
        assert!(off.status.success(), "{what} --site-counts off: {}", text(&off.stderr));
        let empty = std::fs::read_to_string(counts).expect("--site-counts off writes its file");
        assert_eq!(empty, "", "{what} --site-counts off");
    }
    // The checkout's own baseline file carries them without the flag.
    std::fs::write(dir.join("lsc-baselines.txt"), format!("{page_count}{callable_count}")).unwrap();
    for (what, args) in &forms {
        let out = hand_command(&dir, args, "on");
        assert!(out.status.success(), "{what} baselined: {}{}", text(&out.stdout), text(&out.stderr));
    }
    std::fs::remove_file(dir.join("lsc-baselines.txt")).unwrap();
    // A build kept with the switch off is no way past the gate with it on.
    let cached = |args: &[&str], switch: &str| {
        Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .env("LSC_HAND_JSON", switch)
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .args(args)
            .output()
            .unwrap()
    };
    for (what, args) in &forms {
        let first = cached(args, "off");
        assert!(first.status.success(), "{what} cached off: {}", text(&first.stderr));
        let again = cached(args, "off");
        assert!(again.status.success(), "{what} cached off again: {}", text(&again.stderr));
        let on = cached(args, "on");
        assert!(!on.status.success(), "{what} on after a kept build: {}", text(&on.stderr));
        assert!(text(&on.stderr).contains("error: hand-json"), "{what}: {}", text(&on.stderr));
    }
}

/// `args` with `flag value` after its first word.
fn flag_after_build<'a>(args: &[&'a str], flag: &'a str, value: &'a str) -> Vec<&'a str> {
    let mut given = args.to_vec();
    given.splice(1..1, [flag, value]);
    given
}

/// `lsc build --target js|node --page` (page.lsc,
/// `pageBuild`) runs the hand-json gate as the other builds do. A library
/// of the page with an unbaselined site stops the build with
/// `LSC_HAND_JSON=on` and passes with it off; the checkout's baseline file
/// or `--baselines` carries it; `--site-counts` counts instead of judging
/// (and writes an empty file with the switch off); and a page built with
/// the switch off is no way past the gate with it on.
#[test]
fn a_page_build_runs_the_hand_json_gate() {
    let dir = workspace(
        "hand_page",
        &[
            ("p1/p1.lsc", "pub fn frame(name: str) -> str:\n  \"{\\\"name\\\":\" + name + \"}\"\n"),
            ("p2/p2.lsc", "pub fn one() -> int:\n  1\n"),
        ],
    );
    std::fs::write(dir.join("given-baselines.txt"), "hand-json p1/p1.lsc 1\n").unwrap();
    for target in ["js", "node"] {
        let args = vec!["build", "--target", target, "--page", "out", "p1", "p2"];
        let on = hand_command(&dir, &args, "on");
        assert!(!on.status.success(), "{target} on: {}{}", text(&on.stdout), text(&on.stderr));
        let said = hand_errors(&on);
        assert!(
            said.len() == 1
                && said[0].contains("error: hand-json: p1/p1.lsc has 1 sites; lsc-baselines.txt allows 0"),
            "{target} on: {said:?}: {}",
            text(&on.stderr)
        );
        let off = hand_command(&dir, &args, "off");
        assert!(off.status.success(), "{target} off: {}{}", text(&off.stdout), text(&off.stderr));
        let carried =
            hand_command(&dir, &flag_after_build(&args, "--baselines", "given-baselines.txt"), "on");
        assert!(
            carried.status.success(),
            "{target} --baselines: {}{}",
            text(&carried.stdout),
            text(&carried.stderr)
        );
        let counts = dir.join("counts.txt");
        let counts = counts.to_str().unwrap();
        let _ = std::fs::remove_file(counts);
        let counted = hand_command(&dir, &flag_after_build(&args, "--site-counts", counts), "on");
        assert!(
            counted.status.success(),
            "{target} --site-counts: {}{}",
            text(&counted.stdout),
            text(&counted.stderr)
        );
        let written = std::fs::read_to_string(counts).unwrap_or_else(|e| format!("no file: {e}"));
        assert_eq!(written, "hand-json p1/p1.lsc 1\nhand-json p2/p2.lsc 0\n", "{target} --site-counts");
        let _ = std::fs::remove_file(counts);
        let counted_off = hand_command(&dir, &flag_after_build(&args, "--site-counts", counts), "off");
        assert!(counted_off.status.success(), "{target} --site-counts off: {}", text(&counted_off.stderr));
        assert_eq!(
            std::fs::read_to_string(counts).expect("--site-counts off writes its file"),
            "",
            "{target} --site-counts off"
        );
        // The checkout's own baseline file carries it without the flag.
        std::fs::write(dir.join("lsc-baselines.txt"), "hand-json p1/p1.lsc 1\n").unwrap();
        let baselined = hand_command(&dir, &args, "on");
        assert!(
            baselined.status.success(),
            "{target} baselined: {}{}",
            text(&baselined.stdout),
            text(&baselined.stderr)
        );
        std::fs::remove_file(dir.join("lsc-baselines.txt")).unwrap();
        // A page built with the switch off, in a cache home of its own, is no way past it.
        let cached = |switch: &str| {
            Command::new(lsc_test_compiler::path())
                .current_dir(&dir)
                .env("LSC_HAND_JSON", switch)
                .env("XDG_CACHE_HOME", dir.join("cache"))
                .args(&args)
                .output()
                .unwrap()
        };
        assert!(cached("off").status.success(), "{target} cached off");
        assert!(cached("off").status.success(), "{target} cached off again");
        let after = cached("on");
        assert!(!after.status.success(), "{target} on after a kept build: {}", text(&after.stderr));
        assert!(text(&after.stderr).contains("error: hand-json"), "{target}: {}", text(&after.stderr));
    }
}

/// Coverage interns both roots even though its witness emits no codec body.
/// Expand must preserve those shape IDs before grouping a later decoder.
#[test]
fn json_assert_fields_covered_keeps_expand_models_aligned() {
    let source = "import lsc/json\n\nstruct Source:\n  a: str\n\nstruct Projection:\n  a: str\n  local: bool\n\nstruct Decoded:\n  c: int\n\nfn main():\n  json.assertFieldsCovered<Source, Projection>()\n  json.decode<Decoded>(\"{\\\"c\\\":3}\")\n";
    let dir = workspace("fields-covered-expand", &[("main.lsc", source)]);
    for names in ["type", "count"] {
        for per_module in ["on", "off"] {
            let out = Command::new(lsc_test_compiler::path())
                .current_dir(&dir)
                .args(["expand", "main.lsc", "--type", "Decoded"])
                .env("LSC_CODEC_NAMES", names)
                .env("LSC_CODEC_PER_MODULE", per_module)
                .output()
                .unwrap();
            assert!(out.status.success(), "{}", text(&out.stderr));
            let shown = text(&out.stdout);
            let suffix = shown
                .lines()
                .find_map(|line| {
                    let (name, model) = line.strip_prefix("// type TypedJson")?.split_once(" = ")?;
                    (model == "Decoded").then_some(name)
                })
                .expect("expand names Decoded");
            let grouped = shown.split("// shared:").next().unwrap();
            assert!(
                grouped.contains(&format!("fn typedDecode{suffix}(")),
                "names={names} per_module={per_module}: decoder lost its model grouping:\n{shown}"
            );
        }
    }
}

/// Explicitly related independent declarations must not silently drop a newly
/// added optional protocol member. Repeated failures retain the same diagnostic.
#[test]
fn json_assert_fields_covered_detects_protocol_drift() {
    let source = "import lsc/json\n\nstruct SendAttribution:\n  source: str\n  call: str | null = null\n\nstruct RequestAttribution:\n  source: str\n\nfn witness():\n  json.assertFieldsCovered<SendAttribution, RequestAttribution>()\n\nfn main(): pass\n";
    let dir = workspace("fields-covered-drift", &[("main.lsc", source)]);
    for _ in 0..2 {
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success(), "omitted call passed");
        let error = text(&out.stderr);
        assert!(
            error.contains("assertFieldsCovered") && error.contains("call") && error.contains("missing"),
            "{error}"
        );
    }
}

#[test]
fn json_assert_fields_covered_accepts_wire_names_and_projection_extras() {
    let source = "import lsc/json\n\nstruct SendAttribution<T>:\n  source: T\n  call: str | null = null\n\ntype Protocol = SendAttribution<str>\n\nstruct RequestAttribution:\n  source: int\n  @wire(\"call\")\n  operation: str | null = null\n  collector: str = \"eval\"\n\nfn witness():\n  json.assertFieldsCovered<Protocol, RequestAttribution>()\n\nfn main[log]():\n  witness()\n  log(\"covered\")\n";
    assert_eq!(run("fields-covered", source), "covered\n");
    assert_eq!(run_with("fields-covered-global", source, &[("LSC_CODEC_PER_MODULE", "off")]), "covered\n");
    let dir = workspace("fields-covered-node", &[("main.lsc", source)]);
    let out = lsc(&dir, &["run", "--target", "node", "main.lsc"]);
    assert!(out.status.success(), "{}{}", text(&out.stderr), text(&out.stdout));
    assert_eq!(text(&out.stdout), "covered\n");
}

#[test]
fn json_assert_fields_covered_checks_imports_after_cached_source_edits() {
    let main = "import lsc/json\nimport protocol\n\n@wire(case: camel)\nstruct Projection:\n  request_id: str\n\nfn witness():\n  json.assertFieldsCovered<protocol.Source, Projection>()\n\nfn main(): pass\n";
    let dir = workspace(
        "fields-covered-cache",
        &[
            ("main.lsc", main),
            ("protocol/source.lsc", "pub struct Source:\n  @wire(\"requestId\")\n  request: str\n"),
        ],
    );
    for _ in 0..2 {
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
    }
    std::fs::write(
        dir.join("protocol/source.lsc"),
        "pub struct Source:\n  @wire(\"requestId\")\n  request: str\n  evidence: str | null = null\n",
    )
    .unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "cached source addition passed");
    assert!(text(&out.stderr).contains("missing source JSON fields: evidence"), "{}", text(&out.stderr));
}

#[test]
fn json_assert_fields_covered_checks_cached_projection_edits_and_distinct_pairs() {
    let main = "import lsc/json\nimport protocol\n\nstruct Source:\n  x: int\n  hidden: Secret<str>\n\nstruct Other:\n  y: int\n\nfn witness():\n  json.assertFieldsCovered<Source, protocol.Projection>()\n  json.assertFieldsCovered<Source, protocol.Projection>()\n  json.assertFieldsCovered<Other, protocol.OtherProjection>()\n\nfn main[log]():\n  witness()\n  log(\"covered\")\n";
    let projection =
        "pub struct Projection:\n  x: int\n  hidden: Secret<str>\n\npub struct OtherProjection:\n  y: int\n";
    let dir = workspace(
        "fields-covered-projection-cache",
        &[("main.lsc", main), ("protocol/source.lsc", projection)],
    );
    for _ in 0..2 {
        let out = lsc(&dir, &["run", "main.lsc"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "covered\n");
    }
    std::fs::write(
        dir.join("protocol/source.lsc"),
        projection.replace("hidden: Secret<str>", "renamed: Secret<str>"),
    )
    .unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "cached secret-field rename passed");
    assert!(text(&out.stderr).contains("missing source JSON fields: hidden"), "{}", text(&out.stderr));
    std::fs::write(dir.join("protocol/source.lsc"), projection.replace("y: int", "z: int")).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "distinct second pair was skipped");
    assert!(text(&out.stderr).contains("missing source JSON fields: y"), "{}", text(&out.stderr));
}

#[test]
fn json_assert_fields_covered_rejects_unproved_relationships() {
    for (name, source, expected) in [
        (
            "renamed",
            "struct Source:\n  evidence: str | null = null\n\nstruct Projection:\n  other: str | null = null\n",
            "missing source JSON fields: evidence",
        ),
        (
            "array",
            "@wire(shape: array)\nstruct Source:\n  x: int\n\nstruct Projection:\n  x: int\n",
            "two JSON object structs",
        ),
        (
            "extra-source",
            "struct Source:\n  x: int\n  @extra\n  rest: Map<str, json.Raw>\n\nstruct Projection:\n  x: int\n",
            "@extra",
        ),
        (
            "extra-projection",
            "struct Source:\n  x: int\n\nstruct Projection:\n  x: int\n  @extra\n  rest: Map<str, json.Raw>\n",
            "@extra",
        ),
        ("scalar", "type Source = int\n\nstruct Projection:\n  x: int\n", "two JSON object structs"),
        (
            "union",
            "struct A:\n  x: int\n\nstruct B:\n  y: int\n\ntype Source = A | B\n\nstruct Projection:\n  x: int\n",
            "two JSON object structs",
        ),
        (
            "array-projection",
            "struct Source:\n  x: int\n\n@wire(shape: array)\nstruct Projection:\n  x: int\n",
            "two JSON object structs",
        ),
    ] {
        let program = format!(
            "import lsc/json\n\n{source}\nfn witness():\n  json.assertFieldsCovered<Source, Projection>()\n\nfn main(): pass\n"
        );
        let dir = workspace(name, &[("main.lsc", &program)]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success(), "{name} passed");
        let error = text(&out.stderr);
        assert!(error.contains("assertFieldsCovered") && error.contains(expected), "{name}: {error}");
    }
}

#[test]
fn json_assert_fields_covered_requires_concrete_types_and_no_values() {
    for (name, witness, expected) in [
        (
            "one-type",
            "fn witness():\n  json.assertFieldsCovered<Source>()\n",
            "takes two types and no arguments",
        ),
        (
            "value",
            "fn witness():\n  json.assertFieldsCovered<Source, Source>(1)\n",
            "takes two types and no arguments",
        ),
        ("generic", "fn witness<T>():\n  json.assertFieldsCovered<Source, T>()\n", "needs concrete types"),
    ] {
        let program = format!("import lsc/json\n\nstruct Source:\n  x: int\n\n{witness}\nfn main(): pass\n");
        let dir = workspace(name, &[("main.lsc", &program)]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success(), "{name} passed");
        assert!(text(&out.stderr).contains(expected), "{name}: {}", text(&out.stderr));
    }
}

/// Nested schemas are deliberately not compared. A separate direct assertion
/// on that pair still catches the omitted member, including on recursive types.
#[test]
fn json_assert_fields_covered_is_direct_not_recursive_schema_equality() {
    let declarations = "import lsc/json\n\nstruct SourceNode:\n  next: List<SourceNode> = []\n  evidence: str | null = null\n\nstruct ProjectionNode:\n  next: List<ProjectionNode> = []\n\nstruct Source:\n  node: SourceNode\n\nstruct Projection:\n  node: ProjectionNode\n\n";
    let main = format!(
        "{declarations}fn main[log]():\n  json.assertFieldsCovered<Source, Projection>()\n  log(\"covered\")\n"
    );
    assert_eq!(run("fields-covered-direct", &main), "covered\n");
    let checked =
        format!("{declarations}fn main():\n  json.assertFieldsCovered<SourceNode, ProjectionNode>()\n");
    let dir = workspace("fields-covered-nested", &[("main.lsc", &checked)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "nested omission passed");
    assert!(text(&out.stderr).contains("missing source JSON fields: evidence"), "{}", text(&out.stderr));
}

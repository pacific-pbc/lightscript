//! `lsc sources --batch` (compiler/lsc/sources_batch.lsc): one JSON array
//! of words a line on standard input, the words after `lsc sources`, and
//! one `{"exit","stdout","stderr"}` line each on standard output, in input
//! order, each exactly what a lone `lsc sources <words>...` gives in the same
//! folder: started as `lsc` with its front door on, where a stand-aside is
//! the user's error, and with `LSC_FRONT_DOOR=off`, where it is lsc's own
//! line and status 2. A query that fails, stands aside or is not JSON has
//! its own line, and the queries around it theirs; blank lines have none;
//! no input is no output. `--batch` takes no other word, and a line that
//! holds it is refused.

#[path = "support/child_stdin.rs"]
mod child_stdin;
#[path = "support/json.rs"]
mod json;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sources_batch")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `lsc <words>` in `dir`, started as `lsc` (the file `path()` names is
/// `lsc`), with `stdin` on standard input; with `door` false,
/// `LSC_FRONT_DOOR=off`.
fn lsc(dir: &Path, words: &[&str], stdin: &str, door: bool) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .current_dir(dir)
        .args(words)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_RUST")
        .env_remove("LSC_FRONT_DOOR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if !door {
        command.env("LSC_FRONT_DOOR", "off");
    }
    let mut child = command.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    // A refused command line (`--batch` with another word) exits before it
    // reads its input, and a write after that meets a closed pipe. That is
    // no failure of lsc, whose status and output are what each test checks
    // (tests/support/child_stdin.rs).
    child_stdin::feed(&mut input, stdin.as_bytes());
    drop(input);
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `words` as a JSON array of strings, a line of the batch's input.
fn query(words: &[&str]) -> String {
    let quoted: Vec<String> = words
        .iter()
        .map(|w| {
            let mut s = String::from("\"");
            for c in w.chars() {
                match c {
                    '"' => s.push_str("\\\""),
                    '\\' => s.push_str("\\\\"),
                    c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
                    c => s.push(c),
                }
            }
            s.push('"');
            s
        })
        .collect();
    format!("[{}]", quoted.join(","))
}

/// One answer of the batch: its status, standard output and standard error.
#[derive(Debug, PartialEq)]
struct Answer {
    exit: i32,
    stdout: String,
    stderr: String,
}

fn answers(out: &Output) -> Vec<Answer> {
    assert_eq!(out.status.code(), Some(0), "the batch failed:\n{}", text(&out.stderr));
    assert!(text(&out.stderr).is_empty(), "the batch said:\n{}", text(&out.stderr));
    text(&out.stdout)
        .lines()
        .map(|line| {
            let value = json::parse(line).unwrap_or_else(|e| panic!("not JSON: {line:?}: {e}"));
            let exit = match value.get("exit") {
                Some(json::Json::Number(n)) => n.parse().unwrap(),
                other => panic!("no exit in {line:?}: {other:?}"),
            };
            Answer {
                exit,
                stdout: value.get("stdout").and_then(|v| v.as_str()).unwrap().to_string(),
                stderr: value.get("stderr").and_then(|v| v.as_str()).unwrap().to_string(),
            }
        })
        .collect()
}

fn alone(dir: &Path, words: &[&str], door: bool) -> Answer {
    let mut all = vec!["sources"];
    all.extend_from_slice(words);
    let out = lsc(dir, &all, "", door);
    Answer { exit: out.status.code().unwrap(), stdout: text(&out.stdout), stderr: text(&out.stderr) }
}

/// A folder of programs that each flag of `lsc sources` reads, and a
/// query of each kind CI asks, the failing ones among them.
fn programs(dir: &Path) -> Vec<Vec<&'static str>> {
    write(dir, "a/x.lsc", "import util\n\npub fn x() -> int:\n  util.one()\n");
    write(dir, "b/y.lsc", "pub fn y() -> int:\n  2\n");
    write(dir, "util/util.lsc", "pub fn one() -> int in 0..10:\n  1\n");
    write(dir, "t/lib.lsc", "import util\n\npub fn two() -> int:\n  util.one() + 1\n");
    write(
        dir,
        "t/lib.test.lsc",
        "import lsc/testing.{expectEqual}\nimport only\n\nit \"two\":\n  expectEqual(two(), only.three() - 1)!\n",
    );
    write(dir, "t/only/only.lsc", "pub fn three() -> int:\n  3\n");
    write(dir, "main.lsc", "import util\n\nfn main[log]():\n  log(f'${util.one()}')\n");
    write(dir, "page.dom.lsc", "pub fn shown() -> str:\n  \"hi\"\n");
    write(dir, "c/z.lsc", "import extra/more\n\npub fn z() -> int:\n  more.two()\n");
    write(dir, "lib/more/m.lsc", "pub fn two() -> int:\n  2\n");
    write(dir, "lib2/more/m.lsc", "pub fn two() -> int:\n  22\n");
    write(dir, "bad/b.lsc", "import util\n\npub fn b( -> int:\n");
    write(dir, "usesbad/u.lsc", "import bad\n\npub fn u() -> int:\n  1\n");
    vec![
        vec!["a/x.lsc"],
        vec!["--tests", "t"],
        vec!["t"],
        vec!["--lib", "a/x.lsc", "b/y.lsc"],
        vec!["--lib", "b/y.lsc", "a/x.lsc"],
        vec!["main.lsc"],
        vec!["--target", "dom", "page.dom.lsc"],
        vec!["--callable", "page.dom.lsc"],
        vec!["--dep", "extra=lib", "c/z.lsc"],
        // Errors and stand-asides: each its own answer.
        vec!["--test-gpu-max-length", "a/x.lsc"],
        vec!["bad/b.lsc"],
        vec!["usesbad/u.lsc"],
        vec!["missing.lsc"],
        vec![],
        vec!["--tests", "--tests", "t"],
        vec!["--tests", "--lib", "t"],
        vec!["--tests", "--target", "dom", "t"],
        vec!["--frobnicate", "a/x.lsc"],
        vec!["c/z.lsc"],
        vec!["--unstable-computed-const", "a/x.lsc"],
        // Asked again after the failures, and after the modules they share
        // were read: the same answers.
        vec!["a/x.lsc"],
        vec!["--tests", "t"],
        vec!["bad/b.lsc"],
        // The same program with another --dep mapping and without --target:
        // what one query learned must not answer for the other.
        vec!["--dep", "extra=lib2", "c/z.lsc"],
        vec!["page.dom.lsc"],
    ]
}

/// Each answer of one batch is what each lone `lsc sources` gives, with the
/// front door on and off.
#[test]
fn each_answer_is_what_a_lone_lsc_sources_gives() {
    for door in [true, false] {
        let dir = scratch(if door { "door" } else { "door-off" });
        let queries = programs(&dir);
        let input: String = queries.iter().map(|q| query(q) + "\n").collect();
        let batch = answers(&lsc(&dir, &["sources", "--batch"], &input, door));
        assert_eq!(batch.len(), queries.len(), "one answer per query");
        for (words, got) in queries.iter().zip(&batch) {
            let want = alone(&dir, words, door);
            assert_eq!(got, &want, "lsc sources {} (front door {door})", words.join(" "));
        }
        // The answers CI reads: a list, a failure, a stand-aside.
        assert_eq!(batch[0].exit, 0, "{batch:#?}");
        assert!(batch[0].stdout.contains("  a/x.lsc\n"), "{batch:#?}");
        assert_eq!(batch[3].exit, 0, "{batch:#?}");
        assert!(
            batch[3].stdout.contains("  a/x.lsc\n") && batch[3].stdout.contains("  b/y.lsc\n"),
            "{batch:#?}"
        );
        assert_eq!(batch[3], batch[4], "the same list whichever order the sources are named in");
        assert!(batch[1].stdout.contains("  t/lib.test.lsc\n"), "--tests lists the test files: {batch:#?}");
        assert!(
            !batch[2].stdout.contains("lib.test.lsc"),
            "without --tests no test file is read: {batch:#?}"
        );
        assert_eq!(batch[8].exit, 0, "{batch:#?}");
        assert!(batch[8].stdout.contains("  lib/more/m.lsc\n"), "{batch:#?}");
        let aside = &batch[9];
        assert!(aside.stdout.is_empty(), "{batch:#?}");
        if door {
            assert_eq!(aside.exit, 1, "{aside:?}");
            assert!(aside.stderr.contains("lsc does not support"), "{aside:?}");
        } else {
            assert_eq!(aside.exit, 2, "{aside:?}");
            assert!(aside.stderr.contains("stands aside"), "{aside:?}");
        }
        assert_eq!(batch[10].exit, 1, "{batch:#?}");
        assert!(batch[10].stderr.contains("bad/b.lsc"), "{batch:#?}");
        assert_ne!(batch[12].exit, 0, "{batch:#?}");
        // Without --dep, `import extra/more` names no folder: the list is
        // c/z.lsc alone, whatever query 8's --dep mapping found before it.
        assert!(!batch[18].stdout.contains("more/m.lsc"), "c/z.lsc without --dep: {batch:#?}");
        assert_eq!(batch[20], batch[0]);
        assert_eq!(batch[21], batch[1]);
        assert_eq!(batch[22], batch[10]);
        assert!(batch[23].stdout.contains("  lib2/more/m.lsc\n"), "{batch:#?}");
        assert!(!batch[23].stdout.contains("  lib/more/m.lsc\n"), "{batch:#?}");
    }
}

/// Blank lines have no answer, a line that is not a JSON array of strings
/// has exit 2 and its error, a line that holds `--batch` exit 1, and the
/// queries around them their own answers, in order.
#[test]
fn bad_lines_have_their_own_answers_in_order() {
    let dir = scratch("lines");
    programs(&dir);
    let input = format!(
        "\n{}\n   \n{{\"not\": \"a list\"}}\n[\"a/x.lsc\"\n{}\n[1, 2]\r\n{}\n\n",
        query(&["a/x.lsc"]),
        query(&["--batch"]),
        query(&["b/y.lsc"]),
    );
    let batch = answers(&lsc(&dir, &["sources", "--batch"], &input, true));
    assert_eq!(batch.len(), 6, "{batch:?}");
    assert_eq!(batch[0], alone(&dir, &["a/x.lsc"], true));
    for (i, line) in [(1, 4), (2, 5)] {
        assert_eq!(batch[i].exit, 2, "{:?}", batch[i]);
        assert!(batch[i].stdout.is_empty());
        assert!(
            batch[i]
                .stderr
                .starts_with(&format!("error: lsc sources --batch: line {line} is not a JSON array")),
            "{:?}",
            batch[i]
        );
        assert!(batch[i].stderr.ends_with('\n'));
    }
    assert_eq!(batch[3].exit, 1, "{:?}", batch[3]);
    assert!(batch[3].stderr.contains("line 6 holds `--batch`"), "{:?}", batch[3]);
    assert_eq!(batch[4].exit, 2, "{:?}", batch[4]);
    assert!(batch[4].stderr.contains("line 7 is not a JSON array"), "{:?}", batch[4]);
    assert_eq!(batch[5], alone(&dir, &["b/y.lsc"], true));
}

/// No input is no output, and `--batch` takes no other word.
#[test]
fn empty_input_and_other_words() {
    let dir = scratch("empty");
    programs(&dir);
    for input in ["", "\n\n  \n"] {
        let out = lsc(&dir, &["sources", "--batch"], input, true);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    }
    for words in [
        &["sources", "--batch", "a/x.lsc"][..],
        &["sources", "--tests", "--batch"][..],
        &["sources", "--batch", "--batch"][..],
    ] {
        let out = lsc(&dir, words, &(query(&["a/x.lsc"]) + "\n"), true);
        assert_eq!(out.status.code(), Some(1), "{words:?}");
        assert!(out.stdout.is_empty(), "{words:?}: {}", text(&out.stdout));
        assert!(text(&out.stderr).contains("takes no other word"), "{words:?}: {}", text(&out.stderr));
    }
}

/// The loads of one batch take what earlier ones read (a module's pick of
/// files for a target, its files' texts, the root's tree) and an answer to
/// words given again: each answer is still what a lone `lsc sources` gives,
/// for a module of several files that programs read with and without
/// `--tests` and for each target, a root folder of several files, a root
/// named again under `--tests`, and a module that parses only file by file,
/// refused each time it is read.
#[test]
fn shared_reads_answer_as_lone_calls() {
    for door in [true, false] {
        let dir = scratch(if door { "shared" } else { "shared-door-off" });
        write(&dir, "core/a.lsc", "pub fn a() -> int:\n  1\n");
        write(&dir, "core/b.lsc", "pub fn b() -> int:\n  2\n");
        write(
            &dir,
            "core/b.test.lsc",
            "import lsc/testing.{expectEqual}\n\nit \"b\":\n  expectEqual(b(), 2)!\n",
        );
        write(&dir, "core/c.dom.lsc", "pub fn c() -> int:\n  3\n");
        write(&dir, "core/c.native.lsc", "pub fn c() -> int:\n  4\n");
        write(&dir, "p1.lsc", "import core\n\nfn main[log]():\n  log(f'${core.a()}')\n");
        write(&dir, "p2.lsc", "import core\n\nfn main[log]():\n  log(f'${core.b()}')\n");
        write(&dir, "page.dom.lsc", "import core\n\npub fn shown() -> int:\n  core.c()\n");
        write(&dir, "multi/m1.lsc", "import core\n\npub fn m1() -> int:\n  core.a()\n");
        write(&dir, "multi/m2.lsc", "pub fn m2() -> int:\n  2\n");
        write(
            &dir,
            "multi/m2.test.lsc",
            "import lsc/testing.{expectEqual}\n\nit \"m2\":\n  expectEqual(m2(), 2)!\n",
        );
        write(&dir, "split/s1.lsc", "pub fn s1() -> int:\n  1\n");
        write(&dir, "split/s2.lsc", "#!/usr/bin/env lsc\npub fn s2() -> int:\n  2\n");
        write(&dir, "usesplit.lsc", "import split\n\nfn main[log]():\n  log(f'${split.s1()}')\n");
        write(&dir, "usesplit2.lsc", "import split\n\nfn main[log]():\n  log(f'${split.s2()}')\n");
        let queries: Vec<Vec<&str>> = vec![
            vec!["p1.lsc"],
            vec!["p2.lsc"],
            vec!["--tests", "core"],
            vec!["core"],
            vec!["--target", "dom", "page.dom.lsc"],
            vec!["--target", "dom", "core"],
            vec!["multi"],
            vec!["--tests", "multi"],
            vec!["multi/m1.lsc", "multi/m2.lsc"],
            vec!["usesplit.lsc"],
            vec!["usesplit2.lsc"],
            vec!["--tests", "p1.lsc"],
            // Each again, after every module they read was kept.
            vec!["p1.lsc"],
            vec!["core"],
            vec!["--tests", "core"],
            vec!["--target", "dom", "core"],
            vec!["--tests", "multi"],
            vec!["multi"],
            vec!["usesplit.lsc"],
            vec!["usesplit2.lsc"],
            vec!["--tests", "p1.lsc"],
            vec!["p2.lsc"],
        ];
        let input: String = queries.iter().map(|q| query(q) + "\n").collect();
        let batch = answers(&lsc(&dir, &["sources", "--batch"], &input, door));
        assert_eq!(batch.len(), queries.len(), "one answer per query");
        for (words, got) in queries.iter().zip(&batch) {
            let want = alone(&dir, words, door);
            assert_eq!(got, &want, "lsc sources {} (front door {door})", words.join(" "));
        }
        assert_eq!(batch[0].exit, 0, "{batch:#?}");
        assert!(batch[0].stdout.contains("  core/c.native.lsc\n"), "{batch:#?}");
        assert!(!batch[0].stdout.contains("b.test.lsc"), "{batch:#?}");
        assert!(batch[2].stdout.contains("  core/b.test.lsc\n"), "{batch:#?}");
        assert!(batch[4].stdout.contains("  core/c.dom.lsc\n"), "{batch:#?}");
        assert!(!batch[4].stdout.contains("c.native.lsc"), "{batch:#?}");
        assert!(batch[7].stdout.contains("  multi/m2.test.lsc\n"), "{batch:#?}");
        assert!(!batch[6].stdout.contains("m2.test.lsc"), "{batch:#?}");
        assert_ne!(batch[10].exit, 0, "{batch:#?}");
        assert_eq!(batch[19], batch[10]);
    }
}

/// `lsc <words>` in `dir` with `LSC_FRONT_DOOR=off` and the diagnostics
/// log at `log`, whose folder lsc makes itself: a named log's folder must
/// be private (diag_log.lsc, `diagPrivateDir`).
fn logged(dir: &Path, words: &[&str], stdin: &str, log: &Path) -> Output {
    let mut child = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(words)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", log)
        .env("LSC_FRONT_DOOR", "off")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_RUST")
        .env_remove("LSC_DIAGNOSTICS_LOG_MAX_BYTES")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // As in `lsc`: a closed pipe is no failure (tests/support/child_stdin.rs).
    child_stdin::feed(&mut child.stdin.take().unwrap(), stdin.as_bytes());
    child.wait_with_output().unwrap()
}

/// The `sources` records of the diagnostics log at `log`: each one's
/// outcome, kind and target, which name what it logged but not when.
fn records(log: &Path) -> Vec<(String, String, String)> {
    let logged = std::fs::read_to_string(log).unwrap_or_default();
    let field =
        |value: &json::Json, name: &str| value.get(name).and_then(|v| v.as_str()).unwrap_or("").to_string();
    logged
        .lines()
        .map(|line| json::parse(line).unwrap_or_else(|e| panic!("not JSON: {line:?}: {e}")))
        .filter(|value| field(value, "command") == "sources")
        .map(|value| (field(&value, "outcome"), field(&value, "kind"), field(&value, "target")))
        .collect()
}

/// A query given again is logged as a lone one is: after an error that
/// names the same files, a lone `lsc sources` that lists them logs an `ok`
/// record, and so does the batch's answer of the same words again, which
/// takes the first one's answer.
#[test]
fn each_query_is_logged_even_when_answered_again() {
    let dir = scratch("logged");
    programs(&dir);
    let words = [
        &["a/x.lsc"][..],
        &["--frobnicate", "a/x.lsc"][..],
        &["a/x.lsc"][..],
        &["--tests", "t"][..],
        &["a/x.lsc"][..],
        &["--frobnicate", "a/x.lsc"][..],
        &["a/x.lsc"][..],
    ];
    let lone_log = dir.join("log/lone.jsonl");
    let mut lone = Vec::new();
    for w in &words {
        let mut all = vec!["sources"];
        all.extend_from_slice(w);
        let out = logged(&dir, &all, "", &lone_log);
        lone.push(Answer {
            exit: out.status.code().unwrap(),
            stdout: text(&out.stdout),
            stderr: text(&out.stderr),
        });
    }
    let batch_log = dir.join("log/batch.jsonl");
    let input: String = words.iter().map(|q| query(q) + "\n").collect();
    let batch = answers(&logged(&dir, &["sources", "--batch"], &input, &batch_log));
    assert_eq!(batch, lone);
    let lone_records = records(&lone_log);
    let oks = lone_records.iter().filter(|r| r.0 == "ok").count();
    assert_eq!(oks, 2, "an ok after each error:\n{lone_records:#?}");
    assert_eq!(records(&batch_log), lone_records);
}

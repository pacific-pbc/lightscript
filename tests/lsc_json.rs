//! `lsc json [flags] '<jq program>' [file ...]`: jq's command line over
//! lib/jsonpath's jq (compiler/lsc2/json_tool.lsc), so a script's `jq` call ports one for one. Each
//! flag, files and standard input, the exit statuses, and, where the host has `jq`,
//! agreement with it on filters taken from the fleet's scripts.
//!
//! Our CI runs this suite on each change to lsc2's source: it picks the
//! suites whose text names support/lsc2.rs (CI's affected-suites rule,
//! `branchLsc2Marker`), as this line does.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

/// The host's jq, for the agreement tests: none fails the test, unless
/// `LSC_JSON_SKIP_JQ=1`, which skips it with a note.
fn host_jq() -> Option<&'static str> {
    let found = ["/usr/bin/jq", "/opt/homebrew/bin/jq", "/usr/local/bin/jq"]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists());
    if found.is_none() {
        assert_eq!(
            std::env::var("LSC_JSON_SKIP_JQ").as_deref(),
            Ok("1"),
            "no jq on this host to check lsc json against: install jq, or set LSC_JSON_SKIP_JQ=1 to skip"
        );
        eprintln!("no jq on this host; the agreement test is skipped (LSC_JSON_SKIP_JQ=1)");
    }
    found
}

/// `lsc json` and `jq` on the same command line, input and environment:
/// the line that says how they differ, or none. `ours_first` goes before
/// `lsc json`'s words only (as `--env`).
fn differs(
    jq: &str,
    ours_first: &[&str],
    args: &[&str],
    input: &str,
    envs: &[(&str, &str)],
) -> Option<String> {
    let run = |program: &str, words: Vec<&str>| {
        let mut child = Command::new(program)
            .args(&words)
            .envs(envs.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        feed(&mut child, input);
        child.wait_with_output().unwrap()
    };
    let mut words = vec!["json"];
    words.extend_from_slice(ours_first);
    words.extend_from_slice(args);
    let ours = run(lsc_test_compiler::path(), words);
    let theirs = run(jq, args.to_vec());
    if (ours.status.code(), out(&ours)) == (theirs.status.code(), out(&theirs)) {
        return None;
    }
    Some(format!(
        "{args:?}\n  lsc json: {:?} {:?} {:?}\n  jq:       {:?} {:?}",
        ours.status.code(),
        out(&ours),
        err(&ours),
        theirs.status.code(),
        out(&theirs)
    ))
}

/// One folder for every run: each test writes files of its own names, with
/// the same text each run, so nothing piles up.
fn dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lsc-json");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A file in the test's folder holding `text`.
fn file(name: &str, text: &str) -> String {
    let path = dir().join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// `program args...` with `input` on standard input.
fn run_with(program: &str, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    feed(&mut child, input);
    child.wait_with_output().unwrap()
}

/// Writes `input` to the child's standard input from a thread, then closes
/// it: `lsc json` prints as it reads, so writing it all before reading its
/// output would fill both pipes. A child that exits without reading (it
/// was given files) ends the write early, which is fine.
fn feed(child: &mut std::process::Child, input: &str) {
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_string();
    std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
}

/// `lsc json args...` with `input` on standard input.
fn json(args: &[&str], input: &str) -> Output {
    let mut all = vec!["json"];
    all.extend_from_slice(args);
    run_with(lsc_test_compiler::path(), &all, input)
}

fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

/// The standard output of `lsc json args...`, which must exit 0.
fn ok(args: &[&str], input: &str) -> String {
    let o = json(args, input);
    assert_eq!(o.status.code(), Some(0), "lsc json {args:?}: {}", err(&o));
    out(&o)
}

#[test]
fn identity_prints_pretty_json_from_stdin() {
    assert_eq!(
        ok(&["."], r#"{"a":[1,2],"b":"x"}"#),
        "{\n  \"a\": [\n    1,\n    2\n  ],\n  \"b\": \"x\"\n}\n"
    );
    assert_eq!(ok(&[".a[]"], r#"{"a":[1,2]}"#), "1\n2\n");
}

#[test]
fn raw_join_and_compact() {
    assert_eq!(ok(&["-r", ".[]"], r#"["a","b",1]"#), "a\nb\n1\n");
    assert_eq!(ok(&["--raw-output", ".a"], r#"{"a":"x y"}"#), "x y\n");
    assert_eq!(ok(&["-j", ".[]"], r#"["a","b",1]"#), "ab1");
    assert_eq!(ok(&["--join-output", ".[]"], r#"["a",2]"#), "a2");
    assert_eq!(ok(&["-c", "."], r#"{"a": [1, {"b": 2}]}"#), "{\"a\":[1,{\"b\":2}]}\n");
    assert_eq!(ok(&["--compact-output", "."], "[1, 2]"), "[1,2]\n");
    // Short flags join, as jq takes them.
    assert_eq!(ok(&["-rc", ".[]"], r#"["a",{"b":1}]"#), "a\n{\"b\":1}\n");
}

#[test]
fn sort_keys_indent_and_tab() {
    assert_eq!(ok(&["-S", "-c", "."], r#"{"b":1,"a":{"d":1,"c":2}}"#), "{\"a\":{\"c\":2,\"d\":1},\"b\":1}\n");
    assert_eq!(ok(&["--sort-keys", "-c", "."], r#"{"b":1,"a":2}"#), "{\"a\":2,\"b\":1}\n");
    assert_eq!(ok(&["--indent", "3", "."], "[1]"), "[\n   1\n]\n");
    assert_eq!(ok(&["--indent", "0", "."], "[1, 2]"), "[1,2]\n");
    assert_eq!(ok(&["--tab", "."], r#"{"a":1}"#), "{\n\t\"a\": 1\n}\n");
}

#[test]
fn null_input_slurp_and_raw_input() {
    assert_eq!(ok(&["-n", "1 + 2"], ""), "3\n");
    assert_eq!(ok(&["--null-input", "[inputs]", "-c"], "1 2 3"), "[1,2,3]\n");
    assert_eq!(ok(&["-n", "-c", "input"], "4 5"), "4\n");
    assert_eq!(ok(&["-s", "-c", "."], "1 [2] {\"a\":3}"), "[1,[2],{\"a\":3}]\n");
    assert_eq!(ok(&["--slurp", "add"], "1\n2\n3\n"), "6\n");
    assert_eq!(ok(&["-R", "."], "one\ntwo\n"), "\"one\"\n\"two\"\n");
    assert_eq!(ok(&["--raw-input", "-s", "."], "one\ntwo\n"), "\"one\\ntwo\\n\"\n");
    assert_eq!(ok(&["-Rr", "length"], "abc\nde"), "3\n2\n");
}

#[test]
fn args_argjson_slurpfile_and_rawfile() {
    assert_eq!(ok(&["-n", "-r", "--arg", "who", "world", r#""hello \($who)""#], ""), "hello world\n");
    assert_eq!(ok(&["-n", "-c", "--argjson", "v", r#"{"a":[1]}"#, "$v.a"], ""), "[1]\n");
    let s = file("slurp.json", "1 {\"b\":2}\n");
    assert_eq!(ok(&["-n", "-c", "--slurpfile", "s", &s, "$s"], ""), "[1,{\"b\":2}]\n");
    let r = file("raw.txt", "line one\nline two\n");
    assert_eq!(ok(&["-n", "--rawfile", "r", &r, "$r"], ""), "\"line one\\nline two\\n\"\n");
    // $ARGS.named holds each, as jq's does.
    assert_eq!(
        ok(&["-n", "-c", "--arg", "x", "1", "--argjson", "y", "2", "$ARGS"], ""),
        "{\"positional\":[],\"named\":{\"x\":\"1\",\"y\":2}}\n"
    );
    // A flag may come after the program, as jq takes it.
    assert_eq!(ok(&[".a", "-r"], r#"{"a":"z"}"#), "z\n");
}

#[test]
fn program_from_a_file() {
    let p = file("prog.jq", "# a comment\n.items | map(.id)\n");
    let input = file("items.json", r#"{"items":[{"id":1},{"id":2}]}"#);
    assert_eq!(ok(&["-c", "-f", &p, &input], ""), "[1,2]\n");
    assert_eq!(ok(&["-c", "--from-file", &p], r#"{"items":[{"id":3}]}"#), "[3]\n");
}

#[test]
fn files_are_read_in_order_as_one_stream() {
    let a = file("a.json", "{\"n\":1}\n");
    let b = file("b.json", "{\"n\":2} {\"n\":3}");
    assert_eq!(ok(&[".n", &a, &b], ""), "1\n2\n3\n");
    assert_eq!(ok(&["-s", "-c", "map(.n)", &b, &a], ""), "[2,3,1]\n");
    // jq reads the files as one stream: a value may run on into the next.
    let c = file("c.json", "{\"a\":");
    let d = file("d.json", "1}");
    assert_eq!(ok(&["-c", ".", &c, &d], ""), "{\"a\":1}\n");
    // With files, standard input is not read.
    assert_eq!(ok(&[".n", &a], "{\"n\":9}"), "1\n");
}

/// The reviews' cases: jq's precedence of repeated flags, `-` as
/// standard input, `-n`'s lazy read, a negative-number program, an empty
/// one, a user's own `jq:` message and a value that looks like lsc's own
/// build flags.
#[test]
fn jq_s_precedence_and_edges() {
    // The last of -c, --tab and --indent wins.
    assert_eq!(ok(&["-c", "--indent", "3", "."], "[1]"), "[\n   1\n]\n");
    assert_eq!(ok(&["--tab", "--indent", "1", "."], "[1]"), "[\n 1\n]\n");
    assert_eq!(ok(&["--tab", "-c", "."], "[1]"), "[1]\n");
    assert_eq!(ok(&["-c", "--tab", "."], "[1]"), "[\n\t1\n]\n");
    // A name given twice keeps its first value.
    assert_eq!(
        ok(&["-n", "-c", "--arg", "x", "1", "--arg", "x", "2", "[$x, $ARGS.named]"], ""),
        "[\"1\",{\"x\":\"1\"}]\n"
    );
    // `-` is standard input, among the files.
    let a = file("dash.json", "1\n");
    assert_eq!(ok(&[".", "-", &a], "7\n"), "7\n1\n");
    // Under -n, input is read only for a call of `input` or `inputs`: not
    // for `$input`, `.input`, `tool_input`, a key or a comment.
    // Standard input stays open here, so a program that read it would wait.
    // A word in a plain string is no call either.
    for program in [
        "$input",
        ".input",
        ".tool_input",
        "{input: 1}",
        "{a: 1, input: 2}",
        "1 # inputs",
        r#""input""#,
        r#"{"input": 1}"#,
        r#"{a:1,"inputs":2}"#,
        r#""a \(1) inputs""#,
    ] {
        let mut child = Command::new(lsc_test_compiler::path())
            .args(["json", "-n", "-c", "--arg", "input", "v", program])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let open = child.stdin.take();
        let started = std::time::Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if started.elapsed() > std::time::Duration::from_secs(20) {
                child.kill().unwrap();
                child.wait().unwrap();
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        drop(open);
        assert_eq!(status.and_then(|s| s.code()), Some(0), "{program}: it waited on standard input");
    }
    assert_eq!(ok(&["-n", "[inputs]", "-c"], "1 2"), "[1,2]\n");
    assert_eq!(ok(&["-n", "-c", "first(inputs)"], "3 4"), "3\n");
    // A call inside a string's `\(...)`, or before a slice's colon, reads.
    assert_eq!(ok(&["-n", r#""n=\([inputs] | length)""#], "1 2 3"), "\"n=3\"\n");
    assert_eq!(ok(&["-n", "-c", "[1,2,3] | .[input:]"], "1"), "[2,3]\n");
    assert_eq!(ok(&["-n", "-1"], ""), "-1\n");
    let o = json(&[""], "1");
    assert_eq!(o.status.code(), Some(3), "{}", err(&o));
    // Only the `jq: ` that starts a line becomes `lsc json: `.
    let o = json(&["-n", r#"error("jq: mine")"#], "");
    assert_eq!(o.status.code(), Some(5));
    assert!(err(&o).contains("jq: mine"), "{}", err(&o));
    assert!(err(&o).starts_with("lsc json: "), "{}", err(&o));
    // Any text is a value, lsc's own build flags included.
    for value in ["--unstable-computed-const", "--grant"] {
        assert_eq!(ok(&["-n", "-r", "--arg", "v", value, "$v"], ""), format!("{value}\n"));
    }
}

/// A write to standard output that fails is status 2 with a message, as in
/// jq, never a crash.
#[test]
#[cfg(target_os = "linux")]
fn a_failed_write_is_status_2() {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let o = Command::new(lsc_test_compiler::path())
        .args(["json", "-n", "range(100000)"])
        .stdin(Stdio::null())
        .stdout(full)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", err(&o));
    assert!(err(&o).contains("could not write standard output"), "{}", err(&o));
}

#[test]
fn exit_status_flag() {
    let status = |args: &[&str], input: &str| json(args, input).status.code();
    assert_eq!(status(&["-e", ".a"], r#"{"a":1}"#), Some(0));
    assert_eq!(status(&["-e", ".a"], r#"{"a":false}"#), Some(1));
    assert_eq!(status(&["-e", ".a"], r#"{"a":null}"#), Some(1));
    assert_eq!(status(&["--exit-status", ".[]"], "[]"), Some(4));
    assert_eq!(status(&["-e", "-n", "empty"], ""), Some(4));
    // Without -e, false and no output are 0.
    assert_eq!(status(&[".a"], r#"{"a":false}"#), Some(0));
    assert_eq!(status(&[".[]"], "[]"), Some(0));
    // -er, as a shell script read a receipt.
    let o = json(&["-er", ".sha256"], r#"{"sha256":"ab12"}"#);
    assert_eq!((o.status.code(), out(&o)), (Some(0), "ab12\n".to_string()));
    let o = json(&["-er", ".sha256"], "{}");
    assert_eq!((o.status.code(), out(&o)), (Some(1), "null\n".to_string()));
}

#[test]
fn input_that_is_not_json_is_status_2_after_the_good_values() {
    let o = json(&["-c", "."], "1 {");
    assert_eq!(o.status.code(), Some(2), "{}", err(&o));
    assert_eq!(out(&o), "1\n");
    assert!(err(&o).contains("error"), "{}", err(&o));
    let o = json(&["-s", "."], "1 {");
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(out(&o), "");
}

#[test]
fn a_program_that_does_not_compile_is_status_3() {
    let o = json(&[".["], "1");
    assert_eq!(o.status.code(), Some(3), "{}", err(&o));
    assert_eq!(out(&o), "");
    let e = err(&o);
    assert!(e.contains("lsc json") && e.contains(".["), "{e}");
    let o = json(&["-n", "$nope"], "");
    assert_eq!(o.status.code(), Some(3));
    assert!(err(&o).contains("$nope is not defined"), "{}", err(&o));
}

#[test]
fn a_program_that_fails_as_it_runs_is_status_5() {
    let o = json(&[".a.b"], "[1]");
    assert_eq!(o.status.code(), Some(5));
    assert!(err(&o).contains("error"), "{}", err(&o));
    let o = json(&["-n", r#"error("boom")"#], "");
    assert_eq!(o.status.code(), Some(5));
    assert!(err(&o).contains("boom"), "{}", err(&o));
}

#[test]
fn usage_errors_are_status_2() {
    for args in [
        &[][..],
        &["--indent"][..],
        &["--indent", "9", "."][..],
        &["--arg", "x"][..],
        &["--argjson", "x", "{", "."][..],
        &["--no-such-flag", "."][..],
        &["-Z", "."][..],
    ] {
        let o = json(args, "1");
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", err(&o));
        assert!(err(&o).contains("lsc json"), "{args:?}: {}", err(&o));
    }
    let missing = dir().join("missing.json");
    let o = json(&[".", missing.to_str().unwrap()], "");
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("missing.json"), "{}", err(&o));
    let o = json(&["-n", "--slurpfile", "s", missing.to_str().unwrap(), "$s"], "");
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn help() {
    for flag in ["--help", "-h"] {
        let o = json(&[flag], "");
        assert_eq!(o.status.code(), Some(0));
        let text = out(&o);
        assert!(text.starts_with("usage: lsc json"), "{text}");
        assert!(text.contains("`\\(...)`"), "the help names a string's interpolation: {text}");
        for word in ["-r", "--arg", "--slurpfile", "-e", "exit"] {
            assert!(text.contains(word), "{word}: {text}");
        }
    }
}

/// Filters from the fleet's old shell scripts (a pull-request lander, a release follower, a vote
/// checker and a Claude Code hook input), kept here as fixtures, each with
/// its flags and an input, run by `lsc json` and by the host's `jq`: the same output and
/// status. The host must have `jq` (every build host does, for the fleet's
/// scripts): one without fails, unless `LSC_JSON_SKIP_JQ=1` says to skip.
#[test]
fn agrees_with_jq_on_the_fleets_filters() {
    let Some(jq) = host_jq() else { return };
    let releases = r#"[
      {"tag_name":"lsc-0123abcd","target_commitish":"0123abcd99","created_at":"2026-11-06T10:02:00Z","draft":false,"prerelease":false,
       "assets":[{"name":"lsc-x86_64-linux","browser_download_url":"https://f/x"},{"name":"lsc-arm64-macos","browser_download_url":"https://f/m"}]},
      {"tag_name":"lsc-89abcdef","target_commitish":"89abcdef11","created_at":"2026-11-06T10:01:00Z","draft":false,"prerelease":true,
       "assets":[{"name":"lsc-x86_64-linux","browser_download_url":"https://f/y"}]},
      {"tag_name":"lsc2-deadbeef","target_commitish":"deadbeef00","created_at":"2026-11-06T09:00:00Z","draft":false,"prerelease":false,
       "assets":[{"name":"lsc-x86_64-linux","browser_download_url":"https://f/z"}]},
      {"tag_name":"lsc-feedf00d","target_commitish":"feedf00d22","created_at":"2026-11-06T08:00:00Z","draft":false,"prerelease":false,
       "assets":[{"name":"lsc-x86_64-linux","browser_download_url":"https://f/w"}]}
    ]"#;
    let manifest = r#"{"tag":"lsc-0123abcd","commit":"0123abcd99","targets":[
      {"target":"x86_64-linux","status":"available","asset":"lsc-x86_64-linux","bytes":123,"sha256":"aa11"},
      {"target":"arm64-macos","status":"unavailable","reason":"build failed"},
      {"target":"arm64-linux","status":"unavailable"}]}"#;
    let pulls = "[{\"number\":7,\"state\":\"open\",\"merged\":false,\"head\":{\"sha\":\"h7\"},\"base\":{\"ref\":\"main\"}},\
                 {\"number\":3,\"state\":\"open\",\"merged\":false,\"head\":{\"sha\":\"h3\"},\"base\":{\"ref\":\"main\"}}]\n\
                 [{\"number\":5,\"state\":\"closed\",\"merged\":true,\"head\":{},\"base\":{\"ref\":\"main\"}}]\n";
    let reads = "[{\"number\":1}]\n[{\"sha\":\"m1\"},{\"sha\":\"m2\"}]\n{\"number\":4,\"merged\":true,\"state\":\"closed\"}\n\
                 {\"number\":6,\"merged\":false,\"state\":\"open\"}\n\"stray\"\n[]\n";
    let hook = r#"{"cwd":"/home/x/work","tool_input":{"command":"lsc run tools/a.lsc"}}"#;
    let cases: Vec<(Vec<&str>, &str)> = vec![
        // a Claude Code hook input, as a hook script read it
        (vec!["-r", ".cwd // empty"], hook),
        (vec!["-r", ".tool_input.command // empty"], hook),
        (vec!["-r", ".tool_input.command // empty"], "{}"),
        // a release follower script
        (vec!["-r", ".commit.id // empty"], r#"{"commit":{"id":"c0ffee"}}"#),
        (
            vec![
                "-r",
                "--arg",
                "a",
                "lsc-x86_64-linux",
                "[.[] | select(.draft == false and .prerelease == false)\n  | select(.tag_name|test(\"^lsc-[0-9a-f]{8}$\")) | select(any(.assets[]; .name==$a))]\n  | sort_by(.created_at) | .[] | \"\\(.tag_name) \\(.target_commitish) \\(.created_at)\"",
            ],
            releases,
        ),
        (
            vec![
                "-r",
                "--arg",
                "t",
                "lsc-0123abcd",
                r#".[] | select(.tag_name==$t) | .assets[] | "\(.name) \(.browser_download_url)""#,
            ],
            releases,
        ),
        (
            vec![
                "-r",
                "--arg",
                "a",
                "lsc-x86_64-linux",
                "def w: if type == \"string\" and test(\"^[A-Za-z0-9._-]+$\") then . else \"invalid\" end;\n  \"\\(.tag | w) \\(.commit | w) \\([.targets[]? | select(.asset == $a and .status == \"available\") | .sha256] | if length == 1 then (.[0] | w) else \"none\" end)\"",
            ],
            manifest,
        ),
        // the release follower's test script
        (
            vec![
                "-r",
                r#".targets[] | if .status == "available" then "target \(.target): available, \(.asset), \(.bytes) bytes, sha256 \(.sha256)" else "target \(.target): unavailable: \(.reason // "none")" end"#,
            ],
            manifest,
        ),
        (
            vec![
                "-c",
                "--arg",
                "t",
                "lsc-89abcdef",
                "map(if .tag_name == $t then del(.prerelease) else . end) | map(.prerelease)",
            ],
            releases,
        ),
        // a vote checker's fetch
        (
            vec!["-r", "[.state, .merged, .head.sha, .base.ref] | map(tostring) | join(\" \")"],
            r#"{"state":"open","merged":false,"head":{"sha":"abc"},"base":{"ref":"main"}}"#,
        ),
        // a pull-request lander script
        (vec!["-c", r#"select(type=="array" and (length == 0 or (.[0] | has("number"))))"#], reads),
        (
            vec![
                "-c",
                r#"select(type=="array" and length > 0 and (.[0] | has("sha")) and (.[0] | has("number") | not))"#,
            ],
            reads,
        ),
        (
            vec![
                "-r",
                r#"select(type=="object" and has("number")) | "\(.number) \(if .merged then "merged" else .state end)""#,
            ],
            reads,
        ),
        (vec!["-s", "-r", "add | sort_by(.number) | .[].number"], pulls),
        (
            vec!["-s", "-e", "--arg", "s", "m2", "any(.[][]; .sha == $s)"],
            "[{\"sha\":\"m1\"},{\"sha\":\"m2\"}]\n",
        ),
        (
            vec!["-s", "-e", "--arg", "s", "m9", "any(.[][]; .sha == $s)"],
            "[{\"sha\":\"m1\"},{\"sha\":\"m2\"}]\n",
        ),
        (vec!["-c", "type"], reads),
        (vec!["-c", "length"], "[1,2]\n[]\n[3]\n"),
        (vec!["-s", "-c", ".[0:1][]"], pulls),
        (vec!["-r", r#".[] | "\(.number) \(.head.sha // "-")""#], pulls),
        (
            vec![
                "-r",
                "--argjson",
                "max",
                "2",
                r#"if type == "array" then (if length >= $max then "+ " else "" end) + ([.[].sha] | join(" ")) else "! " + .bad end"#,
            ],
            "[{\"sha\":\"a\"},{\"sha\":\"b\"}]\n[{\"sha\":\"c\"}]\n{\"bad\":\"gone\"}\n",
        ),
        (vec!["-r", ".[0].sha // empty"], "[{\"sha\":\"m1\"}]"),
        (
            vec![
                "-n",
                "-c",
                "--rawfile",
                "e",
                "@ERRFILE",
                r#"{error: ([$e | match("HTTP [0-9]+"; "g").string] | first // "its read failed")}"#,
            ],
            "",
        ),
        (
            vec![
                "-n",
                "-c",
                "--rawfile",
                "e",
                "@EMPTYFILE",
                r#"{error: ([$e | match("HTTP [0-9]+"; "g").string] | first // "its read failed")}"#,
            ],
            "",
        ),
    ];
    let errfile = file("c23.err", "curl: (22) The requested URL returned error: HTTP 502\nagain HTTP 404\n");
    let emptyfile = file("empty.err", "");
    let mut differ = Vec::new();
    for (args, input) in &cases {
        let args: Vec<&str> = args
            .iter()
            .map(|a| match *a {
                "@ERRFILE" => errfile.as_str(),
                "@EMPTYFILE" => emptyfile.as_str(),
                a => a,
            })
            .collect();
        let ours = json(&args, input);
        let theirs = run_with(jq, &args, input);
        if (ours.status.code(), out(&ours)) != (theirs.status.code(), out(&theirs)) {
            differ.push(format!(
                "{args:?}\n  lsc json: {:?} {:?} {:?}\n  jq:       {:?} {:?}",
                ours.status.code(),
                out(&ours),
                err(&ours),
                theirs.status.code(),
                out(&theirs)
            ));
        }
    }
    assert!(differ.is_empty(), "lsc json and jq differ:\n{}", differ.join("\n"));
}

/// The fleet's heaviest jq calls: the old zsh lander's `-f select.jq` with
/// three `--slurpfile`s and `--argjson`, its program kept here
/// (`SELECT_JQ`) from the file an earlier change deleted;
/// a build receipt (`env as $e`, which `lsc json` reads with
/// `--env`), kept here from the shell script a LightScript program replaced; and a vote
/// checker's `classify` and `check` over a stream-json
/// transcript, and its `-j '.final'`, kept here from the jq script that
/// a later change removed (the checker is LightScript now).
#[test]
fn agrees_with_jq_on_the_fleets_heaviest_calls() {
    let Some(jq) = host_jq() else { return };
    let mut differ = Vec::new();

    // apilander.zsh and test_select.zsh (deleted in an earlier change): select.jq on
    // fixtures.
    let select = file("select.jq", SELECT_JQ);
    let head = "abc1234def5678abc1234def5678abc1234def56";
    let pulls = file(
        "pulls.json",
        &format!(
            r#"[{{"number":7,"head":{{"sha":"{head}","ref":"lsc/x","repo":{{"full_name":"org/repo"}}}},"draft":false,"title":"t","base":{{"ref":"main"}},"mergeable":true,"body":""}},
               {{"number":9,"head":{{"sha":"9999999999999999999999999999999999999999","ref":"b9","repo":{{"full_name":"org/repo"}}}},"draft":false,"title":"u","base":{{"ref":"main"}},"mergeable":true,"body":"Closes #3"}}]"#
        ),
    );
    let comment = |id: u32, hh: &str, body: &str| {
        format!(
            r#"{{"id":{id},"created_at":"2026-11-12T{hh}:0{}:00Z","body":{},"pull_request_url":"https://forge.example.com/org/repo/pulls/7","issue_url":""}}"#,
            id % 10,
            serde_json_quote(body)
        )
    };
    let comments = [
        comment(1001, "10", &format!("Verdict: approve (claude-fable-5-2) at head {head}\n\nLooks good.")),
        comment(
            1002,
            "10",
            &format!("Verdict: approve (gpt-6-astra) at head {}\n\nNo blockers.", &head[..12]),
        ),
        comment(1003, "10", "queue: after #5"),
        comment(1004, "10", "lane-x: queue: hold"),
        comment(1005, "10", "queue: release"),
    ];
    let cmap = file("cmap.json", &format!(r#"{{"7": [{}], "9": []}}"#, comments.join(",")));
    let ci = file("ci.json", r#"{"pr":7,"state":"success","failed":""}"#);
    let empty_ci = file("noci.json", "");
    for (route, after, mode) in [
        ("null", "null", None),
        (r#"{"since":"2026-11-12T00:00:00Z","ok":"build-1","bad":"mac|chatgpt"}"#, r#"{"5":"merged"}"#, None),
        ("null", r#"{"5":"closed"}"#, None),
        ("null", "null", Some("carry")),
    ] {
        for ci_file in [ci.as_str(), empty_ci.as_str()] {
            let mut args = vec!["-n", "-r"];
            if let Some(m) = mode {
                args.extend_from_slice(&["--arg", "mode", m]);
            }
            args.extend_from_slice(&[
                "--slurpfile",
                "pulls",
                &pulls,
                "--slurpfile",
                "cm",
                &cmap,
                "--slurpfile",
                "ci",
                ci_file,
                "--argjson",
                "route",
                route,
                "--argjson",
                "after",
                after,
                "-f",
                &select,
            ]);
            differ.extend(differs(jq, &[], &args, "", &[]));
        }
    }

    // the build receipt from R_* variables, with --env for lsc json.
    let receipt = BUILD_RECEIPT.to_string();
    assert!(receipt.starts_with("env as $e"), "{receipt}");
    let envs: Vec<(String, String)> = [
        "R_SHA", "R_TREE", "R_WANT", "R_ME", "R_LSCRAN", "R_CLANG", "R_TOOL", "R_TOOLR", "R_LSC", "R_HOST",
        "R_RHOST", "R_RID", "R_JOBS", "R_LANE", "R_REF", "R_START", "R_END",
    ]
    .iter()
    .map(|k| (k.to_string(), format!("{k} value")))
    .chain([("R_BYTES".to_string(), "76754528".to_string())])
    .collect();
    for pr in ["", "7260"] {
        let mut with: Vec<(&str, &str)> = envs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        with.push(("R_PR", pr));
        differ.extend(differs(jq, &["--env"], &["-n", &receipt], "", &with));
    }

    // the vote checker: classify and check over stream-json lines
    // (its jq programs, kept below since a later change ported the
    // checker to LightScript).
    let classify = FABLE_VOTE_CLASSIFY.to_string();
    let check = FABLE_VOTE_CHECK.to_string();
    let init = r#"{"type":"system","subtype":"init","cwd":"/run/fable-vote-x/cwd","tools":["Read","Grep","Glob"],"mcp_servers":[],"model":"claude-fable-5-2"}"#;
    // A transcript that passes every check, so `check` reaches its
    // `{ok: true, ...}` branch: a Read of the review's diff.patch whose
    // result shows each of its 12 lines (numbered with a tab, and with
    // `→`), a Read under the clone with text blocks, and a final message
    // that ends on its verdict line for the head.
    let shown: Vec<String> =
        (1..=12).map(|n| format!("{n:>6}{}line {n}", if n % 2 == 0 { "\t" } else { "\u{2192}" })).collect();
    let read = r#"{"type":"assistant","message":{"id":"msg_1","model":"claude-fable-5-2","content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/run/fable-vote/view-x/diff.patch"}},{"type":"tool_use","id":"t2","name":"Read","input":{"file_path":"/tmp/fable-clone/README.md"}}]},"parent_tool_use_id":null}"#;
    let result_of = format!(
        r##"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"t1","content":{}}},{{"type":"tool_result","tool_use_id":"t2","content":[{{"type":"text","text":"# readme"}}]}}]}}}}"##,
        serde_json_quote(&shown.join("\n"))
    );
    let verdict = "Looks fine.\n\n  \nVerdict: approve (claude-fable-5-2) at head abc1234";
    let say = format!(
        r#"{{"type":"assistant","message":{{"id":"msg_2","model":"claude-fable-5-2","stop_reason":"end_turn","content":[{{"type":"text","text":{}}}]}},"parent_tool_use_id":null}}"#,
        serde_json_quote(verdict)
    );
    let done = format!(
        r#"{{"type":"result","subtype":"success","is_error":false,"stop_reason":"end_turn","result":{},"session_id":"s","modelUsage":{{"claude-fable-5-2":{{}}}}}}"#,
        serde_json_quote(verdict)
    );
    let limited = r#"{"type":"result","is_error":true,"api_error_status":429,"result":"API Error: 429"}"#;
    let billing = r#"{"type":"result","is_error":true,"api_error_status":400,"result":"Your credit balance is too low"}"#;
    let streams = [
        file("stream-ok.jsonl", &[init, read, &result_of, &say, &done].join("\n")),
        file("stream-429.jsonl", &[init, limited].join("\n")),
        file("stream-billing.jsonl", &[init, billing].join("\n")),
        file("stream-none.jsonl", init),
    ];
    let check_args = |stream: &str| -> Vec<String> {
        [
            "-c",
            "-n",
            "--arg",
            "cwd",
            "/run/fable-vote-x/cwd",
            "--arg",
            "clone",
            "/tmp/fable-clone",
            "--arg",
            "review",
            "/run/fable-vote/view-x",
            "--argjson",
            "lines",
            "12",
            "--arg",
            "head",
            "abc1234",
            &check,
            stream,
        ]
        .iter()
        .map(|w| w.to_string())
        .collect()
    };
    // The passing transcript passes, so the agreement covers `check`'s
    // whole program, its regex captures included.
    let passed = json(&check_args(&streams[0]).iter().map(|w| w.as_str()).collect::<Vec<_>>(), "");
    assert!(
        out(&passed).starts_with("{\"ok\":true,")
            && out(&passed).contains("\"tools\":\"Read:2,Grep:0,Glob:0\",\"reads\":1,"),
        "the passing transcript: {} {}",
        out(&passed),
        err(&passed)
    );
    for stream in &streams {
        differ.extend(differs(jq, &[], &["-r", "-n", &classify, stream], "", &[]));
        let words = check_args(stream);
        differ.extend(differs(jq, &[], &words.iter().map(|w| w.as_str()).collect::<Vec<_>>(), "", &[]));
    }
    let out = r#"{"ok":true,"final":"Verdict: approve\nline two","model":"claude-fable-5-2","id":"msg_2","tools":3,"reads":1}"#;
    differ.extend(differs(jq, &[], &["-j", ".final"], out, &[]));
    differ.extend(differs(
        jq,
        &[],
        &["-r", r#""model=\(.model)", "response-id=\(.id)", "tools=\(.tools)", "reads-under-clone=\(.reads)", "result=success""#],
        out,
        &[],
    ));
    assert!(differ.is_empty(), "lsc json and jq differ:\n{}", differ.join("\n"));
}

/// The old zsh lander's select.jq, deleted in an earlier change, its code kept
/// as a fixture for `agrees_with_jq_on_the_fleets_heaviest_calls`, with citations since dropped
/// from its comments.
const SELECT_JQ: &str = r##"# Inputs (slurped): $pulls (pages of open PRs), $cm ([ {"<n>": [every comment of PR n]} ]), $ci (one object per PR);
# and, with --argjson, route: the vote-route hold of holds.json, {since, ok, bad, proof_for, proof}, or null when it
# is lifted; and
# after: the PRs `queue: after #<m>` marks name that are not open, as apilander.zsh read them,
# {"<m>": "merged" | "closed" | "unread:<why>"}, or null (none read).
# Output: one TSV line per open PR:
#   n head ref same_repo draft title claude astra ci_state ci_failed hold closes base mergeable route - named
#   marks after
# Other modes (--arg mode): `carry`, the carry check's rows (item 8); `marks`, `<n> TAB <marks>` a PR, its marks being
# the table's column 18 (item 7; apilander.zsh's page-1 pass, which needs only the marks; test_select.zsh item 9 checks
# the PR under test's row, the first, against column 18). Any other mode is an error.
# Each PR's comments are sorted once and their opening votes and rulings parsed once (prep), which the vote, hold and
# named-hold readings reuse; the route and after-mark readings still read the comments themselves.
#
# The review and hold screens fail closed, meant never to be more lenient than main's reader (the CI core's
# reviews.lsc, reviewsAtHead, which `pr.lsc merge` checks; on the lander's 545 merges of Nov 11-12 they never were).
# Main's reader decides anyway: the lander asks it before every merge call. Reviews of it
# found the old screen took a vote anywhere in a comment, read only comments naming the head, missed lane-prefixed
# holds and took `queue: release once ...` as a release. test_select.zsh holds each case.
#
# 1. Approvals: a comment's opening vote lines only, as main's reviewTopVotes reads them: from the first line with
#    text, each line exactly `Verdict: approve (<model>)` or `Verdict: changes_needed (<model>)`, then nothing or
#    ` at head <hex>`; the `review-of:` lines of the `key: value` header right under them declare heads too (none
#    when a header line holds a backtick). A vote counts for a head only when it declares at least one head and each
#    is 7 to 40 hex that the head starts with (reviewVoteAt). The family's latest such vote at the head must approve.
# 2. Vetoes: every comment counts, in order: its opening votes, then each line that starts with `Verdict` or
#    `Ruling` (after spaces and Markdown marks) or holds a verdict asking for changes. A line that starts so is a veto
#    when its word (right after the line's own `Verdict`/`Ruling`, past `:`, `*`, `_`, `-`, dashes, backticks and a
#    `(model)`) asks for changes (changes, request,
#    reject, block, need..., hold), negates (not, no, do not, never, fail, deny, veto, wait, stop, ...), or is missing
#    or no word at all (a number, the word on the next line): those stay vetoes, failing closed. Another word, as in
#    `VERDICT: SHIP` or `- **Ruling:** \`clipworker.lsc:176-180\` continues`, is no ruling:
#    main's reader reads no `Ruling` line and no verdict word but approve and the changes words. A
#    veto counts against the family the line names, or against both when it names none, both, another model, or is
#    quoted (`>`); an approve outside the opening votes clears nothing. A family whose latest ruling, at any head,
#    is a veto is "changes". One exception: in a comment that opens with votes (`topvotes`, so not one write-marked
#    with only approvals), a line that starts with `Ruling` is the review's prose and no ruling, whatever its word, as
#    main's reader reads no `Ruling` line (a review's "- **Ruling 9:**" in Claude's approvals read
#    as a veto); a
#    `Verdict` line or a quoted changes verdict there still counts as above.
# 3. Holds: a comment that does not open with votes and is not the queue's own (`merge-queue:`) holds when
#    `queue: hold` appears anywhere in it; only a later comment whose first line with text, after up to three spaces
#    or a lane's name and `: `, is exactly `queue: release` ends it (main's reviewReleaseFirstLine), and only when it
#    comes from the hold's own lane or from Delivery's lead, release-lead or delivery as it retires (main's
#    reviewReleaseLifts): a comment's lane is the lane's name its first line starts with
#    (`<lane>: `, `release-lead: `; `delivery: ` too), and one with none is the PR's
#    own lane's, so an unnamed release ends an unnamed hold. A merge selector's release also ends a
#    hold comment that names each of its holds (item 6), as the lander posts one only once they are
#    all off. No review ends a hold here, and lander_gates reads this column again at the merge
#    call, so selection and merge agree.
# 4. The vote route (holds.json's route), when $route is set: the counted gpt-6-astra approve (the
# comment of
#    the family's latest opening vote at the head) counts when it was posted before route.since, or when a line of
#    its route matches route.ok and none matches route.bad. Its route line is its first `review-route:` line, else
#    its first line with the word `route`; a quoted (`>`) line is someone else's. Who posted it ("posted by hand ...
#    from build-1") and what it denies ("not codex on the Mac") neither grant nor refuse, and who asked for it ("Asked
#    by a lane (po <id>)") neither refuses nor grants; a text that breaks the asker rule
#    (`askerstrip`: exactly one well-formed asker phrase and nothing like one besides), or a restating line whose
#    parentheses don't balance or nest more than two deep, grants nothing; each family choice, `ok` and `bad` read the
#    text with its asker phrase replaced first (`noasker`). A restated-votes comment (its opening votes' header says
#    "restated") also has what its restating line says of the gpt-6-astra vote ("<id> (gpt-6-astra, build-1
#    astra-voter)", never the Claude one's note), and else takes its route from the gpt-6-astra receipt it cites,
#    judged the same way, in this thread only. No route line, or a receipt not in the thread: not counted. One
#    positional exception (`chatgptform`), for the review tool's chatgpt route: the counted comment
#    itself, not a restated-votes comment and not a receipt one cites, counts by that route alone
#    when its raw lines 1 to 4, unprocessed and case-sensitive, are
#    `Verdict: approve (gpt-6-astra) at head <40 hex>`, a line matching route.proof_for whole (`review-route: openai
#    gpt-6-astra via chatgpt`), a line matching route.proof whole (`read-proof: <n> commands succeeded`, n from 1),
#    and a line starting `review-of: `; either pattern empty turns it off. In every other case nothing is exempt
#    from route.bad, so a ChatGPT mention anywhere else in the route (a sentence before it, a restating note, the
#    route line inside a fence or below line 2, a cited receipt) still refuses (the negated-route and stopped-Mac-sentence drops unchanged). Text alone can't tell a hand-copied header from one
#    tool-written: this trusts the four lines as much as an `astra-voter` route line is trusted. Column `route`:
#    "ok:<why>", "void:<why>", or "-" when
#    the hold is lifted or the family does not approve.
# 5. Column 16 is "-": it was the guard chain's ok line (the keys guard's), deleted by an earlier
#    change (the Security and access team was
#    retired on Nov 13 2026 and its hold lifted). The column stays so every later column keeps its place.
# 6. Named holds (holds.json's named): column `named` is "<names>:<ids>" when the PR is
#    held (item 3) and every hold comment that stands (no release that ends it came after) names a hold for each `queue: hold` in it, as
#    `queue: hold (cutover)` or `queue: hold until release (cutover)` (any case): the names, sorted, and the comments'
#    ids, in order, each comma-joined ("cutover:173403"). "-" otherwise: not held, or an open hold that names none (an
#    owner's `queue: hold until another PR lands`), which a release would end too; and "-" while an
#    after mark (item 7) waits, which a release would end too.
# 7. `queue: after #<m>` (main's reviews.lsc, reviewAfterOf, afterWaits): a comment whose
#    first line with text (read as item 3 reads a release: a lane's name may come first, any case) starts
#    `queue: after #<m>` holds the PR until PR #m is merged, whatever reviews come; a later first-line
#    `queue: release` alone ends every mark before it. Column `marks`: the open marks' PRs, comma-joined ("-" none).
#    Column `after`: why they hold it, as afterWaits says it ("a `queue: after` mark holds it until
#    another PR is merged: another PR is open"), or "-" when every one is merged. A PR among the
#    open PRs is open; else --argjson after says; a PR it does not name holds as unread. A #m closed
#    unmerged holds, and the text says `queue: release` lifts it.
# Claude's voting models: claude-opus-5-5 (the reader's default for an org/repo PR read since
# a call of Nov 15 2026) and claude-fable-5-2 (main's reviewModels); either counts
def claudevoter($m): $m == "claude-opus-5-5" or $m == "claude-fable-5-2";
def famof($m): if claudevoter($m) then "claude" elif $m == "gpt-6-astra" then "astra" else null end;
def lines: .body // "" | split("\n") | map(sub("\r$"; ""));
# one opening vote line -> {w, f, heads} or null (main's rvTopVote)
def topvote:
  sub("\\s+$"; "") as $l
  | ($l | capture("^Verdict: (?<w>approve|changes_needed) \\((?<m>[^)]*)\\)(?<t>.*)$") // null) as $c
  | if $c == null or famof($c.m) == null then null
    elif $c.t == "" then {w: (if $c.w == "approve" then "approve" else "changes" end), f: famof($c.m), heads: []}
    elif ($c.t | startswith(" at head ")) then
      ($c.t[9:]) as $h
      | {w: (if $c.w == "approve" then "approve" else "changes" end), f: famof($c.m),
         heads: [ if ($h != "" and ($h | test("^[0-9a-f]+$"))) then $h else "?" end ]}
    else null end;
def headerline: test("^[a-z0-9-]+:( |$)");
# the head a review-of: line declares (main's rvDeclared), or "?"
def declared: sub("^\\s+"; "") | (if test("^head[ \\t]") then sub("^head[ \\t]+"; "") else . end)
  | (capture("^(?<w>[^ \\t]*)").w) | sub("[.,;*]+$"; "") | if test("^[0-9a-f]+$") then . else "?" end;
# a comment's opening: its vote lines from the first line with text ({w, f, heads} each), and the `key: value`
# header lines right under them
def opening:
  lines as $ls
  | ([range(0; $ls | length) | select($ls[.] | test("\\S"))] | first // null) as $i0
  | if $i0 == null then {v: [], hdr: []} else
      (reduce range($i0; $ls | length) as $j ({phase: 0, v: [], hdr: []};
         if .phase == 0 then
           (($ls[$j] | topvote) as $tv
            | if $tv != null then .v += [$tv]
              elif ($ls[$j] | headerline) then .phase = 1 | .hdr += [$ls[$j]]
              else .phase = 2 end)
         elif .phase == 1 then (if ($ls[$j] | headerline) then .hdr += [$ls[$j]] else .phase = 2 end)
         else . end)) | {v, hdr}
    end;
# whether a comment carries astra-voter's write-mode line, in any case (main's reviewWriteMarked):
# write mode's text is never a vote, so its approves count for nothing; its changes still stand
def writemarked: (.body // "") | ascii_downcase | contains("astra-voter write mode: not a verdict");
# a comment's opening votes, each with the heads it declares (main's reviewTopVotes)
def topvotes:
  writemarked as $wm
  | opening as $r
  | (if ($r.v | length) == 0 then []
     else ([ if ($r.hdr | any(contains("`"))) then empty
             else ($r.hdr[] | select(startswith("review-of:")) | .[10:] | declared) end ]) as $of
       | [ $r.v[] | .heads += $of ] end)
  | if $wm then map(select(.w != "approve")) else . end;
def voteat($h): (.heads | length) > 0 and (.heads | all(length >= 7 and length <= 40 and (. as $x | $h | startswith($x))));
# the families a ruling line names: [claude], [astra], or both when it names none, both or another model
def lineids: [ascii_downcase | match("(?<![a-z0-9._/-])((claude|gpt)-[a-z0-9._-]*[0-9][a-z0-9._-]*)"; "g").captures[0].string | sub("[.-]+$"; "")];
def linefams: lineids as $ids
  | if ($ids | length) > 0 and ($ids | all(claudevoter(.))) then ["claude"]
    elif ($ids | length) > 0 and ($ids | all(. == "gpt-6-astra")) then ["astra"]
    else ["claude", "astra"] end;
# the spaces and Markdown marks a ruling line may open with, as a regex (one copy for startrule, startruling, ruleword)
def lead: "^[ \\t>*_#+.)0-9-]*";
# a ruling at a line's start (after spaces and Markdown marks): `Verdict ...` or `Ruling ...`
def startrule: test(lead + "(verdict|ruling)([^a-z0-9_]|$)"; "i");
# a line that opens with `Ruling ...` (not `Verdict`)
def startruling: test(lead + "ruling([^a-z0-9_]|$)"; "i");
# the word after a line's first `verdict` or `ruling` (its marks, backticks and a `(model)` skipped, as main's
# rvSkipMarks does): "approve"; "changes" for a word asking for changes or negating, and for no word at all (none on
# the line, as when it is on the next line, or a number: ambiguous, so a veto); "other" for any other word, which is
# no ruling (`VERDICT: SHIP`; `Ruling:` then a code span)
def vetowords: ["hold", "holding", "held", "not", "no", "nope", "don't", "dont", "do", "never", "deny", "denied",
                "veto", "vetoed", "nack", "wait", "stop", "fail", "failed", "fails", "revise", "revisions", "rework",
                "redo", "disapprove", "disapproved", "cannot", "can't", "cant", "unable", "withdraw", "withdrawn",
                "still"];
# the word right after the line's own opening `verdict` or `ruling` (anchored: a later "ruling" on the line never
# stands in for a missing word), its `_` emphasis dropped (`__changes_needed__`)
def ruleword: ascii_downcase
  | ((capture(lead + "(verdict|ruling)[ \\t*_:\\-—–`]*(\\([^)]*\\)[ \\t*_:\\-—–`]*)?(?<w>[a-z'][a-z0-9_']*)").w
      | sub("_+$"; "")) // "?") as $w
  | if ($w | test("^approved?$")) then "approve"
    elif $w == "?" or ($w | test("^(changes|request|reject|block|need)")) or (vetowords | index([$w]) != null) then "changes"
    else "other" end;
# a verdict asking for changes anywhere in a line, as a quote with prose before it (main counts its changes
# against both families)
def midveto: ascii_downcase | test("verdict[ \\t*:\\-—–]*(\\([^)]*\\)[ \\t*:\\-—–]*)?(changes|request|reject|block|needs)");
def queuebody: (.body // "") | sub("^\\s+"; "") | startswith("merge-queue:");
# each comment's rulings: [{f, w, at, id}], given its opening votes $tv (topvotes)
def rulingsof($tv):
  . as $c
  | if queuebody then []
    else
      # a review's opening votes first, then every veto in the comment, its body too (main reads a review's later
      # lines as well: a quoted changes in it counts against both families); a quoted line names no family. In a
      # comment that opens with votes, a body line that opens with `Ruling` is the review's prose, never a ruling:
      # main's reader reads no `Ruling` line, and a review's "- **Ruling 9:** ..." (a number for its word) read as
      # a veto held a PR on its own Claude approvals (Nov 14)
      (($tv | length) > 0) as $voted
      | [ $tv[] | {f, w, at: $c.created_at, id: $c.id} ]
      + [ lines[] | . as $l
          | (if ($l | test("^\\s*>")) then ["claude", "astra"] else ($l | linefams) end) as $fs
          # a line whose opening word is no ruling ("other") may still quote a changes verdict later on
          | (if ($l | startrule) and (($voted and ($l | startruling)) | not) then ($l | ruleword) else "none" end) as $rw
          | if $rw == "approve" or $rw == "changes" then {w: $rw, fs: $fs}
            elif ($l | midveto) then {w: "changes", fs: ["claude", "astra"]}
            else empty end
          | select(.w == "changes") | .w as $w
          | .fs[] | {f: ., w: $w, at: $c.created_at, id: $c.id} ]
    end;
def ordered: sort_by(.created_at, .id);
# a PR's comments, in order, each with its opening votes and rulings parsed once: {c: the comment, tv: its opening
# votes (topvotes), ru: its rulings}. votep and holdeventsp reuse it, so those are parsed once a PR, not once for each
# family and each head asked (the carry rows ask for every voted head: 5 of a 13-minute round at 191 open PRs, Nov 14).
# route and aftermarks still read the comments themselves.
# A superseded-head or unverified-head read (main's reviewSupersededRead,
# core/reviewsuperseded.lsc): its first line with text, past any indent, in any case, starts
# `superseded-head read of ` or `unverified-head read of `. It counts for nothing: prep leaves it
# out, so it gives no vote, no veto and no hold.
def supersededread: ([ (.body // "") | split("\n")[] | select(test("\\S")) ] | first // "")
  | test("^\\s*(superseded|unverified)-head read of "; "i");
def prep($cs): [ ($cs | ordered)[] | select(supersededread | not) | topvotes as $tv | {c: ., tv: $tv, ru: rulingsof($tv)} ];
# a family's standing at head $h: "approve:<id>" only when its latest opening vote at $h approves and its latest
# ruling anywhere is an approve; "changes:<id>" for a veto; "none:0" when it has no vote at $h. $pc: prep's comments.
def votep($pc; $h; $f):
  ([ $pc[] | .c.id as $id | .tv[] | select(.f == $f and voteat($h)) | {w, id: $id} ] | last // null) as $at
  | ([ $pc[] | .ru[] | select(.f == $f) ] | last // null) as $std
  | if $std != null and $std.w != "approve" then "changes:\($std.id)"
    elif $at == null then "none:0"
    elif $at.w != "approve" then "changes:\($at.id)"
    else "approve:\($at.id)" end;
# the first line with text, lowercased, less up to three spaces, as {lane, rest}: the lane's name it starts with,
# before ": " ("" for none; a word with a `-`, or `delivery`: main's rvLaneAt), and what follows (main's rvFirstLine)
def firstsplit:
  ([ (.body // "") | ascii_downcase | split("\n")[] | sub("\r$"; "") | select(test("\\S")) ] | first // "") as $l
  | if ($l | test("^(\t| {0,3}\t| {4})")) then {lane: "", rest: ""}
    else ($l | sub("^ +"; "") | sub("\\s+$"; "")) as $s
      | ($s | capture("^(?<id>[a-z0-9._-]*-[a-z0-9._-]*|delivery): (?<rest>.*)$") // null) as $m
      | if $m == null then {lane: "", rest: $s} else {lane: $m.id, rest: ($m.rest | sub("^\\s+"; ""))} end
    end;
def firstline: firstsplit.rest;
# the lane a comment comes from (main's reviewMarkLane): "" for none, the PR's own lane
def marklane: firstsplit.lane;
# the holds a hold comment names, one for each `queue: hold` in it; null when one of them names none (item 6)
def holdnames: ((.body // "") | ascii_downcase) as $b
  | ([ $b | match("queue: hold"; "g") ] | length) as $all
  | [ $b | match("queue: hold(?: until release)? \\(([a-z0-9][a-z0-9-]*)\\)"; "g").captures[0].string ] as $nm
  | if $all > 0 and ($nm | length) == $all then $nm else null end;
# whether release comment $r ends the hold that comment $h set (main's reviewReleaseLifts, item 3); Delivery's lead
# is the lane named release-lead in this copy since Nov 13, and `delivery`'s releases still count as it retires
def lifts($h; $r): ($r | marklane) as $by
  | $by == "delivery" or $by == "release-lead" or $by == ($h | marklane) or ($by == "merge-selector-bot" and ($h | holdnames) != null);
# the hold and release comments in order, as {k, c}
# ($pc: prep's comments)
def holdeventsp($pc):
  [ $pc[] | .tv as $tv | .c | select(queuebody | not)
    | if firstline == "queue: release" then {k: "release", c: .}
      elif ($tv | length) == 0 and ((.body // "") | ascii_downcase | contains("queue: hold")) then {k: "hold", c: .}
      else empty end ];
# the hold comments that stand: each until a release that ends it (lifts)
def standingof($ev):
  reduce $ev[] as $e ([];
    if $e.k == "release" then map(select(lifts(.; $e.c) | not)) else . + [$e.c] end);
# "hold" while a hold comment stands, "release" when a hold or release comment was read, "-" for none ($ev:
# holdeventsp's events)
def holdof($ev):
  if (standingof($ev) | length) > 0 then "hold" elif ($ev | length) > 0 then "release" else "-" end;
# issues the description closes: a closing keyword then #N, not right after a negation
def closes: (.body // "") | [ match("(?i)(?<!not )(?<!n't )\\b(close[sd]?|fix(e[sd])?|resolve[sd]?)\\s+#([0-9]+)";"g").captures[2].string ] | unique | join(",");

# 4. the vote route (holds.json's route)
# an RFC 3339 time (Z or an offset) in epoch seconds; null when it does not read
def epochof: (. // "") as $s
  | try (if ($s | test("Z$")) then ($s | sub("\\.[0-9]+Z$"; "Z") | fromdateiso8601)
         else ($s | capture("^(?<d>.{19})(?:\\.[0-9]+)?(?<s>[+-])(?<h>[0-9]{2}):(?<m>[0-9]{2})$")
               | ((.d + "Z") | fromdateiso8601) + (if .s == "+" then -1 else 1 end) * ((.h | tonumber) * 3600 + (.m | tonumber) * 60)) end)
    catch null;
# an `ok` or `bad` pattern of holds.json, case-insensitive; an empty one matches nothing
def matches($p): ($p // "") as $q | $q != "" and test($q; "i");
def clip: gsub("[\\t\\r\\n]"; " ") | sub("^\\s+"; "") | .[0:120];
# the OpenAI family named: gpt-6-astra, OpenAI or the word Astra; `astra-voter` alone is a route, not the family
def astrafam: test("gpt-6-astra|openai|(^|[^a-z0-9-])astra([^a-z0-9-]|$)"; "i");
# The asker rule, deliberately strict and fail closed. A text with no `asked by`
# (any case, any whitespace between the words, even inside a word such as "unasked by") is read as it is. A text
# with one counts only when it holds exactly one `asked by` and exactly one well-formed asker phrase: `asked by
# <lane>`, the lane one whole token of letters, digits, `_` and `-`, optionally then ` (po <hex>)` (one space, no
# other whitespace), then an end mark: the end of the text, `)`, one of `.;,!?` before a space or the end, or one
# whitespace character followed by neither `(` nor more whitespace (a lookahead: the mark is not removed). That
# phrase, its po included, is replaced by the word `asker`, and what is left must hold no `(po`. Anything else (a
# second asker, a dotted or glued name, "(po astra-voter)", "(po <id>)/astra-voter", two spaces or a
# tab before a bracket, "unasked by ...") makes the comment grant nothing (`askerbad`). The lane
# asked for the read, never ran it, so it neither refuses (a lane that ran on a reader host), grants
# (an OpenAI lane on a Mac), nor names the family (a Mac OpenAI lane): each family choice
# (`routecand`'s family test, `astranote`, `citedastra`), `ok` and `bad` read the text with the
# phrase replaced (`noasker`). Whether a line names Claude at all, the `restated` and `route` word
# tests, `stoppedmac` and the sentence split read the text unmasked, as on main. The end mark stays,
# so a full stop after the phrase still ends the clause `nonot` and `plain` drop.
def askerre: "\\basked by [a-z0-9_-]+( \\(po [0-9a-f]+\\))?(?=$|\\)|[.;,!?](?:\\s|$)|\\s(?:[^(\\s]|$))";
# {ok, t}: ok false when the text breaks the asker rule; t the text with its one asker phrase replaced by `asker`
def askerstrip: [ match("asked\\s+by"; "gi") ] as $all
  | if ($all | length) == 0 then {ok: true, t: .}
    else [ match(askerre; "gi") ] as $m
      | if ($all | length) != 1 or ($m | length) != 1 then {ok: false, t: .}
        else (.[0:$m[0].offset] + "asker" + .[($m[0].offset + $m[0].length):]) as $t
          | if ($t | test("\\(\\s*po\\b"; "i")) then {ok: false, t: .} else {ok: true, t: $t} end
        end
    end;
def noasker: askerstrip.t;
def askerbad: askerstrip.ok | not;
# a line that may be the Astra vote's route line: never a quoted line, a restating line (what it says of the Astra
# vote is read alone, below), or a line that names Claude and not the OpenAI family (the Claude vote's route never
# routes the Astra one), `astra-voter` alone being no family
def routecand: (test("^\\s*>") or test("restated"; "i")
                or ((gsub("posted[^;,.!?]*"; ""; "i") | test("claude"; "i"))
                    and (noasker | gsub("posted[^;,.!?]*"; ""; "i") | astrafam | not))) | not;
# the index of a comment's route line among its lines: its first `review-route:` line, else its first line with the
# word `route`; null when none
def routeat: lines as $ls
  | ([ range(0; $ls | length) | select($ls[.] | routecand and test("^[\\s*_#+.)0-9-]*review-route:"; "i")) ] | first)
    // ([ range(0; $ls | length) | select($ls[.] | routecand and test("(^|[^a-z0-9_])route([^a-z0-9_]|$)"; "i")) ] | first);
def routepick: lines as $ls | routeat as $i | if $i == null then null else $ls[$i] end;
# the lines that go on with the route line: those right after it, up to a blank line, a `key: value` header line or a
# quoted line, as "(astra-voter was down, so this ran via codex on the Mac host)" on the next line
def routerest: lines as $ls | routeat as $i
  | if $i == null then []
    else (reduce $ls[($i + 1):][] as $l ({go: true, out: []};
            if .go and ($l | test("\\S")) and ($l | headerline | not) and ($l | test("^\\s*>") | not) then .out += [$l]
            else .go = false end) | .out) end;
def sentences: [ splits("(?<=[.!?])\\s+") ];
# for `ok`: only the line's sentence that names the route, so a later sentence about another run, such as "The Mac
# round-2 run was stopped", never grants
def routeline: routepick | if . == null then null
  else (([ sentences[] | select(test("review-route:|(^|[^a-z0-9_])route([^a-z0-9_]|$)"; "i")) ] | first) // .) end;
# a sentence about a stopped Mac run and nothing else: the Mac, codex or ChatGPT named before its `was stopped` (or
# cancelled, killed, aborted), and no `;`, `and`, `but`, `then`, `so`, `instead`, `while` or `whereas` after it that
# could name the run taken (178331: "The Mac round-2 OpenAI run that [the review tool] started was stopped before it
# answered, per the coordinator's hold on Mac codex reviews.")
def stoppedmac: (capture("^(?<pre>.*?)\\b(was|were) (stopped|cancelled|canceled|killed|aborted)\\b(?<post>.*)$"; "i") // null) as $m
  | $m != null and ($m.pre | test("(^|[^a-z0-9])(mac|codex|chatgpt)([^a-z0-9]|$)"; "i"))
    # and the Mac run is what stopped, not a run that went on first ("This review ran via codex on the Mac before the
    # astra-voter retry was stopped.")
    and ($m.pre | test("\\b(ran|answered|replied|reviewed|voted|before|after)\\b"; "i") | not)
    and ($m.post | test(";|\\b(and|but|then|so|instead|while|whereas)\\b"; "i") | not);
# for `bad`: the whole route line and the lines that go on with it, less only a sentence about a stopped Mac run, so a
# fallback told in a later sentence or on the next line still refuses: "astra-voter was unavailable. This ran via codex
# on the Mac host.", "astra-voter was stopped; this ran via codex on the Mac host."
def routewhole: routepick as $l | if $l == null then null
  else ([ $l, routerest[] ] | map([ sentences[] | select(stoppedmac | not) ] | join(" ")) | join(" ")) end;
# the route line and the lines that go on with it, joined by their own line breaks, for the asker rule: a line break
# is no part of an asker phrase, so a phrase split across lines ("Asked by <lane>" then "(po
# <id>).", "Asked" then "by ...") breaks the rule, though `routewhole` joins those lines with spaces
def routenl: routepick as $l | if $l == null then null else ([ $l, routerest[] ] | join("\n")) end;
# a restated-votes comment's restating line: a header line under its opening votes that says "restated"; else null
def restatedline: opening as $r
  | if ($r.v | length) == 0 then null else ([ $r.hdr[] | select(test("restated"; "i")) ] | first) end;
# a parenthesised note: "(...)", which may hold one level of parentheses of its own, so an asker's "(po <hex>)"
# inside a note never cuts it short
def notere: "\\(((?:[^()]|\\([^()]*\\))*)\\)";
# what is wrong with a restating line's parentheses: "don't balance" (a `)` before its `(`, or one left open), "nest
# more than two deep", or null when neither, so every note is read whole; when not null, the comment grants nothing
def parensbad: reduce (explode[] | select(. == 40 or . == 41)) as $ch ({d: 0, neg: false, deep: false};
    if $ch == 40 then .d += 1 | (if .d > 2 then .deep = true else . end)
    else .d -= 1 | (if .d < 0 then .neg = true else . end) end)
  | if .neg or .d != 0 then "don't balance" elif .deep then "nest more than two deep" else null end;
# what a restating line says of the gpt-6-astra vote: the parentheses that name it ("179592 (gpt-6-astra, build-1
# astra-voter)"), never what it says of the Claude one; null when none
def astranote: [ match(notere; "g").captures[0].string | select(noasker | astrafam) ] | if length == 0 then null else join("; ") end;
# a route line less who posted it and what it denies: "posted by hand by a lane from build-1" says
# where the comment was posted, not where the model ran, and "not codex on the Mac" or "not
# build-1's astra-voter" names a route it did not take, so neither grants nor refuses
# `bad` drops only a negated Mac or ChatGPT route ("not codex on the Mac", "not Mac codex"): "astra-voter was not
# available so this ran via codex on a Mac host" keeps the route it took. `ok` drops every `not ...`
# and
# `posted ...` clause, which can only refuse more, and first every clause that says a route was unavailable, down or
# failing: "astra-voter was unavailable" names the route not taken, as do "timed out",
# "unreachable", "errored" and a stopped run.
# Each clause these drop ends at `;`, `,` or a sentence's end (`.`, `!`, `?`), so it never swallows the next
# sentence's route: "The astra-voter job was stopped, not ChatGPT! This review ran via ChatGPT.".
def nonot: gsub("\\bnot (via |on |through |by )?(the |a )?(service )?(mac|codex|chatgpt)\\b[^;,.!?]*"; ""; "i");
def plain: gsub("[^;,.!?]*\\b(unavailable|not available|down|offline|failing|failed|broken|out of service|timed out|timing out|unreachable|not reachable|errored|erroring|crashed|hung|stopped|cancelled|canceled|killed|aborted)\\b[^;,.!?]*"; ""; "i")
  | gsub("posted[^;,.!?]*"; ""; "i") | gsub("\\bnot [^;,.!?]*"; ""; "i");
# the comment ids a restating line cites for the OpenAI family: "<id> (gpt-6-astra...)" or "<id> (OpenAI, ...)"
def citedastra: [ match("([0-9]{4,})\\s*" + notere; "g") | select(.captures[1].string | noasker | astrafam)
                  | .captures[0].string | tonumber ];
# whether comment . is the review tool's chatgpt-route header, by position (item 4): raw lines 1 to 4, unprocessed and
# case-sensitive, are the gpt-6-astra approve with a full head, a line matching $route.proof_for whole, a line
# matching $route.proof whole and a `review-of: ` line, and no restating line (a restated-votes comment never counts
# via chatgpt); false when either pattern is empty
def chatgptform($route): lines as $ls
  | ($route.proof_for // "") as $pf | ($route.proof // "") as $pp
  | $pf != "" and $pp != "" and ($ls | length) >= 4
    and ($ls[0] | test("^Verdict: approve \\(gpt-6-astra\\) at head [0-9a-f]{40}$"))
    and ($ls[1] | test("^(?:" + $pf + ")$")) and ($ls[2] | test("^(?:" + $pp + ")$"))
    and ($ls[3] | startswith("review-of: "))
    and restatedline == null;
# {ok, why} for comment $c, which carries a counted gpt-6-astra approve, under hold $route; $deep: follow a restated
# comment to its receipt (one step only)
def routeby($c; $route; $cs; $deep):
  "gpt-6-astra \($c.id)" as $me
  | ($c.created_at | epochof) as $t
  | if $t != null and $t < ($route.since | epochof) then {ok: true, why: "\($me) posted before \($route.since)"}
    # the chatgpt route counts only by this positional form, on the counted comment itself ($deep: never a receipt)
    elif $deep and ($c | chatgptform($route)) then
      {ok: true, why: "\($me) via \(($c | lines)[1] | clip) with \(($c | lines)[2] | clip)"}
    else
      ($c | routeline) as $rl
      | (if $deep then ($c | restatedline) else null end) as $sl
      | ([$rl, ($sl // "" | astranote)] | map(select(. != null))) as $ev
      # `bad` reads the whole route line (routewhole)
      | ([($c | routewhole), ($sl // "" | astranote)] | map(select(. != null))) as $evbad
      # a refused word counts even in a posted clause ("posted from chatgpt on the Mac")
      # (nothing is exempt here: the chatgpt route's only exception is `chatgptform`, above)
      | ([ $evbad[] | select(noasker | nonot | matches($route.bad)) ] | first) as $bad
      | ([ $ev[] | select(noasker | plain | matches($route.ok)) ] | first) as $good
      | ([ ($ev[], $evbad[], (($c | routenl) // empty)) | select(askerbad) ] | first) as $odd
      | (if $sl != null then ($sl | parensbad) else null end) as $pb
      | if $pb != null then {ok: false, why: "\($me) restates votes on a line whose parentheses \($pb): \($sl | clip)"}
        elif $odd != null then {ok: false, why: "\($me) has an asker phrase that is not `asked by <lane>`: \($odd | clip)"}
        elif $bad != null then {ok: false, why: "\($me) came by a Mac route: \($bad | clip)"}
        elif $good != null then {ok: true, why: "\($me) via \($good | clip)"}
        elif $sl != null then
          ($sl | citedastra | first) as $rid
          | ([ $cs[] | select(.id == $rid) ] | first) as $rc
          | if $rid == null then {ok: false, why: "\($me) restates votes but cites no gpt-6-astra comment, and has no build-1 route of its own"}
            elif $rc == null then {ok: false, why: "\($me) restates \($rid), which is not in this thread, and has no build-1 route of its own"}
            else routeby($rc; $route; $cs; false) as $r | {ok: $r.ok, why: "\($me) restates \($rid): \($r.why)"} end
        elif $rl == null then {ok: false, why: "\($me) has no route line, and was posted after \($route.since)"}
        else {ok: false, why: "\($me) has no build-1 route: \($rl | clip)"} end
    end;
def route($cs; $astra; $route):
  if $route == null or ($astra | startswith("approve:") | not) then "-"
  else ($astra | ltrimstr("approve:") | tonumber) as $id
    | ([ $cs[] | select(.id == $id) ] | first) as $c
    | if $c == null then "void:gpt-6-astra \($id) is not in this thread"
      else routeby($c; $route; $cs; true) | (if .ok then "ok:" else "void:" end) + (.why | gsub("\t"; " ")) end
  end;

# 6. named holds (holds.json's named)
# (holdnames, above holdof(), gives the holds a hold comment names)
# the hold comments that stand (standingof, as holdof() reads them), when each names its holds; "-" too while an after mark waits
# ($waits, item 7, not "-"): the release would end it as well
def namedof($ev; $waits):
  [ standingof($ev)[] | {id, names: holdnames} ]
  | if length == 0 or any(.[]; .names == null) or $waits != "-" then "-"
    else "\([.[].names[]] | unique | join(",")):\([.[].id | tostring] | join(","))" end;

# 7. `queue: after #<m>`
# the PR a comment's mark names, as main's reviewAfterOf reads it: its first line with text (firstline: a lane's name
# may come first, any case) starts `queue: after` as a whole word, then spaces, `#` and the number, which ends there
# or before a character that is no letter, digit, `-` or `_`; the number without its leading zeros, as a string;
# null for any other comment and for `#0`
def afterof: firstline as $s
  | if ($s | startswith("queue: after") | not) then null
    else ($s[12:]) as $r
    | if $r != "" and ($r[0:1] | test("[a-z0-9_-]")) then null
      else ($r | sub("^\\s+"; "") | capture("^#(?<d>[0-9]+)(?<x>.?)") // null) as $c
      | if $c == null or ($c.x | test("[a-z0-9_-]")) then null
        else ($c.d | sub("^0+"; "")) | if . == "" then null else . end end
      end
    end;
# the PRs a PR's open marks name, in the order first marked (PrReview.after): a first-line `queue: release` alone ends
# every mark before it; the queue's own comments mark nothing
def aftermarks($cs):
  reduce (($cs | ordered)[] | select(queuebody | not)) as $c ([];
    (if ($c | firstline) == "queue: release" then [] else . end)
    | ($c | afterof) as $m | if $m != null and (index([$m]) == null) then . + [$m] else . end);
# why the marks $ms hold the PR, as main's afterWaits says it, or "-" when every PR they name is merged. A PR in
# $open (the run's open PRs) is open; else $after (apilander.zsh's read of /pulls/<m>: "merged", "closed" or
# "unread:<why>") says; one it does not name could not be read
def afterwaits($ms; $open; $after):
  [ $ms[] | . as $m
    | {m: $m, s: (if $open[$m] then "open" else (($after // {})[$m] // "unread:not read in this run") end)}
    | select(.s != "merged") ] as $w
  | if ($w | length) == 0 then "-"
    else ($w | map("#" + .m)) as $names
    | "a `queue: after` mark holds it until \($names | join(" and ")) \(if ($names | length) == 1 then "is" else "are" end) merged: "
      + ($w | map("#\(.m) " + (if .s == "open" then "is open"
                                 elif .s == "closed" then "was closed unmerged, so it will not be merged"
                                 else "could not be read (\(.s | ltrimstr("unread:") | gsub("[\\t\\r\\n]"; " "))), so it is not known to be merged" end))
          | join("; "))
      + (if any($w[]; .s == "closed") then ". A comment whose first line is `queue: release` and nothing more lifts every after mark (the PR README, \"The review check\")" else "" end)
    end;

# 8. Carried PRs (`--arg mode carry`; apilander.zsh's carry check, the PR README's "The review check", holds item 5):
#    instead of the table, two kinds of row for apilander.zsh:
#    - `voted <m> <sha> <route>`: each 40-hex commit other than open PR #m's head that an opening vote of #m names
#      (`at head <sha>` or `review-of:`) and at which both families approve, as item 1 reads them (votep(): each
#      family's latest opening vote naming it approves and its latest ruling anywhere is no veto); <route> is item
#      4's column for the counted gpt-6-astra approve there ("-" when $route is null). Only these
#      commits' CI results are read, and main's reader judges each again before it counts.
#    - `carryok <n> <m> <lane> <id> <at> <over>`: a comment on open PR #n whose first line with text, after up to
#      three spaces, is exactly `<lane>: queue: carries #<m> ok`, or that followed by ` at <40 hex> over <40 hex>`
#      (main's carryLineOf, the form every refusal prints: core.carryLineToWrite) (any case; `#<m>` without leading
#      zeros): #m's owner lets #n carry #m's commits. <at> and <over> are the two heads, lowercased, or `-` for the
#      bare line. apilander.zsh counts it only when <lane> is #m's branch's lane, and a line with heads only while #n
#      and #m are at exactly those heads as read at selection (not read again before the POST).
def carryok: (lines | map(select(test("\\S"))) | first // "") as $l
  | ($l | capture("^ {0,3}(?<lane>[A-Za-z0-9][A-Za-z0-9._-]*): queue: carries #(?<m>[1-9][0-9]*) ok( at (?<at>[0-9a-f]{40}) over (?<over>[0-9a-f]{40}))?\\s*$"; "i") // null);
def carryrows($route):
  ($pulls | add | sort_by(.number))[] as $p | ($p.number | tostring) as $k | ($cm[0][$k] // []) as $cs
  | prep($cs) as $pc
  | ( ([ $pc[].tv[] | .heads[] | select(test("^[0-9a-f]{40}$")) ] | unique[] | select(. != $p.head.sha)) as $x
      | votep($pc; $x; "astra") as $a
      | select((votep($pc; $x; "claude") | startswith("approve:")) and ($a | startswith("approve:")))
      | ["voted", $p.number, $x, route($cs; $a; $route)] | @tsv ),
    ( $pc[].c | select(queuebody | not) | . as $c | carryok | select(. != null)
      | ["carryok", $p.number, .m, (.lane | ascii_downcase), $c.id, ((.at // "-") | ascii_downcase), ((.over // "-") | ascii_downcase)] | @tsv );

($ARGS.named.route // null) as $route
| ($ARGS.named.after // null) as $after
| if ($ARGS.named.mode // "") == "carry" then carryrows($route)
# `--arg mode marks`: `<n> TAB <marks>` a line, the marks being the table's column 18 (the test checks the PR under
# test's row, the first, against it; apilander.zsh's page-1 pass needs only the marks, to read their PRs in its
# page-2 call; the whole table there cost about 2 min a round at 191 open PRs)
elif ($ARGS.named.mode // "") == "marks" then
  ($pulls | add | sort_by(.number))[] as $p | ($cm[0][$p.number | tostring] // []) as $cs
  | [ $p.number, (aftermarks($cs) | if length == 0 then "-" else join(",") end) ] | @tsv
# any other mode is a mistake: refuse it rather than give the table in its place (a misspelt `marks` would have
# apilander.zsh read the table's head column as the marks)
elif ($ARGS.named.mode // "") != "" then error("select.jq: unknown --arg mode \(($ARGS.named.mode | tostring) | @json): carry, marks or none")
else
($pulls | add | sort_by(.number)) as $ps
| ([ $ps[] | {key: (.number | tostring), value: true} ] | from_entries) as $open
| ($cm[0]) as $cmap
| ($ci | map(select(.pr != null) | {key:(.pr|tostring), value:.}) | from_entries) as $cim
| $ps[] as $p | ($p.number|tostring) as $k | ($cmap[$k] // []) as $cs | $p.head.sha as $h
| prep($cs) as $pc
| holdeventsp($pc) as $ev
| ($cim[$k]) as $c
# Our CI's status (apilander.zsh passes its statuses already kept to our CI's own under the CI
# status setting: landerlib.zsh's lander_ciown)
| ([$c.statuses[]? | select(.context=="pacific-ci/test")] | first) as $st
| (if $c == null or $c.head != $h then "stale" else ($st.state // "none") end) as $cis
| (($st.description // "") | (capture("failed: (?<f>[^;]*)").f // "") | gsub(" ";"")) as $failed
| votep($pc; $h; "astra") as $astra
| aftermarks($cs) as $marks
| afterwaits($marks; $open; $after) as $waits
| [ $p.number, $h, $p.head.ref, (($p.head.repo.full_name // "") == "org/repo"), ($p.draft // false),
    ($p.title | gsub("\t";" ") | if . == "" then "-" else . end), votep($pc; $h; "claude"), $astra, $cis, ($failed | if . == "" then "-" else . end),
    holdof($ev), ($p | closes | if . == "" then "-" else . end), ($p.base.ref // "-"), ($p.mergeable | tostring),
    route($cs; $astra; $route), "-", namedof($ev; $waits),
    ($marks | if length == 0 then "-" else join(",") end), $waits ]
| @tsv
end
"##;

/// A build receipt program, from its shell script with its tool and route names made generic,
/// which a later change replaced with a LightScript program: one of the heaviest jq programs
/// the fleet ran, so the agreement test keeps it.
const BUILD_RECEIPT: &str = r##"env as $e | {commit: $e.R_SHA, tree: $e.R_TREE, ref: $e.R_REF, unlanded: ($e.R_PR != ""), pr: (if $e.R_PR == "" then null else ($e.R_PR|tonumber) end), target: "//:clip", sha256: $e.R_WANT, bytes: ($e.R_BYTES|tonumber), sha256_checked: ("on the build host and on " + $e.R_ME + " after copy-back; equal; re-read from the installed path after the rename, which must resolve to the install root recorded before the build, or the run fails"), compiler: $e.R_LSC, compiler_sha256: $e.R_LSCRAN, clang: $e.R_CLANG, tool: {clip_per_sha_sha256: $e.R_TOOL, remote_sha256: $e.R_TOOLR}, built_on: $e.R_HOST, reservation: {host: $e.R_RHOST, id: $e.R_RID, jobs: $e.R_JOBS, route: ("host-picker ssh job-runner, lane " + $e.R_LANE)}, build_started_et: $e.R_START, build_finished_et: $e.R_END, built_by: ("build-receipt (" + $e.R_LANE + ")"), linked: false}"##;

/// A vote checker's `classify` program, verbatim from its jq script, which
/// a later change replaced with a LightScript program: still one of the heaviest jq programs
/// the fleet ran, so the agreement test keeps it.
const FABLE_VOTE_CLASSIFY: &str = r##"[inputs] | (map(select(.type == "result")) | last) as $r
  | if $r == null or ($r.is_error // false) != true then "other"
    else (($r.result // "") | tostring) as $t | ($r.api_error_status // 0) as $s
      | if $s == 429 or $s == 529 or ($t | test("API Error: (429|529)|rate_limit_error|overloaded_error")) then "rate-limit"
        elif ($s == 400 and ($t | test("credit balance|billing"; "i"))) or ($t | test("credit balance is too low"; "i")) then "billing"
        else "other" end end"##;

/// The vote checker's `check` program, from the same script.
const FABLE_VOTE_CHECK: &str = r##"def fable: "claude-fable-5-2";
def three: ["Glob", "Grep", "Read"];
def no(w): {ok: false, why: w};
def empty_list(f): ((f // []) | length) == 0;
# The text of a tool_result: its content string, or its text blocks joined.
def result_text: if (.content | type) == "string" then .content
  elif (.content | type) == "array" then [.content[]? | select(type == "object" and .type == "text") | .text | strings] | join("\n")
  else "" end;
[inputs] as $all
| ($all | map(select(.type == "system" and .subtype == "init"))) as $inits
| ($all | map(select(.type == "assistant"))) as $as
| ($all | map(select(.type == "result"))) as $rs
| ([$as[] | .message.content[]? | select(type == "object" and .type == "tool_use")]) as $uses
| ([$all[] | select(.type == "user") | .message.content[]? | select(type == "object" and .type == "tool_result")
    | select((.is_error // false) == false)]) as $okres
| ([$okres[] | .tool_use_id]) as $okids
| ($uses | map(select(.name == "Read" and (.id as $i | $okids | index([$i])) != null))) as $reads
| ($reads | map(select(.input.file_path == ($review + "/diff.patch")))) as $diffreads
| ([$diffreads[] | .id as $i | $okres[] | select(.tool_use_id == $i) | result_text | split("\n")[]
    | capture("^ *(?<n>[0-9]{1,9})(\t|\u2192)")? | .n | tonumber]) as $shown
| if ($inits | length) != 1 then no("not exactly one system/init line")
  else $inits[0] as $init
  | if (($init.tools // []) | sort) != three then no("init does not offer exactly Read, Grep and Glob")
    elif (empty_list($init.mcp_servers) | not) then no("init lists MCP servers")
    elif (empty_list($init.skills) | not) then no("init lists skills")
    elif (empty_list($init.agents) | not) then no("init lists agents")
    elif (empty_list($init.plugins) | not) then no("init lists plugins")
    elif $init.cwd != $cwd then no("init cwd is not the empty folder")
    elif $init.model != fable then no("init model is not claude-fable-5-2")
    elif any($all[]; (.parent_tool_use_id // null) != null) then no("a line has a parent_tool_use_id (a sub-agent)")
    elif ($as | length) == 0 then no("no assistant message")
    elif any($as[]; .message.model != fable) then no("an assistant message model is not claude-fable-5-2")
    elif any($uses[]; .name | IN("Read", "Grep", "Glob") | not) then no("a tool other than Read, Grep or Glob was used")
    elif ($diffreads | length) == 0 then no("no successful Read of review/diff.patch (a blind vote)")
    elif ($shown | unique | map(select(. >= 1 and . <= $lines)) | length) != $lines
      then no("the Reads of review/diff.patch do not cover every line of it")
    elif ($rs | length) != 1 then no("not exactly one result line")
    elif $all[-1].type != "result" then no("the result line is not the last line")
    elif $rs[0].is_error != false then no("the result is an error")
    elif $rs[0].subtype != "success" then no("the result subtype is not success")
    elif (($rs[0].modelUsage // {}) | keys | length) == 0 then no("the result has no modelUsage")
    elif any(($rs[0].modelUsage | keys)[]; . != fable) then no("a modelUsage key is not claude-fable-5-2")
    else ($as[-1].message.id // "") as $fid
    | ($as | map(select(.message.id == $fid))) as $fm
    | ([$fm[] | .message.content[]? | select(type == "object" and .type == "text") | .text] | join("")) as $text
    | ($rs[0].stop_reason // $as[-1].message.stop_reason // "") as $stop
    | if $stop != "end_turn" then no("the stop reason is not end_turn")
      elif ($fid | type) != "string" or ($fid | test("^[A-Za-z0-9_-]{1,128}$") | not) then no("the final message id is missing or malformed")
      elif any($fm[] | .message.content[]?; type == "object" and .type == "tool_use") then no("the final message holds a tool_use")
      elif $text == "" then no("the final message has no text")
      elif $text != $rs[0].result then no("the final message text is not the result text")
      elif ([$text | split("\n")[] | select(test("\\S"))] | last // "") as $vl
        | ($vl != "Verdict: approve (" + fable + ") at head " + $head and $vl != "Verdict: changes_needed (" + fable + ") at head " + $head)
        then no("the final message does not end on its verdict line for this head")
      else {ok: true, model: $as[-1].message.model, id: $fid,
        tools: ("Read:\($uses | map(select(.name == "Read")) | length),Grep:\($uses | map(select(.name == "Grep")) | length),Glob:\($uses | map(select(.name == "Glob")) | length)"),
        reads: ($reads | map(select((.input.file_path // "") | startswith($clone + "/"))) | length),
        final: $text}
      end
    end
  end"##;

/// A JSON string for `s`.
fn serde_json_quote(s: &str) -> String {
    let mut q = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            '\n' => q.push_str("\\n"),
            '\t' => q.push_str("\\t"),
            c if (c as u32) < 0x20 => q.push_str(&format!("\\u{:04x}", c as u32)),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

/// A running `lsc json` whose standard input the test writes as it goes and
/// whose output lines it reads with a deadline: a regression that holds
/// output back fails the test after `LINE_WAIT`, with the child killed,
/// rather than hanging it.
struct Live {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<String>,
}

const LINE_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

impl Live {
    fn start(args: &[&str]) -> Live {
        use std::io::{BufRead, BufReader};
        let mut child = Command::new(lsc_test_compiler::path())
            .arg("json")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let stdin = child.stdin.take();
        Live { child, stdin, lines }
    }

    fn write(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(bytes).unwrap();
        stdin.flush().unwrap();
    }

    /// The next output line, which must come within `LINE_WAIT` while
    /// standard input stays open.
    fn line(&mut self, what: &str) -> String {
        match self.lines.recv_timeout(LINE_WAIT) {
            Ok(line) => line,
            Err(_) => {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!("{what}: no output line within {LINE_WAIT:?} while standard input was open");
            }
        }
    }

    /// Closes standard input; the exit status, which must come within
    /// `LINE_WAIT`.
    fn finish(mut self) -> Option<i32> {
        drop(self.stdin.take());
        let started = std::time::Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            if started.elapsed() > LINE_WAIT {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!("lsc json did not exit within {LINE_WAIT:?} of its input's end");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// The exit status of `lsc json args...` while its standard input stays
/// open and idle: it must exit within `LINE_WAIT` without reading it.
fn status_with_idle_stdin(args: &[&str]) -> Option<i32> {
    let mut child = Command::new(lsc_test_compiler::path())
        .arg("json")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let open = child.stdin.take();
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if started.elapsed() > LINE_WAIT {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    drop(open);
    status
}

/// Each value runs as soon as it ends (here at its closing brace): the
/// first output prints while the producer still holds the pipe open, as
/// jq's does.
#[test]
fn each_value_prints_as_it_comes() {
    let mut live = Live::start(&["-c", ".a"]);
    live.write(b"{\"a\":\n 1}\n");
    assert_eq!(live.line("the first value"), "1");
    live.write(b"{\"a\":2}");
    let status = {
        drop(live.stdin.take());
        let second = live.line("the last value, at the input's end");
        assert_eq!(second, "2");
        live.finish()
    };
    assert_eq!(status, Some(0));
}

/// The program compiles before any input is read: a producer that never
/// ends does not hold back the compile error, nor that of a variable
/// nothing defines, and a program of only comments is no program.
#[test]
fn the_program_compiles_before_the_input_is_read() {
    assert_eq!(status_with_idle_stdin(&[".["]), Some(3), "it waited on standard input before compiling");
    for args in [&["$nope"][..], &["-e", "$nope"][..], &["# only a comment"][..], &["#a\n  # b\n"][..]] {
        assert_eq!(status_with_idle_stdin(args), Some(3), "{args:?}: it waited, or did not refuse");
    }
    // With no input at all, as jq: 3, not 0 or -e's 4.
    for args in [&["$nope"][..], &["-e", "$nope"][..], &["-n", "# c"][..]] {
        let o = json(args, "");
        assert_eq!(o.status.code(), Some(3), "{args:?}: {}", err(&o));
        assert_eq!(out(&o), "", "{args:?}");
    }
    assert!(err(&json(&["$nope"], "")).contains("$nope is not defined"));
    let comments = file("comments.jq", "# a program of comments only\n# prints nothing\n");
    let o = json(&["-f", &comments], "1");
    assert_eq!((o.status.code(), out(&o)), (Some(3), String::new()), "{}", err(&o));
    // A defined one, and $ARGS and $ENV with --env, compile.
    assert_eq!(ok(&["-n", "-c", "--arg", "x", "1", "[$x, $ARGS.named.x]"], ""), "[\"1\",\"1\"]\n");
}

/// $ENV and `env` are empty unless --env asks for the environment, and a
/// program that names them without it is refused, never silently empty.
#[test]
fn the_environment_only_with_env() {
    for program in ["$ENV.HOME", "env.HOME", "env | keys"] {
        let o = json(&["-n", program], "");
        assert_eq!(o.status.code(), Some(2), "{program}: {}", out(&o));
        assert!(err(&o).contains("--env"), "{}", err(&o));
    }
    let o = Command::new(lsc_test_compiler::path())
        .args(["json", "--env", "-n", "-r", "$ENV.LSC_JSON_PROBE, env.LSC_JSON_PROBE"])
        .env("LSC_JSON_PROBE", "here")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out(&o), "here\nhere\n", "{}", err(&o));
    // Nor is the word in a plain string.
    assert_eq!(ok(&["-n", "-c", r#"["env", "$ENV", {"env": 1}]"#], ""), "[\"env\",\"$ENV\",{\"env\":1}]\n");
    // A field or key named env is no read of the environment.
    assert_eq!(ok(&["-c", "{env: .env}"], r#"{"env":1}"#), "{\"env\":1}\n");
}

/// Status 141, with no message, when standard output's reader has gone,
/// as `jq ... | head -1` shows in a shell.
#[test]
#[cfg(unix)]
fn a_gone_reader_is_a_quiet_141() {
    let mut child = Command::new(lsc_test_compiler::path())
        .args(["json", "-n", "range(300000)"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let done = child.wait_with_output().unwrap();
    assert_eq!(done.status.code(), Some(141), "{}", err(&done));
    assert_eq!(err(&done), "");
}

/// The reviews' third round: words that start `-` and no letter are
/// programs, `--indent -1` is a tab, a repeated file name is never opened,
/// bad JSON that `input` reaches is a runtime error (5), and a call inside a
/// nested interpolation still reads.
#[test]
fn third_round_edges() {
    assert_eq!(ok(&["-n", "-(1)"], ""), "-1\n");
    assert_eq!(ok(&["--indent", "-1", "."], "[1]"), "[\n\t1\n]\n");
    let missing = dir().join("never.txt");
    let missing = missing.to_str().unwrap();
    assert_eq!(ok(&["-n", "-r", "--arg", "x", "kept", "--rawfile", "x", missing, "$x"], ""), "kept\n");
    assert_eq!(ok(&["-n", "-r", "--arg", "x", "kept", "--slurpfile", "x", missing, "$x"], ""), "kept\n");
    let o = json(&["-n", "input"], "{");
    assert_eq!(o.status.code(), Some(5), "{}", err(&o));
    assert_eq!(ok(&["-n", r##""\("#") \(input)""##], "42"), "\"# 42\"\n");
    assert_eq!(ok(&["-n", "-c", r#"{"input": 1}"#], ""), "{\"input\":1}\n");
}

/// Each construct lib/jsonpath's subset refuses (docs/l3-jsonpath.md, the
/// jq subset, item 8) is status 3 with a message that names it, before any
/// input is read.
#[test]
fn what_the_subset_refuses_is_status_3_and_named() {
    for (program, names) in [
        ("label $out | 1", "`label`"),
        (r#"import "a" as a; 1"#, "`import`"),
        (". as [$a, $b] | $a", "destructuring"),
        (".[] ?// $x | 1", "`?//`"),
        ("$__loc__", "`$__loc__`"),
        ("@base32", "@base32"),
        ("tostream", "`tostream`"),
        ("input_line_number", "`input_line_number`"),
    ] {
        let o = json(&["-n", program], "");
        assert_eq!(o.status.code(), Some(3), "{program}: {}", err(&o));
        assert!(err(&o).contains(names), "{program}: {}", err(&o));
    }
}

/// A large input runs in time linear in its size: 100,000 JSON lines from
/// a file and from standard input, and one document of 100,000 lines (the
/// review measured 3 minutes for a 14 MB file of lines before the fix).
#[test]
fn a_large_input_runs_in_linear_time() {
    let lines: String =
        (0..100_000).map(|i| format!("{{\"i\":{i},\"s\":\"xxxxxxxxxxxxxxxxxxxx\"}}\n")).collect();
    let path = file("big.jsonl", &lines);
    let pretty: String = format!(
        "[\n{}\n]\n",
        (0..100_000).map(|i| format!("  {{\"i\": {i}}}")).collect::<Vec<_>>().join(",\n")
    );
    let doc = file("big-pretty.json", &pretty);
    let every: String = (0..100_000).map(|i| format!("{i}\n")).collect();
    // One line of 2,000,001 numbers, about 4 MB, which standard input gives
    // in many reads: each byte is looked at once, whatever the reads.
    let long_line = format!("[{}1]\n", "1,".repeat(2_000_000));
    // The compiler may be built on first use: not inside the timing.
    lsc_test_compiler::path();
    for (args, input, want) in [
        (vec!["-c", ".i", path.as_str()], "", every.as_str()),
        (vec!["-c", ".i"], lines.as_str(), every.as_str()),
        (vec!["-c", ".[99999].i", doc.as_str()], "", "99999\n"),
        (vec!["-c", "length"], long_line.as_str(), "2000001\n"),
    ] {
        let started = std::time::Instant::now();
        let o = json(&args, input);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {}", err(&o));
        assert!(
            out(&o) == want,
            "{args:?}: the output differs ({} bytes, want {})",
            o.stdout.len(),
            want.len()
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "{args:?} took {:?}",
            started.elapsed()
        );
    }
}

/// The fourth round: a comment between an object
/// key and its colon is still a key, so `-n` reads nothing and `env` as a
/// key is no read of the environment.
#[test]
fn a_comment_after_a_key_keeps_it_a_key() {
    for (program, want) in [
        ("{input # note\n: 1}", "{\"input\":1}"),
        ("{inputs # note\n: 1}", "{\"inputs\":1}"),
        ("{a: 1, input # note\n: 2}", "{\"a\":1,\"input\":2}"),
    ] {
        let mut child = Command::new(lsc_test_compiler::path())
            .args(["json", "-n", "-c", program])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Standard input stays open: a program that read it would wait.
        let open = child.stdin.take();
        let started = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            if started.elapsed() > LINE_WAIT {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{program:?}: it waited on standard input");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(open);
        let o = child.wait_with_output().unwrap();
        assert_eq!((o.status.code(), out(&o)), (Some(0), format!("{want}\n")), "{program:?}: {}", err(&o));
    }
    assert_eq!(ok(&["-n", "-c", "{env # note\n: 1}"], ""), "{\"env\":1}\n");
    // A real call after a comment still reads.
    assert_eq!(ok(&["-n", "-c", "# input\n[inputs]"], "1 2"), "[1,2]\n");
}

/// `now` is read for each run, so values that come apart see times apart.
#[test]
fn now_is_read_for_each_run() {
    let mut live = Live::start(&["now"]);
    live.write(b"1\n");
    let first: f64 = live.line("the first value").parse().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    live.write(b"2\n");
    let second: f64 = live.line("the second value").parse().unwrap();
    assert_eq!(live.finish(), Some(0));
    assert!(second - first >= 1.0, "now gave {first} then {second}, 1.5 s apart");
}

/// A line that ends one value and opens the next runs the first at once,
/// and a long line is not withheld past its end.
#[test]
fn a_finished_value_is_not_held_back_by_the_next() {
    let mut live = Live::start(&["-c", "."]);
    live.write(b"1 [\n");
    assert_eq!(live.line("the 1 before the open ["), "1");
    live.write(b"2,\n3] \"s\" {\"a\":\n");
    assert_eq!(live.line("the closed list"), "[2,3]");
    assert_eq!(live.line("the string"), "\"s\"");
    live.write(b"1}\n");
    assert_eq!(live.line("the object"), "{\"a\":1}");
    // A bracket or quote right after a scalar starts the next value.
    live.write(b"1[\n");
    assert_eq!(live.line("the 1 before the adjacent ["), "1");
    live.write(b"2]null{\n");
    assert_eq!(live.line("the list"), "[2]");
    assert_eq!(live.line("the null before the adjacent {"), "null");
    live.write(b"\"a\":1}7\"s\"\n");
    assert_eq!(live.line("the object"), "{\"a\":1}");
    assert_eq!(live.line("the 7 before the adjacent quote"), "7");
    assert_eq!(live.line("the string"), "\"s\"");
    assert_eq!(live.finish(), Some(0));
    // A closing bracket with nothing open is bad JSON at once, after the
    // values before it.
    let o = json(&["-c", "."], "1 ] 2\n");
    assert_eq!((o.status.code(), out(&o)), (Some(2), "1\n".to_string()), "{}", err(&o));
}

/// Input that is not UTF-8 is status 2 after the values that end before
/// the bad byte, whatever the reads' sizes: from standard input and a file,
/// streamed or read whole for `input`/`inputs` (with or without -n); with
/// -s, which runs once on all of it, nothing runs.
#[test]
fn bad_utf8_keeps_the_values_before_it() {
    let bytes_run = |args: &[&str], input: &[u8]| {
        let mut child = Command::new(lsc_test_compiler::path())
            .arg("json")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let input = input.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
        child.wait_with_output().unwrap()
    };
    let input: &[u8] = b"1\n2\n\xff3\n4\n";
    let path = dir().join("bad-utf8-whole.jsonl");
    std::fs::write(&path, input).unwrap();
    let path = path.to_str().unwrap();
    for (args, want) in [
        (vec!["-c", "."], "1\n2\n"),
        (vec!["-nc", "inputs"], "1\n2\n"),
        (vec!["-c", "., inputs"], "1\n2\n"),
        (vec!["-nc", "[inputs]"], "[1,2]\n"),
        (vec!["-s", "-c", "."], ""),
        (vec!["-R", "."], "\"1\"\n\"2\"\n"),
    ] {
        let o = bytes_run(&args, input);
        assert_eq!((o.status.code(), out(&o)), (Some(2), want.to_string()), "{args:?} on stdin: {}", err(&o));
        assert!(err(&o).contains("standard input is not UTF-8"), "{args:?}: {}", err(&o));
        let mut with_file = args.clone();
        with_file.push(path);
        let o = json(&with_file, "");
        assert_eq!((o.status.code(), out(&o)), (Some(2), want.to_string()), "{with_file:?}: {}", err(&o));
        assert!(err(&o).contains("is not UTF-8"), "{with_file:?}: {}", err(&o));
    }
    // Only values that end before the bad byte: `2` runs on into it.
    let o = bytes_run(&["-c", "."], b"1 2\xff\n");
    assert_eq!((o.status.code(), out(&o)), (Some(2), "1\n".to_string()), "{}", err(&o));
    // The same bytes in two reads give the same: the 2 ends at the space.
    let mut live = Live::start(&["-c", "."]);
    live.write(b"1 2");
    assert_eq!(live.line("the 1"), "1");
    live.write(b" \xff\n");
    assert_eq!(live.line("the 2, ended by the space"), "2");
    assert_eq!(live.finish(), Some(2));
    // A character a read cuts in two is held for the next read.
    let mut live = Live::start(&["-c", "."]);
    live.write(b"\"\xc3");
    std::thread::sleep(std::time::Duration::from_millis(200));
    live.write(b"\xa9\"\n");
    assert_eq!(live.line("the string with a cut character"), "\"\u{e9}\"");
    assert_eq!(live.finish(), Some(0));
}

/// The exit status is jq's main loop's: the last value's, a failure on an
/// earlier value alone leaving 0, and under -e the last output's when the
/// last value printed nothing; the same when the values run in separate
/// pieces (here, separate files); bad JSON that `inputs` reaches is 5.
#[test]
fn exit_statuses_add_up_as_jq_s() {
    let a = file("status-a.json", "1\n");
    let b = file("status-b.json", "2\n");
    let cases: Vec<(Vec<&str>, &str, Option<i32>, &str)> = vec![
        (vec![r#"if . == 1 then error("bad") else . end"#], "1\n2\n", Some(0), "2\n"),
        (vec![r#"if . == 2 then error("bad") else . end"#], "1\n2\n", Some(5), "1\n"),
        (vec!["-e", r#"if . == 1 then error("x") else empty end"#], "1\n2\n", Some(4), ""),
        (vec!["-e", "if . == 1 then false else empty end"], "1\n2\n", Some(1), "false\n"),
        (vec!["-e", r#"if . == 1 then (1, error("x")) else empty end"#], "1\n2\n", Some(4), "1\n"),
        (vec!["-c", "., inputs"], "1 {", Some(5), "1\n"),
    ];
    for (args, input, status, stdout) in &cases {
        let o = json(args, input);
        assert_eq!(
            (o.status.code(), out(&o)),
            (*status, stdout.to_string()),
            "{args:?} on {input:?}: {}",
            err(&o)
        );
        let mut split = args.clone();
        if *input == "1\n2\n" {
            split.extend_from_slice(&[&a, &b]);
            let o = json(&split, "");
            assert_eq!((o.status.code(), out(&o)), (*status, stdout.to_string()), "{split:?}: {}", err(&o));
        }
    }
    if let Some(jq) = host_jq() {
        let mut differ = Vec::new();
        for (args, input, _, _) in &cases {
            differ.extend(differs(jq, &[], args, input, &[]));
            if *input == "1\n2\n" {
                let mut split = args.clone();
                split.extend_from_slice(&[&a, &b]);
                differ.extend(differs(jq, &[], &split, "", &[]));
            }
        }
        assert!(differ.is_empty(), "lsc json and jq differ:\n{}", differ.join("\n"));
    }
}

/// A runtime error names the value's place in the whole stream, counting
/// each value, not each line or each run.
#[test]
fn errors_count_values_across_runs() {
    let a = file("count-a.json", "1 2\n");
    let b = file("count-b.json", "3\n");
    let o = json(&[r#"if . == 3 then error("x") else empty end"#, &a, &b], "");
    assert_eq!(o.status.code(), Some(5), "{}", err(&o));
    assert!(err(&o).contains("(at <stdin>:3)"), "{}", err(&o));
}

/// `--help` on a standard output that fails is status 2 with a message.
#[test]
#[cfg(target_os = "linux")]
fn help_on_a_failed_write_is_status_2() {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let o = Command::new(lsc_test_compiler::path())
        .args(["json", "--help"])
        .stdin(Stdio::null())
        .stdout(full)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", err(&o));
    assert!(err(&o).contains("could not write standard output"), "{}", err(&o));
}

/// Many files with no line end each run in time linear in their total: the
/// stream takes each file's bytes once, never again with the next file's
/// (the review measured the old split of all held text, quadratic here),
/// and each value prints as its file ends it.
#[test]
fn many_files_without_line_ends_run_in_linear_time() {
    let pad = "x".repeat(2000);
    let folder = dir().join("nonl");
    std::fs::create_dir_all(&folder).unwrap();
    // Short names, relative to the folder the child runs in: 10,000
    // absolute paths would pass macOS's 256 KiB argument limit.
    let mut names = Vec::new();
    let mut want = String::new();
    for i in 0..10_000 {
        let name = format!("{i}.json");
        std::fs::write(folder.join(&name), format!("{{\"i\":{i},\"p\":\"{pad}\"}}")).unwrap();
        names.push(name);
        want.push_str(&format!("{i}\n"));
    }
    // Absolute, as the child runs in another folder (LSC_TEST_COMPILER may
    // name a relative path).
    let lsc = std::fs::canonicalize(lsc_test_compiler::path()).unwrap();
    let started = std::time::Instant::now();
    let o = Command::new(&lsc)
        .args(["json", "-c", ".i"])
        .args(&names)
        .current_dir(&folder)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o) == want, "the output differs ({} bytes, want {})", o.stdout.len(), want.len());
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "10,000 files took {:?}",
        started.elapsed()
    );
    // Read whole, with -s, they are joined once too.
    let started = std::time::Instant::now();
    let o = Command::new(&lsc)
        .args(["json", "-s", "-c", "map(.i) | length"])
        .args(&names)
        .current_dir(&folder)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!((o.status.code(), out(&o)), (Some(0), "10000\n".to_string()), "{}", err(&o));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "10,000 files with -s took {:?}",
        started.elapsed()
    );
}

/// The fifth review at 6c2802ac: only JSON's four
/// whitespace bytes are no input, so a vertical tab, form feed or no-break
/// space after a value is bad JSON (2) wherever a read cuts it; and a
/// parse error that `input` or `inputs` reaches is delivered once, so a
/// program that catches it succeeds, as in jq.
#[test]
fn other_whitespace_is_bad_json_and_a_caught_parse_error_is_spent() {
    for input in ["1 \u{b}", "1 \u{c}", "1 \u{a0}", "1\n\u{b}\n", "\u{b}"] {
        let want = if input.starts_with('1') { "1\n" } else { "" };
        let o = json(&["-c", "."], input);
        assert_eq!((o.status.code(), out(&o)), (Some(2), want.to_string()), "{input:?}: {}", err(&o));
        let path = file("other-space.json", input);
        let o = json(&["-c", ".", &path], "");
        assert_eq!(
            (o.status.code(), out(&o)),
            (Some(2), want.to_string()),
            "{input:?} in a file: {}",
            err(&o)
        );
    }
    // Cut by reads: the vertical tab in a read of its own.
    let mut live = Live::start(&["-c", "."]);
    live.write(b"1 ");
    assert_eq!(live.line("the 1"), "1");
    std::thread::sleep(std::time::Duration::from_millis(200));
    live.write(b"\x0b");
    assert_eq!(live.finish(), Some(2));
    let programs = [
        r#"(try input catch "caught"), inputs"#,
        r#"(try inputs catch "caught"), inputs"#,
        r#"(try first(inputs) catch "caught"), inputs"#,
        r#"(try limit(2; inputs) catch "caught"), inputs"#,
    ];
    for program in programs {
        // jq may read on past bad text (the next line, read or file); lsc
        // json does not, and says so with status 2 rather than end short.
        let spaced = format!("1 X{}2", " ".repeat(5000));
        for input in ["1 X\n2\n", "1 \"\\q\n2\n", "1 X 2\n", spaced.as_str(), "1 X\n"] {
            let o = json(&["-c", program], input);
            assert_eq!(
                (o.status.code(), out(&o)),
                (Some(2), "\"caught\"\n".to_string()),
                "{program} on {input:?}"
            );
            assert!(err(&o).contains("is not read (jq may read on past it)"), "{program}: {}", err(&o));
        }
        // Two files, the first ending in bad text: jq reads the second;
        // lsc json, which joins them, says it did not.
        for (n, bad) in ["1 X ", "1 X", "1 ]", "1 }", "1 [1,]", "1 {\"a\":}", "1 X]", "1 [X]", "1 \"\\q\""]
            .iter()
            .enumerate()
        {
            let first = file(&format!("bad-then-2-a{n}.json"), bad);
            let second = file("bad-then-2-b.json", "2");
            let o = json(&["-c", program, &first, &second], "");
            assert_eq!(
                (o.status.code(), out(&o)),
                (Some(2), "\"caught\"\n".to_string()),
                "{program} on {bad:?} then 2"
            );
        }
        let o = json(&["-c", program], "1 {");
        assert_eq!(
            (o.status.code(), out(&o), err(&o)),
            (Some(0), "\"caught\"\n".to_string(), String::new()),
            "{program}"
        );
    }
    if let Some(jq) = host_jq() {
        let mut differ = Vec::new();
        for program in programs {
            differ.extend(differs(jq, &[], &["-c", program], "1 {", &[]));
        }
        differ.extend(differs(jq, &[], &["-nc", r#"(try [inputs] catch "caught"), [inputs]"#], "1 {", &[]));
        // An error at the input's end, with whitespace after: the same as jq.
        for program in programs {
            differ.extend(differs(jq, &[], &["-c", program], "1 {\n  \n", &[]));
        }
        assert!(differ.is_empty(), "lsc json and jq differ:\n{}", differ.join("\n"));
    }
}

/// Many lines of bad JSON take time linear in their number: the input is
/// split once, and the run stops at the first error (jq's own loop does).
#[test]
fn many_bad_lines_run_in_linear_time() {
    let input = format!("1\n{}", "X\n".repeat(200_000));
    lsc_test_compiler::path();
    for args in [&["-c", "."][..], &["-c", "., (try input catch \"c\")"][..], &["-nc", "[inputs]"][..]] {
        let started = std::time::Instant::now();
        let o = json(args, &input);
        assert!(matches!(o.status.code(), Some(2) | Some(5)), "{args:?}: {:?} {}", o.status.code(), err(&o));
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "{args:?} took {:?}",
            started.elapsed()
        );
    }
}

/// Bytes that no later byte can make UTF-8 are refused at once, with status
/// 2, while the producer still holds standard input open; only a start of
/// a character that more bytes could finish waits for them.
#[test]
fn impossible_utf8_is_refused_without_waiting() {
    for bad in
        [&b"\xff"[..], b"\xc0", b"\xc1", b"\xf5", b"\xe0\x80", b"\xed\xa0", b"\xf4\x90", b"\xf0\x80", b"\x80"]
    {
        let mut child = Command::new(lsc_test_compiler::path())
            .args(["json", "-c", "."])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(b"1\n").unwrap();
        stdin.write_all(bad).unwrap();
        stdin.flush().unwrap();
        let started = std::time::Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if started.elapsed() > LINE_WAIT {
                child.kill().unwrap();
                child.wait().unwrap();
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        drop(stdin);
        assert_eq!(
            status.and_then(|s| s.code()),
            Some(2),
            "{bad:x?}: it waited on the open pipe, or did not refuse"
        );
        let o = child.wait_with_output().unwrap();
        assert_eq!(out(&o), "1\n", "{bad:x?}");
    }
    // A character cut after its second byte, finished by the next read.
    let mut live = Live::start(&["-c", "."]);
    live.write(b"\"\xe2\x82");
    std::thread::sleep(std::time::Duration::from_millis(200));
    live.write(b"\xac\"\n");
    assert_eq!(live.line("the euro sign"), "\"\u{20ac}\"");
    assert_eq!(live.finish(), Some(0));
    // A 4-byte character cut after its third byte.
    let mut live = Live::start(&["-c", "."]);
    live.write(b"\"\xf0\x9f\x98");
    std::thread::sleep(std::time::Duration::from_millis(200));
    live.write(b"\x80\"\n");
    assert_eq!(live.line("the grinning face"), "\"\u{1f600}\"");
    assert_eq!(live.finish(), Some(0));
}

/// The sixth review at 1e57ed36: a word before `,` or `}`
/// inside an object may be a call, as lib/jsonpath reads `0, inputs, 2` as
/// one expression inside an object's `if` or `def`, so only a word before
/// `:` is a key; the scan errs towards reading, and towards refusing `env`.
#[test]
fn a_call_inside_an_object_s_comma_expression_reads() {
    for program in ["{a: if true then 0, inputs, 2 else 0 end}", "{a: def f: 0, inputs, 2; f}"] {
        let o = json(&["-nc", program], "7\n8\n");
        assert!(
            out(&o).contains("{\"a\":7}\n{\"a\":8}\n"),
            "{program}: {:?} {} {}",
            o.status.code(),
            out(&o),
            err(&o)
        );
    }
    let o = json(&["-nc", "{a: if true then 0, input, 2 else 0 end}"], "7\n8\n");
    assert!(out(&o).contains("{\"a\":7}\n"), "input: {:?} {} {}", o.status.code(), out(&o), err(&o));
    for program in ["{a: if true then 0, env, 2 else 0 end}", "{a, env}"] {
        let o = json(&["-nc", program], "");
        assert_eq!(o.status.code(), Some(2), "{program}: {}", out(&o));
        assert!(err(&o).contains("--env"), "{program}: {}", err(&o));
    }
    // A shorthand key is `.input`, as jq reads it; lsc json reads the input
    // for it all the same, and gives jq's output.
    assert_eq!(ok(&["-nc", "{a: 1, input}"], "5"), "{\"a\":1,\"input\":null}\n");
}

//! `lsc json [flags] '<jq program>' [file ...]`: jq's command line over
//! lib/jsonpath's jq (compiler/lsc2/json_tool.lsc), so a script's `jq` call ports one for one. Each
//! flag, files and standard input, the exit statuses, and, where the host has `jq`,
//! agreement with it on filters taken from real shell scripts.
//!
//! CI runs this suite on each change to lsc2's source: it picks the
//! suites whose text names support/lsc2.rs, as this line does.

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

/// Filters from shell scripts, kept here as fixtures (a tool hook's JSON input,
/// release lists and a release manifest, a pull request's state, and paged
/// pull-request and commit lists), each with its flags and an input, run by
/// `lsc json` and by the host's `jq`: the same output and status. The host
/// must have `jq`: one without fails, unless `LSC_JSON_SKIP_JQ=1` says to skip.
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
        // a tool hook's JSON input: its cwd and the command it was given
        (vec!["-r", ".cwd // empty"], hook),
        (vec!["-r", ".tool_input.command // empty"], hook),
        (vec!["-r", ".tool_input.command // empty"], "{}"),
        // a release list: a commit id, the stable `lsc-` tags with a given
        // asset, a tag's assets, and a release manifest's checked fields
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
        // a release manifest's targets as report lines, and a release list
        // with a field deleted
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
        // a pull request's state as one line
        (
            vec!["-r", "[.state, .merged, .head.sha, .base.ref] | map(tostring) | join(\" \")"],
            r#"{"state":"open","merged":false,"head":{"sha":"abc"},"base":{"ref":"main"}}"#,
        ),
        // paged pull-request and commit lists, and an error file's HTTP status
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

/// The heaviest jq calls from those scripts: a long report program run with `-f` and
/// three `--slurpfile`s, two `--argjson`s and an `--arg` (`INDEX_JQ`, a
/// package index's report written for this test in place of an old script's
/// program of the same shape); a build receipt (`env as $e`, which `lsc json`
/// reads with `--env`), kept here from the shell script a LightScript program
/// replaced; and a transcript checker's `classify` and `check` over a
/// stream-json transcript (an agent run must have used only the allowed tools
/// and read a given file in full), and its `-j '.final'`, kept here from a jq
/// script a later change replaced.
#[test]
fn agrees_with_jq_on_the_fleets_heaviest_calls() {
    let Some(jq) = host_jq() else { return };
    let mut differ = Vec::new();

    // The package index's report (INDEX_JQ, below) on fixtures: two pages
    // of packages, their reviews and their download records.
    let index = file("index.jq", INDEX_JQ);
    let sha = "abc1234def5678abc1234def5678abc1234def56";
    let pkgs = file(
        "index-pkgs.json",
        r#"[{"name":"inkwell","version":"2.1.0","repo":{"url":"https://git.example.com/ink/inkwell"},
             "deprecated":false,"summary":"Ink for terminals","base":"2.x","stable":true,
             "description":"Licensed under MIT. Not licensed as GPL-2.0.",
             "maintainers":["Ana-Li","ana-li","Bo"]}]
           [{"name":"bramble","version":"0.9.3","repo":{"url":"https://code.example.org/bramble"},
             "deprecated":true,"summary":"Hedges for build graphs","stable":false,
             "description":"Not licensed under GPL-3.0; licensed as Apache-2.0","maintainers":[]}]"#,
    );
    let review = |id: u32, body: &str| {
        format!(
            r#"{{"id":{id},"created_at":"2026-11-12T10:{:02}:00Z","author":"r{id}","body":{}}}"#,
            id % 60,
            serde_json_quote(body)
        )
    };
    let inkwell = [
        review(1001, "Rating: 5/5 (maintainer) for 2.1.0\n\nWorks well."),
        review(1002, "Rating: 4/5 (user)\nfor-version: 2.1\n\nLicence: MIT (read the source).\nNo issues."),
        review(1003, "requires: quill"),
        review(1004, "ana-li: index: flag (docs)"),
        review(1005, "ana-li: index: unflag"),
        review(1006, "Rating: 4/5 (user) for 2.0.1\nLicence: see review 1002."),
        review(1007, "Rating: 3/5 (maintainer) for 2.0.1"),
        review(1008, &format!("Ana-Li: verified 2.1.0 ok at {sha}")),
    ];
    let bramble = [
        review(2001, "Rating: 2/5 (user) for 0.9.3\nIssue: crashes on empty input (users on 0.9.3)."),
        review(2002, "tom-ek: index: flag until fixed (crash)\nindex: flag (docs)"),
        review(2003, "moderators: requires: thornset"),
        review(2004, "Rating: 4/5 (maintainer)\nfor-version: 0.9.3\nLicence: Apache-2.0 (see review 2001)."),
        review(2005, "Tom-Ek: verified 0.9.2 ok"),
        review(2006, "index-tidy: tagged 0.9.3"),
    ];
    let reviews = file(
        "index-reviews.json",
        &format!(r#"{{"inkwell": [{}], "bramble": [{}]}}"#, inkwell.join(","), bramble.join(",")),
    );
    let dl = file(
        "index-dl.json",
        r#"{"pkg":"inkwell","version":"2.1.0","weekly":1200,
            "checks":[{"context":"build/test","state":"failure",
                       "description":"failed: parse , render; 2 of 40"}]}
           {"pkg":"bramble","version":"0.9.2","weekly":40,"checks":[]}"#,
    );
    let empty_dl = file("index-nodl.json", "");
    let early = r#"{"since":"2026-11-01T00:00:00Z","allow":"mit|apache","deny":"gpl"}"#;
    let later = r#"{"since":"2026-12-01T00:00:00+00:00","allow":"mit|apache","deny":"gpl"}"#;
    let index_args = |policy: &'static str, deps: &'static str, mode: Option<&'static str>, dl: &str| {
        let mut args: Vec<String> = vec!["-n".to_string(), "-r".to_string()];
        if let Some(m) = mode {
            args.extend(["--arg", "mode", m].map(String::from));
        }
        for (name, path) in [("pkgs", pkgs.as_str()), ("rv", reviews.as_str()), ("dl", dl)] {
            args.extend(["--slurpfile", name, path].map(String::from));
        }
        args.extend(["--argjson", "policy", policy].map(String::from));
        args.extend(["--argjson", "deps", deps].map(String::from));
        args.extend(["-f".to_string(), index.clone()]);
        args
    };
    // The plain report runs: one row per package, by name, so the agreement
    // below is over the whole program's output, not two failures that agree.
    let words = index_args("null", "null", None, dl.as_str());
    let report = json(&words.iter().map(|w| w.as_str()).collect::<Vec<_>>(), "");
    let text = out(&report);
    let rows: Vec<&str> = text.lines().collect();
    let want = [
        "bramble\t0.9.3\tcode.example.org\ttrue\tHedges for build graphs\t\
         low:2001\t4:2004\tstale\t-\tflagged\t",
        "inkwell\t2.1.0\tgit.example.com\tfalse\tInk for terminals\t\
         4:1002\t5:1001\tfailure\tparse,render\tcleared\t",
    ];
    assert!(
        report.status.code() == Some(0)
            && rows.len() == want.len()
            && rows.iter().zip(want).all(|(row, want)| row.starts_with(want)),
        "the package report: {text} {}",
        err(&report)
    );
    for (policy, deps, mode) in [
        ("null", "null", None),
        (early, r#"{"quill":"published","thornset":"published"}"#, None),
        (later, r#"{"quill":"yanked"}"#, None),
        (early, "null", Some("audit")),
        ("null", "null", Some("requires")),
    ] {
        for dl_file in [dl.as_str(), empty_dl.as_str()] {
            let words = index_args(policy, deps, mode, dl_file);
            differ.extend(differs(jq, &[], &words.iter().map(|w| w.as_str()).collect::<Vec<_>>(), "", &[]));
        }
    }

    // the build receipt from R_* variables, with --env for lsc json.
    let receipt = BUILD_RECEIPT.to_string();
    assert!(receipt.starts_with("env as $e"), "{receipt}");
    let envs: Vec<(String, String)> = [
        "R_SHA", "R_TREE", "R_WANT", "R_ME", "R_LSCRAN", "R_CLANG", "R_TOOL", "R_TOOLR", "R_LSC", "R_HOST",
        "R_RHOST", "R_RID", "R_JOBS", "R_JOB", "R_REF", "R_START", "R_END",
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

    // the transcript checker: classify and check over stream-json lines
    // (its jq programs, kept below).
    let classify = TRANSCRIPT_CLASSIFY.to_string();
    let check = TRANSCRIPT_CHECK.to_string();
    let init = r#"{"type":"system","subtype":"init","cwd":"/tmp/run-x/cwd","tools":["Read","Grep","Glob"],"mcp_servers":[],"model":"model-a"}"#;
    // A transcript that passes every check, so `check` reaches its
    // `{ok: true, ...}` branch: a Read of the input's diff.patch whose
    // result shows each of its 12 lines (numbered with a tab, and with
    // `→`), a Read under the clone with text blocks, and a final message
    // that ends on its status line for the revision.
    let shown: Vec<String> =
        (1..=12).map(|n| format!("{n:>6}{}line {n}", if n % 2 == 0 { "\t" } else { "\u{2192}" })).collect();
    let read = r#"{"type":"assistant","message":{"id":"msg_1","model":"model-a","content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/tmp/run-x/input/diff.patch"}},{"type":"tool_use","id":"t2","name":"Read","input":{"file_path":"/tmp/run-x/clone/README.md"}}]},"parent_tool_use_id":null}"#;
    let result_of = format!(
        r##"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"t1","content":{}}},{{"type":"tool_result","tool_use_id":"t2","content":[{{"type":"text","text":"# readme"}}]}}]}}}}"##,
        serde_json_quote(&shown.join("\n"))
    );
    let last_text = "Looks fine.\n\n  \nStatus: done (model-a) at rev abc1234";
    let say = format!(
        r#"{{"type":"assistant","message":{{"id":"msg_2","model":"model-a","stop_reason":"end_turn","content":[{{"type":"text","text":{}}}]}},"parent_tool_use_id":null}}"#,
        serde_json_quote(last_text)
    );
    let done = format!(
        r#"{{"type":"result","subtype":"success","is_error":false,"stop_reason":"end_turn","result":{},"session_id":"s","modelUsage":{{"model-a":{{}}}}}}"#,
        serde_json_quote(last_text)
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
            "/tmp/run-x/cwd",
            "--arg",
            "clone",
            "/tmp/run-x/clone",
            "--arg",
            "dir",
            "/tmp/run-x/input",
            "--argjson",
            "lines",
            "12",
            "--arg",
            "rev",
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
    let out =
        r#"{"ok":true,"final":"Status: done\nline two","model":"model-a","id":"msg_2","tools":3,"reads":1}"#;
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

/// A package index's report program, written for
/// `agrees_with_jq_on_the_fleets_heaviest_calls` in place of an old script's
/// program of the same weight: functions with value parameters, recursion,
/// `reduce` state machines, regular expressions with captures, lookbehind and
/// flags, dates with `try`, `explode`, objects built and merged, `@tsv`,
/// `@json` and `error`.
const INDEX_JQ: &str = r##"# Inputs (slurped): $pkgs (pages of packages), $rv ([ {"<name>": [every review of that package]} ]),
# $dl (one download record per package); and, with --argjson,
# policy: the licence policy, {since, allow, deny} (allow and deny are case-insensitive patterns), or null when no
#   policy applies; and
# deps: the packages a `requires:` line names that are not in the index, {"<name>": "published" | "yanked" |
#   "unread:<why>"}, or null (none read).
# Output: one TSV line per package, sorted by name:
#   name version host deprecated summary user maintainer check failed flag licences base stable policy newest
#   maintainers tags requires waits
# Other modes (--arg mode): `audit`, the audit's rows (item 8); `requires`, `<name> TAB <requires>` per package, its
# requires being the table's column 18 (item 7). Any other mode is an error.
# Each package's reviews are sorted once and their opening ratings and notes parsed once (prep), which the score, flag
# and tag readings reuse; the policy and requires readings still read the reviews themselves.
#
# 1. Ratings: a review's opening rating lines only: from the first line with text, each line exactly
#    `Rating: <n>/5 (<kind>)`, n from 0 to 5 and kind `user`, `buyer` (a user) or `maintainer`, then nothing or
#    ` for <version>`; the `for-version:` lines of the `key: value` header right under them name versions too (none
#    when a header line holds a backtick). A rating counts for a version only when it names at least one version and
#    each is the version itself or a prefix of it at a dot (`2.1` rates 2.1.0). The kind's latest such rating counts.
# 2. Notes: every review counts, in order: its low ratings (2 or less), then each line that starts with `Note` or
#    `Issue` and whose first word after it is a bad word, or that has no word after it (`Issue: crashes ...`); the
#    kinds a line names (`users`, `maintainers`) take it, and a line that names neither, or a quoted line, counts for
#    both. A note from a review with a higher id than the kind's counted rating makes the score `issue:<id>`; a
#    counted rating of 2 or less is `low:<id>`; else the score is `<n>:<id>`, or `none:0` with no rating.
# 3. Flags: a review that does not open with ratings and is not the index's own (`index-tidy:`) flags the package
#    when `index: flag` appears anywhere in it; only a later review whose first line with text, after up to three
#    spaces or a name and `: `, is exactly `index: unflag` ends it, and only when it comes from the flag's own author,
#    from the moderators, or from index-tidy when the flag names its reasons. Column `flag`: `flagged` while one
#    stands, `cleared` once every flag is ended, `-` with none.
# 4. Licences: what the package's description says it is licensed under or as, less what follows a `not`.
# 5. The policy (when $policy is set) reads the review behind the counted user score: a review posted before
#    `since` passes; otherwise its `Licence:` line's sentence must name an allowed licence and no denied one, its
#    parentheses balanced and at most two deep; a line that names neither may cite one other review on the same
#    package (`see review <id>`), read the same way once. Column `policy`: `ok:<why>`, `void:<why>` or `-`.
# 6. Newest: the newest version any rating names, by its numbers; `-` with none.
# 7. `requires: <name>` (a review's first line, as item 3 reads it): the package waits for <name> until it is
#    listed in the index or published; a later first-line `requires: none` ends every requirement before it.
#    Column `requires`: the open requirements, comma-joined ("-" none). Column `waits`: why they hold it.
# 8. The audit (`--arg mode audit`): a row `rated` for each other version that both kinds rate 3 or more, with the
#    policy column for it; and a row `verified` for each review whose first line with text is
#    `<name>: verified <version> ok`, with ` at <40 hex>` after it or not.

def kindof($k): if $k == "user" or $k == "buyer" then "user" elif $k == "maintainer" then "maintainer" else null end;
def lines: .body // "" | split("\n") | map(sub("\r$"; ""));
def toprating:
  sub("\\s+$"; "") as $l
  | ($l | capture("^Rating: (?<n>[0-5])/5 \\((?<k>[^)]*)\\)(?<t>.*)$") // null) as $c
  | if $c == null or kindof($c.k) == null then null
    elif $c.t == "" then {n: ($c.n | tonumber), k: kindof($c.k), vs: []}
    elif ($c.t | startswith(" for ")) then
      ($c.t[5:]) as $v
      | {n: ($c.n | tonumber), k: kindof($c.k),
         vs: [ if ($v | test("^[0-9]+(\\.[0-9]+)*$")) then $v else "?" end ]}
    else null end;
def headerline: test("^[a-z0-9-]+:( |$)");
def declared: sub("^\\s+"; "") | (capture("^(?<w>[^ \\t]*)").w) | sub("[.,;*]+$"; "")
  | if test("^[0-9]+(\\.[0-9]+)*$") then . else "?" end;
# the opening rating lines and the header right under them: phase 0 reads ratings, 1 the header, 2 is done
def opening:
  lines as $ls
  | ([range(0; $ls | length) | select($ls[.] | test("\\S"))] | first // null) as $i0
  | if $i0 == null then {r: [], hdr: []} else
      (reduce range($i0; $ls | length) as $j ({phase: 0, r: [], hdr: []};
         if .phase == 0 then
           (($ls[$j] | toprating) as $tr
            | if $tr != null then .r += [$tr]
              elif ($ls[$j] | headerline) then .phase = 1 | .hdr += [$ls[$j]]
              else .phase = 2 end)
         elif .phase == 1 then (if ($ls[$j] | headerline) then .hdr += [$ls[$j]] else .phase = 2 end)
         else . end)) | {r, hdr}
    end;
def topratings:
  opening as $o
  | if ($o.r | length) == 0 then []
    else ([ if ($o.hdr | any(contains("`"))) then empty
            else ($o.hdr[] | select(startswith("for-version:")) | .[12:] | declared) end ]) as $of
      | [ $o.r[] | .vs += $of ] end;
def ratedfor($v): (.vs | length) > 0 and (.vs | all(. as $x | $v == $x or ($v | startswith($x + "."))));
# the kinds a note line names: [user], [maintainer], or both when it names none or both
def kindsnamed: [ ascii_downcase | match("(?<![a-z0-9._/-])(user|buyer|maintainer)s?\\b"; "g").captures[0].string
                  | kindof(.) ] as $ks
  | if ($ks | length) > 0 and ($ks | all(. == "user")) then ["user"]
    elif ($ks | length) > 0 and ($ks | all(. == "maintainer")) then ["maintainer"]
    else ["user", "maintainer"] end;
def lead: "^[ \\t>*_#+.)0-9-]*";
def startnote: test(lead + "(note|issue)([^a-z0-9_]|$)"; "i");
def badwords: ["broken", "breaks", "crash", "crashes", "crashed", "fails", "failed", "slow", "leak", "leaks", "wrong",
               "missing", "bug", "buggy", "hangs", "stale", "unsafe"];
# a note's first word: `good`, `bad` (a bad word, or none at all) or `other`
def noteword: ascii_downcase
  | ((capture(lead + "(note|issue)[ \\t*_:\\-`]*(\\([^)]*\\)[ \\t*_:\\-`]*)?(?<w>[a-z'][a-z0-9_']*)").w
      | sub("_+$"; "")) // "?") as $w
  | if ($w | test("^(works?|fine|good|fixed)$")) then "good"
    elif $w == "?" or (badwords | index([$w]) != null) then "bad"
    else "other" end;
def botbody: (.body // "") | sub("^\\s+"; "") | startswith("index-tidy:");
def notesof($tr):
  . as $r
  | if botbody then []
    else
      [ $tr[] | select(.n <= 2) | {k, at: $r.created_at, id: $r.id} ]
      + [ lines[] | . as $l
          | (if ($l | test("^\\s*>")) then ["user", "maintainer"] else ($l | kindsnamed) end) as $ks
          | (if ($l | startnote) then ($l | noteword) else "none" end) as $nw
          | select($nw == "bad")
          | $ks[] | {k: ., at: $r.created_at, id: $r.id} ]
    end;
def ordered: sort_by(.created_at, .id);
def retracted: ([ (.body // "") | split("\n")[] | select(test("\\S")) ] | first // "")
  | test("^\\s*(retracted|withdrawn): "; "i");
def prep($rs): [ ($rs | ordered)[] | select(retracted | not) | topratings as $tr | {r: ., tr: $tr, no: notesof($tr)} ];
def scorep($pr; $v; $k):
  ([ $pr[] | .r.id as $id | .tr[] | select(.k == $k and ratedfor($v)) | {n, id: $id} ] | last // null) as $at
  | ([ $pr[] | .no[] | select(.k == $k) ] | last // null) as $bad
  | if $bad != null and ($at == null or $bad.id > $at.id) then "issue:\($bad.id)"
    elif $at == null then "none:0"
    elif $at.n <= 2 then "low:\($at.id)"
    else "\($at.n):\($at.id)" end;
def counted: test("^[3-5]:");

# a review's first line with text, lower case, split into who wrote it (a name holding a hyphen, or `moderators`)
# and the rest; an indented line (a tab, or four spaces) is no first line
def firstsplit:
  ([ (.body // "") | ascii_downcase | split("\n")[] | sub("\r$"; "") | select(test("\\S")) ] | first // "") as $l
  | if ($l | test("^(\t| {0,3}\t| {4})")) then {who: "", rest: ""}
    else ($l | sub("^ +"; "") | sub("\\s+$"; "")) as $s
      | ($s | capture("^(?<id>[a-z0-9._-]*-[a-z0-9._-]*|moderators): (?<rest>.*)$") // null) as $m
      | if $m == null then {who: "", rest: $s} else {who: $m.id, rest: ($m.rest | sub("^\\s+"; ""))} end
    end;
def firstline: firstsplit.rest;
def whoof: firstsplit.who;
# the reasons a flag names, one for each `index: flag` in it; null when one of them names none
def flagnames: ((.body // "") | ascii_downcase) as $b
  | ([ $b | match("index: flag"; "g") ] | length) as $all
  | [ $b | match("index: flag(?: until fixed)? \\(([a-z0-9][a-z0-9-]*)\\)"; "g").captures[0].string ] as $nm
  | if $all > 0 and ($nm | length) == $all then $nm else null end;
def lifts($f; $u): ($u | whoof) as $by
  | $by == "moderators" or $by == ($f | whoof) or ($by == "index-tidy" and ($f | flagnames) != null);
def flageventsp($pr):
  [ $pr[] | .tr as $tr | .r | select(botbody | not)
    | if firstline == "index: unflag" then {k: "unflag", r: .}
      elif ($tr | length) == 0 and ((.body // "") | ascii_downcase | contains("index: flag")) then {k: "flag", r: .}
      else empty end ];
def standingof($ev):
  reduce $ev[] as $e ([];
    if $e.k == "unflag" then map(select(lifts(.; $e.r) | not)) else . + [$e.r] end);
def flagof($ev):
  if (standingof($ev) | length) > 0 then "flagged" elif ($ev | length) > 0 then "cleared" else "-" end;
def licences: (.description // "")
  | [ match("(?i)(?<!not )\\blicen[cs]ed (?:under|as) ([A-Za-z0-9.+-]+)"; "g").captures[0].string | sub("\\.+$"; "") ]
  | unique | join(",");

# seconds since 1970 for a time with Z or an offset, with or without a fraction; null when it reads as neither
def epochof: (. // "") as $s
  | try (if ($s | test("Z$")) then ($s | sub("\\.[0-9]+Z$"; "Z") | fromdateiso8601)
         else ($s | capture("^(?<d>.{19})(?:\\.[0-9]+)?(?<s>[+-])(?<h>[0-9]{2}):(?<m>[0-9]{2})$")
               | ((.d + "Z") | fromdateiso8601)
                 + (if .s == "+" then -1 else 1 end) * ((.h | tonumber) * 3600 + (.m | tonumber) * 60)) end)
    catch null;
def matches($p): ($p // "") as $q | $q != "" and test($q; "i");
def clip: gsub("[\\t\\r\\n]"; " ") | sub("^\\s+"; "") | .[0:120];
# the first unquoted line that opens with `Licence:` or `License:`, after a list's or a heading's marks
def licline: lines as $ls
  | ([ range(0; $ls | length)
       | select($ls[.] | test("^\\s*>") | not)
       | select($ls[.] | test("^[\\s*_#+.)0-9-]*licen[cs]e:"; "i")) ] | first) as $i
  | if $i == null then null else $ls[$i] end;
def sentences: [ splits("(?<=[.!?])\\s+") ];
def licsentence: licline | if . == null then null
  else (([ sentences[] | select(test("licen[cs]e"; "i")) ] | first) // .) end;
def parensbad: reduce (explode[] | select(. == 40 or . == 41)) as $ch ({d: 0, neg: false, deep: false};
    if $ch == 40 then .d += 1 | (if .d > 2 then .deep = true else . end)
    else .d -= 1 | (if .d < 0 then .neg = true else . end) end)
  | if .neg or .d != 0 then "don't balance" elif .deep then "nest more than two deep" else null end;
# a `not` and what follows it in its clause names no licence ("not under GPL-3.0")
def nonot: gsub("\\bnot (under |as )?[^;,.!?]*"; ""; "i");
def citedreviews: [ match("\\breview ([0-9]{4,})"; "g").captures[0].string | tonumber ];
def policyby($r; $policy; $rs; $deep):
  "review \($r.id)" as $me
  | ($r.created_at | epochof) as $t
  | if $t != null and $t < ($policy.since | epochof) then {ok: true, why: "\($me) posted before \($policy.since)"}
    else
      ($r | licsentence) as $ls
      | (if $ls == null then null else ($ls | parensbad) end) as $pb
      | if $ls == null then {ok: false, why: "\($me) names no licence"}
        elif $pb != null then {ok: false, why: "\($me) has a licence line whose parentheses \($pb): \($ls | clip)"}
        elif ($ls | nonot | matches($policy.deny)) then {ok: false, why: "\($me) names a denied licence: \($ls | clip)"}
        elif ($ls | nonot | matches($policy.allow)) then {ok: true, why: "\($me) via \($ls | clip)"}
        elif $deep and (($ls | citedreviews | length) > 0) then
          ($ls | citedreviews | first) as $rid
          | ([ $rs[] | select(.id == $rid) ] | first) as $rc
          | if $rc == null then {ok: false, why: "\($me) cites review \($rid), which is not on this package"}
            else policyby($rc; $policy; $rs; false) as $x | {ok: $x.ok, why: "\($me) cites \($rid): \($x.why)"} end
        else {ok: false, why: "\($me) names no allowed licence: \($ls | clip)"} end
    end;
def policy($rs; $user; $policy):
  if $policy == null or ($user | counted | not) then "-"
  else ($user | sub("^[0-9]:"; "") | tonumber) as $id
    | ([ $rs[] | select(.id == $id) ] | first) as $r
    | if $r == null then "void:review \($id) is not on this package"
      else policyby($r; $policy; $rs; true) | (if .ok then "ok:" else "void:" end) + (.why | gsub("\t"; " ")) end
  end;

def vkey: split(".") | map(tonumber);
def newest($pr): [ $pr[].tr[] | .vs[] | select(test("^[0-9]+(\\.[0-9]+)*$")) ] | unique | sort_by(vkey) | last // "-";
def tagsof($ev; $waits):
  [ standingof($ev)[] | {id, names: flagnames} ]
  | if length == 0 or any(.[]; .names == null) or $waits != "-" then "-"
    else "\([.[].names[]] | unique | join(",")):\([.[].id | tostring] | join(","))" end;

def requireof: firstline as $s
  | if ($s | startswith("requires:") | not) then null
    else ($s[9:] | sub("^\\s+"; "")) as $q
    | ($q | capture("^(?<n>[a-z][a-z0-9-]*)(?<x>.?)") // null) as $c
    | if $c == null or ($c.x | test("[a-z0-9_.]")) or $c.n == "none" then null else $c.n end
    end;
def requires($rs):
  reduce (($rs | ordered)[] | select(botbody | not)) as $r ([];
    (if ($r | firstline) == "requires: none" then [] else . end)
    | ($r | requireof) as $m | if $m != null and (index([$m]) == null) then . + [$m] else . end);
def waits($ms; $listed; $deps):
  [ $ms[] | . as $m
    | {m: $m, s: (if $listed[$m] then "listed" else (($deps // {})[$m] // "unread:not read in this run") end)}
    | select(.s != "listed" and .s != "published") ] as $w
  | if ($w | length) == 0 then "-"
    else ($w | map(.m)) as $names
    | "it waits until \($names | join(" and ")) \(if ($names | length) == 1 then "is" else "are" end) published: "
      + ($w | map(.m + " " + (if .s == "yanked" then "was yanked, so it will not be published"
                              else "could not be read (\(.s | ltrimstr("unread:") | gsub("[\\t\\r\\n]"; " "))), so it is not known to be published" end))
          | join("; "))
      + (if any($w[]; .s == "yanked") then ". A review whose first line is `requires: none` and nothing more ends every requirement" else "" end)
    end;

def verifiedok: (lines | map(select(test("\\S"))) | first // "") as $l
  | ($l | capture("^ {0,3}(?<who>[A-Za-z0-9][A-Za-z0-9._-]*): verified (?<v>[0-9]+(\\.[0-9]+)*) ok( at (?<at>[0-9a-f]{40}))?\\s*$"; "i") // null);
def auditrows($policy):
  ($pkgs | add | sort_by(.name))[] as $p | ($rv[0][$p.name] // []) as $rs
  | prep($rs) as $pr
  | ( ([ $pr[].tr[] | .vs[] | select(test("^[0-9]+\\.[0-9]+\\.[0-9]+$")) ] | unique[] | select(. != $p.version)) as $v
      | scorep($pr; $v; "user") as $u
      | select(($u | counted) and (scorep($pr; $v; "maintainer") | counted))
      | ["rated", $p.name, $v, policy($rs; $u; $policy)] | @tsv ),
    ( $pr[].r | select(botbody | not) | . as $r | verifiedok | select(. != null)
      | ["verified", $p.name, .v, (.who | ascii_downcase), $r.id, ((.at // "-") | ascii_downcase)] | @tsv );

($ARGS.named.policy // null) as $policy
| ($ARGS.named.deps // null) as $deps
| if ($ARGS.named.mode // "") == "audit" then auditrows($policy)
elif ($ARGS.named.mode // "") == "requires" then
  ($pkgs | add | sort_by(.name))[] as $p | ($rv[0][$p.name] // []) as $rs
  | [ $p.name, (requires($rs) | if length == 0 then "-" else join(",") end) ] | @tsv
elif ($ARGS.named.mode // "") != "" then error("index.jq: unknown --arg mode \(($ARGS.named.mode | tostring) | @json): audit, requires or none")
else
($pkgs | add | sort_by(.name)) as $ps
| ([ $ps[] | {key: .name, value: true} ] | from_entries) as $listed
| ($rv[0]) as $rmap
| ($dl | map(select(.pkg != null) | {key: .pkg, value: .}) | from_entries) as $dlm
| $ps[] as $p | $p.name as $k | ($rmap[$k] // []) as $rs | $p.version as $v
| prep($rs) as $pr
| flageventsp($pr) as $ev
| ($dlm[$k]) as $d
| ([$d.checks[]? | select(.context == "build/test")] | first) as $st
| (if $d == null or $d.version != $v then "stale" else ($st.state // "none") end) as $check
| (($st.description // "") | (capture("failed: (?<f>[^;]*)").f // "") | gsub(" "; "")) as $failed
| scorep($pr; $v; "user") as $user
| requires($rs) as $req
| waits($req; $listed; $deps) as $waits
| [ $p.name, $v, (($p.repo.url // "") | (capture("^https://(?<h>[^/]+)/").h // "-")), ($p.deprecated // false),
    ($p.summary | gsub("\t"; " ") | if . == "" then "-" else . end), $user, scorep($pr; $v; "maintainer"), $check,
    ($failed | if . == "" then "-" else . end), flagof($ev), ($p | licences | if . == "" then "-" else . end),
    ($p.base // "-"), ($p.stable | tostring), policy($rs; $user; $policy), newest($pr),
    (($p.maintainers // []) | map(ascii_downcase) | unique | join(",") | if . == "" then "-" else . end),
    tagsof($ev; $waits), ($req | if length == 0 then "-" else join(",") end), $waits ]
| @tsv
end
"##;

/// A build receipt program, from a shell script (its names made generic) that a later
/// change replaced with a LightScript program: one of the heaviest of these jq programs,
/// so the agreement test keeps it.
const BUILD_RECEIPT: &str = r##"env as $e | {commit: $e.R_SHA, tree: $e.R_TREE, ref: $e.R_REF, unlanded: ($e.R_PR != ""), pr: (if $e.R_PR == "" then null else ($e.R_PR|tonumber) end), target: "//:app", sha256: $e.R_WANT, bytes: ($e.R_BYTES|tonumber), sha256_checked: ("on the build host and on " + $e.R_ME + " after copy-back; equal; re-read from the installed path after the rename, which must resolve to the install root recorded before the build, or the run fails"), compiler: $e.R_LSC, compiler_sha256: $e.R_LSCRAN, clang: $e.R_CLANG, tool: {app_per_sha_sha256: $e.R_TOOL, remote_sha256: $e.R_TOOLR}, built_on: $e.R_HOST, reservation: {host: $e.R_RHOST, id: $e.R_RID, jobs: $e.R_JOBS, route: ("host picker, ssh job runner, job " + $e.R_JOB)}, build_started_et: $e.R_START, build_finished_et: $e.R_END, built_by: ("build-receipt (" + $e.R_JOB + ")"), linked: false}"##;

/// A stream-json transcript checker's `classify` program, from a jq script that a
/// later change replaced with a LightScript program: one of the heaviest of these jq
/// programs, so the agreement test keeps it.
const TRANSCRIPT_CLASSIFY: &str = r##"[inputs] | (map(select(.type == "result")) | last) as $r
  | if $r == null or ($r.is_error // false) != true then "other"
    else (($r.result // "") | tostring) as $t | ($r.api_error_status // 0) as $s
      | if $s == 429 or $s == 529 or ($t | test("API Error: (429|529)|rate_limit_error|overloaded_error")) then "rate-limit"
        elif ($s == 400 and ($t | test("credit balance|billing"; "i"))) or ($t | test("credit balance is too low"; "i")) then "billing"
        else "other" end end"##;

/// The transcript checker's `check` program, from the same script: the run must
/// offer and use only Read, Grep and Glob, read every line of `$dir/diff.patch`,
/// and end on a status line for `$rev`.
const TRANSCRIPT_CHECK: &str = r##"def want_model: "model-a";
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
| ($reads | map(select(.input.file_path == ($dir + "/diff.patch")))) as $diffreads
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
    elif $init.model != want_model then no("init model is not model-a")
    elif any($all[]; (.parent_tool_use_id // null) != null) then no("a line has a parent_tool_use_id (a sub-agent)")
    elif ($as | length) == 0 then no("no assistant message")
    elif any($as[]; .message.model != want_model) then no("an assistant message model is not model-a")
    elif any($uses[]; .name | IN("Read", "Grep", "Glob") | not) then no("a tool other than Read, Grep or Glob was used")
    elif ($diffreads | length) == 0 then no("no successful Read of input/diff.patch")
    elif ($shown | unique | map(select(. >= 1 and . <= $lines)) | length) != $lines
      then no("the Reads of input/diff.patch do not cover every line of it")
    elif ($rs | length) != 1 then no("not exactly one result line")
    elif $all[-1].type != "result" then no("the result line is not the last line")
    elif $rs[0].is_error != false then no("the result is an error")
    elif $rs[0].subtype != "success" then no("the result subtype is not success")
    elif (($rs[0].modelUsage // {}) | keys | length) == 0 then no("the result has no modelUsage")
    elif any(($rs[0].modelUsage | keys)[]; . != want_model) then no("a modelUsage key is not model-a")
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
        | ($vl != "Status: done (" + want_model + ") at rev " + $rev and $vl != "Status: failed (" + want_model + ") at rev " + $rev)
        then no("the final message does not end on its status line for this revision")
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

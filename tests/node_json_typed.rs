//! `json.encode<T>` and `json.decode<T>` (stdlib S1-21) on `--target node`:
//! the programs in `tests/json_typed/` run natively, on node, and on node
//! under `tests/golden_node.rs`'s poisoned prelude; standard output,
//! standard error and the exit status must match byte for byte. Native's
//! own output is checked in `tests/json_typed.rs`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/timed_programs.rs"]
mod timed_programs;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// both tests poison exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// Runs `source` natively and on node, plain and poisoned, and checks that
/// node says what native says. Returns native's standard output.
fn same_on_node(name: &str, source: &str) -> Option<String> {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return None;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_json_typed").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let native = lsc(&dir, &["run", "--dev", "main.lsc"]);
    let script = dir.join("out.mjs");
    let build = lsc(
        &dir,
        &["build", "--dev", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    );
    assert!(build.status.success(), "node build of {name}: {}", text(&build.stderr));
    for script in [script.clone(), poisoned(&script)] {
        let node = Command::new("node").arg(&script).current_dir(&dir).output().unwrap();
        let label = script.display();
        assert_eq!(text(&node.stdout), text(&native.stdout), "{label}: standard output");
        assert_eq!(text(&node.stderr), text(&native.stderr), "{label}: standard error");
        assert_eq!(node.status.code(), native.status.code(), "{label}: exit status");
    }
    Some(text(&native.stdout))
}

#[test]
fn every_shape_on_node() {
    if let Some(out) = same_on_node("shapes", include_str!("json_typed/shapes.lsc")) {
        assert!(out.ends_with("[1,-0,100,2.5]\n"), "{out}");
    }
}

#[test]
fn errors_on_node() {
    if let Some(out) = same_on_node("errors", include_str!("json_typed/errors.lsc")) {
        assert!(out.ends_with(": nesting depth exceeds 512\n"), "{out}");
    }
}

/// The 200 random round trips, and their digest, as native prints them.
#[test]
fn random_round_trips_on_node() {
    if let Some(out) = same_on_node("round-trip", include_str!("json_typed/round_trip.lsc")) {
        assert!(out.starts_with("200 round trips, 0 failures, digest "), "{out}");
    }
}

/// `json.JsonError` literals with `path: ""`, as `lsc fix` writes it, an
/// alias and `...e`: the same on node.
#[test]
fn json_error_literals_on_node() {
    if let Some(out) = same_on_node("literals", include_str!("json_typed/literals.lsc")) {
        assert!(out.ends_with("bare: at 1, path \"\", bare\n"), "{out}");
    }
}

/// `json.encode<T>(value, spaced: true)` and `Codec<T>.encodeSpaced`: the
/// same bytes on node as natively (tests/json_typed.rs,
/// `encode_spaced_writes_the_hand_written_separators`).
#[test]
fn encode_spaced_on_node() {
    if let Some(out) = same_on_node("encode-spaced", include_str!("json_typed/encode_spaced.lsc")) {
        assert_eq!(out, include_str!("json_typed/encode_spaced.out"));
    }
}

/// `indent:` on node: the same json.dumps layout as native
/// (tests/json_typed.rs, `encode_indent_writes_json_dumps_layout`).
#[test]
fn encode_indent_on_node() {
    if let Some(out) = same_on_node("encode-indent", include_str!("json_typed/encode_indent.lsc")) {
        assert_eq!(out, include_str!("json_typed/encode_indent.out"));
    }
}

/// `@wire(repeats: reject)` on node: the same output as native
/// (tests/json_typed.rs, `repeats_reject_refuses_any_repeated_key`).
#[test]
fn repeats_reject_on_node() {
    if let Some(out) = same_on_node("repeats", include_str!("json_typed/repeats.lsc")) {
        assert_eq!(out, include_str!("json_typed/repeats.out"));
    }
}

/// `json.encodeRaw<T>(value)` on node: the same output as native
/// (tests/json_typed.rs, `encode_raw_gives_a_proven_raw`).
#[test]
fn encode_raw_on_node() {
    if let Some(out) = same_on_node("encode-raw", include_str!("json_typed/encode_raw.lsc")) {
        assert_eq!(out, include_str!("json_typed/encode_raw.out"));
    }
}

/// `json.decodeDoc<T>(doc, i)` on node: the same output as native
/// (tests/json_typed.rs, `decode_doc_reads_a_parsed_document`).
#[test]
fn decode_doc_on_node() {
    if let Some(out) = same_on_node("decode-doc", include_str!("json_typed/decode_doc.lsc")) {
        assert_eq!(out, include_str!("json_typed/decode_doc.out"));
    }
}

/// `@wire` names, and a name that JSON escapes: the same on node.
#[test]
fn wire_names_on_node() {
    if let Some(out) = same_on_node("wire", include_str!("json_typed/wire.lsc")) {
        assert!(out.contains("the same after a round trip\n"), "{out}");
    }
}

/// Secrets on the wire: node wraps, leaves out and words a problem as
/// native does.
#[test]
fn secrets_on_node() {
    if let Some(out) = same_on_node("secret", include_str!("json_typed/secret.lsc")) {
        assert!(out.contains("{\"email\":\"ada@example.com\"}\n"), "{out}");
        assert!(out.contains("found a string in another form\n"), "{out}");
    }
}

/// Tagged unions, and every problem of a tag: the same on node.
#[test]
fn tagged_unions_on_node() {
    if let Some(out) = same_on_node("unions", include_str!("json_typed/unions.lsc")) {
        assert!(out.contains("{\"kind\":\"visa\",\"number\":\"4242\",\"expiryMonth\":12}\n"), "{out}");
        assert!(out.contains("found another string\n"), "{out}");
    }
}

/// A case is its name, alone and in a union of types of cases, and each
/// problem of a name the type does not have: the same on node.
#[test]
fn cases_on_node() {
    if let Some(out) = same_on_node("cases", include_str!("json_typed/cases.lsc")) {
        assert!(out.contains("\"steps\":[\"read\",\"write\"]"), "{out}");
        assert!(out.ends_with("found a number\n"), "{out}");
    }
    if let Some(out) = same_on_node("case-unions", include_str!("json_typed/case_unions.lsc")) {
        assert!(out.starts_with("{\"what\":\"admin\",\"maybe\":\"write\"}\n"), "{out}");
    }
}

/// lib/json's base64 for `Bytes` is the built-in one on node too.
#[test]
fn bytes_are_the_builtin_base64_on_node() {
    if let Some(out) = same_on_node("bytes", include_str!("json_typed/bytes.lsc")) {
        assert!(out.starts_with("520 random values, 0 failures\n"), "{out}");
        assert!(!out.contains("differs"), "{out}");
    }
}

/// A program that bubbles a decode error out of `main`: node prints the
/// error and exits as native does.
#[test]
fn a_decode_error_out_of_main_on_node() {
    let source = "import lsc/json\n\nstruct P:\n  x: uint8\n\nfn main() -> null | json.DecodeError:\n  json.decode<List<P>>(\"[{\\\"x\\\": 1}, {\\\"x\\\": 256}]\")!\n  null\n";
    if node_available() {
        same_on_node("bubbled", source);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_json_typed").join("bubbled");
        let native = lsc(&dir, &["run", "--dev", "main.lsc"]);
        assert_eq!(native.status.code(), Some(1));
        // S1-27: `main`'s error prints its other fields too. L3.3: then its
        // trace, whose places in lsc/json move with that file, so only
        // `main`'s is checked.
        let report = "lsc::json::DecodeError: $[1].x: expected a uint8, found a number out of range\n  object: List<P>\n  at: 17\n  problems: [Problem(path: \"/1/x\", at: 17, code: \"out_of_range\", expected: \"a uint8\", got: \"number\", message: \"$[1].x: expected a uint8, found a number out of range\")]\n  more: 0\n";
        let stderr = text(&native.stderr);
        let trace = stderr.strip_prefix(report).unwrap_or_else(|| panic!("{stderr}"));
        assert!(trace.lines().all(|line| line.starts_with("  at ")), "{stderr}");
        assert!(trace.ends_with("  at main (main.lsc:7)\n"), "{stderr}");
    }
}

/// `tests/l1_json.rs`'s check that error fallbacks over a large list stay
/// linear, on node: 100,000 items, each error with its path, take about
/// eight times the CPU time that 12,500 take
/// (`timed_programs::in_proportion`), where a quadratic path takes 64
/// times: 20,000 items took 3 s on node that way, so 100,000 would take
/// some 75 s, past `FALLBACKS_LIMIT`.
///
/// The program times its loop by the clock and prints it, but that is not
/// the bound: tests running beside it on a loaded box stretch the clock (in
/// CI on Nov 6, 100,000 items took 11,454 and 13,372 ms by it, past a 10 s
/// limit). A limit on the node process's CPU time alone would be thin too:
/// 100,000 items took 3.6 to 4.8 s of it on a quiet build host (Nov 6), and CI
/// hosts have doubled node's CPU time
/// (tests/programs/heap-large-blocks-tasks.lsc). Both runs of the ratio
/// share the host's load.
#[test]
fn error_fallbacks_over_a_large_list_stay_linear_on_node() {
    if !node_available() {
        return;
    }
    let small = fallbacks_on_node(
        12_500,
        "50000 fallbacks, 37500 errors, the last at $[12499].id expected string, found number",
    );
    let large = fallbacks_on_node(
        100_000,
        "400000 fallbacks, 300000 errors, the last at $[99999].id expected string, found number",
    );
    timed_programs::in_proportion("error fallbacks over 100,000 items on node", 8, small, large);
}

/// tests/json_typed/fallbacks.lsc over `items` items, built for node and
/// run within `FALLBACKS_LIMIT` of CPU time: checks that its first line is
/// `first`, and returns the CPU time it took.
fn fallbacks_on_node(items: u32, first: &str) -> Duration {
    let source = include_str!("json_typed/fallbacks.lsc");
    assert!(source.contains("\n  n = 100000\n"), "fallbacks.lsc no longer sets `n = 100000`");
    let source = source.replace("\n  n = 100000\n", &format!("\n  n = {items}\n"));
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_json_typed").join(format!("fallbacks-{items}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let script = dir.join("out.mjs");
    let build = lsc(
        &dir,
        &["build", "--dev", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    );
    assert!(build.status.success(), "node build: {}", text(&build.stderr));
    let mut node = Command::new("node");
    node.arg(&script).current_dir(&dir).stdin(Stdio::null());
    let (node, cpu) = timed_programs::cpu_limit::run_timed(&mut node, FALLBACKS_LIMIT)
        .unwrap_or_else(|error| panic!("{items} items of fallbacks on node: {error}"));
    assert!(node.status.success(), "{}", text(&node.stderr));
    let stdout = text(&node.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.first().copied(), Some(first), "{stdout}");
    let ms: u64 = lines.get(1).and_then(|l| l.strip_prefix("ms=")).unwrap().parse().unwrap();
    eprintln!(
        "fallbacks on node: {items} items, the loop in {ms} ms by the clock; {cpu:?} of CPU time in all"
    );
    cpu
}

/// The CPU time one run of the fallbacks program may take on node: a bound
/// for a run that spins or went quadratic, not the test's measure, which is
/// the ratio.
const FALLBACKS_LIMIT: Duration = Duration::from_secs(60);

/// A field's default fills a missing member on node too.
#[test]
fn field_defaults_on_node() {
    if let Some(out) = same_on_node("defaults", include_str!("json_typed/defaults.lsc")) {
        assert!(out.starts_with("h 8080 0 n -0.5\n"), "{out}");
    }
}

/// L4.1 on node: a defaulted field left out is no problem, and every
/// other problem is collected, as natively.
#[test]
fn a_defaulted_field_left_out_is_no_problem_on_node() {
    if let Some(out) = same_on_node("default-problems", include_str!("json_typed/default_problems.lsc")) {
        assert_eq!(
            out,
            "10 a n 0 null\n7 a null 0 o\n/name missing_field\n\
             /name missing_field, /max out_of_range, /tags/0 wrong_type, /owner wrong_type\n\
             20 x id 3\n5 y null 3\n/q missing_field\n\
             /q missing_field, /pageSize out_of_range, /sortKey wrong_type\n\
             20 v id 4\n20 w id 3\n/lim out_of_range\n"
        );
    }
}

/// A field's default that builds a struct, on node too.
#[test]
fn a_field_default_builds_a_struct_on_node() {
    if let Some(out) = same_on_node("struct-defaults", include_str!("json_typed/struct_defaults.lsc")) {
        assert_eq!(out, "443 3 100 80\n{}\n5 100\nx 443 false\nstep 7 100\n");
    }
}

/// A struct whose defaults are all plain literals, on node too.
#[test]
fn plain_defaults_fill_absent_members_on_node() {
    if let Some(out) = same_on_node("plain-defaults", include_str!("json_typed/plain_defaults.lsc")) {
        assert_eq!(
            out,
            "h 8080 false web\nh 1 true null\n/host missing_field\n\
             {\"host\":\"e\",\"port\":8080,\"tls\":false,\"tag\":\"web\"}\n"
        );
    }
}

/// `json.JsonWriter` as a parameter's type on node too.
#[test]
fn a_json_writer_parameter_on_node() {
    if let Some(out) = same_on_node("writer-type", include_str!("json_typed/writer_type.lsc")) {
        assert_eq!(out, "[{\"name\":\"a\"},{\"name\":\"b\"}]\n");
    }
}

/// A model's wire rules on node: the same output as natively (tests/json_typed.rs,
/// `absent_omit_and_group_give_each_value_one_byte_form`).
#[test]
fn absent_omit_and_group_on_node() {
    if let Some(out) = same_on_node("model-omit", include_str!("json_typed/model_omit.lsc")) {
        assert_eq!(without_rule_notes(&out), include_str!("json_typed/model_omit.out"));
    }
}

/// A model's checks and caps on node, as natively.
#[test]
fn checks_and_caps_on_node() {
    if let Some(out) = same_on_node("model-check", include_str!("json_typed/model_check.lsc")) {
        assert_eq!(without_rule_notes(&out), include_str!("json_typed/model_check.out"));
    }
}

/// `out`, a `--dev` build's output, with the note it adds to each model rule's problem, as `
/// (@wire(omit: default) at main.lsc:10)`, taken off, so it reads as the prod build's .out file
/// does; tests/json_typed.rs, `a_dev_build_names_each_rules_attribute`, holds the notes themselves.
fn without_rule_notes(out: &str) -> String {
    out.lines()
        .map(|line| match line.rfind(" (@") {
            Some(at) if line.ends_with(')') && line[at..].contains(" at main.lsc:") => &line[..at],
            _ => line,
        })
        .map(|line| format!("{line}\n"))
        .collect()
}

/// On node, caps and checks tell nothing inside a secret, as
/// natively (tests/json_typed.rs, `caps_and_checks_tell_nothing_inside_a_secret`).
#[test]
fn caps_and_checks_tell_nothing_inside_a_secret_on_node() {
    if let Some(out) = same_on_node("model-secret", include_str!("json_typed/model_secret.lsc")) {
        // A `--dev` build's note names the rule's attribute in the source;
        // a problem told at a secret carries none.
        for line in out.lines().filter(|l| l.contains("inside it")) {
            assert!(!line.contains(" (@"), "a note on a problem inside a secret: {line}");
        }
        assert_eq!(without_rule_notes(&out), include_str!("json_typed/model_secret.out"));
    }
}

/// On node: `nested: lenient` field reads a strict struct leniently, as natively
/// (tests/json_typed.rs, `a_nested_lenient_field_reads_a_strict_struct_leniently`). The strict
/// reads' problems carry a `--dev` build's notes, taken off to compare.
#[test]
fn a_nested_lenient_field_on_node() {
    if let Some(out) = same_on_node("model-nested", include_str!("json_typed/model_nested.lsc")) {
        assert_eq!(without_rule_notes(&out), include_str!("json_typed/model_nested.out"));
    }
}

/// On node: the deep lenient read through every shape, as natively (tests/json_typed.rs,
/// `a_nested_lenient_read_is_deep_through_every_shape`).
#[test]
fn a_nested_lenient_read_is_deep_on_node() {
    if let Some(out) = same_on_node("model-nested-deep", include_str!("json_typed/model_nested_deep.lsc")) {
        assert_eq!(without_rule_notes(&out), include_str!("json_typed/model_nested_deep.out"));
    }
}

/// Encode tells nothing inside a secret, as natively (tests/json_typed.rs,
/// `encode_tells_nothing_inside_a_secret`).
#[test]
fn encode_tells_nothing_inside_a_secret_on_node() {
    if let Some(out) = same_on_node("model-secret-encode", include_str!("json_typed/model_secret_encode.lsc"))
    {
        assert_eq!(out, include_str!("json_typed/model_secret_encode.out"));
    }
}

/// On node: `shape: array`, `items: lenient` and its warnings, `read: lenient` and the refusal path
/// rule, as natively (tests/json_typed.rs). A `--dev` build's rule notes are taken off to compare.
#[test]
fn slice_3_model_labels_on_node() {
    for (name, source, expected) in [
        (
            "model-array",
            include_str!("json_typed/model_array.lsc"),
            include_str!("json_typed/model_array.out"),
        ),
        (
            "model-items",
            include_str!("json_typed/model_items.lsc"),
            include_str!("json_typed/model_items.out"),
        ),
        ("model-read", include_str!("json_typed/model_read.lsc"), include_str!("json_typed/model_read.out")),
        (
            "model-refusal-path",
            include_str!("json_typed/model_refusal_path.lsc"),
            include_str!("json_typed/model_refusal_path.out"),
        ),
    ] {
        if let Some(out) = same_on_node(name, source) {
            assert_eq!(without_rule_notes(&out), expected, "{name}");
        }
    }
}

/// On node: `json.fields<T>()`, `json.Raw` and `@wire(bad: absent)`, as natively (tests/json_typed.rs).
#[test]
fn slice_4_model_labels_on_node() {
    for (name, source, expected) in [
        (
            "model-fields",
            include_str!("json_typed/model_fields.lsc"),
            include_str!("json_typed/model_fields.out"),
        ),
        ("model-raw", include_str!("json_typed/model_raw.lsc"), include_str!("json_typed/model_raw.out")),
        ("model-bad", include_str!("json_typed/model_bad.lsc"), include_str!("json_typed/model_bad.out")),
        (
            "model-bad-null",
            include_str!("json_typed/model_bad_null.lsc"),
            include_str!("json_typed/model_bad_null.out"),
        ),
        // Design rule 1: members read as `fn new` takes them.
        (
            "model-new-reads",
            include_str!("json_typed/model_new_reads.lsc"),
            include_str!("json_typed/model_new_reads.out"),
        ),
        (
            "model-new-reads-paths",
            include_str!("json_typed/model_new_reads_paths.lsc"),
            include_str!("json_typed/model_new_reads_paths.out"),
        ),
    ] {
        if let Some(out) = same_on_node(name, source) {
            assert_eq!(without_rule_notes(&out), expected, "{name}");
        }
    }
}

/// The struct encoders' comma and plain-member forms on node, as
/// natively (tests/json_typed.rs), the forms Note's live.mjs runs.
#[test]
fn struct_encoders_place_each_comma_on_node() {
    if let Some(out) = same_on_node("struct-commas", include_str!("json_typed/struct_commas.lsc")) {
        assert_eq!(out, include_str!("json_typed/struct_commas.out"));
    }
}

/// A sure `json.encode<T>`'s `str` and its bytes, as native prints them.
#[test]
fn a_sure_encode_on_node() {
    if let Some(out) = same_on_node("encode-sure", include_str!("json_typed/encode_sure.lsc")) {
        assert_eq!(out, include_str!("json_typed/encode_sure.out"));
    }
}

//! `json.encode<T>` and `json.decode<T>` (stdlib S1-21) on `--target node`:
//! the programs in `tests/json_typed/` run natively, on node, and on node
//! under `tests/golden_node.rs`'s poisoned prelude; standard output,
//! standard error and the exit status must match byte for byte. Native's
//! own output is checked in `tests/json_typed.rs`.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/timed_programs.rs"]
mod timed_programs;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The folder a test writes its copy of a program into. It sits under a
/// `tests` folder, as the originals do in tests/json_typed/, so the
/// hand-json check exempts their JSON literals the same way
/// (compiler/lsc/hand_json.lsc, `handJsonExemptPath`) wherever the target
/// folder is: where it is inside the checkout (the default for a plain
/// `cargo test`, with CARGO_TARGET_DIR unset) lsc finds the checkout's
/// lsc-baselines.txt, which allows 0 sites for a path such as
/// `target/tmp/node_json_typed/x/main.lsc`, while a target folder outside
/// any checkout checks nothing.
/// tests/l6_http.rs and tests/compiler_lsc_n9.rs place their copies the same way.
fn scratch(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_json_typed").join("tests").join(name)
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
        eprintln!("skipping: `node` does not run here");
        return None;
    }
    let dir = scratch(name);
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

/// A flat struct's one-interpolation entries on node: the same
/// 41 lines as native (tests/json_typed.rs,
/// `encode_flat_writes_what_the_sure_encoder_writes`), every one `same`.
#[test]
fn encode_flat_on_node() {
    if let Some(out) = same_on_node("encode-flat", include_str!("json_typed/encode_flat.lsc")) {
        assert_eq!(out.matches(" same, depth ").count(), 41, "{out}");
        assert!(!out.contains(" differs: "), "{out}");
        assert_eq!(out, include_str!("json_typed/encode_flat.out"));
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

/// `inline_leaves:` on node: the same layout as native
/// (tests/json_typed.rs, `encode_inline_leaves_keeps_scalar_containers_on_one_line`).
#[test]
fn encode_inline_leaves_on_node() {
    if let Some(out) = same_on_node("encode-leaves", include_str!("json_typed/encode_leaves.lsc")) {
        assert_eq!(out, include_str!("json_typed/encode_leaves.out"));
    }
}

/// `keep_verbatim:` on node: the same bytes as native
/// (tests/json_typed.rs, `encode_keep_verbatim_keeps_raw_verbatim_bytes`),
/// spans counted as node's `str.length()` counts them on both sides.
#[test]
fn encode_keep_verbatim_on_node() {
    if let Some(out) =
        same_on_node("encode-keep-verbatim", include_str!("json_typed/encode_keep_verbatim.lsc"))
    {
        assert_eq!(out, include_str!("json_typed/encode_keep_verbatim.out"));
    }
}

/// `compact_items:` on node: the same bytes as native
/// (tests/json_typed.rs, `encode_compact_items_puts_each_list_item_on_its_own_line`).
#[test]
fn encode_compact_items_on_node() {
    if let Some(out) =
        same_on_node("encode-compact-items", include_str!("json_typed/encode_compact_items.lsc"))
    {
        assert_eq!(out, include_str!("json_typed/encode_compact_items.out"));
    }
}

/// `json.Codec<T>`'s five layout methods on node: the same bytes as native
/// (tests/json_typed.rs, `codec_layout_methods_match_encode_calls`).
#[test]
fn codec_layout_on_node() {
    if let Some(out) = same_on_node("codec-layout", include_str!("json_typed/codec_layout.lsc")) {
        assert_eq!(out, include_str!("json_typed/codec_layout.out"));
    }
}

/// `@wire(layout:)` on node: the same layout as native
/// (tests/json_typed.rs, `layout_lays_a_member_out_on_one_line_over_the_calls_mode`).
#[test]
fn encode_layout_on_node() {
    if let Some(out) = same_on_node("encode-layout", include_str!("json_typed/encode_layout.lsc")) {
        assert_eq!(out, include_str!("json_typed/encode_layout.out"));
    }
}

/// `@extra` on node: the same members written and read as native
/// (tests/json_typed.rs, `extra_writes_and_reads_the_members_no_field_names`).
#[test]
fn extra_on_node() {
    if let Some(out) = same_on_node("model-extra", include_str!("json_typed/model_extra.lsc")) {
        assert_eq!(out, include_str!("json_typed/model_extra.out"));
    }
}

/// Open ranges and list length ranges on node: the same output as native
/// (tests/json_typed.rs, `open_ranges_and_list_lengths_decode`).
#[test]
fn open_ranges_on_node() {
    if let Some(out) = same_on_node("open-ranges", include_str!("json_typed/open_ranges.lsc")) {
        assert_eq!(out, include_str!("json_typed/open_ranges.out"));
    }
}

/// `json.schema<T>(...)` on node: the same text as native
/// (tests/json_typed.rs, `json_schema_writes_a_types_schema_in_place`).
#[test]
fn json_schema_on_node() {
    if let Some(out) = same_on_node("schema-call", include_str!("json_typed/schema_call.lsc")) {
        assert_eq!(out, include_str!("json_typed/schema_call.out"));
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

/// `json.jcsRaw(doc, i)` on node: the same output as native
/// (tests/json_typed.rs, `jcs_raw_gives_a_proven_raw`).
#[test]
fn jcs_raw_on_node() {
    if let Some(out) = same_on_node("jcs-raw", include_str!("json_typed/jcs_raw.lsc")) {
        assert_eq!(out, include_str!("json_typed/jcs_raw.out"));
    }
}

/// `json.jsonRawWriter()` on node: the same output as native
/// (tests/json_typed.rs, `writer_raw_gives_a_proven_raw`).
#[test]
fn writer_raw_on_node() {
    if let Some(out) = same_on_node("writer-raw", include_str!("json_typed/writer_raw.lsc")) {
        assert_eq!(out, include_str!("json_typed/writer_raw.out"));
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

/// A case's `@wire("...")` name is its JSON name on node as natively
/// (tests/json_typed.rs, `a_case_wire_name_is_its_json_name`), through the
/// host reader and the tape reader alike.
#[test]
fn case_wire_names_on_node() {
    if let Some(out) = same_on_node("case-wire", include_str!("json_typed/case_wire.lsc")) {
        assert!(out.starts_with("{\"status\":\"pr-merged\",\"reason\":\"missing top item\""), "{out}");
    }
}

/// A codec's tag key and tag values, and their agreement with `encode`:
/// the same on node.
#[test]
fn codec_tags_on_node() {
    if let Some(out) = same_on_node("codec-tags", include_str!("json_typed/codec_tags.lsc")) {
        assert!(out.starts_with("type [Add=add, Remove=rm, ListAll=list_all]\n"), "{out}");
        assert!(out.ends_with("Either agrees true\n"), "{out}");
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
        let dir = scratch("bubbled");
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
    let dir = scratch(&format!("fallbacks-{items}"));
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
            "model-array-omit",
            include_str!("json_typed/model_array_omit.lsc"),
            include_str!("json_typed/model_array_omit.out"),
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

/// The numbers `JSON.parse` reads as integers that an int field may refuse,
/// one named case each (json_typed/host_whole.lsc): `-0` into an int, which
/// the guarded `JSON.parse` path reads itself, and `1e2` and `1.0` into an
/// int, and an int `100` beside a float `1e2`, where it gives way to
/// lib/json's own parse. Each decode gives what lib/json's own `Doc` decode
/// gives, on node, plain and poisoned, as natively.
#[test]
fn whole_numbers_read_as_lib_json_reads_them_on_node() {
    if let Some(out) = same_on_node("host-whole", include_str!("json_typed/host_whole.lsc")) {
        assert_eq!(out, include_str!("json_typed/host_whole.out"));
    }
}

/// The parity test of `json.decode<T>`'s two ways to read a text on node
/// (lib/json/host.lsc): the engine's `JSON.parse`, guarded, with a decoder
/// over its value (compiler/lsc/json_codec.lsc, `codecHostDecoder`; the
/// helpers in compiler/lsc/carried/jsgen-runtime-strings.js, which the
/// node backend, compiler/lsc/js_gen.lsc and js.lsc's `jsJsonHostLine`,
/// puts in place), and lib/json's own parse and decode. For one fixed seed
/// and one drawn for this run, 2,000 cases each (a few seconds), node must
/// print what native prints, line for line, and no case may differ from
/// lib/json's own `Doc` (json_typed/host_parity.lsc says what it draws). A
/// failure names the seed: rerun with it, as
/// `lsc run --target node tests/json_typed/host_parity.lsc -- <seed> 2000 each`.
/// A copy of the node module that counts the decodes the path served
/// (`served_counted`) must print the same and count at least
/// `SERVED_AT_LEAST` of each seed's; the test prints each count.
#[test]
fn the_host_parse_reads_what_lib_json_reads_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = scratch("host-parity");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), include_str!("json_typed/host_parity.lsc")).unwrap();
    let script = dir.join("out.mjs");
    let build =
        lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()]);
    assert!(build.status.success(), "node build: {}", text(&build.stderr));
    let served = served_counted(&script);
    let drawn = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() % 1_000_000_007)
        .unwrap_or(1);
    for seed in [20261130, drawn] {
        let seed = seed.to_string();
        let native = lsc(&dir, &["run", "main.lsc", "--", &seed, "2000"]);
        let node =
            Command::new("node").arg(&script).args([&seed, "2000"]).current_dir(&dir).output().unwrap();
        let said = text(&node.stdout);
        assert!(said.contains(" 0 differ, "), "seed {seed}: node\n{said}\n{}", text(&node.stderr));
        assert!(
            text(&native.stdout).contains(" 0 differ, "),
            "seed {seed}: native\n{}",
            text(&native.stdout)
        );
        assert_eq!(said, text(&native.stdout), "seed {seed}: node against native");
        assert_eq!(node.status.code(), Some(0), "seed {seed}: node's exit status");
        let counted =
            Command::new("node").arg(&served).args([&seed, "2000"]).current_dir(&dir).output().unwrap();
        assert_eq!(text(&counted.stdout), said, "seed {seed}: the counted copy's standard output");
        let tally = text(&counted.stderr);
        let n: usize = tally
            .lines()
            .find_map(|l| l.strip_prefix("host path served "))
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or_else(|| panic!("seed {seed}: no count from the counted copy: {tally}"));
        eprintln!("seed {seed}: the host path served {n} of 2000 decodes");
        assert!(
            n >= SERVED_AT_LEAST,
            "seed {seed}: the host path served {n} of 2000 decodes, under {SERVED_AT_LEAST}"
        );
        // Each case decodes once with the guarded path, so a count past the
        // cases means the program decodes a case twice.
        assert!(n <= 2000, "seed {seed}: the host path served {n}, past the 2000 decodes");
    }
}

/// A difference the parity test finds prints its shortest failing text
/// (json_typed/host_parity.lsc, `shrink`). With `plant`, a text lib/json parses that holds `"x":1e400`
/// differs, so each such case, a whole `Wide` or a list of them, must
/// shrink to `{"x":1e400}`, natively and on node alike.
#[test]
fn a_planted_difference_shrinks_to_its_shortest_text() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = scratch("host-parity-shrink");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), include_str!("json_typed/host_parity.lsc")).unwrap();
    let script = dir.join("out.mjs");
    let build =
        lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()]);
    assert!(build.status.success(), "node build: {}", text(&build.stderr));
    let args = ["20261130", PLANT_CASES, "plant"];
    let native = lsc(&dir, &["run", "main.lsc", "--", args[0], args[1], args[2]]);
    let node = Command::new("node").arg(&script).args(args).current_dir(&dir).output().unwrap();
    let said = text(&node.stdout);
    assert_eq!(said, text(&native.stdout), "plant: node against native");
    assert_eq!(node.status.code(), Some(1), "plant: node's exit status\n{said}");
    let shortest: Vec<&str> = said.lines().filter_map(|l| l.strip_prefix("  shortest: ")).collect();
    assert!(!shortest.is_empty(), "plant: no case differed\n{said}");
    for s in &shortest {
        assert_eq!(*s, r#"{"x":1e400}"#, "plant: a shortest text\n{said}");
    }
    let longest = said.lines().filter_map(|l| l.strip_prefix("  text: ")).map(str::len).max();
    eprintln!("plant: {} cases shrank, the longest from {longest:?} bytes", shortest.len());
}

/// The cases the plant test draws: enough that some hold `"x":1e400`.
const PLANT_CASES: &str = "200";

/// The fewest of a seed's 2,000 parity cases the guarded path must serve.
/// Two seeds served 557 and 498 when this was written (the rest are
/// refused, or have a form the path gives way on), so a count under 300
/// means it stopped serving a whole kind of case.
const SERVED_AT_LEAST: usize = 300;

/// A copy of `script` that counts each decode the guarded path served (an
/// entry's `return $v_fast;`, after `typedHost<n>` gave a value) and writes
/// `host path served <n>` to standard error as the process exits.
fn served_counted(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    const SERVED: &str = "return $v_fast;";
    let js = std::fs::read_to_string(script).unwrap();
    assert!(js.contains(SERVED), "{}: no entry returns the host path's value", script.display());
    let js = js.replace(SERVED, "return ($jsonHostServed++, $v_fast);");
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let count = "var $jsonHostServed = 0;\nprocess.on(\"exit\", () => process.stderr.write(`host path served \
                 ${$jsonHostServed}\\n`));";
    let out = script.with_extension("served.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{count}\n{after}")).unwrap();
    out
}

/// A hostable `json.decode<T>` program and the variants that must not take
/// the guarded `JSON.parse` path, each built for node: the hostable one's
/// module calls the runtime's `$jsonHostParse` (lib/json/host.lsc's
/// `typedHostParse`, whose body js.lsc's `jsJsonHostLine` makes that call),
/// and none calls it when built with `LSC_JSON_HOST_PARSE=off` or
/// `LSC_JS_NUMBER_INTS=off`, nor for a call that passes `warnings:`, a type
/// with a `@check` or a type that holds a `Secret`
/// (compiler/lsc/json_codec.lsc, `codecHostTypes`). Each prints what it
/// read. A call counts as one `$jsonHostParse(` that is not the runtime's
/// own definition (compiler/lsc/carried/jsgen-runtime-strings.js). A
/// hostable program that decodes two types holds two `typedHostRead`
/// functions. The `finally` that ends a read's parse,
/// `$jsonHostDone($jsonMark);`, is in the same builds and no others, one
/// per `typedHostRead` function: the switch turns it off with the path.
#[test]
fn the_host_parse_is_used_where_it_may_be_and_nowhere_else_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    const PLAIN: &str = r#"import lsc/json

struct P:
  x: int
  name: str
  tags: List<str>

fn main[log]():
  v = json.decode<P>("{\"x\":1,\"name\":\"a\",\"tags\":[\"t\"]}")
  if v is json.DecodeError:
    log(v.message)
  else:
    log(f'${v.x} ${v.name} ${v.tags.length()}')
"#;
    const WARNINGS: &str = r#"import lsc/json

struct P:
  x: int
  name: str

fn main[log]():
  mut dropped: List<json.Problem> = []
  v = json.decode<P>("{\"x\":1,\"name\":\"a\"}", warnings: mut dropped)
  if v is json.DecodeError:
    log(v.message)
  else:
    log(f'${v.x} ${dropped.length()}')
"#;
    const CHECKED: &str = r#"import lsc/json

fn isOne(s: str) -> bool:
  s.length() == 1

struct P:
  x: int
  @check(isOne, "one character")
  name: str

fn main[log]():
  v = json.decode<P>("{\"x\":1,\"name\":\"a\"}")
  if v is json.DecodeError:
    log(v.message)
  else:
    log(f'${v.x} ${v.name}')
"#;
    const SECRET: &str = r#"import lsc/json

struct P:
  x: int
  name: Secret<str>

fn main[log]():
  v = json.decode<P>("{\"x\":1,\"name\":\"a\"}")
  if v is json.DecodeError:
    log(v.message)
  else:
    log(f'${v.x} read')
"#;
    const TWO: &str = r#"import lsc/json

struct P:
  x: int
  name: str

struct Q:
  id: int
  tags: List<str>

fn main[log]():
  p = json.decode<P>("{\"x\":1,\"name\":\"a\"}")
  q = json.decode<Q>("{\"id\":2,\"tags\":[\"t\"]}")
  if p is json.DecodeError:
    log(p.message)
  elif q is json.DecodeError:
    log(q.message)
  else:
    log(f'${p.x} ${p.name} ${q.id} ${q.tags.length()}')
"#;
    // Name, program, environment, how many `typedHostRead` functions read
    // through the host parse (0: none may), and its output.
    type HostCase =
        (&'static str, &'static str, &'static [(&'static str, &'static str)], usize, &'static str);
    let cases: [HostCase; 7] = [
        ("host-used", PLAIN, &[], 1, "1 a 1\n"),
        ("host-two-types", TWO, &[], 2, "1 a 2 1\n"),
        ("host-switch-off", PLAIN, &[("LSC_JSON_HOST_PARSE", "off")], 0, "1 a 1\n"),
        ("host-number-ints-off", PLAIN, &[("LSC_JS_NUMBER_INTS", "off")], 0, "1 a 1\n"),
        ("host-warnings", WARNINGS, &[], 0, "1 0\n"),
        ("host-check", CHECKED, &[], 0, "1 a\n"),
        ("host-secret", SECRET, &[], 0, "1 read\n"),
    ];
    for (name, source, envs, hosted, said) in cases {
        let wanted = hosted > 0;
        let dir = scratch(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let script = dir.join("out.mjs");
        let mut build = Command::new(lsc_test_compiler::path());
        build.current_dir(&dir).env_remove("LSC_JSON_HOST_PARSE").env_remove("LSC_JS_NUMBER_INTS");
        build.envs(envs.iter().copied());
        build.args(["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()]);
        let built = build.output().unwrap();
        assert!(built.status.success(), "{name}: node build: {}", text(&built.stderr));
        let js = std::fs::read_to_string(&script).unwrap();
        let calls = js.matches("$jsonHostParse(").count() - js.matches("function $jsonHostParse(").count();
        eprintln!("{name}: {calls} call(s) of $jsonHostParse");
        assert_eq!(calls > 0, wanted, "{name}: calls of $jsonHostParse in {}: {calls}", script.display());
        // Each read that parses ends its parse in a `finally` (js.lsc,
        // `jsJsonHostWrap`): one per `typedHostRead` function where the
        // path is used, and none in a build that never parses. With two
        // decoded types there are two such functions (host-two-types), so
        // a read that lost its `finally` while the other kept one fails.
        let wraps = js.matches("$jsonHostDone($jsonMark);").count();
        let reads = js.matches("function $f_lsc_mjson_mtypedHostRead").count();
        let ends = if wanted { reads } else { 0 };
        if wanted {
            assert_eq!(reads, hosted, "{name}: typedHostRead functions in {}", script.display());
        }
        assert_eq!(
            wraps,
            ends,
            "{name}: `finally` ends of a read in {}, against {reads} reads",
            script.display()
        );
        let node = Command::new("node").arg(&script).current_dir(&dir).output().unwrap();
        assert_eq!(text(&node.stdout), said, "{name}: node's standard output");
        assert_eq!(node.status.code(), Some(0), "{name}: node's exit status: {}", text(&node.stderr));
    }
}

/// A struct with `@wire(omit:)` and `@wire(group:)`, as lsc/outbox's `Saved`
/// and `Remembered` (the nightly json-queue-bench's type), takes the guarded
/// `JSON.parse` path (compiler/lsc/json_codec.lsc, `codecHostShape` and
/// `codecHostDecoder`): json_typed/host_omit.lsc's 11 decodes print on node
/// what they print natively and on node with the path switched off
/// (`LSC_JSON_HOST_PARSE=off`), so each `written_default` and
/// `partial_group` problem is the same, and the path serves exactly the 5
/// decodes that give no problem (`served_counted`).
#[test]
fn omit_and_group_take_the_host_parse_and_refuse_as_before_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = scratch("host-omit");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), include_str!("json_typed/host_omit.lsc")).unwrap();
    let native = lsc(&dir, &["run", "main.lsc"]);
    assert_eq!(native.status.code(), Some(0), "native: {}", text(&native.stderr));
    let said = text(&native.stdout);
    for problem in [
        "/forgot_through written_default ",
        "/items/0/queued_at written_default ",
        "/note written_default ",
        "/forward partial_group ",
        "/serving partial_group ",
        "/forward written_default ",
    ] {
        assert!(said.contains(problem), "native gives no `{problem}`:\n{said}");
    }
    assert_eq!(said.lines().count(), 11, "native: one line a decode\n{said}");
    assert_eq!(said.lines().filter(|l| l.starts_with("refused ")).count(), 6, "native refusals\n{said}");
    for (name, envs) in [("on", &[][..]), ("off", &[("LSC_JSON_HOST_PARSE", "off")][..])] {
        let script = dir.join(format!("{name}.mjs"));
        let mut build = Command::new(lsc_test_compiler::path());
        build.current_dir(&dir).env_remove("LSC_JSON_HOST_PARSE").env_remove("LSC_JS_NUMBER_INTS");
        build.envs(envs.iter().copied());
        build.args(["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()]);
        let built = build.output().unwrap();
        assert!(built.status.success(), "{name}: node build: {}", text(&built.stderr));
        let js = std::fs::read_to_string(&script).unwrap();
        let calls = js.matches("$jsonHostParse(").count() - js.matches("function $jsonHostParse(").count();
        assert_eq!(calls > 0, name == "on", "{name}: calls of $jsonHostParse: {calls}");
        for run in [script.clone(), poisoned(&script)] {
            let node = Command::new("node").arg(&run).current_dir(&dir).output().unwrap();
            assert_eq!(text(&node.stdout), said, "{}: node against native", run.display());
            assert_eq!(node.status.code(), Some(0), "{}: {}", run.display(), text(&node.stderr));
        }
        if name == "on" {
            let served = served_counted(&script);
            let counted = Command::new("node").arg(&served).current_dir(&dir).output().unwrap();
            assert_eq!(text(&counted.stdout), said, "the counted copy's standard output");
            let tally = text(&counted.stderr);
            let n: usize = tally
                .lines()
                .find_map(|l| l.strip_prefix("host path served "))
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or_else(|| panic!("no count from the counted copy: {tally}"));
            assert_eq!(n, 5, "the host path served {n} of 11 decodes, not the 5 with no problem");
        }
    }
}

/// Each read of the engine's parse ends its parse however it leaves
/// (compiler/lsc/js.lsc, `jsJsonHostWrap`; `$jsonHostDone` in
/// compiler/lsc/carried/jsgen-runtime-strings.js), from a library whose
/// exports a host calls, plain and under the poisoned prelude. A decode
/// whose field initializer overflows node's stack throws out of its read,
/// and the host catches it: the tables are back at their base at once,
/// and stay there after the next decode, as after a plain one and one
/// whose field initializer decodes (a read inside another's). That inner
/// read clears each slot it used as it ends (`left 0`). The two counts
/// come from an export appended to the module, and the cleared slots from
/// a stand-in for `$jsonHostDone` that counts the slots past the count
/// that a read inside another's left set.
#[test]
fn a_throw_inside_a_host_read_leaves_no_parse_behind_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    const LIBRARY: &str = r#"import lsc/json

struct P:
  x: int
  name: str

fn deep(n: int in 0..1_000_000) -> int:
  if n == 0: 0 else: deep(n - 1).add(1, saturate)

// Its default overflows node's stack, inside the read of `Far`.
struct Far:
  x: int
  far: int = deep(1_000_000)

fn inner() -> int:
  v = json.decode<P>("{\"x\":7,\"name\":\"in\"}")
  if v is P: v.x else: -1

// Its default decodes, inside the read of `Nest`.
struct Nest:
  x: int
  y: int = inner()

pub fn readP(text: str) -> str:
  v = json.decode<P>(text)
  if v is json.DecodeError: return v.message
  f'${v.x} ${v.name}'

pub fn readNest(text: str) -> str:
  v = json.decode<Nest>(text)
  if v is json.DecodeError: return v.message
  f'${v.x} ${v.y}'

pub fn readFar(text: str) -> str:
  v = json.decode<Far>(text)
  if v is json.DecodeError: return v.message
  f'${v.x} ${v.far}'
"#;
    // Appended to the module: the tables' two counts, and the slots past
    // the count that a read inside another's left set as it ended.
    const PROBE: &str = r#"
let $hostLeft = 0;
const $hostDoneReal = $jsonHostDone;
$jsonHostDone = function (mark) {
  const before = $jsonHostCount;
  $hostDoneReal(mark);
  if (mark > 0) for (let i = $jsonHostCount; i < before; i++) if ($jsonHostValues[i] !== null) $hostLeft++;
};
export function hostTables() {
  return $jsonHostCount + " " + $jsonHostParseCount;
}
export function hostLeft() {
  return $hostLeft;
}
"#;
    // Loaded first, so that what the host uses is captured before the
    // poisoned prelude runs.
    const PRE: &str = r#"import { writeSync } from "node:fs";
const RE = RangeError;
export const out = (s) => writeSync(1, s + "\n");
export const kind = (e) => (e instanceof RE ? "RangeError" : "another error");
"#;
    const HOST: &str = r#"import { out, kind } from "./pre.mjs";
import * as m from "./lib.mjs";
out("read " + m.readP('{"x":1,"name":"a"}'));
out("tables " + m.hostTables());
out("nested " + m.readNest('{"x":2}'));
out("tables " + m.hostTables());
try {
  out("far " + m.readFar('{"x":3}'));
} catch (e) {
  out("far threw " + kind(e));
}
out("tables " + m.hostTables());
out("read " + m.readP('{"x":4,"name":"b"}'));
out("tables " + m.hostTables());
out("left " + m.hostLeft());
"#;
    const SAID: &str = "read 1 a\ntables 0 0\nnested 2 7\ntables 0 0\nfar threw RangeError\ntables 0 0\n\
                        read 4 b\ntables 0 0\nleft 0\n";
    let dir = scratch("host-throw");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("lib.lsc"), LIBRARY).unwrap();
    let mut build = Command::new(lsc_test_compiler::path());
    build.current_dir(&dir).env_remove("LSC_JSON_HOST_PARSE").env_remove("LSC_JS_NUMBER_INTS");
    build.args(["build", "--target", "node", "lib.lsc", "-o", "lib.mjs"]);
    let built = build.output().unwrap();
    assert!(built.status.success(), "library build: {}", text(&built.stderr));
    let js = std::fs::read_to_string(dir.join("lib.mjs")).unwrap();
    const MARKER: &str = "// --- runtime ready ---";
    for mode in ["plain", "poisoned"] {
        let sub = dir.join(mode);
        std::fs::create_dir_all(&sub).unwrap();
        let module = if mode == "plain" {
            format!("{js}{PROBE}")
        } else {
            let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
            format!("{before}{MARKER}\n{}\n{after}{PROBE}", poison_prelude())
        };
        std::fs::write(sub.join("lib.mjs"), module).unwrap();
        std::fs::write(sub.join("pre.mjs"), PRE).unwrap();
        std::fs::write(sub.join("host.mjs"), HOST).unwrap();
        let node = Command::new("node").arg("host.mjs").current_dir(&sub).output().unwrap();
        assert_eq!(text(&node.stdout), SAID, "{mode}: node's standard output\n{}", text(&node.stderr));
        assert_eq!(node.status.code(), Some(0), "{mode}: node's exit status: {}", text(&node.stderr));
    }
    // The way it does so: the `finally` of `jsJsonHostWrap`.
    assert!(js.contains("$jsonHostDone($jsonMark);"), "no read ends its parse in a `finally`");
}

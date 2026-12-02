//! lsc writes typed JSON's codecs (step 4 of the typed decode errors work). Each
//! `json.encode<T>(value)` and `json.decode<T>(text)` becomes, at link time,
//! a call of a codec written as LightScript source for `T`, by
//! compiler/lsc/json_codec.lsc.
//!
//! A codec's functions record no location in a trace, native or node
//! (`a_codec_records_no_location`). The comparisons with the Rust lsc's
//! codecs, checks and runs went with the Rust lsc's sources.

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc::{cpu_limit, lsc as lsc_bound};

/// The CPU time one compile or one run may take: lsc builds the largest of
/// these programs in about 1.3 s, and `fallbacks.lsc` runs about 0.3 s
/// natively and 1.5 s on node. By the clock, a multiple of that which a
/// loaded box stretches (tests/cpu_limit/).
const LIMIT: Duration = Duration::from_secs(60);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-codecs")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Runs `command` in `directory`, with no stdin, under `LIMIT`. The
/// diagnostics log and the node-gap warnings of `lsc check` are off, as
/// lsc prints no warnings.
fn within_limit_in(command: &mut Command, directory: &Path, what: &str) -> Output {
    let command = command
        .current_dir(directory)
        .stdin(Stdio::null())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_NODE_GAPS", "off");
    cpu_limit::run(command, LIMIT).unwrap_or_else(|error| panic!("{what} {error}"))
}

/// Runs `command` in the repository, as `within_limit_in` does.
fn within_limit(command: &mut Command, what: &str) -> Output {
    within_limit_in(command, &root(), what)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The location texts in `bytes` that name a function json_codec.lsc
/// writes, as `lsc::json::typedEncode0 (main.lsc:4)`: a `typedEncode` or
/// `typedDecode` name that ends in a digit (`typedDecodeText0`,
/// `typedDecode3Member1`), followed by ` (`. lib/json's own helpers, as
/// `typedParse` and `typedSink`, keep their places.
fn codec_places(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut found = Vec::new();
    let mut rest: &str = &text;
    while let Some(at) = rest.find("lsc::json::typed") {
        let tail = &rest[at..];
        let end =
            tail.find(|c: char| !(c.is_ascii_alphanumeric() || c == ':' || c == '_')).unwrap_or(tail.len());
        let name = &tail["lsc::json::typed".len()..end];
        let generated = (name.starts_with("Encode") || name.starts_with("Decode"))
            && name.ends_with(|c: char| c.is_ascii_digit());
        if generated && tail[end..].starts_with(" (") {
            let close = tail[end..].find(')').map_or(tail.len(), |i| end + i + 1);
            found.push(tail[..close].to_string());
        }
        rest = &tail[end..];
    }
    found
}

/// A codec's functions record no location
/// (compiler/lsc/lower_traces.lsc, `tracedName`), as the hidden built-in
/// modules' do not. Their lines are the codecs' generated text's, so read
/// as the program's they named another file's line, one that moved with
/// the modules' slots. The native
/// executable holds a location for each function's site, lib/json's
/// `typedParse` among them, and none for a codec's. The node script holds
/// a location only where code adds one to a trace, which these codecs do
/// not today: its check guards a codec that would.
#[test]
fn a_codec_records_no_location() {
    let dir = scratch("places");
    let path = "tests/json_typed/shapes.lsc";
    let binary = dir.join("shapes");
    let built = within_limit(
        Command::new(lsc_bound()).args(["--target", "x86_64-linux", path, "-o"]).arg(&binary),
        &format!("lsc {path}"),
    );
    assert!(built.status.success(), "lsc {path}: {}{}", text(&built.stdout), text(&built.stderr));
    let bytes = std::fs::read(&binary).unwrap();
    assert!(
        String::from_utf8_lossy(&bytes).contains("main (shapes.lsc:"),
        "the native build of {path} holds no location of `main`, so this test finds nothing"
    );
    assert!(
        String::from_utf8_lossy(&bytes).contains("lsc::json::typedParse (lsc/json/typed.lsc:"),
        "the native build of {path} holds no location of lib/json's `typedParse`, which keeps its place"
    );
    assert_eq!(codec_places(&bytes), Vec::<String>::new(), "the native build of {path}");
    let script = dir.join("shapes.mjs");
    let built = within_limit(
        Command::new(lsc_bound()).args(["--target", "node", "--main", path, "-o"]).arg(&script),
        &format!("lsc --target node {path}"),
    );
    assert!(
        built.status.success(),
        "lsc --target node {path}: {}{}",
        text(&built.stdout),
        text(&built.stderr)
    );
    assert_eq!(
        codec_places(&std::fs::read(&script).unwrap()),
        Vec::<String>::new(),
        "the node build of {path}"
    );
}

/// A model's rules come
/// only from labels no program used before (`@wire(absent:)`, `omit:`,
/// `group:`, `max_bytes:`, `max_depth:` and `@check`), so a struct with
/// none of them gets the same codec source as before they were built.
/// tests/json_typed/codecs/ holds `lsc expand --target wire` of four
/// fixtures: plain structs with defaults, every `@wire` struct and field
/// form, tagged unions, whose members' encoders are inline, and
/// struct_commas, whose `omit:` structs pin the comma forms. The first
/// three's functions are the compiler's before the rules (release
/// lsc-b6194df0), byte for byte, apart from the model's name that each decode entry
/// passes for `DecodeError.object`, and from a
/// struct encoder's form, which now writes its "{" with its first
/// key, a string, int or bool member with its key in one append, and a
/// key's comma as a literal wherever it is known (`codecFieldWrites`),
/// and with no encoder of its own for a string, int or bool type that only
/// such members use (`CodecTypes.mark`), and in every encoder's
/// own appends, which append with `now out.text = out.text + ...` and open
/// and close a container with writes to `out.depth`, not `outAppend`,
/// `outEnter` and `outLeave` calls (floats, `Bytes` and `Raw` still go
/// through their `TypedOut` writers), the bytes each writes unchanged
/// (tests/json_typed.rs and its node twin), and since the json-encode-chain
/// change, a run of always-written string, int and bool members, with the
/// closing "}" where the run ends the struct, in one chained append whose pieces are literals,
/// a field's int or bool `.text()` (taken in place now), or bound first (`text_i`
/// for a string's quote, `key_i`), so lsc takes the chain path.
/// struct_commas.txt holds the
/// comma forms: a literal where the comma is known, `comma` only between
/// a member that may be left out and a member written after it.
#[test]
fn a_struct_with_no_model_label_gets_the_codecs_it_had() {
    for name in ["defaults", "wire", "unions", "struct_commas"] {
        let path = format!("tests/json_typed/{name}.lsc");
        let out = within_limit(
            Command::new(lsc_bound()).args(["expand", &path, "--target", "wire"]),
            &format!("lsc expand {path} --target wire"),
        );
        assert!(out.status.success(), "lsc expand {path}: {}", text(&out.stderr));
        let golden =
            std::fs::read_to_string(root().join(format!("tests/json_typed/codecs/{name}.txt"))).unwrap();
        assert!(
            text(&out.stdout) == golden,
            "the codecs of {path} changed from tests/json_typed/codecs/{name}.txt"
        );
    }
}

/// `lsc expand --type T`: one
/// model's derived code, by target, with the shared functions it calls
/// and the aliases and check functions the code names, the same bytes on
/// each run. tests/json_typed/codecs/expand-span.txt holds it for
/// tests/json_typed/model_check.lsc's `Span`, whose `@check`s and caps
/// derive both targets.
#[test]
fn expand_prints_one_model_by_target() {
    let path = "tests/json_typed/model_check.lsc";
    let run = || {
        let out = within_limit(
            Command::new(lsc_bound()).args(["expand", path, "--type", "Span"]),
            &format!("lsc expand {path} --type Span"),
        );
        assert!(out.status.success(), "lsc expand {path}: {}", text(&out.stderr));
        text(&out.stdout)
    };
    let first = run();
    assert_eq!(first, run(), "two runs of `lsc expand` differ");
    let golden = std::fs::read_to_string(root().join("tests/json_typed/codecs/expand-span.txt")).unwrap();
    assert!(
        first == golden,
        "`lsc expand {path} --type Span` changed from tests/json_typed/codecs/expand-span.txt"
    );
    // A model the program has not is an error naming the ones it has.
    let none = within_limit(
        Command::new(lsc_bound()).args(["expand", path, "--type", "Nope"]),
        &format!("lsc expand {path} --type Nope"),
    );
    assert!(!none.status.success());
    assert!(text(&none.stderr).contains("the program has no model `Nope`"), "{}", text(&none.stderr));
    // `--target check` holds only the checks.
    let checks = within_limit(
        Command::new(lsc_bound()).args(["expand", path, "--type", "Span", "--target", "check"]),
        &format!("lsc expand {path} --target check"),
    );
    let checks = text(&checks.stdout);
    assert!(checks.contains("fn typedDecodeCheck") && !checks.contains("fn typedDecodeText"), "{checks}");
    // A model whose code calls another model's says so: `Trace` reads
    // each `Span` with `Span`'s decoder, which `--type Trace` leaves out.
    let trace = within_limit(
        Command::new(lsc_bound()).args(["expand", path, "--type", "Trace"]),
        &format!("lsc expand {path} --type Trace"),
    );
    let trace = text(&trace.stdout);
    assert!(
        trace.contains("// `Trace` also calls the code of `Span`, which `--type` prints for each"),
        "{trace}"
    );
}

/// `lsc ast --codecs` became `lsc expand`: it exits 1 naming the command to run instead.
#[test]
fn ast_codecs_names_lsc_expand() {
    let path = "tests/json_typed/defaults.lsc";
    let out = within_limit(
        Command::new(lsc_bound()).args(["ast", "--codecs", path]),
        &format!("lsc ast --codecs {path}"),
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains(&format!(
            "error: `lsc ast --codecs` is now `lsc expand {path}`, which prints the codecs grouped by target and model"
        )),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "");
}

/// Origin marks: an error the
/// checker finds in a line a model's rule derives is reported at the
/// attribute, with a help line that quotes the derived line, naming the
/// program's function, and the `lsc expand` command that prints it.
/// tests/errors/model-check-derived-code.lsc holds the error line.
#[test]
fn an_error_in_derived_code_is_at_its_attribute() {
    let out = within_limit_in(
        Command::new(lsc_bound()).args(["check", "--dev", "model-check-derived-code.lsc"]),
        &root().join("tests/errors"),
        "lsc check model-check-derived-code.lsc",
    );
    assert!(!out.status.success());
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains(
            "model-check-derived-code.lsc:12:3: error: a changing call cannot appear inside a condition or an `and`/`or` operand, in the code `@check(short)` on field `ids` of `Batch` derives
  help: that code is `if not short(value.ids):`; run `lsc expand model-check-derived-code.lsc --type Batch` to see it"
        ),
        "{stderr}"
    );
}

/// `lsc expand` shows the lenient
/// decoder the compiler writes for a struct a `nested: lenient` field
/// reads, beside its strict one, under its model.
#[test]
fn expand_shows_a_lenient_decoder() {
    let path = "tests/json_typed/model_nested.lsc";
    let out = within_limit(
        Command::new(lsc_bound()).args(["expand", path, "--type", "Health"]),
        &format!("lsc expand {path} --type Health"),
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    assert!(shown.contains("\nfn typedDecode0(") && shown.contains("\nfn typedDecodeLenient0("), "{shown}");
    // A tagged union's member is read inside the union's lenient decoder:
    // it gets no lenient decoder of its own (tests/json_typed/
    // model_nested_deep.lsc's `HttpCheck`).
    let deep = "tests/json_typed/model_nested_deep.lsc";
    let out = within_limit(Command::new(lsc_bound()).args(["expand", deep]), &format!("lsc expand {deep}"));
    assert!(out.status.success(), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    let alias = shown
        .lines()
        .find_map(|l| l.strip_prefix("// type ")?.strip_suffix(" = HttpCheck"))
        .unwrap_or_else(|| panic!("no alias of HttpCheck in:\n{shown}"));
    let returns = format!("-> {alias} | TypedBad:");
    let lenient: Vec<&str> =
        shown.lines().filter(|l| l.starts_with("fn typedDecodeLenient") && l.contains(&returns)).collect();
    assert!(!lenient.is_empty(), "no lenient read of HttpCheck:\n{shown}");
    assert!(lenient.iter().all(|l| l.contains("Member")), "{lenient:?}");
}

/// The type an expanded entry function gives, before `| DecodeError`.
fn entry_gives(shown: &str, name: &str) -> String {
    let head = format!("\nfn {name}(");
    let at = shown.find(&head).unwrap_or_else(|| panic!("no `fn {name}` in:\n{shown}"));
    let line = shown[at + 1..].lines().next().unwrap();
    let gives = line.split(" -> ").nth(1).unwrap_or_else(|| panic!("no return type: {line}"));
    gives.trim_end_matches(':').trim_end_matches(" | DecodeError").to_string()
}

/// The entries a method of a route's either-codec calls, in order: the
/// name before each `(` that follows `paged = ` and `return `.
fn either_calls(block: &str) -> (String, String) {
    let paged = block.split("paged = ").nth(1).unwrap().split('(').next().unwrap().to_string();
    let reply = block.split("return ").nth(1).unwrap().split('(').next().unwrap().to_string();
    (paged, reply)
}

/// A route with `reply:` and `paged:` reads through one codec that tries the
/// page, then the bare reply. Its `decodeDoc` calls the same two types'
/// doc entries in the same order as its `decode` calls their text entries
/// (tests/json_typed/route_either.lsc builds the codec).
#[test]
fn a_route_codecs_decode_doc_reads_as_its_decode_does() {
    let path = "tests/json_typed/route_either.lsc";
    let out = within_limit(
        Command::new(lsc_bound()).args(["expand", path, "--target", "wire"]),
        &format!("lsc expand {path}"),
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    let start = shown.find("\nstruct TypedEither0 impl Codec<").expect("the either codec");
    let codec = &shown[start..];
    let method = |name: &str| {
        let at = codec.find(&format!("  fn {name}(")).unwrap_or_else(|| panic!("no `{name}`"));
        codec[at..].split("\n\n").next().unwrap().to_string()
    };
    let (text_paged, text_reply) = either_calls(&method("decode"));
    let doc = method("decodeDoc");
    assert!(doc.contains("(doc, i)"), "{doc}");
    let (doc_paged, doc_reply) = either_calls(&doc);
    assert_eq!(entry_gives(&shown, &text_paged), entry_gives(&shown, &doc_paged), "the page: {doc}");
    assert_eq!(entry_gives(&shown, &text_reply), entry_gives(&shown, &doc_reply), "the reply: {doc}");
    assert_ne!(entry_gives(&shown, &doc_paged), entry_gives(&shown, &doc_reply), "{doc}");
}

/// `lsc expand` shows a
/// `shape: array` struct's decoder reading a list by position, the
/// dropping decoder of an `items: lenient` field, and the entry of a
/// `decode` call that passes `warnings:`.
#[test]
fn expand_shows_an_array_codec_and_a_dropping_decoder() {
    let path = "tests/json_typed/model_items.lsc";
    let out = within_limit(
        Command::new(lsc_bound()).args(["expand", path, "--target", "wire"]),
        &format!("lsc expand {path}"),
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    assert!(shown.contains("\nfn typedDecodeWarnText0(text: str, mut warnings: List<Problem>)"), "{shown}");
    assert!(shown.contains("\nfn typedDecodeItems"), "{shown}");
    assert!(shown.contains("now sink.itemEnd(doc, child, mark, element is TypedBad,"), "{shown}");
    assert!(shown.contains("now sink.labelled(child, \"at_ms\")"), "{shown}");
}

/// `lsc expand` shows
/// `json.fields<T>()`'s list, a `json.Raw` field's reader and writer, and
/// a `bad: absent` member's read.
#[test]
fn expand_shows_the_slice_4_codecs() {
    let path = "tests/json_typed/model_raw.lsc";
    let out = within_limit(
        Command::new(lsc_bound()).args(["expand", path, "--target", "wire"]),
        &format!("lsc expand {path}"),
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    assert!(shown.contains("  typedRaw(doc, node, mut sink)\n"), "{shown}");
    assert!(shown.contains("  now out.outRaw(value)\n"), "{shown}");
    for (path, wanted) in [
        ("tests/json_typed/model_fields.lsc", "\nfn typedFields0() -> List<Field>:\n"),
        ("tests/json_typed/model_bad.lsc", " = now sink.badEnd(doc, child, mark_"),
        // `@wire(bad: null)`'s read, and a `bad:` member at a position
        // (model_bad_null.out proves `null`-only there).
        ("tests/json_typed/model_bad_null.lsc", "aside_1 = now sink.badNullEnd(doc, child, mark_1, "),
        (
            "tests/json_typed/model_bad_null.lsc",
            "now sink.labelled(child, \"label\")\n        now seen_1 = true\n        mark_1 = now sink.itemStart()\n",
        ),
        // A `bad:` member at a position of a `shape: array` struct (`codecArrayBody`).
        (
            "tests/json_typed/model_bad.lsc",
            "now sink.labelled(child, \"label\")\n        now seen_1 = true\n        mark_1 = now sink.itemStart()\n",
        ),
    ] {
        let out = within_limit(
            Command::new(lsc_bound()).args(["expand", path, "--target", "wire"]),
            &format!("lsc expand {path}"),
        );
        assert!(out.status.success(), "{}", text(&out.stderr));
        let shown = text(&out.stdout);
        assert!(shown.contains(wanted), "no `{wanted}` in:\n{shown}");
    }
}

/// lsc's bare `--codecs` flag went too: it exits 1 naming
/// `lsc expand`, as `ast --codecs` does.
#[test]
fn bare_codecs_names_lsc_expand() {
    let path = "tests/json_typed/defaults.lsc";
    let out =
        within_limit(Command::new(lsc_bound()).args(["--codecs", path]), &format!("lsc --codecs {path}"));
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains(&format!(
            "error: `lsc --codecs` is now `lsc expand {path}`, which prints the codecs grouped by target and model"
        )),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "");
}

/// A codec's name is lsc/json's alone: an lsc/json whose own
/// source already has an item named as a codec (`typedEncodeText0`, the
/// entry of a program's first `json.encode<T>`) is refused at link (in
/// `pkg lock`'s check, or the build's), with
/// the name, rather than one of the two taking the other's calls. The same
/// lsc/json without that item builds. The lsc/json here is a copy of
/// lib/json as a path dependency, whose manifest names it `lsc/json`
/// (modules.lsc, `isJsonUnit`).
#[test]
fn an_lsc_json_item_named_as_a_codec_is_refused() {
    let dir = scratch("clash");
    let json = dir.join("json");
    std::fs::create_dir_all(&json).unwrap();
    for entry in std::fs::read_dir(root().join("lib/json")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "package.lsc" || (name.ends_with(".lsc") && !name.ends_with(".test.lsc")) {
            std::fs::copy(&path, json.join(&name)).unwrap();
        }
    }
    let app = dir.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        app.join("package.lsc"),
        format!(
            "Package(\n  name: \"lsc/codec_clash\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  \
             deps: [Dep(name: \"json\", path: \"{}\")]\n)\n",
            json.display()
        ),
    )
    .unwrap();
    std::fs::write(
        app.join("main.lsc"),
        "import json\n\nstruct Point:\n  x: int\n\nfn main[log]():\n  text = json.encode<Point>(Point(x: 1))\n  \
         if text is str: log(text)\n",
    )
    .unwrap();
    // `pkg lock` checks the program too, so a clash stops it there; else
    // the build's own output.
    let build = |what: &str| {
        let lock = within_limit_in(
            Command::new(lsc_bound()).args(["pkg", "lock", "."]),
            &app,
            &format!("{what}: lock"),
        );
        if !lock.status.success() {
            return lock;
        }
        within_limit_in(
            Command::new(lsc_bound())
                .args(["--target", "node", "--main", ".", "-o"])
                .arg(dir.join("app.mjs")),
            &app,
            what,
        )
    };
    let plain = build("the copy as it is");
    assert!(plain.status.success(), "the copy of lib/json: {}{}", text(&plain.stdout), text(&plain.stderr));
    std::fs::write(json.join("clash.lsc"), "pub fn typedEncodeText0() -> int:\n  0\n").unwrap();
    let clashed = build("the copy with a codec's name");
    let said = format!("{}{}", text(&clashed.stdout), text(&clashed.stderr));
    assert!(!clashed.status.success(), "a codec's name in lsc/json built:\n{said}");
    assert!(
        said.contains("lsc/json already has an item named `typedEncodeText0`, a name the codecs take"),
        "{said}"
    );
}

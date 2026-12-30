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

/// Whether `name` holds a codec body's type name, `H` and 16 lowercase hex
/// digits (json_codec.lsc, `CodecTypes.nameAll`).
fn holds_type_name(name: &str) -> bool {
    name.match_indices('H').any(|(at, _)| {
        let hex = &name[at + 1..];
        hex.len() >= 16
            && hex.as_bytes()[..16].iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    })
}

/// The names in `bytes` that start `typedEncode` or `typedDecode`, each
/// taken to the end of its run of letters, digits and underscores: in a
/// `--symbols` build, the codec functions it links.
fn codec_symbols(bytes: &[u8]) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    for prefix in [&b"typedEncode"[..], &b"typedDecode"[..]] {
        let mut at = 0;
        while let Some(i) = bytes[at..].windows(prefix.len()).position(|w| w == prefix) {
            let start = at + i;
            let end = bytes[start..]
                .iter()
                .position(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                .map_or(bytes.len(), |n| start + n);
            found.insert(String::from_utf8_lossy(&bytes[start..end]).into_owned());
            at = end;
        }
    }
    found
}

/// Whether `name` is a codec body named by count, as `typedEncode0` or
/// `typedDecodeSure12`: after `typedEncode` or `typedDecode` and any
/// letters, only digits. An entry named by module, as
/// `typedEncodeTextMe3b0c442n0`, is not one.
fn named_by_count(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("typedEncode").or_else(|| name.strip_prefix("typedDecode")) else {
        return false;
    };
    let digits = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// The location texts in `bytes` that name a function json_codec.lsc
/// writes, as `lsc::json::typedEncode0 (main.lsc:4)`: a `typedEncode` or
/// `typedDecode` name that ends in a digit (`typedDecodeTextMe3b0c442n0`,
/// `typedDecode3Member1`) or holds a body's type name
/// (`typedEncodeH0123456789abcdef`, json_codec.lsc `codecNameHash`),
/// followed by ` (`. lib/json's own helpers, as `typedParse` and
/// `typedSink`, keep their places.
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
            && (name.ends_with(|c: char| c.is_ascii_digit()) || holds_type_name(name));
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
    // Each lenient decoder sits beside the strict one of its type, which
    // takes the same name after `typedDecode` (by type, `H` and its hash).
    let lenient: Vec<&str> =
        shown.lines().filter_map(|l| l.strip_prefix("fn typedDecodeLenient")?.split('(').next()).collect();
    assert!(!lenient.is_empty(), "no lenient decoder in:\n{shown}");
    for name in &lenient {
        assert!(
            shown.contains(&format!("\nfn typedDecode{name}(")),
            "no strict `typedDecode{name}` in:\n{shown}"
        );
    }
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
    assert!(
        shown.contains("\nfn typedDecodeWarnTextMe3b0c442n0(text: str, mut warnings: List<Problem>)"),
        "{shown}"
    );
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
        ("tests/json_typed/model_fields.lsc", "\nfn typedFieldsMe3b0c442n0() -> List<Field>:\n"),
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
/// source already has an item named as a codec (`typedEncodeTextMe3b0c442n0`, the
/// entry of the root module's first `json.encode<T>`, named by the root's
/// tag, the sha256 of its empty import path, and its own count) is refused at link (in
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
    std::fs::write(json.join("clash.lsc"), "pub fn typedEncodeTextMe3b0c442n0() -> int:\n  0\n").unwrap();
    let clashed = build("the copy with a codec's name");
    let said = format!("{}{}", text(&clashed.stdout), text(&clashed.stderr));
    assert!(!clashed.status.success(), "a codec's name in lsc/json built:\n{said}");
    assert!(
        said.contains(
            "lsc/json already has an item named `typedEncodeTextMe3b0c442n0`, a name the codecs take"
        ),
        "{said}"
    );
}

/// The codec entries' names `lsc expand` prints are the ones `lsc build`
/// links, under `LSC_CODEC_PER_MODULE` unset and `off` alike: `lsc expand`
/// holds no environment, so `main` reads the switch for it and its link
/// takes the mode (`Loaded.codec_per_module`). Two modules
/// encode one library's `Point`: per module, each names an entry of its
/// own, by its tag and its own count; under `off`, the entries are counted
/// across the program and the later module's call names the earlier
/// module's entry. Each name expand prints is in the `--symbols` build's
/// binary of the same mode. The builds run unset, `off`, then unset again
/// in one build cache, which keys the mode (build_cache.lsc,
/// `reachedKeyTexts`): each gives its own mode's executable, never one kept
/// under the other.
#[test]
fn expand_names_the_codec_entries_the_build_links() {
    let directory = scratch("expand-codec-mode");
    std::fs::write(
        directory.join("main.lsc"),
        "import early\nimport late\n\nfn main[log]():\n  log(early.greet())\n  log(late.show())\n",
    )
    .unwrap();
    for (name, body) in [
        ("shapes", "pub struct Point:\n  x: int\n"),
        (
            "early",
            "import lsc/json\nimport shapes\n\npub fn greet() -> str:\n  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n  \
             if r is str: return r\n  \"early\"\n",
        ),
        (
            "late",
            "import lsc/json\nimport shapes\n\npub fn show() -> str:\n  r = json.encode<shapes.Point>(shapes.Point(x: 5))\n  \
             if r is str: return r\n  \"late\"\n",
        ),
    ] {
        std::fs::create_dir_all(directory.join(name)).unwrap();
        std::fs::write(directory.join(format!("{name}/{name}.lsc")), body).unwrap();
    }
    // One build cache for every build, so a build under one mode that the
    // cache gave back for the other would show here.
    let cache = directory.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let entries = |mode: Option<&str>, out: &str| -> (Vec<String>, Vec<u8>) {
        let set = |command: &mut Command| {
            match mode {
                Some(value) => command.env("LSC_CODEC_PER_MODULE", value),
                None => command.env_remove("LSC_CODEC_PER_MODULE"),
            };
            command.env("XDG_CACHE_HOME", &cache).env_remove("LSC_BUILD_CACHE").env_remove("LSC_RUN_CACHE");
        };
        let what = format!("LSC_CODEC_PER_MODULE={} ({out})", mode.unwrap_or("(unset)"));
        let mut expand = Command::new(lsc_bound());
        expand.args(["expand", "main.lsc", "--target", "wire"]);
        set(&mut expand);
        let shown = within_limit_in(&mut expand, &directory, &format!("{what}: lsc expand"));
        assert!(shown.status.success(), "{what}: lsc expand: {}", text(&shown.stderr));
        let names: Vec<String> = text(&shown.stdout)
            .lines()
            .filter_map(|line| line.strip_prefix("fn typedEncodeText"))
            .map(|rest| format!("typedEncodeText{}", rest.split('(').next().unwrap()))
            .collect();
        let out = directory.join(out);
        let mut build = Command::new(lsc_bound());
        build.args(["build", "--symbols", "main.lsc", "-o"]).arg(&out);
        set(&mut build);
        let built = within_limit_in(&mut build, &directory, &format!("{what}: lsc build --symbols"));
        assert!(built.status.success(), "{what}: lsc build: {}", text(&built.stderr));
        (names, std::fs::read(&out).unwrap())
    };
    let holds = |binary: &[u8], name: &str| binary.windows(name.len()).any(|w| w == name.as_bytes());
    // Unset, then `off`, then unset again, in the one cache.
    let (per_module, per_module_binary) = entries(None, "out-unset");
    let (numbered, numbered_binary) = entries(Some("off"), "out-off");
    let (again, again_binary) = entries(None, "out-unset-again");
    // Per module: one entry each for `early` and `late`, each `...M<tag>n0`.
    assert_eq!(per_module.len(), 2, "{per_module:?}");
    assert!(per_module.iter().all(|n| n.contains('M') && n.ends_with("n0")), "{per_module:?}");
    assert!(per_module[0] != per_module[1], "{per_module:?}");
    // `off`: one entry counted across the program, which both calls name.
    assert_eq!(numbered, vec!["typedEncodeText0".to_string()], "under off, lsc expand printed {numbered:?}");
    for name in &per_module {
        assert!(holds(&per_module_binary, name), "`{name}`, which lsc expand printed, is not in the build");
        assert!(!holds(&numbered_binary, name), "`{name}` is in the build under off");
    }
    assert!(holds(&numbered_binary, "typedEncodeText0"), "the build under off has no `typedEncodeText0`");
    // Unset again: the first build's names and executable, not the `off` one's.
    assert_eq!(again, per_module, "unset again, lsc expand printed {again:?}");
    assert!(again_binary == per_module_binary, "unset again, the build differs from the first unset build");
}

/// `LSC_CODEC_NAMES`: unset, the codecs' bodies and aliases are named by
/// their type, `H` and 16 hex digits (json_codec.lsc,
/// `CodecTypes.nameAll`), and every codec body the `--symbols` build
/// holds is one `lsc expand` prints by that name, with none named by
/// count (a small body may be inlined, so the build need not hold every
/// one expand prints); under `count` they are named by the order the
/// program interned their types, as before, and no codec name in its build
/// holds a type name; unset again gives the first build's executable from
/// the one cache, which keys the mode (build_cache.lsc, `reachedKeyTexts`).
/// Where two types' hashes give one name (`LSC_TEST_CODEC_HASH_BITS=0`
/// keeps no bits, so every type takes one), the build names the program by
/// count, writes `count`'s executable, and its cache log says why. That
/// build has a cache of its own: the test switch is no part of the build
/// cache's key.
#[test]
fn codec_names_by_type_or_by_count() {
    let directory = scratch("codec-names");
    std::fs::write(
        directory.join("main.lsc"),
        "import lsc/json\n\nstruct Point:\n  x: int\n\nstruct Pair:\n  a: str\n  p: Point\n\n\
         fn main[log]():\n  log(json.encode<Pair>(Pair(a: \"a\", p: Point(x: 1))))\n  \
         d = json.decode<Point>(\"{\\\"x\\\": 2}\")\n  if d is Point: log(d.x.text())\n",
    )
    .unwrap();
    let cache = directory.join("cache");
    let apart = directory.join("cache-apart");
    let built =
        |names: Option<&str>, bits: Option<&str>, cache: &Path, out: &str| -> (String, Vec<u8>, String) {
            let set = |command: &mut Command| {
                match names {
                    Some(value) => command.env("LSC_CODEC_NAMES", value),
                    None => command.env_remove("LSC_CODEC_NAMES"),
                };
                match bits {
                    Some(value) => command.env("LSC_TEST_CODEC_HASH_BITS", value),
                    None => command.env_remove("LSC_TEST_CODEC_HASH_BITS"),
                };
                command
                    .env("XDG_CACHE_HOME", cache)
                    .env("LSC_BUILD_CACHE_LOG", "1")
                    .env_remove("LSC_CODEC_PER_MODULE")
                    .env_remove("LSC_BUILD_CACHE")
                    .env_remove("LSC_RUN_CACHE");
            };
            let what = format!("LSC_CODEC_NAMES={} ({out})", names.unwrap_or("(unset)"));
            let mut expand = Command::new(lsc_bound());
            expand.args(["expand", "main.lsc", "--target", "wire"]);
            set(&mut expand);
            let shown = within_limit_in(&mut expand, &directory, &format!("{what}: lsc expand"));
            assert!(shown.status.success(), "{what}: lsc expand: {}", text(&shown.stderr));
            let out = directory.join(out);
            let mut build = Command::new(lsc_bound());
            build.args(["build", "--symbols", "main.lsc", "-o"]).arg(&out);
            set(&mut build);
            let done = within_limit_in(&mut build, &directory, &format!("{what}: lsc build --symbols"));
            assert!(done.status.success(), "{what}: lsc build: {}", text(&done.stderr));
            (text(&shown.stdout), std::fs::read(&out).unwrap(), text(&done.stderr))
        };
    // The aliases `lsc expand` prints, `// type TypedJson<name> = T`, and
    // the bodies by type it prints, `fn typed...H<hex>(`.
    let aliases = |shown: &str| -> Vec<String> {
        shown
            .lines()
            .filter_map(|l| Some(l.strip_prefix("// type TypedJson")?.split(" = ").next()?.to_string()))
            .collect()
    };
    let bodies = |shown: &str| -> Vec<String> {
        shown
            .lines()
            .filter_map(|l| Some(l.trim_start().strip_prefix("fn ")?.split('(').next()?.to_string()))
            .filter(|name| holds_type_name(name))
            .collect()
    };
    let (by_type, by_type_binary, _) = built(None, None, &cache, "out-unset");
    let (counted, counted_binary, _) = built(Some("count"), None, &cache, "out-count");
    let (_, again_binary, _) = built(None, None, &cache, "out-unset-again");
    let typed = aliases(&by_type);
    assert!(typed.len() >= 2, "unset, lsc expand printed the aliases {typed:?}:\n{by_type}");
    assert!(typed.iter().all(|a| a.starts_with('H') && holds_type_name(a)), "unset: {typed:?}");
    let named = bodies(&by_type);
    assert!(!named.is_empty(), "unset, lsc expand printed no body by type:\n{by_type}");
    // Every codec body the build holds is one expand printed, by type, and
    // none is named by count; a small body may be inlined away, so the
    // build need not hold every one.
    let linked = codec_symbols(&by_type_binary);
    let linked_by_type: Vec<&String> = linked.iter().filter(|name| holds_type_name(name)).collect();
    assert!(!linked_by_type.is_empty(), "unset, the build holds no codec body by type: {linked:?}");
    for name in &linked_by_type {
        assert!(named.contains(*name), "`{name}` is in the build, but lsc expand printed only {named:?}");
    }
    let by_count: Vec<&String> = linked.iter().filter(|name| named_by_count(name)).collect();
    assert!(by_count.is_empty(), "unset, the build holds codec bodies by count: {by_count:?}");
    // Under count, no codec name in the build holds a type name.
    let linked_counted = codec_symbols(&counted_binary);
    assert!(
        linked_counted.iter().any(|name| named_by_count(name)),
        "under count, the build holds no codec body by count: {linked_counted:?}"
    );
    let typed_counted: Vec<&String> = linked_counted.iter().filter(|name| holds_type_name(name)).collect();
    assert!(typed_counted.is_empty(), "under count, the build holds {typed_counted:?}");
    let numbered = aliases(&counted);
    let want: Vec<String> = (0..numbered.len()).map(|n| n.to_string()).collect();
    assert_eq!(numbered, want, "under count, lsc expand printed the aliases {numbered:?}");
    assert!(bodies(&counted).is_empty(), "under count, lsc expand printed {:?}", bodies(&counted));
    assert!(again_binary == by_type_binary, "unset again, the build differs from the first unset build");
    // No bits kept: every type takes one name, so the program falls back
    // to count, and says so.
    // `lsc expand` holds no environment and reads no test switch, so only
    // the build shows the clash.
    let (_, fell_binary, said) = built(None, Some("0"), &apart, "out-clash");
    assert!(
        said.contains("codec names: by count (H0000000000000000 names two types)"),
        "the clash's build log says nothing of it:\n{said}"
    );
    assert!(fell_binary == counted_binary, "after the clash, the build differs from count's");
}

/// `lsc run`'s cache keys the codec mode as the build cache does (run.lsc,
/// `runSwitchWords`, which its manifest's key reads too): in one cache, a
/// run unset keeps its program, a run under `LSC_CODEC_PER_MODULE=off`
/// misses rather than starting the per-module one, and a run unset again
/// hits the first. Two modules encode one library's `Point`, so the two
/// modes link other codec entries.
#[test]
fn run_keys_the_codec_mode() {
    let directory = scratch("run-codec-mode");
    std::fs::write(
        directory.join("main.lsc"),
        "import early\nimport late\n\nfn main[log]():\n  log(early.greet())\n  log(late.show())\n",
    )
    .unwrap();
    for (name, body) in [
        ("shapes", "pub struct Point:\n  x: int\n"),
        (
            "early",
            "import lsc/json\nimport shapes\n\npub fn greet() -> str:\n  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n  \
             if r is str: return r\n  \"early\"\n",
        ),
        (
            "late",
            "import lsc/json\nimport shapes\n\npub fn show() -> str:\n  r = json.encode<shapes.Point>(shapes.Point(x: 5))\n  \
             if r is str: return r\n  \"late\"\n",
        ),
    ] {
        std::fs::create_dir_all(directory.join(name)).unwrap();
        std::fs::write(directory.join(format!("{name}/{name}.lsc")), body).unwrap();
    }
    let cache = directory.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let run = |mode: Option<&str>, what: &str| -> (String, String) {
        let mut command = Command::new(lsc_bound());
        command.args(["run", "main.lsc"]);
        match mode {
            Some(value) => command.env("LSC_CODEC_PER_MODULE", value),
            None => command.env_remove("LSC_CODEC_PER_MODULE"),
        };
        command
            .env("XDG_CACHE_HOME", &cache)
            .env("LSC_RUN_CACHE_LOG", "1")
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_BUILD_CACHE");
        let ran = within_limit_in(&mut command, &directory, &format!("lsc run, {what}"));
        assert!(ran.status.success(), "lsc run, {what}: {}", text(&ran.stderr));
        (text(&ran.stdout), text(&ran.stderr))
    };
    let (first_out, first) = run(None, "unset");
    assert!(first.contains("lsc run: cache miss\n"), "unset: {first}");
    let (off_out, off) = run(Some("off"), "off");
    assert!(off.contains("lsc run: cache miss\n"), "under off, the run did not miss: {off}");
    let (again_out, again) = run(None, "unset again");
    assert!(again.contains("lsc run: cache hit\n"), "unset again, the run did not hit: {again}");
    // Each mode's program prints the same text.
    assert_eq!(first_out, "{\"x\":1}\n{\"x\":5}\n", "{first}");
    assert_eq!(off_out, first_out, "{off}");
    assert_eq!(again_out, first_out, "{again}");
}

/// Two programs whose modules ask for the same codecs, linked in other
/// orders, write the same codecs (json_codec.lsc, `codecRequestsInModuleOrder`):
/// `one.lsc` imports `early` then `late`, `two.lsc` the reverse, and each
/// library encodes a struct of its own, so numbered in link order the two
/// structs' codec functions (`typedEncode<n>`, `TypedJson<n>`) would swap
/// numbers. `lsc expand` prints the same text for both, and each build runs.
#[test]
fn two_link_orders_write_the_same_codecs() {
    let directory = scratch("codec-link-order");
    for (root, first, second) in [("one", "early", "late"), ("two", "late", "early")] {
        std::fs::write(
            directory.join(format!("{root}.lsc")),
            format!(
                "import {first}\nimport {second}\n\nfn main[log]():\n  log({first}.said())\n  log({second}.said())\n"
            ),
        )
        .unwrap();
    }
    for (name, body) in [
        ("shapes", "pub struct Point:\n  x: int\n\npub struct Pair:\n  a: str\n  b: int\n"),
        (
            "early",
            "import lsc/json\nimport shapes\n\npub fn said() -> str:\n  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n  \
             if r is str: return r\n  \"early\"\n",
        ),
        (
            "late",
            "import lsc/json\nimport shapes\n\npub fn said() -> str:\n  r = json.encode<shapes.Pair>(shapes.Pair(a: \"p\", b: 2))\n  \
             if r is str: return r\n  \"late\"\n",
        ),
    ] {
        std::fs::create_dir_all(directory.join(name)).unwrap();
        std::fs::write(directory.join(format!("{name}/{name}.lsc")), body).unwrap();
    }
    let expand = |root: &str| -> String {
        let mut command = Command::new(lsc_bound());
        command.args(["expand", &format!("{root}.lsc"), "--target", "wire"]);
        let shown = within_limit_in(&mut command, &directory, &format!("lsc expand {root}.lsc"));
        assert!(shown.status.success(), "lsc expand {root}.lsc: {}", text(&shown.stderr));
        text(&shown.stdout)
    };
    let one = expand("one");
    assert!(one.contains("Point") && one.contains("Pair"), "{one}");
    assert_eq!(one, expand("two"), "the two link orders wrote different codecs");
    for root in ["one", "two"] {
        let mut command = Command::new(lsc_bound());
        command
            .args(["run", &format!("{root}.lsc")])
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_BUILD_CACHE");
        let ran = within_limit_in(&mut command, &directory, &format!("lsc run {root}.lsc"));
        assert!(ran.status.success(), "lsc run {root}.lsc: {}", text(&ran.stderr));
        let want = if root == "one" {
            "{\"x\":1}\n{\"a\":\"p\",\"b\":2}\n"
        } else {
            "{\"a\":\"p\",\"b\":2}\n{\"x\":1}\n"
        };
        assert_eq!(text(&ran.stdout), want, "lsc run {root}.lsc");
    }
}

//! `lsc schema` (docs/l1-json.md, "JSON Schema"): the JSON Schema of each
//! type a program passes to `json.decode<T>` or `json.encode<T>`, or that
//! `--type` names, as a LightScript module. `tests/json_schema/mixed/` is a
//! program with a mix of shapes, and `tests/json_schema/tagged/` one with
//! tagged unions, secrets and doc comments; `schemas.lsc` in each is the
//! module `lsc schema` writes for it. Each program prints each schema,
//! decodes each of its examples, and encodes a few values; a small
//! validator here, for the keywords lsc writes, checks that the schema
//! takes each text decode takes and refuses each text decode refuses,
//! apart from the few rules JSON Schema has no word for, each of which an
//! example names.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering as Atomic};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `files`.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Atomic::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("json_schema")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, body) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

/// A real package scope for wire-lock fixtures. Named sources now read
/// package.lsc too: use its declared JSON dependency, not carried imports
/// that only a manifest-free script can use.
fn json_package(name: &str) -> String {
    let json = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    format!(
        "Package(name: \"{name}\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"json\", path: \"{}\")])\n",
        json.display()
    )
}

fn lock_json_package(dir: &Path, folder: &str) {
    let out = lsc(dir, &["pkg", "lock", folder]);
    assert!(out.status.success(), "lsc pkg lock {folder}: {}", text(&out.stderr));
}

/// `pkg lock` needs a root source even when this fixture deliberately
/// keeps every program below the root. Seed only dependency locking,
/// then restore that layout before any schema or wire-lock assertions.
fn lock_json_package_below(dir: &Path, folder: &str) {
    let seed = dir.join(folder).join("lock_seed.lsc");
    std::fs::write(&seed, LOCKED.replace("import lsc/json", "import json")).unwrap();
    lock_json_package(dir, folder);
    std::fs::remove_file(seed).unwrap();
}

fn program_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/json_schema").join(name)
}

/// How many of a program's lines `holds_to_decode` checked.
#[derive(Debug, PartialEq)]
struct Counts {
    schemas: usize,
    /// Examples that decode and the schema both take, or both refuse.
    taken: usize,
    refused: usize,
    /// Examples the schema takes and decode refuses, each with its reason.
    differ: usize,
    encoded: usize,
}

/// The golden module of program `name` (its `files`, under
/// tests/json_schema/<name>), the program and its examples, and what
/// `encode` writes, all against the schemas.
fn holds_to_decode(name: &str, files: &[&str]) -> Counts {
    let golden = std::fs::read_to_string(program_dir(name).join("schemas.lsc")).unwrap();
    let copies: Vec<(&str, String)> =
        files.iter().map(|f| (*f, std::fs::read_to_string(program_dir(name).join(f)).unwrap())).collect();
    let copies: Vec<(&str, &str)> = copies.iter().map(|(f, body)| (*f, body.as_str())).collect();
    let dir = workspace(name, &copies);
    // The first `lsc schema`, before main.lsc's calls of its functions
    // have anything to call: it links the program and does not check it.
    let out = lsc(&dir, &["schema", ".", "-o", "schemas.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "");
    let written = std::fs::read_to_string(dir.join("schemas.lsc")).unwrap();
    if written != golden && std::env::var_os("LSC_WRITE_SCHEMA_GOLDEN").is_some() {
        std::fs::write(program_dir(name).join("schemas.lsc"), &written).unwrap();
    }
    assert!(
        written == golden,
        "tests/json_schema/{name}/schemas.lsc is stale (LSC_WRITE_SCHEMA_GOLDEN=1 writes it); `lsc schema` writes:\n{written}"
    );
    // Again, with the module among the sources: the same text, printed.
    let again = lsc(&program_dir(name), &["schema", "."]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(text(&again.stdout), golden);

    let run = lsc(&dir, &["run", "."]);
    assert!(run.status.success(), "{}\n{}", text(&run.stderr), text(&run.stdout));
    let output = text(&run.stdout);
    let mut schemas: Vec<(String, Json)> = Vec::new();
    let mut counts = Counts { schemas: 0, taken: 0, refused: 0, differ: 0, encoded: 0 };
    for line in output.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let schema = |kind: &str| -> &Json {
            &schemas.iter().find(|(name, _)| name == kind).unwrap_or_else(|| panic!("no schema {kind}")).1
        };
        match fields.as_slice() {
            ["schema", name, json] => {
                let parsed =
                    parse(json).unwrap_or_else(|e| panic!("the schema of {name} is not JSON: {e}\n{json}"));
                // A `default` is a value its own schema takes.
                defaults_hold(&parsed, &parsed);
                schemas.push((name.to_string(), parsed));
            }
            ["example", kind, verdict, why, json] => {
                let value = parse(json).unwrap_or_else(|e| panic!("example {json}: {e}"));
                let schema = schema(kind);
                let valid = valid(schema, &value, schema);
                if why.is_empty() {
                    assert_eq!(
                        valid,
                        *verdict == "ok",
                        "{kind} {json}: decode says {verdict}, the schema {}",
                        if valid { "takes it" } else { "refuses it" }
                    );
                    if valid {
                        counts.taken += 1;
                    } else {
                        counts.refused += 1;
                    }
                } else {
                    // The one way the two may differ: decode is stricter.
                    assert!(valid && *verdict != "ok", "{kind} {json} ({why}): decode says {verdict}");
                    counts.differ += 1;
                }
            }
            ["encoded", kind, json] => {
                let value = parse(json).unwrap_or_else(|e| panic!("encoded {json}: {e}"));
                assert!(
                    checks(schema(kind), &value, schema(kind), true),
                    "the schema of {kind} refuses {json}"
                );
                counts.encoded += 1;
            }
            _ => panic!("a line of no form: {line}"),
        }
    }
    counts.schemas = schemas.len();
    counts
}

#[test]
fn a_mixed_program_gets_its_module_and_each_schema_holds_to_decode() {
    let counts = holds_to_decode("mixed", &["main.lsc", "models/models.lsc"]);
    assert_eq!(counts, Counts { schemas: 10, taken: 25, refused: 38, differ: 7, encoded: 2 });
}

/// A tagged union is `oneOf` its members, each with its tag's `const`; a
/// field that holds a secret is `writeOnly` unless its struct sends it;
/// a `///` doc comment is a `description`.
#[test]
fn tagged_unions_and_secrets_get_schemas_that_hold_to_decode() {
    let counts = holds_to_decode("tagged", &["main.lsc"]);
    assert_eq!(counts, Counts { schemas: 6, taken: 15, refused: 24, differ: 1, encoded: 4 });
}

/// `json.schema<T>()` with no option is `lsc schema`'s text for `T`, byte
/// for byte: each program prints the same
/// with every call of its golden module's functions written as the call
/// of `json.schema<T>()` of its type, `$defs`, `///` descriptions, defaults,
/// tagged unions, a secret's `writeOnly` and a `read: lenient` root's
/// lenient entry among them.
/// A program under tests/json_schema: its name, its files, and each call
/// of its golden module's functions with the type the call names.
type SchemaProgram<'a> = (&'a str, &'a [&'a str], &'a [(&'a str, &'a str)]);

#[test]
fn json_schema_without_options_is_lsc_schemas_text() {
    let programs: &[SchemaProgram] = &[
        (
            "mixed",
            &["main.lsc", "models/models.lsc"],
            &[
                ("purchaseSchema()", "Purchase"),
                ("nodeSchema()", "Node"),
                ("purchasesSchema()", "Purchases"),
                ("addressOrNullSchema()", "Address | null"),
                ("intIn0To10Schema()", "int in 0..10"),
                ("stringIn4To8Schema()", "str in 4..8"),
                ("itemSchema()", "Item"),
                ("modelsItemSchema()", "models.Item"),
                ("emptySchema()", "Empty"),
                ("pageItemSchema()", "Page<Item>"),
            ],
        ),
        (
            "tagged",
            &["main.lsc"],
            &[
                ("myOrderSchema()", "MyOrder"),
                ("exprSchema()", "Expr"),
                ("paymentOrNullSchema()", "Payment | null"),
                ("loginSchema()", "Login"),
                ("signUpSchema()", "SignUp"),
                ("secretStringSchema()", "Secret<str>"),
            ],
        ),
    ];
    for (name, files, calls) in programs {
        let mut copies: Vec<(String, String)> = files
            .iter()
            .map(|f| (f.to_string(), std::fs::read_to_string(program_dir(name).join(f)).unwrap()))
            .collect();
        copies.push((
            "schemas.lsc".to_string(),
            std::fs::read_to_string(program_dir(name).join("schemas.lsc")).unwrap(),
        ));
        let borrowed: Vec<(&str, &str)> = copies.iter().map(|(f, b)| (f.as_str(), b.as_str())).collect();
        let before = lsc(&workspace(&format!("{name}-module"), &borrowed), &["run", "."]);
        assert!(before.status.success(), "{name}: {}", text(&before.stderr));
        let mut main = copies[0].1.clone();
        for (call, ty) in *calls {
            assert!(main.contains(call), "{name}: {call}");
            main = main.replace(call, &format!("json.schema<{ty}>().text()"));
        }
        copies[0].1 = main;
        let borrowed: Vec<(&str, &str)> = copies.iter().map(|(f, b)| (f.as_str(), b.as_str())).collect();
        let after = lsc(&workspace(&format!("{name}-call"), &borrowed), &["run", "."]);
        assert!(after.status.success(), "{name}: {}", text(&after.stderr));
        assert!(text(&before.stdout).contains("schema\t"), "{name}");
        assert_eq!(text(&after.stdout), text(&before.stdout), "{name}");
    }
}

/// `-o` writes over a module `lsc schema` wrote, and over no other file.
#[test]
fn schema_writes_over_its_own_module_only() {
    let main = "import lsc/json\n\nstruct Point:\n  x: int\n\nfn main[log]():\n  p = json.decode<Point>(\"{}\")\n  if p is Point: log(p.x.text())\n";
    let dir = workspace("own", &[("main.lsc", main), ("mine.lsc", "// mine\n")]);
    let out = lsc(&dir, &["schema", "main.lsc", "-o", "mine.lsc"]);
    assert!(!out.status.success());
    assert_eq!(
        text(&out.stderr),
        "error: mine.lsc exists, and `lsc schema` did not write it: name another file, or move it away first\n"
    );
    assert_eq!(std::fs::read_to_string(dir.join("mine.lsc")).unwrap(), "// mine\n");
    let out = lsc(&dir, &["schema", "main.lsc", "-o", "gen/schemas.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = std::fs::read_to_string(dir.join("gen/schemas.lsc")).unwrap();
    // A module it wrote, with other text: written over, whole, with no
    // file of its own left beside it.
    let stale = format!("{}\n// stale\n", module.lines().next().unwrap());
    std::fs::write(dir.join("gen/schemas.lsc"), stale).unwrap();
    let out = lsc(&dir, &["schema", "main.lsc", "-o", "gen/schemas.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("gen/schemas.lsc")).unwrap(), module);
    // One an earlier `lsc schema` wrote, whose comments were `//` lines:
    // written over too.
    let first = module.lines().next().unwrap();
    assert!(first.starts_with("# Generated by `lsc schema`"), "{module}");
    let old = format!("//{}\n// stale\n", first.strip_prefix('#').unwrap());
    std::fs::write(dir.join("gen/schemas.lsc"), old).unwrap();
    let out = lsc(&dir, &["schema", "main.lsc", "-o", "gen/schemas.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("gen/schemas.lsc")).unwrap(), module);
    let files: Vec<_> = std::fs::read_dir(dir.join("gen")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files, ["schemas.lsc"]);
    assert!(
        module.ends_with(
            "\n# `Point`\npub fn pointSchema() -> str:\n  \"{\\\"type\\\":\\\"object\\\",\\\"properties\\\":{\\\"x\\\":{\\\"type\\\":\\\"integer\\\",\\\"minimum\\\":-9223372036854775808,\\\"maximum\\\":9223372036854775807}},\\\"required\\\":[\\\"x\\\"]}\"\n"
        ),
        "{module}"
    );
}

/// What `lsc schema` refuses, each with what to do instead.
#[test]
fn schema_refuses_a_program_with_nothing_to_describe_or_a_type_with_no_json_form() {
    let none = workspace("none", &[("main.lsc", "fn main[log]():\n  log(\"hi\")\n")]);
    let out = lsc(&none, &["schema", "main.lsc"]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(
        err.contains("error: the program passes no type to `json.decode<T>` or `json.encode<T>`"),
        "{err}"
    );
    let union = "import lsc/json\n\nfn main[log]():\n  r = json.decode<int | str>(\"1\")\n  log(\"read\")\n";
    let dir = workspace("union", &[("main.lsc", union)]);
    let schema = lsc(&dir, &["schema", "main.lsc"]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(!schema.status.success() && !check.status.success());
    assert!(text(&schema.stderr).contains("`json.decode<int | str>`: `int | str` has no JSON form"));
    // The same refusal as `lsc check` gives.
    assert!(text(&check.stderr).starts_with(&text(&schema.stderr)), "{}", text(&check.stderr));
    // Two types that would take one name: neither takes it, so a name
    // never passes from one type to another as a program grows.
    let twins = "import lsc/json\n\nstruct Item:\n  n: int\n\nstruct ListItem:\n  m: int\n\nfn main[log]():\n  a = json.decode<List<Item>>(\"[]\")\n  b = json.decode<ListItem>(\"{}\")\n  log(\"read\")\n";
    let twins = workspace("twins", &[("main.lsc", twins)]);
    let out = lsc(&twins, &["schema", "main.lsc"]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(
        err.contains("error: `lsc schema` would give `ListItem` and `List<Item>` the one name `ListItem`"),
        "{err}"
    );
    assert!(err.contains("rename one of the two types"), "{err}");
    // So would two structs in `$defs`, as `Page<Item>` and `PageItem`.
    let held = "import lsc/json\n\nstruct Item:\n  n: int\n\nstruct Page<T>:\n  rows: List<T>\n\nstruct PageItem:\n  m: int\n\nstruct Both:\n  a: Page<Item>\n  b: PageItem\n\nfn main[log]():\n  r = json.decode<Both>(\"{}\")\n  log(\"read\")\n";
    let held = workspace("held", &[("main.lsc", held)]);
    let err = text(&lsc(&held, &["schema", "main.lsc"]).stderr);
    assert!(
        err.contains("error: `lsc schema` would give `Page<Item>` and `PageItem` the one name `PageItem`"),
        "{err}"
    );
    // And a union written out and a struct, as `Card | Cash` and
    // `CardOrCash`, each in `$defs`.
    let union = "import lsc/json\n\nstruct Card:\n  n: int\n\nstruct Cash:\n  m: int\n\nstruct CardOrCash:\n  k: int\n\nstruct Both:\n  a: Card | Cash\n  b: CardOrCash\n\nfn main[log]():\n  r = json.decode<Both>(\"{}\")\n  log(\"read\")\n";
    let union = workspace("union-name", &[("main.lsc", union)]);
    let err = text(&lsc(&union, &["schema", "main.lsc"]).stderr);
    assert!(
        err.contains(
            "error: `lsc schema` would give `Card | Cash` and `CardOrCash` the one name `CardOrCash`"
        ),
        "{err}"
    );
    let out = lsc(&dir, &["schema", "--target", "node", "main.lsc"]);
    assert_eq!(
        text(&out.stderr),
        "error: `lsc schema` writes a module for every target: it takes no `--target`\n"
    );
    let out = lsc(&dir, &["schema"]);
    assert!(text(&out.stderr).starts_with("usage: lsc schema <source>..."));
}

/// A dependency's own calls are its business: the module holds the
/// program's types only, in the order the program names them.
#[test]
fn schema_writes_the_programs_types_not_a_dependencys() {
    let library = "import lsc/json\n\npub struct Inner:\n  n: int\n\npub fn read(text: str) -> int:\n  r = json.decode<Inner>(text)\n  if r is Inner: r.n else: 0\n";
    let main = "import lsc/json\nimport util\n\nstruct Mine:\n  ok: bool\n\nfn main[log]():\n  inner = json.encode<List<util.Inner>>([])\n  if inner is str: log(inner)\n  log(util.read(\"{}\").text())\n  m = json.decode<Mine>(\"{}\")\n  if m is Mine: log(\"mine\")\n";
    let dir = workspace("dep", &[("app/main.lsc", main), ("util/util.lsc", library)]);
    let out = lsc(&dir.join("app"), &["schema", "--dep", "util=../util", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    let functions: Vec<&str> = module.lines().filter(|l| l.starts_with("pub fn")).collect();
    assert_eq!(
        functions,
        ["pub fn listUtilInnerSchema() -> str:", "pub fn mineSchema() -> str:"],
        "{module}"
    );
    assert!(
        module.contains(r##"\"items\":{\"\$ref\":\"#/\$defs/UtilInner\"},\"\$defs\":{\"UtilInner\":"##),
        "{module}"
    );
    // With `--type`, the types it names, a dependency's by the name the
    // program gives it, and not the program's own calls.
    let out = lsc(&dir.join("app"), &["schema", "--dep", "util=../util", "main.lsc", "--type", "util.Inner"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    let functions: Vec<&str> = module.lines().filter(|l| l.starts_with("pub fn")).collect();
    assert_eq!(functions, ["pub fn utilInnerSchema() -> str:"], "{module}");
}

/// examples/web-notes serves the schemas of its module `schemas`, which must be
/// the module `lsc schema` writes for it now.
#[test]
fn the_web_notes_example_serves_the_module_lsc_schema_writes() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/web-notes");
    let out = lsc(&example, &["schema", "."]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    let file = std::fs::read_to_string(example.join("schemas/schemas.lsc")).unwrap();
    assert!(
        module == file,
        "examples/web-notes/schemas/schemas.lsc is stale: `lsc schema examples/web-notes -o examples/web-notes/schemas/schemas.lsc` writes it as\n{module}"
    );
    assert!(module.contains(r#"\"description\":\"The arguments of notes.create.\""#), "{module}");
}

/// Open ranges and a list's length range: `str in 1..` is a `minLength`
/// with no `maxLength`, `List<T> in 1..3` an array with `minItems` and
/// `maxItems` after its `items`, `List<T> in 1..` `minItems` alone,
/// `int in 0..` the type's own `maximum`, and `str in 1.. | null` a
/// nullable ranged string; function and `$defs` names say `In1Up`, and
/// `Items1Up` for a list's count.
#[test]
fn schema_writes_open_ranges_and_list_lengths() {
    let source = "import lsc/json\n\nstruct Form:\n  name: str in 1..\n  note: str in 1.. | null = null\n  digits: List<int in 0..9> in 1..\n  few: List<str> in 1..3\n  maybe: List<int> in 1.. | null = null\n  count: int in 0..\n  keys: Map<str in 1.., int>\n\nfn main[log]() -> null | json.DecodeError:\n  log(json.decode<Form>(\"{}\")!.name)\n  null\n";
    let dir = workspace("open-ranges", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    for want in [
        r#"\"name\":{\"type\":\"string\",\"minLength\":1}"#,
        r#"\"note\":{\"type\":[\"string\",\"null\"],\"minLength\":1,\"default\":null}"#,
        r#"\"digits\":{\"type\":\"array\",\"items\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9},\"minItems\":1}"#,
        r#"\"few\":{\"type\":\"array\",\"items\":{\"type\":\"string\"},\"minItems\":1,\"maxItems\":3}"#,
        r#"\"maybe\":{\"type\":[\"array\",\"null\"],\"items\":{\"type\":\"integer\",\"minimum\":-9223372036854775808,\"maximum\":9223372036854775807},\"minItems\":1,\"default\":null}"#,
        r#"\"count\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9223372036854775807}"#,
        r#"\"propertyNames\":{\"minLength\":1}"#,
    ] {
        assert!(module.contains(want), "{want}\n{module}");
    }
    assert!(!module.contains("maxLength"), "{module}");
    let out = lsc(&dir, &["schema", "main.lsc", "--type", "List<str> in 1..", "--type", "str in 2.."]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    assert!(
        module.contains("pub fn listStringItems1UpSchema() -> str:\n  \"{\\\"type\\\":\\\"array\\\",\\\"items\\\":{\\\"type\\\":\\\"string\\\"},\\\"minItems\\\":1}\"")
            && module.contains("pub fn stringIn2UpSchema() -> str:\n  \"{\\\"type\\\":\\\"string\\\",\\\"minLength\\\":1}\""),
        "{module}"
    );
}

/// A list's length range is in its wire text: `List<str> in 1..3` and
/// `List<str in 1..3>` differ, and a changed length range changes the
/// model's text and hash, so a wire.lock fails on it.
#[test]
fn fingerprint_holds_a_lists_length_range() {
    let source = "import lsc/json\n\nstruct Ranged:\n  few: List<str> in 1..3\n  each: List<str in 1..3>\n  some: List<int> in 1..\n\nfn main[log]():\n  r = json.decode<Ranged>(\"{}\")\n  if r is Ranged: log(r.few.length())\n";
    let dir = workspace("fingerprint-list-range", &[("main.lsc", source)]);
    let first = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let printed = text(&first.stdout);
    for line in [
        "  member \"few\": List<str> in 1..3\n",
        "  member \"each\": List<str in 1..3>\n",
        "  member \"some\": List<int> in 1..\n",
    ] {
        assert!(printed.contains(line), "no `{line}` in:\n{printed}");
    }
    std::fs::write(dir.join("main.lsc"), source.replace("List<str> in 1..3", "List<str> in 1..4")).unwrap();
    let changed = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(changed.status.success(), "{}", text(&changed.stderr));
    let changed = text(&changed.stdout);
    assert!(changed.contains("  member \"few\": List<str> in 1..4\n"), "{changed}");
    let hash = |out: &str| out.lines().find(|l| l.starts_with("Ranged ")).map(str::to_string);
    assert!(hash(&printed).is_some(), "{printed}");
    assert_ne!(hash(&printed), hash(&changed), "a changed length range kept the hash");
}

/// `--type` names the types of a library that decodes none itself, as its
/// root module writes them; the module holds those, in that order, each
/// once.
#[test]
fn schema_writes_each_type_that_type_names() {
    let library = "import models\n\n/// A note.\npub struct Note:\n  /// Its title.\n  title: str\n  tags: List<models.Tag>\n\n/// Maybe a note.\ntype MaybeNote = Note | null\n\n/// A count.\ntype Count = int in 0..10\n\npub fn count(n: Note) -> int:\n  n.tags.length()\n";
    let models = "pub struct Tag:\n  name: str in 1..32\n";
    let dir = workspace("named", &[("notes.lsc", library), ("models/models.lsc", models)]);
    let out = lsc(&dir, &["schema", "."]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(err.contains("error: the program passes no type to `json.decode<T>`"), "{err}");
    assert!(
        err.contains("or name each type with `--type`, as in `lsc schema --type Config <source>`"),
        "{err}"
    );
    let out = lsc(
        &dir,
        &[
            "schema",
            ".",
            "--type",
            "Note",
            "--type",
            "List<models.Tag>",
            "--type=int in 0..10",
            "--type",
            "Note",
            "--type",
            "Secret<str> | null",
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    let functions: Vec<&str> = module.lines().filter(|l| l.starts_with("pub fn")).collect();
    assert_eq!(
        functions,
        [
            "pub fn noteSchema() -> str:",
            "pub fn listModelsTagSchema() -> str:",
            "pub fn intIn0To10Schema() -> str:",
            "pub fn secretStringOrNullSchema() -> str:",
        ],
        "{module}"
    );
    assert!(
        module.contains(r#"\"description\":\"A note.\""#)
            && module.contains(r#"\"description\":\"Its title.\""#),
        "{module}"
    );
    assert!(module.contains(r#"{\"type\":[\"string\",\"null\"],\"writeOnly\":true}"#), "{module}");
    // An alias's doc comment is the description, unless the struct it
    // holds has one: an object has one `description`.
    let out = lsc(&dir, &["schema", ".", "--type", "MaybeNote", "--type", "Count"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    let body = |function: &str| {
        let mut lines = module.lines().skip_while(|l| !l.starts_with(&format!("pub fn {function}()")));
        lines.nth(1).unwrap_or_else(|| panic!("no {function} in {module}")).to_string()
    };
    let maybe = body("maybeNoteSchema");
    assert_eq!(maybe.matches("description").count(), 2, "{maybe}");
    assert!(maybe.contains(r#"\"description\":\"A note.\""#) && !maybe.contains("Maybe a note."), "{maybe}");
    assert!(body("countSchema").contains(r#"\"description\":\"A count.\""#), "{module}");
    // Each refusal names the type as given.
    let refused = |ty: &str| {
        let out = lsc(&dir, &["schema", ".", "--type", ty]);
        assert!(!out.status.success());
        text(&out.stderr)
    };
    let err = refused("Nope");
    assert!(err.starts_with("error: `--type Nope`: unknown type `Nope`"), "{err}");
    let err = refused("List<");
    assert!(err.starts_with("error: `--type List<` is not a type"), "{err}");
    assert!(err.contains("name a type as the program writes it"), "{err}");
    let err = refused("other.Tag");
    assert!(err.starts_with("error: `--type other.Tag`: the program has no module `other`"), "{err}");
    let err = refused("Map<int, str>");
    assert!(err.starts_with("error: `--type Map<int, str>`: `Map<int, str>` has no JSON form"), "{err}");
    let out = lsc(&dir, &["schema", ".", "--type"]);
    assert!(text(&out.stderr).starts_with("usage: lsc schema <source>... [--type <T>]..."));
}

/// A type of cases declared in a module other than the root is a string
/// of its cases' names in `lsc schema`'s module too, as the root's are,
/// not an object with a field `case`: the schema reads the codecs' input,
/// which held no cases for such a type before the type's cases were added.
#[test]
fn a_case_of_another_module_is_a_string_of_its_names() {
    let dir = workspace(
        "case-module",
        &[
            ("main.lsc", include_str!("json_typed/case_module/main.lsc")),
            ("front/caddy.lsc", include_str!("json_typed/case_module/front/caddy.lsc")),
        ],
    );
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    assert!(module.contains(r#"\"enum\":[\"replace\",\"if_absent\"]"#), "{module}");
    assert!(module.contains(r#"\"enum\":[\"low\",\"high\"]"#), "{module}");
    assert!(!module.contains(r#"\"case\""#), "{module}");
}

/// A case's `@wire("...")` name is what `lsc schema` lists in its type's
/// `enum`, beside the own names of the cases that give none, for a type
/// another module declares over several lines.
#[test]
fn a_case_wire_name_is_in_the_schema_enum() {
    let dir = workspace(
        "case-wire-module",
        &[
            ("main.lsc", include_str!("json_typed/case_wire_module/main.lsc")),
            ("front/status.lsc", include_str!("json_typed/case_wire_module/front/status.lsc")),
        ],
    );
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    assert!(module.contains(r#"\"enum\":[\"open\",\"pr-merged\",\"missing top item\"]"#), "{module}");
    assert!(!module.contains("pr_merged"), "{module}");
}

/// The fingerprint, which wire.lock pins, holds a case's `@wire` name, so
/// adding one to a case of a stored type changes the hash a wire.lock
/// checks.
#[test]
fn fingerprint_holds_a_case_wire_name() {
    let source = "import lsc/json\n\ntype Status = .open | .pr_merged @wire(\"pr-merged\")\n\nstruct Row:\n  status: Status\n\nfn main[log]():\n  r = json.decode<Row>(\"{}\")\n  if r is Row: log(r.status.text())\n";
    let dir = workspace("fingerprint-case-wire", &[("main.lsc", source)]);
    let first = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let printed = text(&first.stdout);
    assert!(printed.contains("pr-merged"), "{printed}");
    std::fs::write(dir.join("main.lsc"), source.replace(" @wire(\"pr-merged\")", "")).unwrap();
    let plain = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let plain = text(&plain.stdout);
    assert!(!plain.contains("pr-merged"), "{plain}");
    let hash = |out: &str| out.lines().find(|l| l.starts_with("Row ")).map(str::to_string);
    assert!(hash(&printed).is_some(), "{printed}");
    assert_ne!(hash(&printed), hash(&plain), "a case's added `@wire` kept the hash");
}

/// A field with a default is not `required`, since decode fills it when
/// it is absent (friction log, compiler 14; docs/l1-json.md, B6).
#[test]
fn a_field_with_a_default_is_not_required() {
    let main = "import lsc/json\n\nstruct Retry:\n  times: int\n  wait_ms: int = 100\n  note: str | null = \"n\"\n\nfn main[log]():\n  r = json.decode<Retry>(\"{\\\"times\\\": 5}\")\n  if r is Retry: log(r.wait_ms.text())\n";
    let dir = workspace("defaults", &[("main.lsc", main)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    assert!(module.contains(r#"\"required\":[\"times\"]"#), "{module}");
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "100\n");
}

/// A tagged union's member with a defaulted field: its schema leaves the
/// field out of `required`, as a plain struct's does, and decode fills it
/// when the member leaves it out.
#[test]
fn a_tagged_members_field_with_a_default_is_not_required() {
    let main = "import lsc/json\n\nstruct Retry:\n  times: int\n  wait_ms: int = 100\n\nstruct Stop {}\n\n@wire(tag: \"kind\")\ntype Step = Retry | Stop\n\nfn main[log]():\n  r = json.decode<Step>(\"{\\\"kind\\\": \\\"retry\\\", \\\"times\\\": 5}\")\n  if r is Retry: log(r.wait_ms.text())\n";
    let dir = workspace("tagged-defaults", &[("main.lsc", main)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    assert!(module.contains(r#"\"required\":[\"kind\",\"times\"]"#), "{module}");
    assert!(!module.contains(r#"\"wait_ms\"]"#), "{module}");
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "100\n");
}

/// A field with `@wire(omit:)` is
/// never `required`, since decode takes its default where it is left out,
/// and under `@wire(absent: reject)` every other field is, `T | null` and
/// defaulted fields included, as decode requires each member.
#[test]
fn absent_reject_requires_every_member_but_an_omit_field() {
    let main = "import lsc/json\n\n@wire(absent: reject)\nstruct Retry:\n  times: int\n  wait_ms: int = 100\n  note: str | null\n  @wire(omit: default)\n  tags: List<str> = []\n  @wire(omit: null)\n  stop_ms: int | null\n\nstruct Plain:\n  n: int\n  @wire(omit: default)\n  floor: int = 0\n\nfn main[log]():\n  r = json.decode<Retry>(\"{\\\"times\\\": 5, \\\"wait_ms\\\": 1, \\\"note\\\": null}\")\n  if r is Retry: log(r.wait_ms.text())\n  p = json.decode<Plain>(\"{\\\"n\\\": 1}\")\n  if p is Plain: log(p.floor.text())\n";
    let dir = workspace("absent", &[("main.lsc", main)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    assert!(module.contains(r#"\"required\":[\"times\",\"wait_ms\",\"note\"]"#), "{module}");
    assert!(module.contains(r#"\"required\":[\"n\"]"#), "{module}");
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "1\n0\n");
}

/// An `@extra` field is no property: a `Map<str, T>` one gives the other
/// members' schema as `additionalProperties`, `T`'s; a `json.Raw` one
/// leaves them open, as JSON Schema does by default.
#[test]
fn an_extra_field_is_additional_properties() {
    let main = "import lsc/json\n\nstruct Counts:\n  total: int\n  @extra\n  by_name: Map<str, bool>\n\nstruct Tagged:\n  part: str\n  @extra\n  rest: json.Raw\n\nfn main[log]():\n  c = json.decode<Counts>(\"{\\\"total\\\": 1, \\\"a\\\": true}\")\n  if c is Counts: log(c.total.text())\n  t = json.decode<Tagged>(\"{\\\"part\\\": \\\"p\\\", \\\"b\\\": 2}\")\n  if t is Tagged: log(t.rest.text())\n";
    let dir = workspace("extra", &[("main.lsc", main)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    assert!(module.contains(r#"\"additionalProperties\":{\"type\":\"boolean\""#), "{module}");
    assert!(!module.contains(r#"\"by_name\""#), "{module}");
    assert!(!module.contains(r#"\"rest\""#), "{module}");
    assert_eq!(module.matches("additionalProperties").count(), 1, "{module}");
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "1\n{\"b\":2}\n");
}

/// A field's default is its `default`, as JSON, where it is a number, a
/// String, a bool, `null`, `[]` or `{}`, a constant's value too; a
/// struct's literal has none yet. Each is the value the
/// field holds: a text that gives every default decodes to the struct
/// that one which leaves them out does, a `float32`'s too.
#[test]
fn a_fields_default_is_its_default() {
    let defaults = [
        ("wait_ms", "100"),
        ("backoff", "1000.5"),
        ("floor", "-2"),
        ("cap", "12"),
        ("name", r#""a\"b""#),
        ("verbose", "false"),
        ("note", "null"),
        ("tags", "[]"),
        ("extra", "{}"),
        ("ratio", "1.0000001192092896"),
        ("dip", "-0.10000000149011612"),
    ];
    let given: Vec<String> = defaults.iter().map(|(field, json)| format!("\"{field}\": {json}")).collect();
    let full = format!("{{\"times\": 5, {}}}", given.join(", ")).replace('\\', "\\\\").replace('"', "\\\"");
    let main = format!(
        "import lsc/json\n\nconst limit = 3 * 4\n\nstruct Tls:\n  on: bool = true\n\nstruct Retry:\n  times: int\n  wait_ms: int = 100\n  backoff: float64 = 1_000.5\n  floor: int = -2\n  cap: int = limit\n  name: str = \"a\\\"b\"\n  verbose: bool = false\n  note: str | null = null\n  tags: List<str> = []\n  extra: Map<str, int> = Map<str, int>()\n  ratio: float32 = 1.0000000596046448\n  dip: float32 = -0.1\n  tls: Tls = Tls()\n\nfn main[log]():\n  left = json.decode<Retry>(\"{{\\\"times\\\": 5}}\")\n  all = json.decode<Retry>(\"{full}\")\n  if left is Retry and all is Retry:\n    log(left.cap.text())\n    log(if left == all: \"the same\" else: \"differs\")\n"
    );
    let dir = workspace("default-values", &[("main.lsc", &main)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let module = text(&out.stdout);
    // Each property's schema, to its closing brace, ends with its default.
    for (field, json) in defaults {
        let key = format!(r#"\"{field}\":{{"#);
        let at = module.find(&key).unwrap_or_else(|| panic!("no {field}: {module}")) + key.len() - 1;
        let mut depth = 0;
        let close = module[at..]
            .char_indices()
            .find_map(|(i, c)| {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                (depth == 0).then_some(at + i)
            })
            .unwrap_or_else(|| panic!("{field} does not close: {module}"));
        let written = json.replace('\\', "\\\\").replace('"', "\\\"");
        let property = &module[at..=close];
        assert!(property.ends_with(&format!(r#",\"default\":{written}}}"#)), "{field}: {property}");
    }
    // `tls`, the last field, is its `$ref` alone: no default.
    assert!(module.contains(r##"\"tls\":{\"\$ref\":\"#/\$defs/Tls\"}}"##), "{module}");
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "12\nthe same\n");
}

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn array(&self) -> &[Json] {
        match self {
            Json::Arr(items) => items,
            other => panic!("not an array: {other:?}"),
        }
    }

    fn str(&self) -> &str {
        match self {
            Json::Str(s) => s,
            other => panic!("not a string: {other:?}"),
        }
    }

    fn num(&self) -> &str {
        match self {
            Json::Num(n) => n,
            other => panic!("not a number: {other:?}"),
        }
    }
}

/// Whether `value` matches `schema`, in the keywords lsc writes; `root` is
/// the document, with its `$defs`. A keyword lsc does not write fails the
/// test, so a new one is checked here before it ships.
fn valid(schema: &Json, value: &Json, root: &Json) -> bool {
    checks(schema, value, root, false)
}

/// `valid`; with `response`, a `writeOnly` property may be missing though
/// `required` names it, as OpenAPI 3.0 read a response (docs/l1-json.md,
/// "JSON Schema", item 4.6).
fn checks(schema: &Json, value: &Json, root: &Json, response: bool) -> bool {
    let Json::Obj(keywords) = schema else { panic!("a schema is an object: {schema:?}") };
    let properties = schema.get("properties");
    let write_only = |name: &str| {
        properties.and_then(|p| p.get(name)).and_then(|s| s.get("writeOnly")) == Some(&Json::Bool(true))
    };
    let valid = |schema: &Json, value: &Json| checks(schema, value, root, response);
    keywords.iter().all(|(keyword, v)| match keyword.as_str() {
        "$defs" | "contentEncoding" | "description" | "writeOnly" | "default" => true,
        "$ref" => {
            let name = v.str().strip_prefix("#/$defs/").expect("a $ref into $defs");
            let def = root
                .get("$defs")
                .and_then(|d| d.get(name))
                .unwrap_or_else(|| panic!("no $defs entry {name}"));
            valid(def, value)
        }
        "anyOf" => v.array().iter().any(|s| valid(s, value)),
        "oneOf" => v.array().iter().filter(|s| valid(s, value)).count() == 1,
        "const" => value == v,
        "type" => match v {
            Json::Str(t) => is_type(t, value),
            Json::Arr(types) => types.iter().any(|t| is_type(t.str(), value)),
            other => panic!("a type is a string or a list: {other:?}"),
        },
        "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => {
            let Json::Num(n) = value else { return true };
            let order = compare(n, v.num());
            match keyword.as_str() {
                "minimum" => order != Ordering::Less,
                "maximum" => order != Ordering::Greater,
                "exclusiveMinimum" => order == Ordering::Greater,
                _ => order == Ordering::Less,
            }
        }
        "minLength" | "maxLength" => {
            let Json::Str(s) = value else { return true };
            let length = s.chars().count() as u128;
            let bound: u128 = v.num().parse().unwrap();
            if keyword == "minLength" { length >= bound } else { length <= bound }
        }
        "pattern" => {
            assert_eq!(v.str(), "^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$");
            let Json::Str(s) = value else { return true };
            base64_shaped(s)
        }
        "enum" => v.array().contains(value),
        "items" => match value {
            Json::Arr(items) => items.iter().all(|item| valid(v, item)),
            _ => true,
        },
        "properties" => match value {
            Json::Obj(members) => {
                members.iter().all(|(name, member)| v.get(name).is_none_or(|s| valid(s, member)))
            }
            _ => true,
        },
        "required" => match value {
            Json::Obj(_) => v
                .array()
                .iter()
                .all(|name| value.get(name.str()).is_some() || (response && write_only(name.str()))),
            _ => true,
        },
        "additionalProperties" => match value {
            Json::Obj(members) => members
                .iter()
                .filter(|(name, _)| properties.is_none_or(|p| p.get(name).is_none()))
                .all(|(_, member)| match v {
                    Json::Bool(allowed) => *allowed,
                    s => valid(s, member),
                }),
            _ => true,
        },
        "propertyNames" => match value {
            Json::Obj(members) => members.iter().all(|(name, _)| valid(v, &Json::Str(name.clone()))),
            _ => true,
        },
        other => panic!("the validator does not know `{other}`: add it"),
    })
}

/// Holds each `default` in `schema`, a part of the document `root`, to the
/// schema it is a keyword of: a default is a value decode takes.
fn defaults_hold(schema: &Json, root: &Json) {
    match schema {
        Json::Obj(members) => {
            if let Some(value) = schema.get("default") {
                assert!(valid(schema, value, root), "the default {value:?} does not hold to {schema:?}");
            }
            for (_, member) in members {
                defaults_hold(member, root);
            }
        }
        Json::Arr(items) => items.iter().for_each(|item| defaults_hold(item, root)),
        _ => {}
    }
}

/// JSON Schema's types: an `integer` is any number with no fraction, as
/// `1.0` and `1e1` are.
fn is_type(name: &str, value: &Json) -> bool {
    match (name, value) {
        ("null", Json::Null) | ("boolean", Json::Bool(_)) | ("number", Json::Num(_)) => true,
        ("string", Json::Str(_)) | ("array", Json::Arr(_)) | ("object", Json::Obj(_)) => true,
        ("integer", Json::Num(n)) => {
            integer_token(n) || n.parse::<f64>().is_ok_and(|f| f.is_finite() && f.fract() == 0.0)
        }
        _ => false,
    }
}

fn integer_token(n: &str) -> bool {
    !n.contains(['.', 'e', 'E'])
}

/// Two JSON numbers: exactly when both are integer tokens, else as
/// float64s, as most validators read them.
fn compare(a: &str, b: &str) -> Ordering {
    if integer_token(a) && integer_token(b) {
        let sign = |n: &str| if n.starts_with('-') { -1 } else { 1 };
        let digits = |n: &str| n.trim_start_matches('-').trim_start_matches('0').to_string();
        let (da, db) = (digits(a), digits(b));
        let (sa, sb) = (if da.is_empty() { 0 } else { sign(a) }, if db.is_empty() { 0 } else { sign(b) });
        if sa != sb {
            return sa.cmp(&sb);
        }
        let magnitude = da.len().cmp(&db.len()).then_with(|| da.cmp(&db));
        return if sa < 0 { magnitude.reverse() } else { magnitude };
    }
    let (x, y): (f64, f64) = (a.parse().unwrap(), b.parse().unwrap());
    x.partial_cmp(&y).unwrap()
}

/// What lsc's base64 `pattern` takes: whole groups of four from the
/// standard alphabet, the last of which may end in `=` or `==`.
fn base64_shaped(s: &str) -> bool {
    let body = s.trim_end_matches('=');
    s.len().is_multiple_of(4)
        && s.len() - body.len() <= 2
        && body.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

fn parse(text: &str) -> Result<Json, String> {
    Parser { s: text.as_bytes(), i: 0 }.parse()
}

/// A small RFC 8259 reader, as tests/catalog.rs has. An object keeps a
/// repeated key, as a validator that reads it with a JSON library may.
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn parse(&mut self) -> Result<Json, String> {
        let value = self.value()?;
        self.ws();
        if self.i != self.s.len() {
            return Err(format!("trailing text at byte {}", self.i));
        }
        Ok(value)
    }

    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected `{}` at byte {}", c as char, self.i))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.ws();
        match self.s.get(self.i) {
            Some(b'{') => {
                self.i += 1;
                let mut fields = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Json::Obj(fields));
                }
                loop {
                    self.ws();
                    let key = self.string()?;
                    self.eat(b':')?;
                    fields.push((key, self.value()?));
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Json::Obj(fields));
                        }
                        _ => return Err(format!("expected `,` or `}}` at byte {}", self.i)),
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Json::Arr(items));
                }
                loop {
                    items.push(self.value()?);
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Json::Arr(items));
                        }
                        _ => return Err(format!("expected `,` or `]` at byte {}", self.i)),
                    }
                }
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') if self.s[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(Json::Bool(true))
            }
            Some(b'f') if self.s[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(Json::Bool(false))
            }
            Some(b'n') if self.s[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(Json::Null)
            }
            Some(c) if *c == b'-' || c.is_ascii_digit() => {
                let start = self.i;
                while self.i < self.s.len()
                    && matches!(self.s[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    self.i += 1;
                }
                Ok(Json::Num(String::from_utf8(self.s[start..self.i].to_vec()).unwrap()))
            }
            _ => Err(format!("unexpected byte at {}", self.i)),
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if self.s.get(self.i) != Some(&b'"') {
            return Err(format!("expected a string at byte {}", self.i));
        }
        self.i += 1;
        let mut out = Vec::new();
        loop {
            let Some(&c) = self.s.get(self.i) else { return Err("unterminated string".into()) };
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).map_err(|e| e.to_string()),
                b'\\' => {
                    let Some(&e) = self.s.get(self.i) else { return Err("unterminated escape".into()) };
                    self.i += 1;
                    match e {
                        b'"' | b'\\' | b'/' => out.push(e),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex = std::str::from_utf8(&self.s[self.i..self.i + 4])
                                .map_err(|e| e.to_string())?;
                            let code = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
                            self.i += 4;
                            let c = char::from_u32(code).ok_or("a surrogate escape")?;
                            out.extend_from_slice(c.to_string().as_bytes());
                        }
                        _ => return Err(format!("bad escape at byte {}", self.i)),
                    }
                }
                c => out.push(c),
            }
        }
    }
}

/// The program the wire.lock tests fingerprint: a struct with every label
/// the fingerprint reads, a tagged union, and a call of a type that is no
/// struct, with a test for `lsc test` to run.
const LOCKED: &str = "import lsc/json\n\n@wire(absent: reject, max_bytes: 400)\nstruct Release:\n  id: str\n  @wire(\"case\")\n  mode: str\n  @wire(omit: default)\n  attempt: int in 1..100 = 1\n  @wire(omit: null, group: \"span\")\n  start_ms: int | null = null\n  @wire(omit: null, group: \"span\")\n  end_ms: int | null = null\n\nstruct Card:\n  last4: str\n\nstruct Bank:\n  iban: str\n\n@wire(tag: \"kind\")\ntype Payment = Card | Bank\n\nfn main[log]():\n  r = json.decode<Release>(\"{}\")\n  if r is Release: log(r.id)\n  p = json.decode<Payment>(\"{}\")\n  if p is Card: log(p.last4)\n  out = json.encode<List<Release>>([])\n  if out is str: log(out)\n";

const PASSING_TEST: &str = "fn main[log]():\n  log(\"ok\")\n";

/// `lsc schema --fingerprint`
/// prints each model's canonical text and its sha256, sorted by name, the
/// same bytes on each run, with every label that decides the bytes.
#[test]
fn fingerprint_is_stable_and_holds_what_decides_the_bytes() {
    let dir = workspace("fingerprint", &[("main.lsc", LOCKED)]);
    let first = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let printed = text(&first.stdout);
    let again = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert_eq!(printed, text(&again.stdout), "two fingerprints of one program differ");
    for line in [
        "source main.lsc",
        "type List<Release>\n  is List<Release>\n",
        "union Payment\n  tag: kind\n  max_bytes: none\n  max_depth: none\n  member Card: \"card\"\n  member Bank: \"bank\"\n",
        "struct Release\n  absent: reject\n  unknown: ignore\n  case: snake\n  secrets: omit\n  max_bytes: 400\n  max_depth: none\n  member \"id\": str\n  member \"case\": str\n  member \"attempt\": int in 1..100 = 1, omit: default\n  member \"start_ms\": int | null = null, omit: null, group: \"span\"\n  member \"end_ms\": int | null = null, omit: null, group: \"span\"\n",
    ] {
        assert!(printed.contains(line), "no `{line}` in:\n{printed}");
    }
    // Each model's hash line follows its text, and the models are sorted.
    let names: Vec<&str> = printed
        .lines()
        .filter(|l| !l.starts_with(' ') && !l.starts_with('#') && !l.is_empty() && !l.starts_with("source "))
        .filter(|l| l.rsplit(' ').next().is_some_and(|h| h.len() == 64))
        .map(|l| l.rsplit_once(' ').unwrap().0)
        .collect();
    assert_eq!(names, ["Bank", "Card", "List<Release>", "Payment", "Release"], "{printed}");
}

/// With no wire.lock, `lsc test`
/// checks nothing; `--write` writes one, which then passes; a changed
/// member fails the run, naming the type, the member, both texts and what
/// to write.
#[test]
fn lsc_test_fails_on_a_changed_member_of_a_locked_model() {
    let dir = workspace("lock-change", &[("main.lsc", LOCKED), ("test_ok.lsc", PASSING_TEST)]);
    let unlocked = lsc(&dir, &["test", "."]);
    assert!(unlocked.status.success(), "{}{}", text(&unlocked.stdout), text(&unlocked.stderr));
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "main.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    let lock = std::fs::read_to_string(dir.join("wire.lock")).unwrap();
    assert_eq!(lock, text(&lsc(&dir, &["schema", "--fingerprint", "main.lsc"]).stdout));
    let locked = lsc(&dir, &["test", "."]);
    assert!(locked.status.success(), "{}{}", text(&locked.stdout), text(&locked.stderr));
    std::fs::write(dir.join("main.lsc"), LOCKED.replace("int in 1..100 = 1", "int in 1..10 = 1")).unwrap();
    let changed = lsc(&dir, &["test", "."]);
    assert!(!changed.status.success(), "a changed member passed:\n{}", text(&changed.stdout));
    let out = text(&changed.stdout);
    assert!(
        out.contains("FAIL wire.lock: the program's wire shapes differ from the lock\n  the wire shape of `Release` changed at `attempt`: was `int in 1..100 = 1, omit: default`, now `int in 1..10 = 1, omit: default`; if objects in the old shape exist, keep the old shape as a member of a tagged union and convert it; if none exist, run `lsc schema --fingerprint --write main.lsc`"),
        "{out}"
    );
    assert!(out.contains("1 passed, 1 failed"), "{out}");
    // A member whose JSON name is a label's, `case`, is never taken for
    // the label.
    assert!(!out.contains("`case`") && !out.contains("label"), "{out}");
}

/// A model the program decodes
/// or encodes that the lock lacks fails, naming it, and so does a lock
/// entry for a type no longer decoded or encoded.
#[test]
fn lsc_test_fails_on_a_missing_model_and_a_stale_entry() {
    let dir = workspace("lock-stale", &[("main.lsc", LOCKED), ("test_ok.lsc", PASSING_TEST)]);
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "main.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    std::fs::write(
        dir.join("main.lsc"),
        LOCKED.replace("json.encode<List<Release>>([])", "json.encode<List<str>>([])"),
    )
    .unwrap();
    let out = lsc(&dir, &["test", "."]);
    assert!(!out.status.success());
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("`List<str>` is decoded or encoded, and wire.lock has no entry for it: run `lsc schema --fingerprint --write main.lsc` to add it"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wire.lock has `List<Release>`, which the program no longer decodes or encodes: run `lsc schema --fingerprint --write main.lsc` to drop it"),
        "{stdout}"
    );
}

/// A lock that checks nothing
/// fails, naming why: here its `source` was renamed away.
#[test]
fn lsc_test_fails_on_a_lock_whose_source_is_gone() {
    let dir = workspace("lock-gone", &[("main.lsc", LOCKED), ("test_ok.lsc", PASSING_TEST)]);
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "main.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    std::fs::rename(dir.join("main.lsc"), dir.join("app.lsc")).unwrap();
    let out = lsc(&dir, &["test", "."]);
    assert!(!out.status.success(), "a lock with no source passed:\n{}", text(&out.stdout));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("FAIL wire.lock: its source main.lsc is not there ("), "{stdout}");
    assert!(stdout.contains("so the wire shapes were not checked"), "{stdout}");
}

/// `--write` takes one source and no `--dep`: the lock names one source,
/// which `lsc test` reads again alone.
#[test]
fn fingerprint_write_takes_one_source() {
    let dir = workspace("lock-two", &[("main.lsc", LOCKED), ("more.lsc", PASSING_TEST)]);
    let out = lsc(&dir, &["schema", "--fingerprint", "--write", "main.lsc", "more.lsc"]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("`lsc schema --fingerprint --write` takes one source"),
        "{}",
        text(&out.stderr)
    );
    assert!(!dir.join("wire.lock").exists());
}

/// The layout a package opts in with: package.lsc and wire.lock at its
/// root, the program in src/, a test in a subfolder. `--write` from the
/// source writes the lock beside package.lsc; `lsc test` on the root,
/// which it names, checks the lock there and fails on a changed member;
/// a run that `--filter` narrows leaves the lock to the whole run.
#[test]
fn a_packages_lock_at_its_root_is_checked_from_a_test_below() {
    let source = LOCKED.replace("import lsc/json", "import json");
    let manifest_0 = json_package("demo/app");
    let dir = workspace(
        "lock-package",
        &[("package.lsc", &manifest_0), ("src/main.lsc", &source), ("checks/test_ok.lsc", PASSING_TEST)],
    );
    lock_json_package_below(&dir, ".");
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "src/main.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    let lock = std::fs::read_to_string(dir.join("wire.lock")).unwrap();
    assert!(lock.contains("\nsource src/main.lsc\n"), "{lock}");
    assert!(!dir.join("src/wire.lock").exists());
    let locked = lsc(&dir, &["test", "."]);
    assert!(locked.status.success(), "{}{}", text(&locked.stdout), text(&locked.stderr));
    std::fs::write(dir.join("src/main.lsc"), source.replace("int in 1..100 = 1", "int in 1..10 = 1"))
        .unwrap();
    let changed = lsc(&dir, &["test", "."]);
    assert!(!changed.status.success(), "a changed member passed:\n{}", text(&changed.stdout));
    assert!(
        text(&changed.stdout).contains("the wire shape of `Release` changed at `attempt`"),
        "{}",
        text(&changed.stdout)
    );
    let filtered = lsc(&dir, &["test", ".", "--filter", "test_ok"]);
    assert!(filtered.status.success(), "{}{}", text(&filtered.stdout), text(&filtered.stderr));
    assert!(!text(&filtered.stdout).contains("wire.lock"), "{}", text(&filtered.stdout));
}

/// A lock below the folder
/// `lsc test` is given is found by walking up from a test's folder: the
/// package (package.lsc and wire.lock in app/) is not named, only its
/// parent, and a test in app/checks/ leads to it.
#[test]
fn a_lock_below_the_folder_named_is_found_from_a_test_beside_it() {
    let source = LOCKED.replace("import lsc/json", "import json");
    let manifest_0 = json_package("demo/app");
    let dir = workspace(
        "lock-walk",
        &[
            ("app/package.lsc", &manifest_0),
            ("app/main.lsc", &source),
            ("app/checks/test_ok.lsc", PASSING_TEST),
        ],
    );
    lock_json_package(&dir, "app");
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "app/main.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    assert!(dir.join("app/wire.lock").exists());
    let locked = lsc(&dir, &["test", "."]);
    assert!(locked.status.success(), "{}{}", text(&locked.stdout), text(&locked.stderr));
    std::fs::write(dir.join("app/main.lsc"), source.replace("int in 1..100 = 1", "int in 1..10 = 1"))
        .unwrap();
    let changed = lsc(&dir, &["test", "."]);
    assert!(!changed.status.success(), "a changed member passed:\n{}", text(&changed.stdout));
    assert!(
        text(&changed.stdout).contains("app/wire.lock: the program's wire shapes differ from the lock"),
        "{}",
        text(&changed.stdout)
    );
}

/// A wire.lock that is there but can't be read, here a folder, fails
/// rather than turning the check off.
#[test]
fn lsc_test_fails_on_a_lock_it_cannot_read() {
    let dir = workspace("lock-unreadable", &[("main.lsc", LOCKED), ("test_ok.lsc", PASSING_TEST)]);
    std::fs::create_dir_all(dir.join("wire.lock")).unwrap();
    let out = lsc(&dir, &["test", "."]);
    assert!(!out.status.success(), "an unreadable lock passed:\n{}", text(&out.stdout));
    assert!(
        text(&out.stdout).contains("FAIL wire.lock: it cannot be read, so the wire shapes were not checked"),
        "{}",
        text(&out.stdout)
    );
}

/// A model that keeps its name and changes kind, a struct becoming a
/// tagged union, names the model's line, never a label.
#[test]
fn lsc_test_fails_on_a_model_that_changes_kind() {
    let dir = workspace("lock-kind", &[("main.lsc", LOCKED), ("test_ok.lsc", PASSING_TEST)]);
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "main.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    let changed = LOCKED
        .replace("@wire(absent: reject, max_bytes: 400)\nstruct Release:", "@wire(absent: reject)\nstruct ReleaseV2:")
        .replace("struct Card:", "@wire(tag: \"kind\")\ntype Release = ReleaseV2 | ReleaseV1\n\nstruct ReleaseV1:\n  id: str\n\nstruct Card:");
    std::fs::write(dir.join("main.lsc"), changed).unwrap();
    let out = lsc(&dir, &["test", "."]);
    assert!(!out.status.success(), "a changed kind passed:\n{}", text(&out.stdout));
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("the wire shape of `Release` changed at the model's line `struct Release`: was `struct Release`, now gone"),
        "{stdout}"
    );
    assert!(stdout.contains("the model's line `union Release`: new, `union Release`"), "{stdout}");
    assert!(!stdout.contains("the label `struct") && !stdout.contains("the label `union"), "{stdout}");
}

/// A lock whose source lsc stands aside at, here a source that is not
/// UTF-8, fails rather than passing unchecked.
#[test]
fn lsc_test_fails_on_a_lock_whose_source_lsc_stands_aside_at() {
    let dir = workspace("lock-aside", &[("main.lsc", LOCKED), ("test_ok.lsc", PASSING_TEST)]);
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "main.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    std::fs::write(dir.join("main.lsc"), b"import lsc/json\n\xff\n").unwrap();
    let out = lsc(&dir, &["test", "."]);
    assert!(!out.status.success(), "a lock lsc stood aside at passed:\n{}", text(&out.stdout));
    assert!(
        text(&out.stdout).contains(
            "FAIL wire.lock: lsc stood aside at its source main.lsc, so the wire shapes were not checked"
        ),
        "{}",
        text(&out.stdout)
    );
}

/// A JSON name the fingerprint writes as a literal: one holding a `:`, as
/// `aws:SourceArn`, or a line break keeps its member line whole and its
/// own. The lock written passes `lsc test`, and a change
/// to one member names that member, not one that shares its prefix.
const ODD_NAMES: &str = r#"import lsc/json

struct Grant:
  @wire("aws:SourceArn")
  arn: str
  @wire("aws:SourceAccount")
  account: str
  @wire("two\nlines")
  note: str

fn main[log]():
  g = json.decode<Grant>("{}")
  if g is Grant: log(g.arn)
"#;

#[test]
fn a_name_with_a_colon_or_a_line_break_keeps_its_own_member_line() {
    let dir = workspace("lock-names", &[("main.lsc", ODD_NAMES), ("test_ok.lsc", PASSING_TEST)]);
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "main.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    let lock = std::fs::read_to_string(dir.join("wire.lock")).unwrap();
    for line in ["  member \"aws:SourceArn\": str\n", "  member \"aws:SourceAccount\": str\n"] {
        assert!(lock.contains(line), "no `{line}` in:\n{lock}");
    }
    assert!(!lock.contains("two\nlines"), "a raw line break in:\n{lock}");
    let locked = lsc(&dir, &["test", "."]);
    assert!(locked.status.success(), "{}{}", text(&locked.stdout), text(&locked.stderr));
    std::fs::write(dir.join("main.lsc"), ODD_NAMES.replace("  account: str", "  account: int")).unwrap();
    let out = lsc(&dir, &["test", "."]);
    assert!(!out.status.success(), "a changed member passed:\n{}", text(&out.stdout));
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("the wire shape of `Grant` changed at `aws:SourceAccount`: was `str`, now `int`;"),
        "{stdout}"
    );
    assert!(!stdout.contains("SourceArn"), "an unchanged member named:\n{stdout}");
}

/// A field's `@wire(nested: lenient)`
/// is in its holder's fingerprint text, so a lock sees it come or go.
#[test]
fn fingerprint_holds_a_nested_lenient_label() {
    let source = include_str!("json_typed/model_nested.lsc");
    let dir = workspace("fingerprint-nested", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout);
    assert!(printed.contains("  member \"health\": Health | null = null, nested: lenient\n"), "{printed}");
    assert!(printed.contains("  member \"checks\": List<Health> = [], nested: lenient\n"), "{printed}");
}

/// A `shape: array` struct's
/// schema is an array of its positions, JSON Schema 2020-12's
/// `prefixItems`, each member's schema titled by its field's name,
/// `minItems` the positions up to the last the decoder requires,
/// `maxItems` the members, and `"items": false` only under `unknown:
/// reject`.
#[test]
fn a_shape_array_struct_has_a_prefix_items_schema() {
    let source = "import lsc/json\n\n@wire(shape: array)\nstruct Mark:\n  at_ms: int\n  kind: str\n  rid: str = \"\"\n\n@wire(shape: array, unknown: reject)\nstruct Pair:\n  a: int\n  b: int | null\n\nfn main[log]():\n  log(json.encode<Mark>(Mark(at_ms: 1, kind: \"a\")) catch \"\")\n  log(json.encode<Pair>(Pair(a: 1, b: null)) catch \"\")\n";
    let dir = workspace("schema-array", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout).replace("\\\"", "\"");
    for part in [
        "\"type\":\"array\",\"prefixItems\":[{\"type\":\"integer\",",
        "\"title\":\"at_ms\"}",
        "\"title\":\"kind\"}",
        "\"title\":\"rid\"",
        "],\"minItems\":2,\"maxItems\":3",
        "],\"minItems\":1,\"maxItems\":2,\"items\":false",
    ] {
        assert!(printed.contains(part), "no `{part}` in:\n{printed}");
    }
}

/// `@wire(omit:)` on a `shape: array` struct's trailing fields: `minItems`
/// counts no `omit:` position, under `absent: reject` too, and `maxItems`
/// is every field; the fingerprint records each `omit:` beside its
/// position, so adding or removing one fails the wire.lock check.
#[test]
fn a_shape_array_struct_with_trailing_omits_has_its_schema_and_fingerprint() {
    let source = "import lsc/json\n\n@wire(shape: array)\nstruct Row:\n  key: str\n  @wire(omit: default)\n  count: int = 0\n  @wire(omit: null)\n  note: str | null\n\n@wire(shape: array, absent: reject, unknown: reject)\nstruct Strict:\n  key: str\n  @wire(omit: null)\n  note: str | null\n\nfn main[log]():\n  log(json.encode<Row>(Row(key: \"a\", count: 0, note: null)) catch \"\")\n  log(json.encode<Strict>(Strict(key: \"a\", note: null)) catch \"\")\n";
    let dir = workspace("schema-array-omit", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout).replace("\\\"", "\"");
    for part in ["],\"minItems\":1,\"maxItems\":3", "],\"minItems\":1,\"maxItems\":2,\"items\":false"] {
        assert!(printed.contains(part), "no `{part}` in:\n{printed}");
    }
    let out = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout);
    for line in [
        "  shape: array\n  member \"key\": str, position: 0\n  member \"count\": int = 0, omit: default, position: 1\n  member \"note\": str | null, omit: null, position: 2\n",
        "  member \"key\": str, position: 0\n  member \"note\": str | null, omit: null, position: 1\n",
    ] {
        assert!(printed.contains(line), "no `{line}` in:\n{printed}");
    }
}

/// `shape: array` and
/// each member's position, `items: lenient` and `read: lenient` are in the
/// fingerprint, each only where it is said, so a lock written before them
/// reads the same.
#[test]
fn fingerprint_holds_the_slice_3_labels() {
    let source = "import lsc/json\n\n@wire(shape: array)\nstruct Mark:\n  at_ms: int\n  kind: str\n\n@wire(read: lenient, absent: reject)\nstruct State:\n  offset: int\n  @wire(items: lenient)\n  marks: List<Mark> = []\n\nfn main[log]():\n  s = json.decode<State>(\"{}\")\n  if s is State: log(\"ok\")\n";
    let dir = workspace("fingerprint-slice-3", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout);
    for line in [
        "  max_depth: none\n  shape: array\n  member \"at_ms\": int, position: 0\n  member \"kind\": str, position: 1\n",
        "  max_depth: none\n  read: lenient\n  member \"offset\": int\n  member \"marks\": List<Mark> = [], items: lenient\n",
    ] {
        assert!(printed.contains(line), "no `{line}` in:\n{printed}");
    }
}

/// `@wire(layout:)` on a struct and on a member, and the `@extra` field,
/// are in the fingerprint, each only where it is said, so a lock written
/// before them reads the same: each decides the bytes encode writes.
#[test]
fn fingerprint_holds_layout_and_extra() {
    let source = "import lsc/json\n\n@wire(layout: spaced)\nstruct Seed:\n  release: str\n\nstruct Doc:\n  @wire(layout: compact)\n  seed: Seed\n  @extra\n  rest: Map<str, int>\n\nfn main[log]():\n  d = json.decode<Doc>(\"{}\")\n  if d is Doc: log(\"ok\")\n";
    let dir = workspace("fingerprint-layout-extra", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout);
    for line in [
        "  max_depth: none\n  layout: spaced\n  member \"release\": str\n",
        "  member \"seed\": Seed, layout: compact\n  member \"rest\": Map<str, int>, extra\n",
    ] {
        assert!(printed.contains(line), "no `{line}` in:\n{printed}");
    }
}

/// A test program whose sources declare a `shape: array` model, in a
/// module it imports, as an app's compat test imports its state.
const ARRAY_STATE: &str = "import lsc/json\n\n@wire(shape: array)\npub struct Mark:\n  at_ms: int\n  kind: str\n  source: str\n\npub fn first(text: str) -> str:\n  marks = json.decode<List<Mark>>(text)\n  if marks is List<Mark>:\n    m = marks.get(0) ?: return \"none\"\n    return m.kind\n  \"bad\"\n";
const ARRAY_TEST: &str =
    "import state\n\nfn main[log]():\n  log(state.first(\"[[1,\\\"a\\\",\\\"s\\\"]]\"))\n";

/// `lsc test` fails a program
/// it compiles that decodes or encodes a `shape: array` model no wire.lock
/// of its own package records, a lock or none; once `--write` records it, the
/// run passes, and a reorder of its members then fails the lock's check,
/// naming the moved members.
#[test]
fn lsc_test_fails_on_a_shape_array_model_no_lock_records() {
    let dir = workspace("lock-array", &[("state/state.lsc", ARRAY_STATE), ("test_marks.lsc", ARRAY_TEST)]);
    let unlocked = lsc(&dir, &["test", "."]);
    assert!(!unlocked.status.success(), "an unlocked array model passed:\n{}", text(&unlocked.stdout));
    let out = text(&unlocked.stdout);
    assert!(
        out.contains("`state.Mark` says `@wire(shape: array)`, whose members' order is the format, and the wire.lock of its package (beside its package.lsc, or beside the program where there is none) does not record it"),
        "{out}"
    );
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "test_marks.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    let locked = lsc(&dir, &["test", "."]);
    assert!(locked.status.success(), "{}{}", text(&locked.stdout), text(&locked.stderr));
    std::fs::write(
        dir.join("state/state.lsc"),
        ARRAY_STATE.replace("  kind: str\n  source: str\n", "  source: str\n  kind: str\n"),
    )
    .unwrap();
    let swapped = lsc(&dir, &["test", "."]);
    assert!(!swapped.status.success(), "a reorder passed:\n{}", text(&swapped.stdout));
    let out = text(&swapped.stdout);
    assert!(out.contains("changed at `kind`: was `str, position: 1`, now `str, position: 2`"), "{out}");
    assert!(out.contains("changed at `source`: was `str, position: 2`, now `str, position: 1`"), "{out}");
}

/// A test program that declares and decodes its own `shape: array` `Mark`.
const OWN_MARK_TEST: &str = "import lsc/json\n\n@wire(shape: array)\nstruct Mark:\n  at_ms: int\n  kind: str\n\nfn main[log]():\n  m = json.decode<Mark>(\"[1,\\\"a\\\"]\")\n  if m is Mark: log(m.kind)\n";

/// Only the wire.lock of the program's own package counts. `b/`'s lock
/// records a `Mark` of the same name, and `a/`'s test still fails, naming
/// `a/`'s program; once `a/`'s own lock records it, the run passes.
#[test]
fn only_the_programs_own_packages_lock_records_an_array_model() {
    let source = OWN_MARK_TEST.replace("import lsc/json", "import json");
    let manifest_0 = json_package("demo/alpha");
    let manifest_1 = json_package("demo/beta");
    let dir = workspace(
        "lock-array-packages",
        &[
            ("a/package.lsc", &manifest_0),
            ("a/test_marks.lsc", &source),
            ("b/package.lsc", &manifest_1),
            ("b/test_marks.lsc", &source),
        ],
    );
    lock_json_package(&dir, "a");
    lock_json_package(&dir, "b");
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "b/test_marks.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    assert!(std::fs::read_to_string(dir.join("b/wire.lock")).unwrap().contains("\nstruct Mark\n"));
    let out = lsc(&dir, &["test", "."]);
    assert!(!out.status.success(), "another package's lock counted:\n{}", text(&out.stdout));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("a/test_marks.lsc: `Mark` says `@wire(shape: array)`"), "{stdout}");
    assert!(!stdout.contains("b/test_marks.lsc: `Mark` says"), "{stdout}");
    let own = lsc(&dir, &["schema", "--fingerprint", "--write", "a/test_marks.lsc"]);
    assert!(own.status.success(), "{}", text(&own.stderr));
    let locked = lsc(&dir, &["test", "."]);
    assert!(locked.status.success(), "{}{}", text(&locked.stdout), text(&locked.stderr));
}

/// A test in a subfolder of a package, `a/tests/`, whose lock sits beside
/// `a/package.lsc`: the package's lock records its model, and is read
/// whether the run names the root or only the subfolder (the lock is read where the package's rule puts it,
/// not only among the folders the run walks).
#[test]
fn a_test_below_its_package_reads_the_packages_lock() {
    let source = OWN_MARK_TEST;
    let manifest_0 = "Package(name: \"demo/alpha\", version: \"0.1.0\")\n";
    let dir =
        workspace("lock-array-sub", &[("a/package.lsc", manifest_0), ("a/tests/test_marks.lsc", source)]);
    // Keep this directory program's original carried JSON import in legacy
    // scope for both builds and named-source schema/lock reads. Dependency
    // scope stops at deps.lsc; wireLockDir still chooses a/package.lsc and
    // therefore a/wire.lock. No root source or nearer package is introduced.
    std::fs::write(dir.join("a/tests/deps.lsc"), "[]\n").unwrap();
    let unlocked = lsc(&dir, &["test", "a/tests"]);
    assert!(!unlocked.status.success(), "an unlocked array model passed:\n{}", text(&unlocked.stdout));
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "a/tests/test_marks.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    assert!(dir.join("a/wire.lock").exists() && !dir.join("a/tests/wire.lock").exists());
    for named in [".", "a", "a/tests"] {
        let out = lsc(&dir, &["test", named]);
        assert!(out.status.success(), "lsc test {named}:\n{}{}", text(&out.stdout), text(&out.stderr));
    }
}

/// A run narrowed to a subfolder of a
/// package, `lsc test a/tests`, checks the package's own wire.lock beside
/// `a/package.lsc` too, not only the folders it walks: a reorder of a
/// locked `shape: array` model fails that run, naming the moved members.
#[test]
fn a_run_of_a_packages_subfolder_checks_the_packages_lock() {
    let source = OWN_MARK_TEST;
    let manifest_0 = "Package(name: \"demo/alpha\", version: \"0.1.0\")\n";
    let dir = workspace(
        "lock-array-sub-reorder",
        &[("a/package.lsc", manifest_0), ("a/tests/test_marks.lsc", source)],
    );
    // Keep this directory program's original carried JSON import in legacy
    // scope for both builds and named-source schema/lock reads. Dependency
    // scope stops at deps.lsc; wireLockDir still chooses a/package.lsc and
    // therefore a/wire.lock. No root source or nearer package is introduced.
    std::fs::write(dir.join("a/tests/deps.lsc"), "[]\n").unwrap();
    let wrote = lsc(&dir, &["schema", "--fingerprint", "--write", "a/tests/test_marks.lsc"]);
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    let locked = lsc(&dir, &["test", "a/tests"]);
    assert!(locked.status.success(), "{}{}", text(&locked.stdout), text(&locked.stderr));
    std::fs::write(
        dir.join("a/tests/test_marks.lsc"),
        source.replace("  at_ms: int\n  kind: str\n", "  kind: str\n  at_ms: int\n"),
    )
    .unwrap();
    let out = lsc(&dir, &["test", "a/tests"]);
    assert!(!out.status.success(), "a reorder passed a narrowed run:\n{}", text(&out.stdout));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("the wire shape of `Mark` changed at `kind`"), "{stdout}");
    assert!(stdout.contains("the wire shape of `Mark` changed at `at_ms`"), "{stdout}");
    // The lock is one by its real path however the run spells its folder:
    // `./a` beside the package folder `a`, and `a` beside `a/tests/..`, each
    // check it once.
    for named in [&["./a"][..], &["a", "a/tests/.."][..]] {
        let mut args = vec!["test"];
        args.extend_from_slice(named);
        let out = lsc(&dir, &args);
        assert!(!out.status.success(), "lsc test {named:?} passed:\n{}", text(&out.stdout));
        let stdout = text(&out.stdout);
        // A failed lock is printed as it is found and again in the summary,
        // under one spelling and counted once.
        let locks: std::collections::BTreeSet<&str> =
            stdout.lines().filter(|l| l.starts_with("FAIL ") && l.contains("wire.lock:")).collect();
        assert_eq!(locks.len(), 1, "{named:?}:\n{stdout}");
        assert!(stdout.contains("1 passed, 1 failed"), "{named:?}:\n{stdout}");
    }
}

/// A struct read under a holder's
/// `@wire(nested: lenient)`, or under a root that says `@wire(read:
/// lenient)`, has a lenient `$defs` entry, `<Name>@lenient`, whose
/// `required` is the members with neither an initializer nor `T | null`,
/// and the lenient read's `$ref` points to it; the struct's own entry stays
/// strict, its stored form. A `read: lenient` root's schema is its lenient
/// form, with its strict entry beside it in `$defs`.
#[test]
fn a_lenient_read_has_a_lenient_defs_entry() {
    let source = "import lsc/json\n\n@wire(absent: reject)\nstruct Health:\n  path: str\n  @wire(omit: default)\n  interval_s: int = 10\n  args: List<str> | null\n\nstruct Derived:\n  name: str\n  @wire(nested: lenient)\n  health: Health | null = null\n  stored: Health | null = null\n\n@wire(read: lenient, absent: reject)\nstruct State:\n  inode: int\n  @wire(omit: default)\n  checked: int = 0\n  health: Health | null = null\n\n@wire(read: lenient, absent: reject)\nstruct Start:\n  id: str\n  note: str | null\n  health: Health | null = null\n\nstruct Stop:\n  at: int\n\ntype Event = Start | Stop\n\nfn main[log]():\n  d = json.decode<Derived>(\"{}\")\n  s = json.decode<State>(\"{}\")\n  e = json.decode<Event>(\"{}\")\n  if d is Derived and s is State and e is Stop: log(\"ok\")\n";
    let dir = workspace("schema-lenient", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    // The module's literals escape `"` and `$`.
    let printed = text(&out.stdout).replace("\\\"", "\"").replace("\\$", "$");
    // Each function's schema, by its name.
    let schema_of = |name: &str| -> &str {
        let at =
            printed.find(&format!("pub fn {name}()")).unwrap_or_else(|| panic!("no {name} in {printed}"));
        let rest = &printed[at..];
        rest[1..].find("\npub fn ").map_or(rest, |end| &rest[..end + 1])
    };
    let derived = schema_of("derivedSchema");
    let state = schema_of("stateSchema");
    let event = schema_of("eventSchema");
    // Every `$ref` names an entry its schema's `$defs` writes, the strict
    // entry of a `read: lenient` root's subtree included.
    for schema in [derived, state, event] {
        let defs = schema.split("\"$defs\":").nth(1).unwrap_or("");
        for piece in schema.split("\"$ref\":\"#/$defs/").skip(1) {
            let name = piece.split('"').next().unwrap();
            assert!(defs.contains(&format!("\"{name}\":{{")), "`{name}` has no `$defs` entry in:\n{schema}");
        }
    }
    // A tagged union's member that says `read: lenient` is read leniently
    // in the union too: its tag and `id` are required, not `note`, and its
    // `health` refers to the lenient entry.
    assert!(event.contains("\"required\":[\"type\",\"id\"]"), "{event}");
    assert!(event.contains("\"health\":{\"anyOf\":[{\"$ref\":\"#/$defs/Health@lenient\"}"), "{event}");
    for (part, label, schema) in [
        ("\"health\":{\"anyOf\":[{\"$ref\":\"#/$defs/Health@lenient\"}", "the lenient field", derived),
        ("\"stored\":{\"anyOf\":[{\"$ref\":\"#/$defs/Health\"}", "the strict field", derived),
        ("\"Health\":{\"type\":\"object\"", "the strict entry", derived),
        ("\"Health@lenient\":{\"type\":\"object\"", "the lenient entry", derived),
        ("\"health\":{\"anyOf\":[{\"$ref\":\"#/$defs/Health@lenient\"}", "under read: lenient", state),
        ("\"State\":{\"type\":\"object\"", "the root's stored form", state),
    ] {
        assert!(schema.contains(part), "{label}: no `{part}` in:\n{schema}");
    }
    // Strict: absent: reject requires each member but the omit one;
    // lenient: only the one with neither an initializer nor `T | null`.
    let entry = |schema: &str, name: &str| -> String {
        let at =
            schema.find(&format!("\"{name}\":{{\"type\"")).unwrap_or_else(|| panic!("no {name} in {schema}"));
        schema[at..].split("\"required\":").nth(1).unwrap().split(']').next().unwrap().to_string()
    };
    assert_eq!(entry(derived, "Health"), "[\"path\",\"args\"");
    assert_eq!(entry(derived, "Health@lenient"), "[\"path\"");
    assert_eq!(entry(state, "State"), "[\"inode\",\"health\"");
    // The root itself, read leniently: only `inode` is required.
    let root = state.split("\"$defs\"").next().unwrap();
    assert!(root.contains("\"required\":[\"inode\"]"), "{root}");
}

/// A `json.Raw` field's
/// schema takes any value, and a `bad: absent` field keeps its type's
/// schema, so a validator refuses what decode sets aside; the fingerprint
/// names `json.Raw` and holds `bad: absent`.
#[test]
fn schema_and_fingerprint_hold_the_slice_4_labels() {
    let source = "import lsc/json\n\nstruct Trigger:\n  id: str\n  payload: json.Raw\n  @wire(omit: null)\n  note: json.Raw | null = null\n  @wire(bad: absent)\n  client: str | null = null\n\nfn main[log]():\n  t = json.decode<Trigger>(\"{}\")\n  if t is Trigger: log(\"ok\")\n";
    let dir = workspace("schema-slice-4", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout).replace("\\\"", "\"");
    for part in
        ["\"payload\":{},", "\"note\":{\"default\":null}", "\"client\":{\"type\":[\"string\",\"null\"]"]
    {
        assert!(printed.contains(part), "no `{part}` in:\n{printed}");
    }
    assert!(!printed.contains("\"source\""), "Raw's own field in:\n{printed}");
    let out = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout);
    for part in ["  member \"payload\": json.Raw\n", "  member \"client\": str | null = null, bad: absent\n"]
    {
        assert!(printed.contains(part), "no `{part}` in:\n{printed}");
    }
}

/// A `bad: null` field keeps its
/// type's schema, as a `bad: absent` one does, so a validator refuses the
/// `null` decode sets aside; the fingerprint holds `bad: null`.
#[test]
fn schema_and_fingerprint_hold_bad_null() {
    let source = "import lsc/json\n\nstruct Session:\n  id: str\n  @wire(bad: null)\n  creator: str = \"\"\n\nfn main[log]():\n  s = json.decode<Session>(\"{}\")\n  if s is Session: log(\"ok\")\n";
    let dir = workspace("schema-bad-null", &[("main.lsc", source)]);
    let out = lsc(&dir, &["schema", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout).replace("\\\"", "\"");
    assert!(printed.contains("\"creator\":{\"type\":\"string\""), "{printed}");
    assert!(!printed.contains("\"creator\":{\"type\":[\"string\",\"null\"]"), "{printed}");
    let out = lsc(&dir, &["schema", "--fingerprint", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout);
    let part = "  member \"creator\": str = \"\", bad: null\n";
    assert!(printed.contains(part), "no `{part}` in:\n{printed}");
}

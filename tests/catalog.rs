//! Catalog C0 (docs/c0-catalog.md): `lsc catalog --dump` on the example in
//! tests/catalog/shop, the checked-in read-overrides list, and codegen that
//! doc comments and annotations leave unchanged. Dump v2's reachable types
//! and shapes use tests/catalog/shapes too. The error fixtures are in
//! tests/errors/c0-*.lsc.

#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/str_spelling.rs"]
mod str_spelling;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use str_spelling::{str_spelling, str_spelling_of_types};

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("catalog").join(name)
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A copy of the shop example in a fresh directory, with `overrides` as its
/// list, or no list.
fn shop_copy(name: &str, overrides: Option<&str>) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("catalog").join(name);
    std::fs::create_dir_all(root.join("orders")).unwrap();
    let shop = dir("shop");
    std::fs::copy(shop.join("main.lsc"), root.join("main.lsc")).unwrap();
    std::fs::copy(shop.join("orders/orders.lsc"), root.join("orders/orders.lsc")).unwrap();
    let list = root.join("catalog-read-overrides.toml");
    match overrides {
        Some(text) => std::fs::write(&list, text).unwrap(),
        None => {
            if list.exists() {
                std::fs::write(&list, "").unwrap();
            }
        }
    }
    root
}

#[test]
fn dump_prints_the_example_docs_and_annotations() {
    let out = lsc().args(["catalog", "--dump", "main.lsc"]).current_dir(dir("shop")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let expected = std::fs::read_to_string(dir("shop.json")).unwrap();
    // The type text in either spelling, `String` or `str` (`lsc fix --str`);
    // the rest of the dump as written.
    assert_eq!(
        str_spelling_of_types(&String::from_utf8(out.stdout).unwrap()),
        str_spelling_of_types(&expected)
    );
}

/// The dump of the example in `tests/catalog/<name>`, parsed.
fn dump_of(name: &str) -> Json {
    let out = lsc().args(["catalog", "--dump", "main.lsc"]).current_dir(dir(name)).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let text = String::from_utf8(out.stdout).unwrap();
    Parser { s: text.as_bytes(), i: 0 }.parse().unwrap_or_else(|e| panic!("{e}\nin {text}"))
}

fn item_paths(dump: &Json) -> Vec<String> {
    dump.get("items").unwrap().array().iter().map(|i| i.get("path").unwrap().str().to_string()).collect()
}

/// Every `ref` path in a shape, at any depth.
fn refs(json: &Json, out: &mut Vec<String>) {
    match json {
        Json::Obj(fields) => {
            for (key, value) in fields {
                if key == "ref"
                    && let Json::Str(path) = value
                {
                    out.push(path.clone());
                }
                refs(value, out);
            }
        }
        Json::Arr(items) => items.iter().for_each(|i| refs(i, out)),
        _ => {}
    }
}

#[test]
fn dump_v2_lists_every_reachable_type() {
    let shop = dump_of("shop");
    assert_eq!(shop.get("v"), Some(&Json::Num("2".into())));
    let paths = item_paths(&shop);
    for path in ["orders.Pending", "orders.Shipped", "orders.Stage", "orders.CreateOrder", "orders.Line"] {
        assert!(paths.contains(&path.to_string()), "{path} missing from {paths:?}");
    }
    let shapes = dump_of("shapes");
    let paths = item_paths(&shapes);
    assert_eq!(paths, ["Draft", "Final", "Note", "Page", "Status", "Title"]);
    let page =
        shapes.get("items").unwrap().array().iter().find(|i| i.get("path").unwrap().str() == "Page").unwrap();
    assert_eq!(page.get("type_params"), Some(&Json::Arr(vec![Json::Str("T".into())])));
    // Closed: every `ref` names an item, so a reader needs nothing else.
    for dump in [&shop, &shapes] {
        let mut found = Vec::new();
        refs(dump, &mut found);
        assert!(!found.is_empty());
        let paths = item_paths(dump);
        for path in found {
            assert!(paths.contains(&path), "`ref` {path} names no item in {paths:?}");
        }
    }
}

/// The type text that a shape stands for, as `lsc` prints it, with the string
/// type spelled `String`: `check_shapes` compares it with the source's own
/// spelling, `String` or `str`, through `str_spelling`.
fn text_of(shape: &Json) -> String {
    let Json::Obj(fields) = shape else { panic!("a shape is an object: {shape:?}") };
    assert_eq!(fields.len(), 1, "a shape has one key: {shape:?}");
    let (tag, body) = &fields[0];
    let list = |items: &Json| items.array().iter().map(text_of).collect::<Vec<_>>().join(", ");
    let range = |lo: &str, hi: &str| match (body.get(lo), body.get(hi)) {
        (Some(Json::Num(lo)), Some(Json::Num(hi))) => format!(" in {lo}..{hi}"),
        (None, None) => String::new(),
        _ => panic!("a range needs both bounds: {shape:?}"),
    };
    match tag.as_str() {
        "int" => format!("{}{}", body.get("type").unwrap().str(), range("min", "max")),
        "float" => body.get("type").unwrap().str().to_string(),
        "string" => format!("String{}", range("min_bytes", "max_bytes")),
        "bool" => "bool".into(),
        "null" => "null".into(),
        "optional" => format!("{} | null", text_of(body)),
        "union" => body.array().iter().map(text_of).collect::<Vec<_>>().join(" | "),
        "list" => format!("List<{}>", text_of(body)),
        "map" => {
            format!("Map<{}, {}>", text_of(body.get("key").unwrap()), text_of(body.get("value").unwrap()))
        }
        "tuple" => format!("({})", list(body)),
        "ref" | "param" => body.str().to_string(),
        "apply" => format!("{}<{}>", body.get("ref").unwrap().str(), list(body.get("args").unwrap())),
        "builtin" => match body.get("args") {
            Some(args) => format!("{}<{}>", body.get("name").unwrap().str(), list(args)),
            None => body.get("name").unwrap().str().to_string(),
        },
        other => panic!("unknown shape `{other}`"),
    }
}

/// Checks each `type`/`shape` and `returns`/`returns_shape` pair under
/// `json`; returns how many it checked.
fn check_shapes(json: &Json) -> usize {
    let mut checked = 0;
    match json {
        Json::Obj(fields) => {
            for (text, shape) in [("type", "shape"), ("returns", "returns_shape")] {
                if let (Some(Json::Str(text)), Some(shape)) = (json.get(text), json.get(shape)) {
                    assert_eq!(str_spelling(&text_of(shape)), str_spelling(text), "{shape:?}");
                    checked += 1;
                }
            }
            for (_, value) in fields {
                checked += check_shapes(value);
            }
        }
        Json::Arr(items) => checked += items.iter().map(check_shapes).sum::<usize>(),
        _ => {}
    }
    checked
}

#[test]
fn dump_v2_shapes_match_type_text() {
    // shop: 3 params and 4 results, 8 fields, 2 aliases.
    assert_eq!(check_shapes(&dump_of("shop")), 17);
    let shapes = dump_of("shapes");
    // shapes: 4 params and 1 result, 8 fields, 2 aliases.
    assert_eq!(check_shapes(&shapes), 15);
    let out = lsc().args(["catalog", "--dump", "main.lsc"]).current_dir(dir("shapes")).output().unwrap();
    // The type text in either spelling, `String` or `str` (`lsc fix --str`);
    // the rest of the dump as written.
    let text = str_spelling_of_types(&String::from_utf8(out.stdout).unwrap());
    for expected in [
        "{\"name\": \"limit\", \"type\": \"int in 1..100 | null\", \"shape\": {\"optional\": {\"int\": {\"type\": \"int\", \"min\": 1, \"max\": 100}}}}",
        "{\"name\": \"at\", \"type\": \"(int, String)\", \"shape\": {\"tuple\": [{\"int\": {\"type\": \"int\"}}, {\"string\": {}}]}}",
        "\"returns\": \"Page<Note> | Draft\", \"returns_shape\": {\"union\": [{\"apply\": {\"ref\": \"Page\", \"args\": [{\"ref\": \"Note\"}]}}, {\"ref\": \"Draft\"}]}",
        "{\"name\": \"tags\", \"type\": \"Map<str, uint32>\", \"shape\": {\"map\": {\"key\": {\"string\": {}}, \"value\": {\"int\": {\"type\": \"uint32\"}}}}}",
        "{\"name\": \"offset\", \"type\": \"int in -5..5\", \"shape\": {\"int\": {\"type\": \"int\", \"min\": -5, \"max\": 5}}}",
        "{\"name\": \"items\", \"type\": \"List<T>\", \"shape\": {\"list\": {\"param\": \"T\"}}}",
        "\"type\": \"String in 1..80\", \"shape\": {\"string\": {\"min_bytes\": 1, \"max_bytes\": 80}}}",
        "\"type\": \"Draft | Final\", \"shape\": {\"union\": [{\"ref\": \"Draft\"}, {\"ref\": \"Final\"}]}}",
    ] {
        assert!(text.contains(&str_spelling_of_types(expected)), "missing {expected}\nin {text}");
    }
}

/// An open range's shape has no `max` or `max_bytes` (docs/c0-catalog.md,
/// "open range"), and a list's length range is in its type text alone.
#[test]
fn dump_v2_shapes_an_open_range_with_no_upper_bound() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("catalog").join("open-ranges");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("main.lsc"),
        "scopes:\n  Scope(\"notes:read\", class: read)\n\n/// Find notes.\n/// when: You search notes.\n@op(scope: \"notes:read\")\npub fn find(query: str in 1.., floor: int in 0.., tags: List<str> in 1..3) -> int:\n  floor\n",
    )
    .unwrap();
    let out = lsc().args(["catalog", "--dump", "main.lsc"]).current_dir(&root).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let text = str_spelling_of_types(&String::from_utf8(out.stdout).unwrap());
    for expected in [
        "{\"name\": \"query\", \"type\": \"String in 1..\", \"shape\": {\"string\": {\"min_bytes\": 1}}}",
        "{\"name\": \"floor\", \"type\": \"int in 0..\", \"shape\": {\"int\": {\"type\": \"int\", \"min\": 0}}}",
        "{\"name\": \"tags\", \"type\": \"List<String> in 1..3\", \"shape\": {\"list\": {\"string\": {}}}}",
    ] {
        assert!(text.contains(&str_spelling_of_types(expected)), "missing {expected}\nin {text}");
    }
}

/// A JSON value, for reading the dump in these tests.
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
}

/// A small RFC 8259 reader: enough for the dump.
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

/// `proc.read` and `proc.inspect` make an
/// operation `read`, as `fs.read` does; `proc` makes it `write`.
#[test]
fn proc_read_and_proc_inspect_are_read_effects() {
    let out = lsc().args(["catalog", "--dump", "main.lsc"]).current_dir(dir("proc")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let json = String::from_utf8(out.stdout).unwrap();
    for (path, effects) in [("count", "read"), ("argc", "read"), ("start", "write")] {
        let at =
            json.find(&format!("{{\"path\": \"{path}\"")).unwrap_or_else(|| panic!("no {path} in {json}"));
        let rest = &json[at..];
        let end = rest[1..].find("{\"path\": ").map(|n| n + 1).unwrap_or(rest.len());
        assert!(rest[..end].contains(&format!("\"effects\": \"{effects}\"")), "{path}: {}", &rest[..end]);
    }
}

#[test]
fn dump_prints_a_gpu_fn_docs_and_annotations() {
    let out = lsc().args(["catalog", "--dump", "main.lsc"]).current_dir(dir("gpu")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let json = String::from_utf8(out.stdout).unwrap();
    for expected in [
        "{\"path\": \"fill\", \"file\": \"main.lsc\", \"line\": 11, \"doc\": {\"summary\": \"Fill a grid with half of one value.\", \"when\": \"You clear a grid before a run.\"}, \"effects\": \"read\"",
        "\"deprecated\": {\"use\": \"grid.clear\", \"sunset\": \"2027-03-31\"}, \"params\": [{\"name\": \"i\", \"type\": \"uint32\", \"shape\": {\"int\": {\"type\": \"uint32\"}}}, {\"name\": \"device\", \"type\": \"GpuBuffer<float32>\", \"shape\": {\"builtin\": {\"name\": \"GpuBuffer\", \"args\": [{\"float\": {\"type\": \"float32\"}}]}}}, {\"name\": \"value\", \"type\": \"float32\", \"shape\": {\"float\": {\"type\": \"float32\"}}}]",
        "\"annotations\": [{\"name\": \"op\", \"args\": {\"scope\": \"grid:read\", \"cost\": 2}}, {\"name\": \"deprecated\", \"args\": {\"use\": \"grid.clear\", \"sunset\": \"2027-03-31\"}}]}",
        "\"items\": [\n    {\"path\": \"halve\", \"kind\": \"fn\", \"file\": \"main.lsc\", \"line\": 15, \"doc\": {\"summary\": \"Half of a value.\"}}\n  ]",
    ] {
        assert!(json.contains(expected), "missing {expected}\nin {json}");
    }
}

#[test]
fn an_annotation_on_a_gpu_helper_is_refused() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("catalog").join("gpu-helper");
    std::fs::create_dir_all(&root).unwrap();
    let source = std::fs::read_to_string(dir("gpu").join("main.lsc")).unwrap();
    let source =
        source.replace("/// Half of a value.\n", "/// Half of a value.\n@deprecated(use: \"grid.half\")\n");
    std::fs::write(root.join("main.lsc"), source).unwrap();
    let out = lsc().args(["check", "--dev", "main.lsc"]).current_dir(&root).output().unwrap();
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains(
            "`@deprecated` goes on an operation or a field; `halve` is a fn that is not `pub`, or a method"
        ),
        "{}",
        stderr(&out)
    );
}

#[test]
fn the_example_checks_and_runs() {
    let out = lsc().args(["run", "--dev", "main.lsc"]).current_dir(dir("shop")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "0\n");
}

#[test]
fn dump_takes_only_its_flag_and_sources() {
    for args in [
        &["catalog"][..],
        &["catalog", "main.lsc"],
        &["catalog", "--dump"],
        &["catalog", "--dump", "--x", "main.lsc"],
    ] {
        let out = lsc().args(args).current_dir(dir("shop")).output().unwrap();
        assert!(!out.status.success(), "{args:?}");
        assert!(stderr(&out).contains("usage: lsc catalog --dump"), "{args:?}: {}", stderr(&out));
    }
}

#[test]
fn the_list_entry_must_match_the_override() {
    let entry = |op: &str, effects: &str| {
        format!("[[override]]\nop = \"{op}\"\neffects = \"{effects}\"\nreview = \"#1\"\n")
    };
    let cases = [
        (
            "effects",
            entry("orders.rate", "sensitive"),
            "overrides its class to `read`, and `catalog-read-overrides.toml` line 1 lists `sensitive`",
        ),
        (
            "stale",
            format!("{}{}", entry("orders.rate", "read"), entry("orders.gone", "read")),
            "catalog-read-overrides.toml:5: `orders.gone` has no read override in the program: remove the entry",
        ),
        (
            "twice",
            format!("{}{}", entry("orders.rate", "read"), entry("orders.rate", "read")),
            "line 5: `orders.rate` is listed twice (first on line 1)",
        ),
        (
            "key",
            "[[override]]\nop = \"orders.rate\"\nwho = \"me\"\n".to_string(),
            "line 3: unknown key `who`",
        ),
        (
            "missing",
            "[[override]]\nop = \"orders.rate\"\neffects = \"read\"\n".to_string(),
            "line 1: this `[[override]]` has no `review`",
        ),
        ("unquoted", "[[override]]\nop = orders.rate\n".to_string(), "line 2: `op` takes a quoted string"),
        ("outside", "op = \"orders.rate\"\n".to_string(), "line 1: `op` goes inside an `[[override]]` table"),
        (
            "class",
            entry("orders.rate", "write"),
            "line 1: `effects` is \"read\" or \"sensitive\", not \"write\"",
        ),
    ];
    for (name, text, message) in cases {
        let root = shop_copy(name, Some(&text));
        let out = lsc().args(["check", "--dev", "main.lsc"]).current_dir(&root).output().unwrap();
        assert!(!out.status.success(), "{name}");
        assert!(stderr(&out).contains(message), "{name}: {}", stderr(&out));
    }
    let root = shop_copy("listed", Some(&entry("orders.rate", "read")));
    let out = lsc().args(["check", "--dev", "main.lsc"]).current_dir(&root).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
}

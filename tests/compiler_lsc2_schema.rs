//! `lsc2 schema` (compiler/lsc2/schema.lsc) on tests/json_schema/mixed,
//! whose module is its schemas.lsc: printed, and written by `-o` over a
//! module it wrote, through a link to one, and over no other file; a
//! dependency's request the root makes too, a shortened and an ambiguous
//! module name in `--type`, and `-o` below a regular file. Its
//! comparisons with the Rust `lsc schema` and `lsc sources`
//! over every program, package and refused argument went with the Rust
//! lsc's sources.

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-schema")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A fresh directory holding `files`.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = scratch(name);
    for (path, body) in files {
        let path = directory.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    directory
}

/// What a command printed, as its bytes, and its exit status. A whole
/// output compares by its bytes; `out` and `err` give it as text for the
/// partial checks, and fail where it is not UTF-8 rather than decode it
/// lossily.
#[derive(PartialEq)]
struct Printed {
    status: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Printed {
    fn out(&self) -> &str {
        std::str::from_utf8(&self.stdout).unwrap_or_else(|e| panic!("stdout is not UTF-8 ({e}): {self:?}"))
    }

    fn err(&self) -> &str {
        std::str::from_utf8(&self.stderr).unwrap_or_else(|e| panic!("stderr is not UTF-8 ({e}): {self:?}"))
    }
}

impl std::fmt::Debug for Printed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Printed")
            .field("status", &self.status)
            .field("stdout", &String::from_utf8_lossy(&self.stdout))
            .field("stderr", &String::from_utf8_lossy(&self.stderr))
            .finish()
    }
}

/// `program` run with `args` in `directory`, with no diagnostics log.
fn printed(program: &Path, directory: &Path, args: &[&str]) -> Printed {
    let output = Command::new(program)
        .current_dir(directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .args(args)
        .checked_output();
    Printed { status: output.status.code(), stdout: output.stdout, stderr: output.stderr }
}

/// tests/json_schema/mixed, whose module is its schemas.lsc, from its own
/// directory.
#[test]
fn lsc2_schema_prints_the_mixed_module() {
    let mixed = root().join("tests/json_schema/mixed");
    let module = printed(lsc2(), &mixed, &["schema", "."]);
    assert!(module.stdout == std::fs::read(mixed.join("schemas.lsc")).unwrap(), "{module:?}");
}

/// `schema -o`: the module tests/json_schema/mixed holds, written over a
/// module lsc2 wrote, through a link to one, and over no other file, with
/// no file of its own left beside it.
#[test]
fn lsc2_schema_writes_over_its_own_module_only() {
    let mixed = root().join("tests/json_schema/mixed");
    let golden = std::fs::read_to_string(mixed.join("schemas.lsc")).unwrap();
    let directory = workspace(
        "written",
        &[
            ("main.lsc", &std::fs::read_to_string(mixed.join("main.lsc")).unwrap()),
            ("models/models.lsc", &std::fs::read_to_string(mixed.join("models/models.lsc")).unwrap()),
        ],
    );
    let run = |args: &[&str]| {
        let out = printed(lsc2(), &directory, args);
        assert_eq!(
            (out.status, out.stdout.as_slice(), out.stderr.as_slice()),
            (Some(0), &b""[..], &b""[..]),
            "{args:?}: {out:?}"
        );
    };
    run(&["schema", ".", "-o", "gen/schemas.lsc"]);
    assert_eq!(std::fs::read_to_string(directory.join("gen/schemas.lsc")).unwrap(), golden);
    // Its own module, with other text.
    let stale = format!("{}\n// stale\n", golden.lines().next().unwrap());
    std::fs::write(directory.join("gen/schemas.lsc"), &stale).unwrap();
    run(&["schema", ".", "-o", "gen/schemas.lsc"]);
    assert_eq!(std::fs::read_to_string(directory.join("gen/schemas.lsc")).unwrap(), golden);
    // Through a link, which stays one: in a directory of its own, as a
    // link among the sources is refused.
    std::fs::write(directory.join("gen/schemas.lsc"), &stale).unwrap();
    std::fs::create_dir_all(directory.join("out")).unwrap();
    std::os::unix::fs::symlink("../gen/schemas.lsc", directory.join("out/linked.lsc")).unwrap();
    run(&["schema", ".", "-o", "out/linked.lsc"]);
    assert!(std::fs::symlink_metadata(directory.join("out/linked.lsc")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(directory.join("gen/schemas.lsc")).unwrap(), golden);
    let files: Vec<_> =
        std::fs::read_dir(directory.join("gen")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files, ["schemas.lsc"]);
    // Another file, which lsc2 refuses and leaves as it is.
    std::fs::write(directory.join("mine.lsc"), "// mine\n").unwrap();
    printed(lsc2(), &directory, &["schema", "main.lsc", "-o", "mine.lsc"]);
    assert_eq!(std::fs::read_to_string(directory.join("mine.lsc")).unwrap(), "// mine\n");
}

/// `lsc schema` publishes a `///` doc as a `description` and holds a `'''`
/// docstring back until the opt-in that publishes docstrings, so the
/// comment flag day changes no text a model reads.
#[test]
fn lsc2_schema_publishes_slash_docs_and_holds_docstrings() {
    let directory = workspace(
        "held-docstrings",
        &[(
            "main.lsc",
            "/// Published.\nstruct A:\n  /// A published field.\n  x: int\n\n'''Held.'''\nstruct B:\n  '''A held field.'''\n  y: int\n\nfn main[log]():\n  _ <= log.out(A(x: 1).x + B(y: 2).y)\n",
        )],
    );
    let schema = printed(lsc2(), &directory, &["schema", "--type", "A", "--type", "B", "main.lsc"]);
    assert_eq!(schema.status, Some(0), "{schema:?}");
    assert!(schema.out().contains(r#"\"description\":\"Published.\""#), "{}", schema.out());
    assert!(schema.out().contains(r#"\"description\":\"A published field.\""#), "{}", schema.out());
    assert!(!schema.out().contains("Held"), "{}", schema.out());
    assert!(!schema.out().contains("held field"), "{}", schema.out());
}

/// `lsc2 schema` of `args` in `directory`: its standard output, which must
/// be its whole output, with exit 0.
fn module_of(directory: &Path, args: &[&str]) -> Vec<u8> {
    let got = printed(lsc2(), directory, args);
    assert_eq!((got.status, got.stderr.as_slice()), (Some(0), &b""[..]), "{args:?}: {got:?}");
    got.stdout
}

/// A request that a dependency's module makes, which the root module then
/// makes too, is promoted to a root request (compiler/lsc2/modules.lsc,
/// the `root: true` copy of the earlier request): the module is the one
/// the root's call alone gives, and a request only the dependency makes
/// is no request of the program's.
#[test]
fn lsc2_schema_promotes_a_dependency_request_the_root_makes_too() {
    let dep = "import lsc/json\n\npub struct Item:\n  name: str\n\npub fn named(text: str) -> str:\n  r = json.decode<Item>(text)\n  if r is Item: return r.name\n  \"\"\n";
    let dep_quiet = "pub struct Item:\n  name: str\n\npub fn named(text: str) -> str:\n  text\n";
    let main_both = "import lsc/json\nimport dep\n\nfn main[log]():\n  _ <= log.out(dep.named(\"{}\"))\n  r = json.decode<dep.Item>(\"{}\")\n  if r is dep.Item: _ <= log.out(r.name)\n";
    let main_dep_only = "import dep\n\nfn main[log]():\n  _ <= log.out(dep.named(\"{}\"))\n";
    let args = ["schema", "--dep", "dep=vendor/dep", "main.lsc"];
    let both = workspace("promoted", &[("main.lsc", main_both), ("vendor/dep/dep.lsc", dep)]);
    let root_only = workspace("promoted-root", &[("main.lsc", main_both), ("vendor/dep/dep.lsc", dep_quiet)]);
    let dep_only = workspace("promoted-dep", &[("main.lsc", main_dep_only), ("vendor/dep/dep.lsc", dep)]);
    let promoted = module_of(&both, &args);
    let alone = module_of(&root_only, &args);
    assert!(
        promoted == alone,
        "promoted:\n{}\nthe root's call alone:\n{}",
        String::from_utf8_lossy(&promoted),
        String::from_utf8_lossy(&alone)
    );
    let text = String::from_utf8(promoted).unwrap();
    assert!(text.contains("\n# `dep.Item`\npub fn depItemSchema() -> str:\n"), "{text}");
    let theirs = printed(lsc2(), &dep_only, &args);
    assert_eq!(
        (theirs.status, theirs.stdout.as_slice(), theirs.err()),
        (
            Some(1),
            &b""[..],
            "main.lsc:1:1: error: the program passes no type to `json.decode<T>` or `json.encode<T>`: `lsc schema` writes the schema of each type it does\n  help: call `json.decode<T>(text)` for each type the program reads, as in `json.decode<Config>(text)`\n  help: or name each type with `--type`, as in `lsc schema --type Config <source>`\n"
        ),
        "{theirs:?}"
    );
}

/// `--type` takes a module by the last name of its folder, so `models.Item`
/// names `api/models`'s `Item`, which the module shows by its whole path;
/// where two imported modules end in `models`, the name is ambiguous and
/// refused (compiler/lsc2/schema.lsc, `schemaLinkNamed`).
#[test]
fn lsc2_schema_takes_a_shortened_module_name_and_refuses_an_ambiguous_one() {
    let item = "pub struct Item:\n  name: str\n";
    let one = "import api/models\n\nfn main[log]():\n  _ <= log.out(models.Item(name: \"a\").name)\n";
    let two = "import api/models\nimport store/models as kept\n\nfn main[log]():\n  _ <= log.out(models.Item(name: \"a\").name + kept.Item(name: \"b\").name)\n";
    let directory = workspace(
        "shortened",
        &[
            ("one.lsc", one),
            ("two.lsc", two),
            ("api/models/models.lsc", item),
            ("store/models/models.lsc", item),
        ],
    );
    let text =
        String::from_utf8(module_of(&directory, &["schema", "--type", "models.Item", "one.lsc"])).unwrap();
    assert!(text.contains("\n# `api/models.Item`\npub fn apiModelsItemSchema() -> str:\n"), "{text}");
    let got = printed(lsc2(), &directory, &["schema", "--type", "models.Item", "two.lsc"]);
    assert_eq!(
        (got.status, got.stdout.as_slice(), got.stderr.as_slice()),
        (
            Some(1),
            &b""[..],
            &b"error: `--type models.Item`: `models` names 2 modules of the program\n  help: pass the type to `json.decode<T>` in the program, and run `lsc schema` without `--type`\n"[..]
        ),
        "{got:?}"
    );
}

/// `--type kept.Item` names a module the program imports `as kept`, as its
/// import binds it, even where two imports end in `models`.
#[test]
fn lsc2_schema_takes_an_aliased_import_name() {
    let item = "pub struct Item:\n  name: str\n";
    let two = "import api/models\nimport store/models as kept\n\nfn main[log]():\n  _ <= log.out(models.Item(name: \"a\").name + kept.Item(name: \"b\").name)\n";
    let directory = workspace(
        "aliased",
        &[("two.lsc", two), ("api/models/models.lsc", item), ("store/models/models.lsc", item)],
    );
    let text =
        String::from_utf8(module_of(&directory, &["schema", "--type", "kept.Item", "two.lsc"])).unwrap();
    assert!(text.contains("\n# `store/models.Item`\npub fn storeModelsItemSchema() -> str:\n"), "{text}");
}

/// An import binds only in the file that writes it, so a root folder's files
/// may bind `kept` to different modules: by `as` in both, or by `as` in one
/// and the folder's name in the other. `--type kept.Item` refuses either as
/// naming 2 modules, as it does `models`, and does not pick one.
#[test]
fn lsc2_schema_refuses_an_alias_that_the_roots_files_bind_differently() {
    let item = "pub struct Item:\n  name: str\n";
    let main =
        |import: &str| format!("{import}\n\nfn main[log]():\n  _ <= log.out(kept.Item(name: \"a\").name)\n");
    let other = |import: &str| format!("{import}\n\npub fn other() -> str:\n  kept.Item(name: \"b\").name\n");
    let refusal = b"error: `--type kept.Item`: `kept` names 2 modules of the program\n  help: pass the type to `json.decode<T>` in the program, and run `lsc schema` without `--type`\n";
    for (name, first, second) in [
        ("two-aliases", "import x/models as kept", "import y/models as kept"),
        ("alias-and-folder", "import x/models as kept", "import y/kept"),
    ] {
        let (first_text, second_text) = (main(first), other(second));
        let directory = workspace(
            name,
            &[
                ("src/main.lsc", first_text.as_str()),
                ("src/other.lsc", second_text.as_str()),
                ("src/x/models/models.lsc", item),
                ("src/y/models/models.lsc", item),
                ("src/y/kept/kept.lsc", item),
            ],
        );
        let got = printed(lsc2(), &directory, &["schema", "--type", "kept.Item", "src"]);
        assert_eq!(
            (got.status, got.stdout.as_slice(), got.stderr.as_slice()),
            (Some(1), &b""[..], &refusal[..]),
            "{name}: {got:?}"
        );
    }
}

/// A selective import (`import y/models.{Item}`) binds `Item` and no module
/// name, so it does not make `--type models.Item` ambiguous with another
/// file's `import x/foo as models`.
#[test]
fn lsc2_schema_ignores_a_selective_import_when_naming_an_alias() {
    let item = "pub struct Item:\n  name: str\n";
    let first = "import x/foo as models\n\nfn main[log]():\n  _ <= log.out(models.Item(name: \"a\").name)\n";
    let second = "import y/models.{Item}\n\npub fn other() -> str:\n  Item(name: \"b\").name\n";
    let directory = workspace(
        "selective-and-alias",
        &[
            ("src/main.lsc", first),
            ("src/other.lsc", second),
            ("src/x/foo/foo.lsc", item),
            ("src/y/models/models.lsc", item),
        ],
    );
    let text = String::from_utf8(module_of(&directory, &["schema", "--type", "models.Item", "src"])).unwrap();
    assert!(text.contains("\n# `x/foo.Item`\n"), "{text}");
}

/// `-o <file>/child.lsc`, where the output's parent is a regular file:
/// lsc2 stands aside where it would make that folder (exit 2; it does not
/// give lsc's error for it yet), writes nothing, and leaves the file as it
/// was. Its line is on standard error, as `sources`' is, and nothing is on
/// standard output.
#[test]
fn lsc2_schema_stands_aside_at_an_output_below_a_regular_file() {
    let mixed = root().join("tests/json_schema/mixed");
    let directory = workspace(
        "below-a-file",
        &[
            ("main.lsc", &std::fs::read_to_string(mixed.join("main.lsc")).unwrap()),
            ("models/models.lsc", &std::fs::read_to_string(mixed.join("models/models.lsc")).unwrap()),
            ("regular-file", "mine\n"),
        ],
    );
    let got = printed(lsc2(), &directory, &["schema", ".", "-o", "regular-file/child.lsc"]);
    assert_eq!(
        (got.status, got.stdout.as_slice(), got.stderr.as_slice()),
        (Some(2), &b""[..], &b".: stands aside: cannot create regular-file: already exists\n"[..]),
        "{got:?}"
    );
    assert_eq!(std::fs::read_to_string(directory.join("regular-file")).unwrap(), "mine\n");
}

/// A source whose name marks a target is no stand-aside of `schema`: it
/// loads the program for native, so the file is lsc's error (status 1, on
/// standard error), where `sources` lists it for `--target dom`.
#[test]
fn lsc2_schema_refuses_a_target_marked_file_and_sources_lists_it() {
    let directory = workspace(
        "target-marked",
        &[("main.dom.lsc", "import lsc/json\n\nfn main[log]():\n  _ <= log.out(\"x\")\n")],
    );
    let got = printed(lsc2(), &directory, &["schema", "main.dom.lsc"]);
    assert_eq!(
        (got.status, got.stdout.as_slice(), got.stderr.as_slice()),
        (
            Some(1),
            &b""[..],
            &b"error: `main.dom.lsc` builds for target `dom` only, and this build is for target `native`: build it with `--target dom`\n"[..]
        ),
        "{got:?}"
    );
    let listed = printed(lsc2(), &directory, &["sources", "--target", "dom", "main.dom.lsc"]);
    assert_eq!(listed.status, Some(0), "{listed:?}");
    assert!(listed.out().ends_with("  main.dom.lsc\n"), "{listed:?}");
    assert_eq!(listed.err(), "", "{listed:?}");
}

//! `lsc sources` (compiler/lsc/schema.lsc, `sourcesTool`) takes the
//! loader's word that a module's file parsed on its own (modules.lsc,
//! `Loaded.alone`; schema.lsc, `partParsedAlone`) rather than parse each
//! file again, and the root's tree from the loader (driver.lsc,
//! `rootParsed`). The list and its refusals stay what they were: a file
//! that parses only inside its module's joined text is still refused at
//! its own line, a module whose files parse only one by one still stands
//! aside, and a file with no line break after its last line is still
//! listed with the digest of its bytes. Each answer below, exit status,
//! standard output and standard error, is the one the lsc before this
//! change gave, byte for byte, behind the front door and without it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sources_alone")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A fresh directory holding `files`.
fn workspace<B: AsRef<[u8]>>(name: &str, files: &[(&str, B)]) -> PathBuf {
    let dir = scratch(name);
    for (path, body) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body.as_ref()).unwrap();
    }
    dir
}

/// The test compiler copied to a folder of its own as `lsc`, the name it
/// ships under, so that it starts behind the front door
/// (compiler/lsc/front.lsc) unless `LSC_FRONT_DOOR=off`.
fn as_lsc() -> &'static Path {
    static LSC: OnceLock<PathBuf> = OnceLock::new();
    LSC.get_or_init(|| {
        let lsc = scratch("bin").join("lsc");
        std::fs::copy(lsc_test_compiler::path(), &lsc).unwrap();
        lsc
    })
}

/// `lsc sources <args>` in `dir`: behind the front door where `front`
/// holds, where a stand-aside is the user's error with status 1, else as
/// lsc itself, where it is lsc's own line with status 2.
fn sources(dir: &Path, args: &[&str], front: bool) -> Output {
    let mut command = Command::new(as_lsc());
    command
        .current_dir(dir)
        .arg("sources")
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_RUST")
        .stdin(Stdio::null());
    if front {
        command.env_remove("LSC_FRONT_DOOR");
    } else {
        command.env("LSC_FRONT_DOOR", "off");
    }
    command.output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The list `files` of `dir` makes: each file's digest and name, sorted.
fn list_of(dir: &Path, files: &[&str]) -> String {
    let mut names: Vec<&str> = files.to_vec();
    names.sort();
    names
        .iter()
        .map(|name| {
            let bytes = std::fs::read(dir.join(name)).unwrap();
            format!("{}  {name}\n", sha256::hex(&sha256::digest(&bytes)))
        })
        .collect()
}

/// What `sources` answers.
enum Want {
    /// Status 0, these files listed with their digests, nothing on
    /// standard error.
    Listed(&'static [&'static str]),
    /// Status 1, nothing on standard output, this error on standard
    /// error, with and without the front door.
    Error(&'static str),
    /// A stand-aside for this reason: behind the front door, the user's
    /// error with status 1; without it, lsc's own line with status 2.
    Aside(&'static str),
}

const MAIN: &str = "import m\n\nfn main():\n  pass\n";
const FA: &str = "pub fn fa() -> int:\n  1\n";
const FB: &str = "pub fn fb() -> int:\n  2\n";
const MAIN_AB: [&str; 3] = ["main.lsc", "m/a.lsc", "m/b.lsc"];
const SPLIT_READ: &str =
    "the module of m/a.lsc parses only file by file, and lsc reads its imports from its whole text";

/// A case: its name, its files, and each set of `sources` arguments it is
/// asked with, with what that answers.
type Case = (&'static str, Vec<(&'static str, &'static str)>, Vec<(Vec<&'static str>, Want)>);

/// Each case's files, the `sources` arguments it is asked with and what
/// each of them answers.
fn cases() -> Vec<Case> {
    use Want::*;
    let main_ab = || Listed(&MAIN_AB);
    vec![
        (
            "listed",
            vec![
                ("main.lsc", "import m\nimport n\n\nfn main():\n  pass\n"),
                ("m/a.lsc", FA),
                ("m/b.lsc", "pub fn fb() -> int:\n  2"),
                ("n/n.lsc", "pub fn fn1() -> int:\n  3\n"),
            ],
            vec![
                (vec!["main.lsc"], Listed(&["main.lsc", "m/a.lsc", "m/b.lsc", "n/n.lsc"])),
                (vec!["."], Listed(&["main.lsc", "m/a.lsc", "m/b.lsc", "n/n.lsc"])),
                (vec!["--tests", "main.lsc"], Listed(&["main.lsc", "m/a.lsc", "m/b.lsc", "n/n.lsc"])),
            ],
        ),
        (
            "root-script",
            vec![
                ("main.lsc", "#!/usr/bin/env -S lsc run\nimport m\n\nfn main():\n  pass\n"),
                ("m/a.lsc", FA),
                ("m/b.lsc", FB),
            ],
            vec![(vec!["main.lsc"], main_ab())],
        ),
        (
            "root-no-eol",
            vec![("main.lsc", "import m\n\nfn main():\n  pass"), ("m/a.lsc", FA), ("m/b.lsc", FB)],
            vec![(vec!["main.lsc"], main_ab())],
        ),
        (
            "root-error",
            vec![("main.lsc", "import m\n\nfn main(:\n  pass\n"), ("m/a.lsc", FA), ("m/b.lsc", FB)],
            vec![(vec!["main.lsc"], Error("main.lsc:3:9: error: expected a name, found `:`\n"))],
        ),
        (
            "root-two",
            vec![
                ("a.lsc", "import m\n\npub fn x() -> int:\n  m.fa()\n"),
                ("b.lsc", "pub fn y() -> int:\n  2"),
                ("m/a.lsc", FA),
                ("m/b.lsc", FB),
            ],
            vec![(vec!["--lib", "a.lsc", "b.lsc"], Listed(&["a.lsc", "b.lsc", "m/a.lsc", "m/b.lsc"]))],
        ),
        (
            "split",
            vec![("main.lsc", MAIN), ("m/a.lsc", "pub fn f() -> int:\n"), ("m/b.lsc", "  1\n")],
            vec![(vec!["main.lsc"], Error("m/b.lsc:1:3: error: expected `fn`, found `1`\n"))],
        ),
        (
            "split-string",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", "pub fn f() -> str:\n  \"\"\"\n"),
                ("m/b.lsc", "  x\n  \"\"\"\n"),
            ],
            vec![(
                vec!["main.lsc"],
                Error(
                    "m/a.lsc:2:5: error: unterminated multiline string: it ends at a line that holds only \
                     indentation and its closing `\"`\n",
                ),
            )],
        ),
        (
            "block-colon",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", "pub fn fa() -> int:\n  1\npub fn g() -> int:\n"),
                ("m/b.lsc", "  3\npub fn fb() -> int:\n  2\n"),
            ],
            vec![(vec!["main.lsc"], Error("m/b.lsc:1:3: error: expected `fn`, found `3`\n"))],
        ),
        (
            "docstring",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", "pub fn fa() -> int:\n  1\n\n/// fb's doc.\n"),
                ("m/b.lsc", FB),
            ],
            vec![(vec!["main.lsc"], main_ab())],
        ),
        (
            "comment-end",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", "pub fn fa() -> int:\n  1\n\n// a comment\n"),
                ("m/b.lsc", FB),
            ],
            vec![(vec!["main.lsc"], main_ab())],
        ),
        (
            "comment-no-eol",
            vec![("main.lsc", MAIN), ("m/a.lsc", "pub fn fa() -> int:\n  1\n// a comment"), ("m/b.lsc", FB)],
            vec![(vec!["main.lsc"], main_ab())],
        ),
        (
            "shebang-later",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", FA),
                ("m/b.lsc", "#!/usr/bin/env lsc\npub fn fb() -> int:\n  2\n"),
            ],
            vec![(vec!["main.lsc"], Aside(SPLIT_READ))],
        ),
        (
            "shebang-first",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", "#!/usr/bin/env lsc\npub fn fa() -> int:\n  1\n"),
                ("m/b.lsc", FB),
            ],
            vec![(vec!["main.lsc"], main_ab())],
        ),
        (
            "no-eol",
            vec![("main.lsc", MAIN), ("m/a.lsc", "pub fn fa() -> int:\n  1"), ("m/b.lsc", FB)],
            vec![(vec!["main.lsc"], main_ab())],
        ),
        (
            "crlf",
            vec![("main.lsc", MAIN), ("m/a.lsc", "pub fn fa() -> int:\r\n  1\r\n"), ("m/b.lsc", FB)],
            vec![(vec!["main.lsc"], main_ab())],
        ),
        (
            "bom-later",
            vec![("main.lsc", MAIN), ("m/a.lsc", FA), ("m/b.lsc", "\u{feff}pub fn fb() -> int:\n  2\n")],
            vec![(vec!["main.lsc"], Error("m/b.lsc:1:1: error: unexpected character `\u{feff}`\n"))],
        ),
        (
            "empty-file",
            vec![("main.lsc", MAIN), ("m/a.lsc", FA), ("m/b.lsc", ""), ("m/c.lsc", FB)],
            vec![(vec!["main.lsc"], Listed(&["main.lsc", "m/a.lsc", "m/b.lsc", "m/c.lsc"]))],
        ),
        (
            "blank-file",
            vec![("main.lsc", MAIN), ("m/a.lsc", FA), ("m/b.lsc", "\n\n"), ("m/c.lsc", FB)],
            vec![(vec!["main.lsc"], Listed(&["main.lsc", "m/a.lsc", "m/b.lsc", "m/c.lsc"]))],
        ),
        (
            "indented-later",
            vec![("main.lsc", MAIN), ("m/a.lsc", FA), ("m/b.lsc", "  pub fn fb() -> int:\n    2\n")],
            vec![(vec!["main.lsc"], Aside(SPLIT_READ))],
        ),
        (
            "test-block",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", FA),
                ("m/b.lsc", FB),
                ("m/a.test.lsc", "describe \"a\":\n  it \"one\":\n    pass\n"),
            ],
            vec![
                (vec!["main.lsc"], main_ab()),
                (vec!["--tests", "main.lsc"], main_ab()),
                (vec!["--tests", "m"], Listed(&["m/a.lsc", "m/a.test.lsc", "m/b.lsc"])),
            ],
        ),
        (
            "test-in-module",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", "pub fn fa() -> int:\n  1\n\ndescribe \"a\":\n  it \"one\":\n    pass\n"),
                ("m/b.lsc", FB),
            ],
            vec![(vec!["main.lsc"], main_ab()), (vec!["--tests", "main.lsc"], main_ab())],
        ),
        (
            "one-file-module-error",
            vec![("main.lsc", MAIN), ("m/m.lsc", "pub fn f( -> int:\n")],
            vec![(vec!["main.lsc"], Error("m/m.lsc:1:11: error: expected a name, found `->`\n"))],
        ),
        (
            "later-file-error",
            vec![("main.lsc", MAIN), ("m/a.lsc", FA), ("m/b.lsc", "pub fn fb( -> int:\n")],
            vec![(vec!["main.lsc"], Error("m/b.lsc:1:12: error: expected a name, found `->`\n"))],
        ),
        (
            "receiver-method",
            vec![
                ("main.lsc", MAIN),
                ("m/a.lsc", "pub struct P:\n  x: int\n"),
                ("m/b.lsc", "pub fn P.get(self) -> int:\n  self.x\n"),
            ],
            vec![(vec!["main.lsc"], Error("m/b.lsc:1:9: error: expected `(`, found `.`\n"))],
        ),
    ]
}

/// Every case, asked with each of its arguments, behind the front door and
/// without it, answers as the lsc before this change did.
#[test]
fn each_case_answers_as_before() {
    let mut wrong = Vec::new();
    for (name, files, asks) in cases() {
        let dir = workspace(name, &files);
        for (args, want) in &asks {
            for front in [true, false] {
                let out = sources(&dir, args, front);
                let got = (out.status.code(), text(&out.stdout), text(&out.stderr));
                let expected = match want {
                    Want::Listed(listed) => (Some(0), list_of(&dir, listed), String::new()),
                    Want::Error(error) => (Some(1), String::new(), error.to_string()),
                    Want::Aside(reason) if front => (
                        Some(1),
                        String::new(),
                        format!("error: main.lsc: lsc does not support {reason} yet\n"),
                    ),
                    Want::Aside(reason) => {
                        (Some(2), String::new(), format!("main.lsc: stands aside: {reason}\n"))
                    }
                };
                if got != expected {
                    wrong.push(format!(
                        "{name}: sources {}{}:\n  got  {got:?}\n  want {expected:?}",
                        args.join(" "),
                        if front { "" } else { " (LSC_FRONT_DOOR=off)" }
                    ));
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A later file of a module that is not UTF-8: the loader stands aside
/// before any file is listed, as before.
#[test]
fn a_file_that_is_not_utf8_still_stands_aside() {
    let dir = workspace(
        "bad-utf8",
        &[
            ("main.lsc", MAIN.as_bytes()),
            ("m/a.lsc", FA.as_bytes()),
            ("m/b.lsc", &b"pub fn fb() -> str:\n  \"\xff\"\n"[..]),
        ],
    );
    let out = sources(&dir, &["main.lsc"], true);
    assert_eq!(
        (out.status.code(), text(&out.stdout), text(&out.stderr)),
        (
            Some(1),
            String::new(),
            "error: main.lsc: lsc does not support a source that is not UTF-8 yet\n".into()
        )
    );
    let out = sources(&dir, &["main.lsc"], false);
    assert_eq!(
        (out.status.code(), text(&out.stdout), text(&out.stderr)),
        (Some(2), String::new(), "main.lsc: stands aside: a source that is not UTF-8\n".into())
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

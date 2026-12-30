//! lsc's link cache (compiler/lsc/link_cache.lsc): a native build of
//! modules keeps each module's link, keyed by everything that link reads,
//! and links again only the modules whose key changed.
//!
//! 1. Each field of `Linker` has a line in the audit at the end of
//!    link_cache.lsc that says how the cache holds it, and each class is
//!    held where the audit says, so a new field is classified before it
//!    can reach a module's link unkeyed. "Held" is a text check on code:
//!    the function's lines with literals, comments and docstrings blanked
//!    (`body_code`) contain the read as `l.<field>`, or the assignment
//!    `now self.<field> =`. So the audited functions (`linkGlobalDigest`,
//!    `linkPointeeDigest`, `linkReplay`, `linkDone`, `putRenamed`,
//!    `startModule`) are assumed to name each field they hold that way;
//!    a read through another name (a local alias, a helper) is not seen,
//!    and a mention in a comment or a literal does not count.
//! 2. Each kind of edit hits and misses the modules it should, gives the
//!    bytes a build without the cache gives, and passes
//!    `LSC_LINK_CACHE=verify`, which links every module again and compares.
//!    An earlier module that gains a duplicate `json.encode<T>` request
//!    changes the codecs' state every later module starts from, so every
//!    later module misses; an edit that leaves that state alone keeps them,
//!    and so does one that only moves lines. A line moved from the end of one file to the
//!    start of the next leaves the module's text as it was and moves the
//!    place a call there renders, so that module misses.
//! 3. Under verify a kept entry that differs fails the build and names the
//!    module; a damaged entry is a miss.
//! 4. `LSC_LINK_CACHE=off` links every module and neither looks up nor
//!    stores an executable; a value other than `off`, `verify` and `on` is
//!    refused.

#[path = "support/base64.rs"]
mod base64;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "support/cache_seal.rs"]
mod cache_seal;
#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/comments.rs"]
mod comments;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

fn source(path: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
}

/// The lines of the top-level item that starts with `header` in `text`,
/// masked text (`mask_code`, where a comment is blank), up to the next
/// non-blank line at the header's indent or left of it.
fn item<'a>(text: &'a str, header: &str) -> Vec<&'a str> {
    let mut lines = text.lines().skip_while(|line| !line.trim_start().starts_with(header));
    let first = lines.next().unwrap_or_else(|| panic!("no `{header}`"));
    let indent = first.len() - first.trim_start().len();
    let mut out = vec![first];
    out.extend(
        lines.take_while(|line| line.trim().is_empty() || line.len() - line.trim_start().len() > indent),
    );
    out
}

/// The fields of `struct <name>:` in `file`.
fn fields(file: &str, name: &str) -> Vec<String> {
    let fields = fields_of(&source(file), name);
    assert!(fields.len() >= 4, "found only {fields:?} in `struct {name}` ({file})");
    fields
}

/// The fields of `struct <name>:` in `text`, read on `mask_code`'s lines,
/// so a field's docstring or comment, or a literal, names no field.
fn fields_of(text: &str, name: &str) -> Vec<String> {
    let text = code_mask::mask_code(text);
    item(&text, &format!("struct {name}:"))
        .iter()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|rest| !rest.starts_with(' ') && !rest.starts_with("fn "))
        .map(|rest| rest.strip_prefix("mut ").unwrap_or(rest))
        .filter_map(|rest| rest.split_once(':').map(|(field, _)| field.to_string()))
        .filter(|field| {
            !field.is_empty()
                && field.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
        .collect()
}

/// The audit's `Linker.<field>: <class>` lines and the `Linker.<method>:`
/// lines of its `reach` list, after a `//` or `#` comment marker.
fn audit_lines<'a>(text: &'a str, key: &str) -> Vec<(&'a str, &'a str)> {
    text.lines().filter_map(|line| comments::directive(line, key).map(|rest| (line, rest))).collect()
}

/// An annotation line opens a declaration, so a comment block followed by
/// `@export(...)` and its `fn` ends the body above it, as `//` did on main.
#[test]
fn an_annotation_line_starts_a_declaration() {
    assert!(is_declaration("@export(\"x\")"));
    assert!(is_declaration("pub fn g():"));
    assert!(is_declaration("import lsc/json"));
    for form in [
        "gpu fn scale(i: uint32):",
        "pub gpu fn fill(i: uint32):",
        "error interface Failure:",
        "pub error interface Fail:",
        "unit chicken:",
        "scopes:",
        "describe \"the ledger\":",
        "it \"adds\":",
    ] {
        assert!(is_declaration(form), "{form}");
    }
    assert!(!is_declaration("  x = 1"));
    assert!(!is_declaration("items"));
    assert!(!is_declaration("ideas"));
    // Each of them ends the body above it.
    for form in
        ["gpu fn k(i: uint32):", "error interface E:", "unit u:", "scopes:", "describe \"d\":", "it \"i\":"]
    {
        assert_eq!(body(&format!("fn g():\n  1\n{form}\n  2\n"), "g("), "fn g():\n  1", "{form}");
        assert_eq!(body(&format!("fn g():\n  1\n# Docs.\n{form}\n  2\n"), "g("), "fn g():\n  1", "{form}");
    }
    // A column-0 `)` closing the parameters (the signature), and a comment
    // that leads on into the body, are the body's.
    assert_eq!(
        body("fn g(\n  a: int\n):\n  1\n# more\n  2\nfn h():\n", "g("),
        "fn g(\n  a: int\n):\n  1\n# more\n  2"
    );
}

/// A line at the body's indent or left of it that starts no known form
/// stops the test, naming the line, rather than extending the body.
#[test]
#[should_panic(expected = "starts no form is_declaration knows: \"mystery Thing:\"")]
fn an_unknown_top_level_form_fails_loudly() {
    body("fn g():\n  1\nmystery Thing:\n  l.read\n", "g(");
}

/// A multi-line string's lines are blank to `body` (`mask_code`), whatever
/// they hold at column 0: a `fn h():`, a `#` or a `'''` there neither ends
/// the body nor stops the test.
#[test]
fn a_multi_line_string_is_the_bodys_whatever_it_holds() {
    let text = "fn g():\n  s = \"\nfn h():\n# not a comment\n'''\n\"\n  l.read\nfn k():\n";
    assert_eq!(body(text, "g("), "fn g():\n  s = \"\nfn h():\n# not a comment\n'''\n\"\n  l.read");
}

/// A quoted default holding `//` or `#`, an
/// inline body and an empty `{}` body each end the signature on their own
/// line, so it never takes in the next function.
#[test]
fn a_signature_ends_at_its_own_colon_or_braces() {
    let text = "fn g(a: str = \"a//b\", b: str = \"a #b\"):\n  l.x\nfn h():\n  l.y\n";
    assert_eq!(body(text, "g("), "fn g(a: str = \"a//b\", b: str = \"a #b\"):\n  l.x");
    assert_eq!(body("fn g() -> int: 1\nfn h():\n  l.y\n", "g("), "fn g() -> int: 1");
    assert_eq!(body("fn g() {}\nfn h():\n  l.y\n", "g("), "fn g() {}");
    // `:` inside the parameters, the brackets or a generic bound is not the end.
    let text = "fn g<T: Equal>[fs.read](\n  a: Map<str, T>\n) -> List<T>:\n  l.x\nfn h():\n";
    assert_eq!(body(text, "g<"), "fn g<T: Equal>[fs.read](\n  a: Map<str, T>\n) -> List<T>:\n  l.x");
    // The `>` of `=>` and a comparison's `<` and `>` close nothing.
    let text = "fn g(f: Pick = x => x > 1, n: bool = 1 < 2):\n  l.x\nfn h():\n";
    assert_eq!(body(text, "g("), "fn g(f: Pick = x => x > 1, n: bool = 1 < 2):\n  l.x");
}

/// A docstring that leads to an unknown form stops the test naming that
/// form, not the docstring's prose.
#[test]
#[should_panic(expected = "starts no form is_declaration knows: \"mystery Thing:\"")]
fn a_docstring_before_an_unknown_form_names_the_form() {
    body("fn g():\n  1\n'''\nDocs: prose.\n'''\nmystery Thing:\n  2\n", "g(");
}

/// A column-0 `)` is the signature's only: after it, in the body, it is
/// no form.
#[test]
#[should_panic(expected = "starts no form is_declaration knows: \")\"")]
fn a_column_0_paren_in_the_body_fails_loudly() {
    body("fn g(\n  a: int\n):\n  1\n)\n  2\n", "g(");
}

/// A header or `):` with an end-of-line comment still ends the signature.
#[test]
fn a_signature_line_with_a_comment_ends_the_signature() {
    let text = "fn g(): # one\n  1\n)\nfn h():\n";
    let caught = std::panic::catch_unwind(|| body(text, "g("));
    assert!(caught.is_err(), "the `)` after `fn g(): # one` is in the body, not the signature");
    assert_eq!(
        body("fn g(\n  a: int\n): // closes\n  1\nfn h():\n", "g("),
        "fn g(\n  a: int\n): // closes\n  1"
    );
    assert_eq!(body("fn g(): # one\n  1\nfn h():\n", "g("), "fn g(): # one\n  1");
}

/// A signature that never ends with `:` does not swallow the next item:
/// its first line at the header's indent that is no `)` stops the test.
#[test]
#[should_panic(expected = "signature meets a line at its indent or left of it that is no `)`: \"fn h():\"")]
fn a_signature_meeting_an_item_fails_loudly() {
    body("fn g(\n  a: int\n) -> int\nfn h():\n  l.read\n", "g(");
}

/// A comment block or docstring at column 0 between body lines is the
/// body's, all its lines included; one after the last body line is not.
#[test]
fn a_docstring_inside_the_body_is_the_bodys() {
    let text = "fn g():\n  1\n'''\nprose: x\n'''\n# more\n  2\n# next\nfn h():\n";
    assert_eq!(body(text, "g("), "fn g():\n  1\n'''\nprose: x\n'''\n# more\n  2");
    // The audit reads `body_code`: the read in the comment is not there.
    let text = "fn g():\n  # l.ghost\n  s = \"l.ghost\"\n  l.real\nfn h():\n";
    let code = body_code(text, "g(");
    assert!(code.contains("l.real") && !code.contains("l.ghost"), "{code}");
}

/// A docstring line that quotes the header is not the function.
#[test]
fn body_skips_a_docstring_that_quotes_its_header() {
    let text = "'''\nfn g(): l.wrong\n'''\nfn g():\n  l.right\nfn h():\n";
    assert_eq!(body(text, "g("), "fn g():\n  l.right");
}

#[test]
fn the_readers_take_either_comment_marker_and_skip_docstrings() {
    for (comment, docstring) in
        [("//", "  // A field's comment: not one.\n"), ("#", "  '''\n  docs: not a field\n  '''\n")]
    {
        let text = format!(
            "{comment} audit Linker.a: G\n{comment} reach Linker.b: M\nstruct Linker:\n  a: int\n{docstring}  \
             b: int\n  {comment} c: no field\n  mut d: int\n  e: int\n{comment} after\nfn f():\n  pass\n"
        );
        assert_eq!(fields_of(&text, "Linker"), ["a", "b", "d", "e"], "{text}");
        assert_eq!(
            audit_lines(&text, " audit "),
            [(format!("{comment} audit Linker.a: G").as_str(), "Linker.a: G")]
        );
        assert_eq!(audit_lines(&text, " reach Linker.").len(), 1);
        assert_eq!(body(&format!("fn g():\n  1\n{comment} next\nfn h():\n"), "g("), "fn g():\n  1");
    }
    assert_eq!(body("fn g():\n  1\n'''\nDocs.\n'''\nfn h():\n", "g("), "fn g():\n  1");
    assert_eq!(body("fn g():\n  1\n\n# audit Linker.a: G\n", "g("), "fn g():\n  1");
    assert_eq!(body("fn g():\n  1\n'''Docs.'''\npub fn h():\n", "g("), "fn g():\n  1");
    // Methods end at the next method's comment, at their own indent.
    let text = "struct S:\n  fn a():\n    1\n  // b's comment\n  fn b():\n    2\n";
    assert_eq!(body(text, "a("), "  fn a():\n    1");
}

/// How the audit may classify a field (link_cache.lsc, at its end).
const CLASSES: [&str; 10] = ["G", "P", "M", "kept", "refused", "scratch", "after", "fix", "cache", "C"];

/// The source lines of `fn <name>` in `text`, at any indent: its signature
/// and body. It reads `code_mask::mask_code(text)`, so a
/// string literal (of any form, over any lines), a comment, a `###` block
/// or a `'''` docstring is blank to it, and their text can neither end the
/// function nor be taken for its header; a literal or docstring it can't
/// read stops the test (`mask_code`). On the masked lines:
/// - the header is the first line starting `fn <name>`;
/// - the signature runs to the first `:` or `{` outside `(...)`, `[...]`
///   and `<...>`, counted from the header (so `fn g() -> int: 1` and
///   `fn g() {}` end it on their own line, and `):` may close it at
///   column 0); each signature line after the header at the header's
///   indent or left of it must start with `)`, or the test stops naming it;
/// - the body is every later line deeper than the header, and blank
///   (masked) lines between them; it ends at the first non-blank line at
///   the header's indent or left of it that `is_declaration` knows, or at
///   the end of the text; any other non-blank line there stops the test
///   naming it.
///
/// It returns the source's own lines (comments included) from the header to
/// the last non-blank masked line, so a comment block or docstring just
/// before the next item is not the body's.
fn body(text: &str, name: &str) -> String {
    let (from, to, _) = body_span(text, name);
    text.lines().collect::<Vec<_>>()[from..=to].join("\n")
}

/// `body`'s lines as `mask_code` reads them: code alone, with literals,
/// comments and docstrings blank. The audit checks reads in this, so a
/// field named only in a comment or a literal is not held.
fn body_code(text: &str, name: &str) -> String {
    let (from, to, masked) = body_span(text, name);
    masked.lines().collect::<Vec<_>>()[from..=to].join("\n")
}

/// The first and last line index of `body`'s lines, and `text` as
/// `mask_code` gives it.
fn body_span(text: &str, name: &str) -> (usize, usize, String) {
    let header = format!("fn {name}");
    let masked = code_mask::mask_code(text);
    let code: Vec<&str> = masked.lines().collect();
    let source: Vec<&str> = text.lines().collect();
    assert_eq!(code.len(), source.len(), "mask_code keeps every line");
    let at_header = code
        .iter()
        .position(|line| line.trim_start().starts_with(&header))
        .unwrap_or_else(|| panic!("no `{header}`"));
    let indent = code[at_header].len() - code[at_header].trim_start().len();
    let at_indent = |line: &str| !line.trim().is_empty() && line.len() - line.trim_start().len() <= indent;
    // The signature: to the line holding its first `:` or `{` at depth 0,
    // counting `(`/`[` and, apart from them, a generic's `<...>`: a `<`
    // right after a name opens one, and a `>` closes one only while one is
    // open and it is not the `>` of `->` or `=>`, so a comparison's `<` or
    // `>` in a default value counts for nothing.
    let mut depth = 0i32;
    let mut angles = 0i32;
    let mut n = at_header;
    'signature: loop {
        let line = *code.get(n).unwrap_or_else(|| {
            panic!("`fn {name}`'s signature has no `:` or `{{` before the end of the text")
        });
        assert!(
            n == at_header || !at_indent(line) || line.trim_start().starts_with(')'),
            "`fn {name}`'s signature meets a line at its indent or left of it that is no `)`: {:?}",
            source[n]
        );
        let bytes = line.as_bytes();
        for (at, &b) in bytes.iter().enumerate() {
            let after_name = at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
            let arrow = at > 0 && (bytes[at - 1] == b'-' || bytes[at - 1] == b'=');
            match b {
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b'<' if after_name => angles += 1,
                b'>' if angles > 0 && !arrow => angles -= 1,
                b':' | b'{' if depth == 0 && angles == 0 => break 'signature,
                _ => {}
            }
            assert!(depth >= 0, "`fn {name}`'s signature closes more than it opens: {:?}", source[n]);
        }
        n += 1;
    }
    // The body.
    let mut last = n;
    for (m, line) in code.iter().enumerate().skip(n + 1) {
        if line.trim().is_empty() {
            continue;
        }
        if at_indent(line) {
            if is_declaration(line.trim_start()) {
                break;
            }
            panic!(
                "`fn {name}`'s body meets a line at its indent or left of it that starts no form \
                 is_declaration knows: {:?}. Add the form to is_declaration if the language has it",
                source[m]
            );
        }
        last = m;
    }
    (at_header, last, masked)
}

/// Whether `line`, trimmed, starts a top-level form: a declaration, an
/// annotation, an import or a test block. `body` reads masked lines
/// (`mask_code`: literals, comments and docstrings blank) and ends at the
/// first non-blank one at its indent or left of it that starts such a
/// form; any other non-blank line there stops the test naming the line, so
/// a form missing here fails loudly rather than ending or extending a body
/// silently. A multi-line literal's lines are blank to it, whatever they
/// hold. Grow this list with the language, and tests/lsc_doc.rs's
/// `declarations_spelled`, which names the declaration forms `lsc doc`
/// quotes, with it.
fn is_declaration(line: &str) -> bool {
    // An annotation line, as `@export(...)`, opens the declaration below it.
    if line.starts_with('@') {
        return true;
    }
    let line = line.strip_prefix("pub ").unwrap_or(line);
    [
        "fn ",
        "gpu fn ",
        "struct ",
        "error struct ",
        "error interface ",
        "enum ",
        "type ",
        "interface ",
        "impl ",
        "const ",
        "import ",
        "service ",
        "unit ",
        "scopes:",
        // A test file's top-level blocks.
        "describe ",
        "describe(",
        "it ",
        "it(",
    ]
    .iter()
    .any(|start| line.starts_with(start))
}

#[test]
fn each_linker_field_has_an_audit_line_held_where_it_says() {
    let cache = source("compiler/lsc/link_cache.lsc");
    let modules = source("compiler/lsc/modules.lsc");
    let mut lines: Vec<(String, String)> = Vec::new();
    for (line, rest) in audit_lines(&cache, " audit ") {
        let (name, class) =
            rest.split_once(": ").unwrap_or_else(|| panic!("an audit line with no class: {line}"));
        let field =
            name.strip_prefix("Linker.").unwrap_or_else(|| panic!("an audit line not of Linker: {line}"));
        let class = class.split(" (").next().unwrap().trim().to_string();
        assert!(CLASSES.contains(&class.as_str()), "`{line}`: the class is one of {CLASSES:?}");
        lines.push((field.to_string(), class));
    }
    let linker = fields("compiler/lsc/modules.lsc", "Linker");
    let mut missing = Vec::new();
    let mut twice = Vec::new();
    for field in &linker {
        match lines.iter().filter(|(f, _)| f == field).count() {
            0 => missing.push(field.clone()),
            1 => {}
            _ => twice.push(field.clone()),
        }
    }
    assert!(
        missing.is_empty(),
        "Linker's {missing:?} have no audit line (`// audit Linker.<field>: <class>`, or after `#`) at the \
         end of compiler/lsc/link_cache.lsc. A module's \
         link may read them, and the link cache keeps a module's link by a key of what it reads: say how \
         the cache holds each one (G, P, M, kept, refused, scratch, after, fix, cache), and put it there. \
         Where unsure, G"
    );
    assert!(twice.is_empty(), "{twice:?} have more than one audit line");
    let gone: Vec<&String> = lines.iter().map(|(f, _)| f).filter(|f| !linker.contains(f)).collect();
    assert!(gone.is_empty(), "the audit lists {gone:?}, which are no field of Linker");

    let global = body_code(&cache, "linkGlobalDigest(");
    let pointees = body_code(&cache, "linkPointeeDigest(");
    let replay = body_code(&cache, "linkReplay(");
    let done = body_code(&cache, "linkDone(");
    let put_renamed = body_code(&modules, "putRenamed(");
    let start = body_code(&modules, "startModule(");
    let scratch = fields("compiler/lsc/link_cache.lsc", "LinkScratch");
    let mut wrong = Vec::new();
    for (field, class) in &lines {
        let read = format!("l.{field}");
        let held = match class.as_str() {
            "G" => global.contains(&read),
            "P" => pointees.contains(&read),
            "kept" => {
                replay.contains(&read)
                    || (replay.contains("l.putRenamed(")
                        && put_renamed.contains(&format!("now self.{field} =")))
            }
            "refused" => done.contains(&read),
            "scratch" => scratch.contains(field) || start.contains(&format!("now self.{field} =")),
            _ => true,
        };
        if !held {
            wrong.push(format!("{field}: {class}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "the audit says {wrong:?}, but link_cache.lsc does not hold them so: a G field goes in \
         `linkGlobalDigest`, a P one in `linkPointeeDigest`, a kept one in `linkReplay`, a refused one \
         in `linkDone`, and a scratch one in `LinkScratch` unless `startModule` resets it"
    );

    // Each `reach` line names a method of `Linker`.
    let mut reaches = 0;
    for (line, rest) in audit_lines(&cache, " reach Linker.") {
        let (method, _) =
            rest.split_once(':').unwrap_or_else(|| panic!("a reach line with no class: {line}"));
        assert!(modules.contains(&format!("  fn {method}(")), "`{line}` names no method of Linker");
        reaches += 1;
    }
    assert!(reaches >= 4, "the audit lists each read of another module's node");
}

/// A fresh directory for one test's files.
fn scratch_dir(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-link-cache")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `command` printed and how it ended, tried again where a copy of
/// lsc another test thread just wrote is busy (ETXTBSY).
fn output_of(command: &mut Command) -> Output {
    for _ in 0..100 {
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            other => {
                let output = other.unwrap();
                shared_lsc::cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
        }
    }
    command.checked_output()
}

/// lsc run in `directory` with `args`, its caches in `directory/cache`,
/// the cache's log on, and `vars` set.
fn build_with(directory: &Path, args: &[&str], vars: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc_bound());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_LINK_CACHE")
        .env_remove("LSC_LINK_CODECS")
        .env_remove("LSC_LINK_ROUTES_KEPT")
        .env_remove("LSC_LINK_JOIN_REUSE");
    for (name, value) in vars {
        command.env(name, value);
    }
    output_of(command.args(args))
}

/// The bytes a build gives and its output.
fn outcome(directory: &Path, vars: &[(&str, &str)]) -> (Vec<u8>, Output) {
    let output = build_with(directory, &["build", "main.lsc", "-o", "out"], vars);
    assert!(output.status.success(), "the build ({vars:?}) failed: {}", text(&output.stderr));
    (std::fs::read(directory.join("out")).unwrap(), output)
}

/// What the link cache said of each module, in the modules' order: its
/// name and whether it hit. A miss line may end with the reason the module
/// is not kept (` (not kept: route-touched)`, under `LSC_LINK_ROUTES_KEPT=off`);
/// it is not part of the name.
fn modules_said(output: &Output) -> Vec<(String, bool)> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: link cache "))
        .filter_map(|rest| {
            if let Some(name) = rest.strip_prefix("hit ") {
                Some((name.to_string(), true))
            } else {
                rest.strip_prefix("miss ").map(|name| {
                    (name.strip_suffix(" (not kept: route-touched)").unwrap_or(name).to_string(), false)
                })
            }
        })
        .collect()
}

/// The place of the module whose name ends with `name` in `said`.
fn place(said: &[(String, bool)], name: &str) -> usize {
    said.iter()
        .position(|(n, _)| n == name || n.ends_with(&format!("/{name}")))
        .unwrap_or_else(|| panic!("no module {name} in {said:?}"))
}

/// The link cache's entries in `directory/cache` (`linkCacheVersion`).
fn link_entries(directory: &Path) -> Vec<PathBuf> {
    let dir = directory.join("cache/lsc/build");
    let Ok(listed) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .filter(|path| {
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            text(&meta).lines().next() == Some("lsc2-link-cache 1")
        })
        .collect();
    out.sort();
    out
}

const MAIN: &str = "import early
import late

fn main[log]():
  log(early.greet())
  log(late.show())
";

const SHAPES: &str = "pub struct Point:
  x: int
  y: int = 2

pub fn describe(p: Point) -> str:
  helperOnly(p)

fn helperOnly(p: Point) -> str:
  f'${p.x},${p.y}'

pub fn scaled(n: int in 0..1000, by: int in 0..1000 = 3) -> int:
  n * by
";

const EARLY: &str = "import lsc/json
import shapes

pub fn greet() -> str:
  r = json.encode<shapes.Point>(shapes.Point(x: 1))
  if r is str: return r
  \"failed\"
";

const LATE: &str = "import lsc/json
import shapes

pub fn show() -> str:
  p = shapes.Point(x: 5)
  r = json.encode<shapes.Point>(p)
  if r is str: return r + shapes.describe(p)
  \"late\"
";

/// The program: the root, `early` and `late`, each of which encodes a
/// `shapes.Point`, and `shapes`, whose `Point` has a field default and
/// whose `scaled` a parameter's default.
fn program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), MAIN).unwrap();
    for (name, body) in [("shapes", SHAPES), ("early", EARLY), ("late", LATE)] {
        std::fs::create_dir_all(directory.join(name)).unwrap();
        std::fs::write(directory.join(format!("{name}/{name}.lsc")), body).unwrap();
    }
}

/// `old` in `file`, found exactly once, becomes `new`.
fn edit(directory: &Path, file: &str, old: &str, new: &str) {
    let path = directory.join(file);
    let was = std::fs::read_to_string(&path).unwrap();
    assert_eq!(was.matches(old).count(), 1, "`{old}` in {file}");
    std::fs::write(&path, was.replace(old, new)).unwrap();
}

/// `early`'s `greet` as a chain of 600 statements, which takes its node
/// slot past 2048 and so moves every later module's ids.
fn chain() -> String {
    let mut out = String::from("  s0 = \"a\"\n");
    for i in 1..600 {
        out.push_str(&format!("  s{i} = s{} + \".\"\n", i - 1));
    }
    out.push_str("  if s599 == \"\": return s599\n");
    out
}

/// Which modules an edit misses: those it edits alone, every module from
/// the one it edits on, or every module (G changed).
#[derive(Clone, Copy, Debug)]
enum Misses {
    Only(&'static str),
    From(&'static str),
    All,
}

/// An edit: its name, the file, the text it replaces, what replaces it,
/// and the modules it misses.
fn edits() -> Vec<(&'static str, &'static str, &'static str, String, Misses)> {
    vec![
        ("string", "early/early.lsc", "\"failed\"", "\"failed!\"".to_string(), Misses::Only("early")),
        (
            // After `late`'s `json.encode`, whose arena nodes hold their
            // lines: a statement before it would move them, and so the
            // codec state of every module after `late`.
            "statement",
            "late/late.lsc",
            "  r = json.encode<shapes.Point>(p)\n",
            "  r = json.encode<shapes.Point>(p)\n  q = 1\n  if q > 2: return \"q\"\n".to_string(),
            Misses::Only("late"),
        ),
        // A request of a type `early` asks for already, in the same body,
        // so no declaration changes: the codecs' arena grows (`adoptType`)
        // though the requests do not, so every later module starts from
        // another codec state, and misses, while the root, before it,
        // hits (an earlier regression). "string" above is the edit
        // that leaves that state alone, where the later modules hit.
        (
            "duplicate codec request",
            "early/early.lsc",
            "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n",
            "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n  again = json.encode<shapes.Point>(shapes.Point(x: 3))\n  if again is str: return again\n"
                .to_string(),
            Misses::From("early"),
        ),
        // A call that leaves out a parameter's default appends its copy
        // (`leftOutArg`), so every later module's appended nodes move.
        (
            "appended",
            "early/early.lsc",
            "  \"failed\"\n",
            "  f'failed ${shapes.scaled(2)}'\n".to_string(),
            Misses::From("early"),
        ),
        // Lines above `early`'s `json.encode`, which move its places, its
        // codec arena nodes' and its request's among them: no module's
        // link reads another's places, so G and C hold none, and `early`
        // alone misses.
        (
            "comment lines",
            "early/early.lsc",
            "pub fn greet",
            "// a note\n// and another\npub fn greet".to_string(),
            Misses::Only("early"),
        ),
        // Past a multiple of 2048 nodes, `early`'s slot moves every later
        // module and the program's node count, which G holds.
        ("past 2048 nodes", "early/early.lsc", "  \"failed\"\n", chain() + "  \"failed\"\n", Misses::All),
    ]
}

#[test]
fn each_edit_hits_what_it_should_and_verify_passes() {
    for (name, file, old, new, misses) in edits() {
        let directory = scratch_dir(&format!("edit-{}", name.replace(' ', "-")));
        program(&directory);
        let (_, cold) = outcome(&directory, &[]);
        let cold_said = modules_said(&cold);
        assert!(cold_said.iter().all(|(_, hit)| !hit), "{name}: a cold build hit: {cold_said:?}");
        assert!(!link_entries(&directory).is_empty(), "{name}: a cold build kept no link");
        edit(&directory, file, old, &new);
        let (kept, warm) = outcome(&directory, &[]);
        let said = modules_said(&warm);
        let (from, only) = match misses {
            Misses::Only(module) => (place(&said, module), true),
            Misses::From(module) => (place(&said, module), false),
            Misses::All => (0, false),
        };
        for (at, (module, hit)) in said.iter().enumerate() {
            let should_miss = if only { at == from } else { at >= from };
            assert_eq!(!hit, should_miss, "{name}: {module} ({said:?}): {}", text(&warm.stderr));
        }
        let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
        assert!(kept == fresh, "{name}: the link cache gave other bytes");
        let (verified, verify) = outcome(&directory, &[("LSC_LINK_CACHE", "verify")]);
        assert!(verified == fresh, "{name}: verify gave other bytes");
        let err = text(&verify.stderr);
        assert!(
            err.lines().any(|line| line == "lsc build: cache lookup skipped: LSC_LINK_CACHE=verify"),
            "{name}: {err}"
        );
        assert!(
            err.lines().any(|line| line == "lsc build: not stored: LSC_LINK_CACHE=verify"),
            "{name}: {err}"
        );
        let kept_count = said.len();
        assert!(
            err.lines()
                .any(|line| line == format!("lsc build: link cache verify: {kept_count} kept modules match")),
            "{name}: {err}"
        );
    }
}

/// A `json.codec<T>()` call's request
/// is stored with its `value` mark: `early` asks for a codec, an edit
/// to `late` alone misses `late`, `early` replays its kept entry, and the
/// build is a fresh build's bytes, under verify too.
#[test]
fn a_kept_codec_value_request_replays() {
    let directory = scratch_dir("codec-value");
    program(&directory);
    edit(
        &directory,
        "early/early.lsc",
        "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n",
        "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n  c = json.codec<shapes.Point>()\n  again = c.encode(shapes.Point(x: 3))\n  if again is str: return again\n",
    );
    let (_, cold) = outcome(&directory, &[]);
    assert!(modules_said(&cold).iter().all(|(_, hit)| !hit), "a cold build hit");
    edit(&directory, "late/late.lsc", "\"late\"", "\"late!\"");
    let (kept, warm) = outcome(&directory, &[]);
    let said = modules_said(&warm);
    let late = place(&said, "late");
    for (at, (module, hit)) in said.iter().enumerate() {
        assert_eq!(!hit, at == late, "{module} ({said:?}): {}", text(&warm.stderr));
    }
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "the link cache gave other bytes");
    let (verified, _) = outcome(&directory, &[("LSC_LINK_CACHE", "verify")]);
    assert!(verified == fresh, "verify gave other bytes");
}

/// A module's text is its files' texts joined, and a link renders a call's
/// place by its own file (`callerArg`, `callerPlace`): `there` passes its
/// own `file:line` to `place`, which calls `callerLocation()`. Moving
/// `there`'s line from the end of `a.lsc` to the start of `b.lsc` leaves
/// the joined text as it was, so the key holds each file's start too
/// (`linkPrekey`): `spot` misses, and the bytes are a fresh build's, with
/// `there`'s new place.
#[test]
fn a_line_moved_to_the_next_file_misses_its_module() {
    let directory = scratch_dir("file-boundary");
    std::fs::write(directory.join("main.lsc"), "import spot\n\nfn main[log]():\n  log(spot.there())\n")
        .unwrap();
    std::fs::create_dir_all(directory.join("spot")).unwrap();
    let moved = "pub fn there() -> str: place()\n";
    std::fs::write(
        directory.join("spot/a.lsc"),
        format!("pub fn place() -> str:\n  callerLocation()\n\n{moved}"),
    )
    .unwrap();
    std::fs::write(directory.join("spot/b.lsc"), "pub fn other() -> str:\n  \"b\"\n").unwrap();
    let (before, cold) = outcome(&directory, &[]);
    let cold_said = modules_said(&cold);
    assert!(cold_said.iter().all(|(_, hit)| !hit), "a cold build hit: {cold_said:?}");
    edit(&directory, "spot/a.lsc", moved, "");
    edit(&directory, "spot/b.lsc", "pub fn other", &format!("{moved}pub fn other"));
    let (kept, warm) = outcome(&directory, &[]);
    let said = modules_said(&warm);
    assert!(!said[place(&said, "spot")].1, "spot hit: {said:?}: {}", text(&warm.stderr));
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(before != fresh, "the move changed no place, so this tests nothing");
    assert!(kept == fresh, "the link cache gave other bytes");
    let (verified, _) = outcome(&directory, &[("LSC_LINK_CACHE", "verify")]);
    assert!(verified == fresh, "verify gave other bytes");
}

/// A folder dependency given by an absolute path (`--dep spot=/abs/spot`)
/// whose `there` passes its own place to `callerLocation()`: a build names
/// it `spot/a.lsc:4`, never the host path (modules.lsc, `callerFiles`), and `--absolute-source-paths` names
/// it by that path. The link cache keys the flag apart for the dependency's module
/// (link_cache.lsc, `linkReadingFor`): a flagged build never takes the
/// plain build's link, nor the other way round. Each build's program
/// prints its own kind of place.
#[test]
fn an_absolute_dep_s_caller_location_is_its_name_and_the_flag_is_keyed_apart() {
    let directory = scratch_dir("absolute-dep-place");
    let spot = directory.join("elsewhere").join("spot");
    std::fs::create_dir_all(&spot).unwrap();
    std::fs::write(directory.join("main.lsc"), "import spot\n\nfn main[log]():\n  log(spot.there())\n")
        .unwrap();
    std::fs::write(
        spot.join("a.lsc"),
        "pub fn place() -> str:\n  callerLocation()\n\npub fn there() -> str: place()\n",
    )
    .unwrap();
    let dep = format!("spot={}", spot.display());
    let said = |absolute: bool| {
        let mut args = vec!["build", "main.lsc", "--dep", dep.as_str(), "-o", "out"];
        if absolute {
            args.push("--absolute-source-paths");
        }
        // The caches on: the build cache keys the two apart by their names
        // (`keyBytesRooted`), so each build's link reads the link cache.
        let output = build_with(&directory, &args, &[]);
        assert!(output.status.success(), "the build (absolute: {absolute}) failed: {}", text(&output.stderr));
        let run = Command::new(directory.join("out")).checked_output();
        (text(&run.stdout).trim().to_string(), modules_said(&output))
    };
    let host = format!("{}:4", spot.join("a.lsc").display());
    let (plain, _) = said(false);
    assert_eq!(plain, "spot/a.lsc:4");
    let (flagged, links) = said(true);
    assert!(!links.is_empty(), "the flagged build read no link cache, so this tests nothing");
    assert_eq!(flagged, host, "the flagged build took the plain build's link: {links:?}");
    std::fs::remove_dir_all(directory.join("cache/lsc/build")).ok();
    let (flagged_first, _) = said(true);
    assert_eq!(flagged_first, host);
    std::fs::remove_file(directory.join("out")).unwrap();
    let (plain_after, links) = said(false);
    assert_eq!(plain_after, "spot/a.lsc:4", "the plain build took the flagged build's link: {links:?}");
}

/// A local named `hash` that a method is read from (`hash.lower()`) loads
/// the library's hidden `hash` module, which no name reaches, so the program links again without it
/// (modules.lsc, `unreachedLibrary`). That second link keys every module
/// by its nodes and keeps its own entries: an edit to `late` misses `late`
/// alone, the bytes are a fresh build's, and verify passes.
#[test]
fn the_link_again_without_an_unreached_library_module_keeps_its_own_entries() {
    let directory = scratch_dir("relink");
    program(&directory);
    edit(&directory, "early/early.lsc", "  \"failed\"\n", "  hash = \"u\"\n  hash.lower() + \"failed\"\n");
    let (_, cold) = outcome(&directory, &[]);
    let err = text(&cold.stderr);
    assert!(err.contains("linked again without an unreached library module"), "{err}");
    let cold_said = modules_said(&cold);
    assert!(!cold_said.is_empty() && cold_said.iter().all(|(_, hit)| !hit), "{cold_said:?}");
    edit(&directory, "late/late.lsc", "\"late\"", "\"later\"");
    let (kept, warm) = outcome(&directory, &[]);
    let err = text(&warm.stderr);
    assert!(err.contains("linked again without an unreached library module"), "{err}");
    let said = modules_said(&warm);
    for (module, hit) in &said {
        let should_miss = module == "late" || module.ends_with("/late");
        assert_eq!(!hit, should_miss, "{module}: {said:?}: {err}");
    }
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "the link again gave other bytes from the cache");
    let (verified, verify) = outcome(&directory, &[("LSC_LINK_CACHE", "verify")]);
    assert!(verified == fresh, "verify gave other bytes");
    let err = text(&verify.stderr);
    assert!(
        err.lines()
            .any(|line| line == format!("lsc build: link cache verify: {} kept modules match", said.len())),
        "{err}"
    );
}

/// A one-file program whose only `uuid` is a local read bare loads no
/// library module, so it builds without a link at all (build.lsc's
/// `buildLoaded`), lowering its one module (`(instances)` in the cache's
/// log). Under `LSC_LIBRARY_SCAN=bare`, the kill switch, the local loads
/// the `uuid` module as before, so the program takes the linked route
/// (`(root)`). Both run alike.
#[test]
fn a_one_file_program_with_a_bare_library_name_needs_no_link() {
    let directory = scratch_dir("bare-library-name-one-file");
    std::fs::write(directory.join("main.lsc"), "fn main[log]():\n  uuid = \"u\"\n  log(uuid + \"x\")\n")
        .unwrap();
    for (vars, linked) in [(&[][..], false), (&[("LSC_LIBRARY_SCAN", "bare")][..], true)] {
        std::fs::remove_dir_all(directory.join("cache")).ok();
        let built = build_with(&directory, &["build", "main.lsc", "-o", "out"], vars);
        let err = text(&built.stderr);
        assert!(built.status.success(), "{vars:?}: {err}");
        // The linked route lowers the root module, `(root)`; the path with
        // no link lowers the program's one, `(instances)`.
        assert_eq!(err.contains("lowering cache miss (root)"), linked, "{vars:?}: {err}");
        assert_eq!(err.contains("lowering cache miss (instances)"), !linked, "{vars:?}: {err}");
        let ran = output_of(&mut Command::new(directory.join("out")));
        assert_eq!(text(&ran.stdout), "ux\n", "{vars:?}");
    }
}

/// A local named `uuid` that no member is read from (`uuid + "failed"`)
/// names no library namespace (modules.lsc, `namespaceReceiver`), so the
/// build loads no `uuid` module and links once: no second link without an
/// unreached library module, and the bytes are a fresh build's and those
/// of `LSC_LIBRARY_SCAN=bare`, which links twice as before.
#[test]
fn a_local_of_a_library_name_read_bare_links_once() {
    let directory = scratch_dir("bare-library-name");
    program(&directory);
    edit(&directory, "early/early.lsc", "  \"failed\"\n", "  uuid = \"u\"\n  uuid + \"failed\"\n");
    let (kept, cold) = outcome(&directory, &[]);
    let err = text(&cold.stderr);
    assert!(cold.status.success(), "{err}");
    assert!(!err.contains("linked again"), "{err}");
    assert!(err.contains("link cache"), "the build wrote no link cache line, so this tests nothing: {err}");
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "the build gave other bytes than a fresh one");
    // `LSC_LIBRARY_SCAN=bare`, the kill switch, after an edit (so the build
    // is not the cache's whole hit): the bare name loads the module again,
    // the link leaves it out in a second link, and the bytes are a fresh
    // build's.
    edit(&directory, "late/late.lsc", "\"late\"", "\"later\"");
    let (bare, again) = outcome(&directory, &[("LSC_LIBRARY_SCAN", "bare")]);
    let err = text(&again.stderr);
    assert!(err.contains("linked again without an unreached library module"), "{err}");
    let (fresh_after, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bare == fresh_after, "LSC_LIBRARY_SCAN=bare gave other bytes");
}

/// `bytes` as the entry at `path`, with its meta file naming the new file
/// (cache.lsc, `programIdentity`) and sealed again (`cacheSealedWrite`), so
/// only decoding or verify can tell.
fn rewrite_entry(path: &Path, bytes: &[u8]) {
    use std::os::unix::fs::MetadataExt;
    std::fs::write(path, bytes).unwrap();
    let info = std::fs::metadata(path).unwrap();
    let identity = format!(
        "{} {} {} {}",
        info.len(),
        info.ino(),
        info.mtime() as i128 * 1_000_000_000 + info.mtime_nsec() as i128,
        info.ctime() as i128 * 1_000_000_000 + info.ctime_nsec() as i128
    );
    let meta = path.with_extension("meta");
    let was = std::fs::read_to_string(&meta).unwrap();
    let mut lines: Vec<&str> = was.splitn(3, '\n').collect();
    assert!(lines.len() == 3, "a meta file of three parts: {was:?}");
    lines[1] = &identity;
    std::fs::write(&meta, lines.join("\n")).unwrap();
    cache_seal::reseal_meta(&meta);
}

#[test]
fn verify_names_a_kept_module_that_differs() {
    let directory = scratch_dir("verify");
    program(&directory);
    outcome(&directory, &[]);
    // shapes' entry alone holds `helperOnly`'s linked name: one letter of
    // it changed is an entry that reads back whole and replays another
    // link.
    let shapes: Vec<PathBuf> = link_entries(&directory)
        .into_iter()
        .filter(|path| std::fs::read(path).unwrap().windows(18).any(|w| w == b"shapes::helperOnly"))
        .collect();
    assert_eq!(shapes.len(), 1, "one entry holds `shapes::helperOnly`");
    let mut bytes = std::fs::read(&shapes[0]).unwrap();
    let at = bytes.windows(18).position(|w| w == b"shapes::helperOnly").unwrap();
    bytes[at + 8] = b'j';
    rewrite_entry(&shapes[0], &bytes);
    let verify = build_with(&directory, &["build", "main.lsc", "-o", "out"], &[("LSC_LINK_CACHE", "verify")]);
    let err = text(&verify.stderr);
    assert!(!verify.status.success(), "verify passed a kept module that differs: {err}");
    assert!(err.contains("the module `shapes`"), "{err}");
    // A damaged entry is a miss, never an error: the edit is in `late`, so
    // shapes' damaged entry and `late` miss.
    rewrite_entry(&shapes[0], &bytes[..bytes.len() / 2]);
    edit(&directory, "late/late.lsc", "\"late\"", "\"later\"");
    let (kept, said) = outcome(&directory, &[]);
    let said = modules_said(&said);
    for (module, hit) in &said {
        let should_miss = module == "shapes" || module == "late";
        assert_eq!(!hit, should_miss, "{module}: {said:?}");
    }
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "a damaged entry gave other bytes");
}

#[test]
fn off_links_every_module_and_keeps_no_executable() {
    let directory = scratch_dir("off");
    program(&directory);
    let off = [("LSC_LINK_CACHE", "off")];
    let (bytes, first) = outcome(&directory, &off);
    let err = text(&first.stderr);
    assert!(err.lines().any(|line| line == "lsc build: cache lookup skipped: LSC_LINK_CACHE=off"), "{err}");
    assert!(err.lines().any(|line| line == "lsc build: not stored: LSC_LINK_CACHE=off"), "{err}");
    // No module's link cache line; the codecs' says why they were linked.
    for line in err.lines().filter(|line| line.starts_with("lsc build: link cache ")) {
        assert_eq!(line, "lsc build: link cache codecs: linked (link cache off)", "{err}");
    }
    assert!(link_entries(&directory).is_empty());
    outcome(&directory, &[]);
    let (again, second) = outcome(&directory, &off);
    assert!(!text(&second.stderr).lines().any(|line| line == "lsc build: cache hit"));
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh && again == fresh, "LSC_LINK_CACHE=off gave other bytes");
}

#[test]
fn an_unknown_mode_is_refused() {
    let directory = scratch_dir("modes");
    program(&directory);
    for vars in
        [&[("LSC_LINK_CACHE", "verfy")][..], &[("LSC_LINK_CACHE", "verfy"), ("LSC_BUILD_CACHE", "off")][..]]
    {
        let output = build_with(&directory, &["build", "main.lsc", "-o", "out"], vars);
        let err = text(&output.stderr);
        assert!(!output.status.success(), "{vars:?}: {err}");
        assert!(err.contains("LSC_LINK_CACHE=verfy is not a mode"), "{vars:?}: {err}");
    }
    assert!(link_entries(&directory).is_empty());
}

/// A `decode` with
/// `warnings:` and a `json.fields<T>()` call are stored with their
/// requests' `warnings` and `fields` marks: `early` makes both, an edit to
/// `late` alone misses `late`, `early` replays its kept entry, and the
/// build is a fresh build's bytes, under verify too.
#[test]
fn a_kept_warnings_and_fields_request_replays() {
    let directory = scratch_dir("codec-fields");
    program(&directory);
    edit(
        &directory,
        "early/early.lsc",
        "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n",
        "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n  listed = json.fields<shapes.Point>()\n  mut dropped: List<json.Problem> = []\n  got = json.decode<shapes.Point>(\"{\\\"x\\\":4}\", warnings: mut dropped)\n  if got is shapes.Point and listed.length() == 2 and dropped.length() == 0: return f'${got.x} ${listed.length()}'\n",
    );
    let (_, cold) = outcome(&directory, &[]);
    assert!(modules_said(&cold).iter().all(|(_, hit)| !hit), "a cold build hit");
    edit(&directory, "late/late.lsc", "\"late\"", "\"late!\"");
    let (kept, warm) = outcome(&directory, &[]);
    let said = modules_said(&warm);
    let late = place(&said, "late");
    for (at, (module, hit)) in said.iter().enumerate() {
        assert_eq!(!hit, at == late, "{module} ({said:?}): {}", text(&warm.stderr));
    }
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "the link cache gave other bytes");
    let (verified, _) = outcome(&directory, &[("LSC_LINK_CACHE", "verify")]);
    assert!(verified == fresh, "verify gave other bytes");
}

/// A `json.schema<T>(...)` call is stored with its request's `schema`
/// mode and the call's labels cleared: `early` makes one, an edit to
/// `late` alone misses `late`, `early` replays its kept entry, and the
/// build is a fresh build's bytes, under verify too. A `///` comment added
/// to the struct, which the schema writes as a `description`, gives a
/// fresh build's bytes too.
#[test]
fn a_kept_schema_request_replays() {
    let directory = scratch_dir("codec-schema");
    program(&directory);
    edit(
        &directory,
        "early/early.lsc",
        "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n",
        "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n  s = json.schema<shapes.Point>(strict: openai)\n  if s.text() == \"\": return \"none\"\n",
    );
    let (_, cold) = outcome(&directory, &[]);
    assert!(modules_said(&cold).iter().all(|(_, hit)| !hit), "a cold build hit");
    edit(&directory, "late/late.lsc", "\"late\"", "\"late!\"");
    let (kept, warm) = outcome(&directory, &[]);
    let said = modules_said(&warm);
    let late = place(&said, "late");
    for (at, (module, hit)) in said.iter().enumerate() {
        assert_eq!(!hit, at == late, "{module} ({said:?}): {}", text(&warm.stderr));
    }
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "the link cache gave other bytes");
    let (verified, _) = outcome(&directory, &[("LSC_LINK_CACHE", "verify")]);
    assert!(verified == fresh, "verify gave other bytes");
    edit(&directory, "shapes/shapes.lsc", "  x: int\n", "  /// Across.\n  x: int\n");
    let (described, _) = outcome(&directory, &[]);
    let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(described == fresh, "the link cache gave other bytes after a doc comment");
    assert!(described != kept, "the doc comment changed nothing");
}

/// Two modules each call `json.schema<T>(...)`, and the link names each
/// call's constant by its module's tag and that module's own count
/// (`codecSchemaRequest`: `typedSchemaM<early's tag>n0` for `early`'s,
/// `typedSchemaM<late's tag>n0` for `late`'s, in another mode; under
/// `LSC_CODEC_PER_MODULE=off`, `typedSchema0` and `typedSchema1`, counted
/// across the program). An edit to `late` alone replays `early`, whose
/// kept requests must be back before `late`'s link counts them; an edit to
/// `early` alone replays `late`, whose kept code calls its entry by name.
/// Each build is a fresh build's bytes, and the program prints each
/// module's own schema, as the cold build did.
#[test]
fn two_modules_schema_calls_keep_their_numbers_across_a_replay() {
    let directory = scratch_dir("codec-schema-two");
    program(&directory);
    edit(
        &directory,
        "early/early.lsc",
        "  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n",
        "  s = json.schema<shapes.Point>(strict: openai).text()\n  if s != \"\": return s\n  r = json.encode<shapes.Point>(shapes.Point(x: 1))\n",
    );
    edit(
        &directory,
        "late/late.lsc",
        "  p = shapes.Point(x: 5)\n",
        "  s = json.schema<shapes.Point>(inline: true).text()\n  if s != \"\": return s\n  p = shapes.Point(x: 5)\n",
    );
    let printed = |step: &str| {
        let run = Command::new(directory.join("out")).checked_output();
        assert!(run.status.success(), "{step}: the program failed: {}", text(&run.stderr));
        text(&run.stdout)
    };
    let (_, cold) = outcome(&directory, &[]);
    assert!(modules_said(&cold).iter().all(|(_, hit)| !hit), "a cold build hit");
    let first = printed("cold");
    let lines: Vec<&str> = first.lines().collect();
    assert_eq!(lines.len(), 2, "{first}");
    assert!(lines[0].contains(r#""additionalProperties":false"#), "early's is not openai's: {first}");
    assert!(!lines[1].contains("additionalProperties"), "late's is not inline's: {first}");
    for (file, old, new, replayed) in [
        ("late/late.lsc", "\"late\"", "\"late!\"", "early"),
        ("early/early.lsc", "\"failed\"", "\"failed!\"", "late"),
    ] {
        edit(&directory, file, old, new);
        let (kept, warm) = outcome(&directory, &[]);
        let said = modules_said(&warm);
        assert!(said[place(&said, replayed)].1, "{replayed} did not replay ({said:?})");
        // What the program prints first, then the bytes, then which other
        // modules hit: a replay that numbered the constants otherwise
        // fails here on the schema a module prints.
        assert_eq!(printed(file), first, "{file}: a module printed another's schema after the replay");
        let (fresh, _) = outcome(&directory, &[("LSC_BUILD_CACHE", "off")]);
        assert!(kept == fresh, "{file}: the link cache gave other bytes");
        let (verified, _) = outcome(&directory, &[("LSC_LINK_CACHE", "verify")]);
        assert!(verified == fresh, "{file}: verify gave other bytes");
        let edited = place(&said, file.split('/').next().unwrap());
        for (at, (module, hit)) in said.iter().enumerate() {
            assert_eq!(!hit, at == edited, "{file}: {module} ({said:?}): {}", text(&warm.stderr));
        }
    }
}

/// What the link said of the json codecs' kept link (codec_kept.lsc):
/// "kept", "linked" or "compared", or none; a linked one's reason is left off
/// (`codecs_line` has it).
fn codecs_said(output: &Output) -> Option<String> {
    codecs_line(output).map(|line| match line.split_once(" (") {
        Some((verdict, _)) => verdict.to_string(),
        None => line,
    })
}

/// The whole line the link said of them: the verdict and, where it linked
/// and did not keep them, `linked (<why>)`.
fn codecs_line(output: &Output) -> Option<String> {
    text(&output.stderr)
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: link cache codecs: "))
        .map(str::to_string)
}

/// Cuts every kept-codecs entry in `directory`'s cache short, so none
/// decodes; whether it found one.
fn damage_kept_codecs(directory: &Path) -> bool {
    // compiler/lsc/codec_kept.lsc's own file magic, which keeps its old name.
    let magic = b"lsc2 codec kept\n";
    let mut found = false;
    let mut todo = vec![directory.join("cache")];
    while let Some(folder) = todo.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else if let Some(bytes) = std::fs::read(&path).ok().filter(|b| b.starts_with(magic)) {
                std::fs::write(&path, &bytes[..magic.len() + 3]).unwrap();
                found = true;
            }
        }
    }
    found
}

/// Each build's bytes are a build without the cache's, and the build under
/// `LSC_LINK_CACHE=verify` and under `LSC_LINK_CODECS=verify` passes.
fn codecs_equal_fresh(directory: &Path, kept: &[u8], step: &str) {
    let (fresh, _) = outcome(directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "{step}: the kept codecs gave other bytes");
    let (verified, _) = outcome(directory, &[("LSC_LINK_CACHE", "verify")]);
    assert!(verified == fresh, "{step}: LSC_LINK_CACHE=verify gave other bytes");
    let (codecs, _) = outcome(directory, &[("LSC_LINK_CODECS", "verify")]);
    assert!(codecs == fresh, "{step}: LSC_LINK_CODECS=verify gave other bytes");
}

/// The json codecs' linked part is kept across builds: an edit to an
/// unrelated function body keeps it, a body that adds a codec use for
/// another struct, and a change of a codec'd struct's fields or
/// annotations, miss it, and each build is a fresh build's bytes, with
/// verify clean (Nov 27).
#[test]
fn the_json_codecs_link_is_kept_until_what_it_reads_changes() {
    let directory = scratch_dir("codecs-kept");
    program(&directory);
    edit(
        &directory,
        "shapes/shapes.lsc",
        "pub fn describe",
        "pub struct Other:\n  n: int\n\npub fn describe",
    );
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // An unrelated body: the codecs are kept.
    edit(&directory, "late/late.lsc", "\"late\"", "\"late!\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "an unrelated body");

    // A body that adds a codec use for a type that had none.
    edit(
        &directory,
        "late/late.lsc",
        "  if r is str: return r + shapes.describe(p)\n",
        "  o = json.encode<shapes.Other>(shapes.Other(n: 1))\n  if o is str: return o\n  if r is str: return r + shapes.describe(p)\n",
    );
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a codec use more");

    // And keeps them again, the set of types as it is.
    edit(&directory, "late/late.lsc", "\"late!\"", "\"late!!\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "an unrelated body again");

    // A field more of a struct that has a codec.
    edit(&directory, "shapes/shapes.lsc", "  y: int = 2\n", "  y: int = 2\n  z: int = 0\n");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a field more");

    // A field's type.
    edit(&directory, "shapes/shapes.lsc", "  z: int = 0\n", "  z: str = \"\"\n");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a field's type");

    // An annotation the encode codecs read (`layout: spaced` changes the encoder's
    // generated plan; decode-only `@wire(unknown: reject)` does not change
    // encode-only generated source).
    edit(&directory, "shapes/shapes.lsc", "pub struct Point:", "@wire(layout: spaced)\npub struct Point:");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "an annotation");

    // A default's value.
    edit(&directory, "shapes/shapes.lsc", "  y: int = 2\n", "  y: int = 3\n");
    let (bytes, built) = outcome(&directory, &[]);
    assert!(codecs_said(&built).is_some(), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a default's value");

    // `off` links the codecs every build and says so.
    let (bytes, built) = outcome(&directory, &[("LSC_LINK_CODECS", "off")]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    assert_eq!(codecs_line(&built).as_deref(), Some("linked (off)"));
    codecs_equal_fresh(&directory, &bytes, "off");
}

/// Whenever the codecs are linked and not kept, the cache's log says why
/// beside the verdict, `linked (<why>)`: no entry, a part of the key that
/// moved, an entry that does not decode, a switch, `verify` (Nov 30).
#[test]
fn the_cache_log_says_why_the_codecs_were_linked() {
    let directory = scratch_dir("codecs-why");
    program(&directory);
    edit(
        &directory,
        "shapes/shapes.lsc",
        "pub fn describe",
        "pub struct Other:\n  n: int\n\npub fn describe",
    );
    let line = |built: &Output| codecs_line(built).unwrap_or_else(|| text(&built.stderr));

    // A first build has no entry.
    let (_, cold) = outcome(&directory, &[]);
    assert_eq!(line(&cold), "linked (no entry)");

    // An unrelated edit keeps them, and says no reason.
    edit(&directory, "late/late.lsc", "\"late\"", "\"late!\"");
    let (_, warm) = outcome(&directory, &[]);
    assert_eq!(line(&warm), "kept");

    // A field more of a struct that has a codec moves the key: it names the
    // part (G, what every module's structs are, or the codecs' source).
    edit(&directory, "shapes/shapes.lsc", "  y: int = 2\n", "  y: int = 2\n  z: int = 0\n");
    let (_, built) = outcome(&directory, &[]);
    let why = line(&built);
    assert!(why.starts_with("linked (key: ") && why.ends_with(')'), "{why}");

    // `verify` on a build whose key moved says so as well.
    edit(&directory, "shapes/shapes.lsc", "  z: int = 0\n", "  z: int = 1\n  w: int = 0\n");
    let (_, built) = outcome(&directory, &[("LSC_LINK_CODECS", "verify")]);
    let why = line(&built);
    assert!(why.starts_with("linked (verify, key: "), "{why}");

    // An entry cut short.
    let (_, kept) = outcome(&directory, &[]);
    assert_eq!(line(&kept), "kept");
    assert!(damage_kept_codecs(&directory), "no kept entry to damage");
    edit(&directory, "late/late.lsc", "\"late!\"", "\"late!!\"");
    let (_, built) = outcome(&directory, &[]);
    // The cache's own check of an entry's bytes may refuse it first, as no
    // entry; one it passes that does not decode says so.
    let why = line(&built);
    assert!(why == "linked (no entry)" || why == "linked (entry failed to decode)", "{why}");

    // The switches.
    let (_, built) = outcome(&directory, &[("LSC_LINK_CODECS", "off")]);
    assert_eq!(line(&built), "linked (off)");
    edit(&directory, "late/late.lsc", "\"late!!\"", "\"late!!!\"");
    let (_, built) = outcome(&directory, &[("LSC_LINK_CACHE", "off")]);
    assert_eq!(line(&built), "linked (link cache off)");
    edit(&directory, "late/late.lsc", "\"late!!!\"", "\"late!!!!\"");
    let (_, built) = outcome(&directory, &[("LSC_CODEC_TREE", "off")]);
    assert_eq!(line(&built), "linked (codec tree off)");

    // `LSC_LINK_CACHE=off` on an empty cache says the switch, not that there
    // is no entry.
    std::fs::remove_dir_all(directory.join("cache")).unwrap();
    let (_, built) = outcome(&directory, &[("LSC_LINK_CACHE", "off")]);
    assert_eq!(line(&built), "linked (link cache off)");
}

const ROUTED: &str = "import lsc/web
import early

struct Acked:
  acked: int

@route(post: \"/v1/ack\", reply: Acked)
struct AckAsk:
  lane: str

fn main[log, clock, net]():
  c = web.Client(host: \"127.0.0.1\", port: 8490, token: \"\")
  got <= web.call<AckAsk>(c, AckAsk(lane: \"x\"), timeout_ms: 1000)
  if got is Acked: log(got.acked)
  log(early.greet())
";

/// A program with a typed route (`@route`, `web.call`) keeps the json
/// codecs' link as one without does (codec_kept.lsc): an edit to an
/// unrelated body keeps it, each build is a fresh build's bytes with
/// `LSC_LINK_CODECS=verify` clean, and an
/// edit to a route (another route added, a route's reply or path changed or a
/// route renamed) links the codecs again, with a fresh build's bytes.
#[test]
fn a_program_with_a_typed_route_keeps_its_codecs() {
    let directory = scratch_dir("codecs-routed");
    program(&directory);
    std::fs::write(directory.join("main.lsc"), ROUTED).unwrap();
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // An unrelated body keeps the codecs.
    edit(&directory, "early/early.lsc", "\"failed\"", "\"failed!\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "an unrelated body");
    // The module that makes the typed call keeps its link too (see
    // a_typed_route_module_keeps_its_link); no line carries the old reason.
    let log = text(&built.stderr);
    assert!(!log.contains("(not kept: route-touched)"), "{log}");
    let said = modules_said(&built);
    assert!(said[place(&said, "main.lsc")].1, "main.lsc hits: {log}");

    // A route's reply type.
    edit(
        &directory,
        "main.lsc",
        "struct Acked:\n  acked: int\n",
        "struct Acked:\n  acked: int\n  more: int = 0\n",
    );
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a reply field");

    // A route's path is in the codecs' source (its request's pieces).
    edit(&directory, "main.lsc", "\"/v1/ack\"", "\"/v1/acked\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a route's path");

    // A second route and its call.
    edit(
        &directory,
        "main.lsc",
        "fn main[log, clock, net]():\n",
        "@route(post: \"/v1/nack\", reply: Acked)\nstruct NackAsk:\n  lane: str\n\nfn main[log, clock, net]():\n  d = web.Client(host: \"127.0.0.1\", port: 8491, token: \"\")\n  other <= web.call<NackAsk>(d, NackAsk(lane: \"y\"), timeout_ms: 1000)\n  if other is Acked: log(other.acked)\n",
    );
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a route more");

    // A route renamed: its struct and call.
    let was = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    std::fs::write(directory.join("main.lsc"), was.replace("NackAsk", "NackedAsk")).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a route renamed");

    // And keeps them again with the routes as they are.
    edit(&directory, "early/early.lsc", "\"failed!\"", "\"failed!!\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "an unrelated body again");
}

/// A function added anywhere (`LinkGlobals.codec` and `LinkPointees.codec`: G and
/// P for the codecs leave out the free functions they do not call) keeps the codecs' link, whatever
/// module it is in and wherever in it, with a fresh build's bytes and
/// `LSC_LINK_CODECS=verify` clean; the same function added at an edit that
/// also changes a struct the codecs read, or a method, links them again.
#[test]
fn a_function_added_anywhere_keeps_the_codecs() {
    let directory = scratch_dir("codecs-fn-added");
    program(&directory);
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // At the end of a module that has a codec request, then in one that has
    // none (one with a defaulted parameter, which P holds), then above `main`
    // in the root, which has none.
    for (step, file, old, new) in [
        (
            "at the end of early",
            "early/early.lsc",
            "  \"failed\"\n",
            "  \"failed\"\n\npub fn addedOne() -> int:\n  1\n",
        ),
        (
            "in shapes",
            "shapes/shapes.lsc",
            "pub fn scaled",
            "pub fn addedTwo(n: int in 0..10) -> int:\n  n\n\npub fn scaled",
        ),
        (
            "with a defaulted parameter in shapes",
            "shapes/shapes.lsc",
            "pub fn scaled",
            "pub fn addedDefault(n: int in 0..10 = 1) -> int:\n  n\n\npub fn scaled",
        ),
        (
            "above main in the root",
            "main.lsc",
            "fn main[log]():",
            "pub fn addedThree() -> int:\n  3\n\nfn main[log]():",
        ),
    ] {
        edit(&directory, file, old, new);
        let (bytes, built) = outcome(&directory, &[]);
        assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{step}: {}", text(&built.stderr));
        codecs_equal_fresh(&directory, &bytes, step);
    }

    // Above a codec request: request and declaration lines are placed after
    // replay (`codecsAliases` / `placeType`), so moving the request's line
    // still keeps the codecs' walk and gives the fresh build's bytes.
    edit(&directory, "late/late.lsc", "pub fn show", "pub fn addedFour() -> int:\n  4\n\npub fn show");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "above a request");

    // A method added to a codec'd struct is read (the codecs build it by
    // `new`), so it is not a free function: the codecs link again.
    edit(
        &directory,
        "shapes/shapes.lsc",
        "  y: int = 2\n",
        "  y: int = 2\n\n  fn twice(self) -> int:\n    self.x.mul(2, saturate)\n",
    );
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a method more");

    // And a field more of the struct still links them again.
    edit(&directory, "shapes/shapes.lsc", "  y: int = 2\n", "  y: int = 2\n  z: int = 0\n");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a field more");
}

/// A struct's `fn new` with a defaulted parameter, whose default is the only
/// edit: the build is a fresh build's bytes with `LSC_LINK_CODECS=verify`
/// clean. Whether the codecs are kept is not asserted: the walk does not read
/// the default (`decodedByNew` runs after it and passes every field), and P
/// for the codecs holds methods' defaults on purpose, so they link again.
#[test]
fn a_new_methods_default_edit_gives_a_fresh_builds_bytes() {
    let directory = scratch_dir("codecs-new-default");
    program(&directory);
    edit(
        &directory,
        "shapes/shapes.lsc",
        "  y: int = 2\n",
        "  y: int = 2\n\n  fn new(x: int, y: int = 2) -> Point:\n    Self(x: x, y: y)\n",
    );
    edit(
        &directory,
        "late/late.lsc",
        "  \"late\"\n",
        "  d = json.decode<shapes.Point>(\"{\\\"x\\\":1}\")\n  if d is shapes.Point: return shapes.describe(d)\n  \"late\"\n",
    );
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // An unrelated body keeps them.
    edit(&directory, "early/early.lsc", "\"failed\"", "\"failed!\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "an unrelated body");

    // Only the default of `new`'s parameter changes.
    edit(&directory, "shapes/shapes.lsc", "fn new(x: int, y: int = 2)", "fn new(x: int, y: int = 3)");
    let (bytes, built) = outcome(&directory, &[]);
    assert!(codecs_said(&built).is_some(), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a new default");
}

/// A model's `@check` function is called by the codecs through lsc/json's
/// bare stand-in, renamed to it after the walk, so the codecs' key holds its
/// name, not where it is or what else is declared: a line added above it, and
/// a function added, keep the codecs; the function renamed (the codecs call
/// another) links them again; each with a fresh build's bytes and
/// `LSC_LINK_CODECS=verify` clean.
#[test]
fn a_check_function_is_in_the_codecs_key_by_name_alone() {
    let directory = scratch_dir("codecs-check-fn");
    program(&directory);
    edit(
        &directory,
        "shapes/shapes.lsc",
        "pub struct Point:\n  x: int\n",
        "pub struct Point:\n  @check(isSmall, \"small\")\n  x: int\n",
    );
    edit(
        &directory,
        "shapes/shapes.lsc",
        "pub fn describe",
        "fn isSmall(n: int) -> bool:\n  n < 100\n\npub fn describe",
    );
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // A line above the check function, then a function added after it.
    edit(&directory, "shapes/shapes.lsc", "fn isSmall", "// a note above\nfn isSmall");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a line above the check function");
    edit(
        &directory,
        "shapes/shapes.lsc",
        "pub fn describe",
        "pub fn addedAfter() -> int:\n  7\n\npub fn describe",
    );
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a function added");

    // The codecs call another function: they link again.
    let was = std::fs::read_to_string(directory.join("shapes/shapes.lsc")).unwrap();
    std::fs::write(directory.join("shapes/shapes.lsc"), was.replace("isSmall", "isSmaller")).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "the check function renamed");
}

/// Key input 5 and a generic instance (codec_kept.lsc): a field default
/// the walk copies into a decoder (`Holder.t = Tag()`, a call that runs when
/// the program runs, `callsDefault`) and a codec of `Box<int>`. An edit to
/// that default, and a change to one of `Box`'s fields, miss the kept
/// codecs, and each build is a fresh build's bytes with verify clean; an
/// unrelated body keeps them.
#[test]
fn a_copied_default_and_a_generic_instance_are_in_the_codecs_key() {
    let directory = scratch_dir("codecs-kept-default");
    program(&directory);
    edit(
        &directory,
        "shapes/shapes.lsc",
        "pub fn describe",
        "pub fn seed() -> int:\n  1\n\npub struct Tag:\n  n: int = seed()\n\npub struct Holder:\n  t: Tag = Tag()\n  id: int = 0\n\npub struct Box<T>:\n  value: T\n  n: int = 0\n\npub fn describe",
    );
    edit(
        &directory,
        "late/late.lsc",
        "  if r is str: return r + shapes.describe(p)\n",
        "  h = json.decode<shapes.Holder>(\"{}\")\n  if h is shapes.Holder: return f'${h.t.n}'\n  b = json.decode<shapes.Box<int>>(\"{\\\"value\\\":1}\")\n  if b is shapes.Box<int>: return f'${b.value}'\n  if r is str: return r + shapes.describe(p)\n",
    );
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    edit(&directory, "late/late.lsc", "\"late\"", "\"late!\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "an unrelated body");

    // The default the walk copies.
    edit(&directory, "shapes/shapes.lsc", "  t: Tag = Tag()\n", "  t: Tag = Tag(n: 5)\n");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a copied default");

    // One of the generic instance's fields.
    edit(
        &directory,
        "shapes/shapes.lsc",
        "  value: T\n  n: int = 0\n",
        "  value: T\n  n: int = 0\n  m: int = 0\n",
    );
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("linked"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a field of Box");

    edit(&directory, "late/late.lsc", "\"late!\"", "\"late!!\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "an unrelated body again");
}

/// `late` with a struct whose field default runs when the program runs (a
/// call, `callsDefault`) and a decode of it, so the codecs' key holds a
/// default in a module after `early`, the module the tests below grow.
fn late_with_a_default(directory: &Path) {
    edit(
        directory,
        "late/late.lsc",
        "pub fn show",
        "pub fn seed() -> int:\n  1\n\npub struct Tag:\n  n: int = seed()\n\npub struct Holder:\n  t: Tag = Tag()\n  id: int = 0\n\npub fn show",
    );
    edit(
        directory,
        "late/late.lsc",
        "  if r is str: return r + shapes.describe(p)\n",
        "  h = json.decode<Holder>(\"{}\")\n  if h is Holder: return f'${h.t.n}'\n  if r is str: return r + shapes.describe(p)\n",
    );
}

/// The codecs' kept link is keyed relative to where the codecs begin
/// (codec_kept.lsc): a module that takes its node slot past a multiple of
/// 2048 nodes moves every later module's ids, the codecs' first node
/// (`base`) and the nodes of a default the walk copies, and the codecs are
/// kept all the same, the build a fresh build's bytes with
/// `LSC_LINK_CODECS=verify` clean, at each of the two positions. A change
/// of a field the codecs read, at the second position, still links them.
#[test]
fn a_module_grown_past_its_slot_keeps_the_codecs() {
    let directory = scratch_dir("codecs-two-positions");
    program(&directory);
    late_with_a_default(&directory);
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_line(&cold).as_deref(), Some("linked (no entry)"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // `early` grows past its slot: every module after it moves.
    edit(&directory, "early/early.lsc", "  \"failed\"\n", &(chain() + "  \"failed\"\n"));
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "late")].1, "late did not move: {said:?}");
    assert_eq!(codecs_line(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "the codecs at a second position");

    // Back to the first position, the entry the second one kept.
    edit(&directory, "early/early.lsc", &chain(), "");
    edit(&directory, "early/early.lsc", "\"failed\"", "\"failed?\"");
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_line(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "the codecs back at the first position");

    // At the second position again, a field the codecs read changes.
    edit(&directory, "early/early.lsc", "  \"failed?\"\n", &(chain() + "  \"failed?\"\n"));
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_line(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "the second position once more");
    edit(&directory, "shapes/shapes.lsc", "  y: int = 2\n", "  y: int = 2\n  z: int = 0\n");
    let (bytes, built) = outcome(&directory, &[]);
    let line = codecs_line(&built).unwrap_or_else(|| text(&built.stderr));
    assert!(line.starts_with("linked (key: ") && !line.contains("base"), "{line}");
    codecs_equal_fresh(&directory, &bytes, "a field more at the second position");

    // A default the walk copies changes at the second position.
    edit(&directory, "late/late.lsc", "  t: Tag = Tag()\n", "  t: Tag = Tag(n: 5)\n");
    let (bytes, built) = outcome(&directory, &[]);
    let line = codecs_line(&built).unwrap_or_else(|| text(&built.stderr));
    assert!(line.starts_with("linked (key: ") && line.contains("defaults"), "{line}");
    codecs_equal_fresh(&directory, &bytes, "a copied default at the second position");
}

/// Every field of `CodecRequest` is in the entry the link cache writes
/// and in the entry it reads back, and every field but a call's place
/// (`line`, `col`) is in its digest of the requests, so a new field can't
/// be left out of a kept module's requests (as `warnings` once was).
#[test]
fn every_codec_request_field_is_in_the_link_cache() {
    let cache = source("compiler/lsc/link_cache.lsc");
    let digest = body_code(&cache, "linkCodecDigest(");
    let written = body_code(&cache, "encodeLinkEntry(");
    let read = body_code(&cache, "decodeLinkEntry(");
    let mut missing = Vec::new();
    for field in fields("compiler/lsc/json_codec.lsc", "CodecRequest") {
        // The digest keys the requests by what changes the codecs; a
        // place (`line`, `col`) is the entry's alone.
        let in_digest = digest.contains(&format!("r.{field}")) || field == "line" || field == "col";
        if !in_digest
            || !written.contains(&format!("r.{field}"))
            || !read.contains(&format!("{field}: {field}"))
        {
            missing.push(field);
        }
    }
    assert!(missing.is_empty(), "CodecRequest's {missing:?} are not kept by the link cache");
}

/// Each side of `join_shortcut_equal` starts with no cache; the steps after
/// the first build warm, each edit changing the sources.
fn fresh_sides(directory: &Path) {
    for side in ["off", "on"] {
        let _ = std::fs::remove_dir_all(directory.join(side));
        std::fs::create_dir_all(directory.join(side)).unwrap();
    }
}

/// The bytes of a build with the link's shortcut `switch` off and with it on,
/// each in a cache folder of its own (`fresh_sides`; each step's edit makes it
/// link), the same; the off build says so in the cache's log, so the test
/// fails if the switch is not read. The bytes are the same either way, so no
/// test shows the off value reaching the join.
fn join_shortcut_equal(directory: &Path, switch: &str, step: &str) {
    let off_dir = directory.join("off");
    let on_dir = directory.join("on");
    let build = |side: &Path, vars: &[(&str, &str)]| {
        let mut command = Command::new(lsc_bound());
        command
            .current_dir(directory)
            .env("XDG_CACHE_HOME", side.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_LINK_JOIN_REUSE");
        for (name, value) in vars {
            command.env(name, value);
        }
        let output = output_of(command.args(["build", "main.lsc", "-o"]).arg(side.join("out")));
        assert!(output.status.success(), "{step}: the build failed: {}", text(&output.stderr));
        (std::fs::read(side.join("out")).unwrap(), output)
    };
    let (off, off_out) = build(&off_dir, &[(switch, "off")]);
    let (on, on_out) = build(&on_dir, &[]);
    let says_off = format!("{switch}=off");
    assert!(
        text(&off_out.stderr).contains(&says_off),
        "{step}: {says_off} was not read: {}",
        text(&off_out.stderr)
    );
    assert!(!text(&on_out.stderr).contains(&says_off), "{step}: the on build says off");
    assert!(on == off, "{step}: {switch}=off gave other bytes");
    // A build with no build cache reads the switch too.
    let (nocache, nocache_out) = build(&off_dir, &[(switch, "off"), ("LSC_BUILD_CACHE", "off")]);
    assert!(
        text(&nocache_out.stderr).contains(&says_off),
        "{step}: {says_off} was not read with no build cache: {}",
        text(&nocache_out.stderr)
    );
    assert!(nocache == on, "{step}: {switch}=off with no build cache gave other bytes");
}

/// A node with no kids joins as it is, not as a copy (`LSC_LINK_JOIN_REUSE`,
/// modules.lsc `linkUnitsReusing`): every build's bytes are a build with the
/// switch off, cold, after a body edit, and after an edit that moves every
/// later module's ids (the chain takes `early`'s slot past 2048).
#[test]
fn the_join_reuses_nodes_with_no_kids_and_keeps_the_bytes() {
    let directory = scratch_dir("join-reuse");
    program(&directory);
    fresh_sides(&directory);
    join_shortcut_equal(&directory, "LSC_LINK_JOIN_REUSE", "cold");
    edit(&directory, "late/late.lsc", "\"late\"", "\"late!\"");
    join_shortcut_equal(&directory, "LSC_LINK_JOIN_REUSE", "a body");
    edit(&directory, "early/early.lsc", "  \"failed\"\n", &(chain() + "  \"failed\"\n"));
    join_shortcut_equal(&directory, "LSC_LINK_JOIN_REUSE", "ids moved");
}

/// A root-module function named like each free function of lsc/json's typed
/// support (the names the generated codecs call bare) does not reach the
/// codecs: their walk resolves such a name in lsc/json (its own scope), and
/// a bare name that lsc/json lacks but the root has is refused as a root
/// leak, never bound (the next test drives that refusal). So changing those
/// root functions keeps the kept codecs,
/// with a fresh build's bytes and `LSC_LINK_CODECS=verify` clean.
#[test]
fn root_items_named_like_codec_helpers_do_not_reach_the_codecs() {
    let directory = scratch_dir("codecs-root-names");
    program(&directory);
    let typed =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json/typed.lsc")).unwrap();
    let mut names: Vec<String> = Vec::new();
    for line in typed.lines() {
        let rest = line.strip_prefix("pub fn ").or_else(|| line.strip_prefix("fn "));
        if let Some(rest) = rest {
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    assert!(names.len() > 20, "lsc/json's typed support names its functions");
    let mut root = String::from(MAIN);
    for name in &names {
        root.push_str(&format!("\nfn {name}() -> int:\n  1\n"));
    }
    std::fs::write(directory.join("main.lsc"), &root).unwrap();
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // Each of those root functions changed, warm.
    let changed = root.replace("() -> int:\n  1\n", "() -> int:\n  2\n");
    std::fs::write(directory.join("main.lsc"), changed).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "root items changed");

    // And one more root function, a name lsc/json does not define, added by the edit.
    let mut more = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    more.push_str("\nfn typedBadExtra() -> int:\n  3\n");
    std::fs::write(directory.join("main.lsc"), more).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "a root item added");
}

/// The manifest of `a_codec_name_lsc_json_lacks_but_the_root_defines_is_refused`'s
/// app, whose `json` is the copy of lib/json beside it.
const ROOT_LEAK_PACKAGE: &str = "Package(
  name: \"lsc/codec_root_leak\"
  version: \"0.1.0\"
  capabilities: [log]
  deps: [Dep(name: \"json\", path: \"../json\")]
)
";

/// That app's root: a `json.encode<Point>` of a struct of a list of ints,
/// which can't fail and is not flat (json_codec.lsc, `codecFlatDepth`:
/// a flat struct's entry is one interpolation), so its entry calls
/// `typedSureOut()` bare (`writeCodecs`), and a root function of that name.
const ROOT_LEAK_MAIN: &str = "import json

struct Point:
  xs: List<int>

fn main[log]():
  text = json.encode<Point>(Point(xs: [1]))
  if text is str: log(text)

fn typedSureOut() -> int:
  1
";

/// A bare name the codecs call that lsc/json lacks but the root module
/// defines is refused as a root leak (modules.lsc, `rootLeak` from `item`),
/// wrapped as the codecs' internal error (`codecInternal`, in `codecsWalk`),
/// and binds nothing: the build writes no output. Without the refusal the
/// codecs' bare call would name the root's `typedSureOut`, whose linked name
/// is its bare one. The lsc/json is a copy of lib/json as a path dependency,
/// whose manifest names it `lsc/json` (modules.lsc, `isJsonUnit`), as
/// compiler_lsc_codecs.rs's `an_lsc_json_item_named_as_a_codec_is_refused`
/// makes it. With its own `typedSureOut`, which nothing in lsc/json calls,
/// the app builds (the walk takes lsc/json's); with that function left out,
/// the app is refused.
#[test]
fn a_codec_name_lsc_json_lacks_but_the_root_defines_is_refused() {
    let typed = source("lib/json/typed.lsc");
    let helper = "fn typedSureOut() -> TypedSureOut:\n  TypedSureOut(text: \"\")\n";
    assert_eq!(typed.matches(helper).count(), 1, "lsc/json's `typedSureOut`, which this test leaves out");
    // A fresh folder with its own caches: a copy of lib/json with
    // `typed_text` as its typed.lsc, and the app. The lock's output where it
    // fails (`pkg lock` checks the program too), else the build's.
    let build = |name: &str, typed_text: &str| -> (PathBuf, Output) {
        let top = scratch_dir(name);
        let json = top.join("json");
        std::fs::create_dir_all(&json).unwrap();
        let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json");
        for entry in std::fs::read_dir(&lib).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            if file == "package.lsc" || (file.ends_with(".lsc") && !file.ends_with(".test.lsc")) {
                std::fs::copy(&path, json.join(&file)).unwrap();
            }
        }
        std::fs::write(json.join("typed.lsc"), typed_text).unwrap();
        let app = top.join("app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("package.lsc"), ROOT_LEAK_PACKAGE).unwrap();
        std::fs::write(app.join("main.lsc"), ROOT_LEAK_MAIN).unwrap();
        let lock = build_with(&top, &["pkg", "lock", "app"], &[]);
        if !lock.status.success() {
            return (top, lock);
        }
        let built = build_with(&top, &["build", "app", "-o", "out"], &[]);
        (top, built)
    };
    let (top, plain) = build("codecs-root-leak-kept", &typed);
    assert!(plain.status.success(), "the copy of lib/json: {}{}", text(&plain.stdout), text(&plain.stderr));
    assert!(top.join("out").exists(), "the copy of lib/json wrote no output");

    let (top, refused) = build("codecs-root-leak-refused", &typed.replace(helper, ""));
    let said = format!("{}{}", text(&refused.stdout), text(&refused.stderr));
    assert!(!refused.status.success(), "a codec's call of the root's `typedSureOut` built:\n{said}");
    // modules.lsc's `rootLeak`, as `codecInternal` words it.
    let internal = "internal error in the codecs of `json.encode` and `json.decode`: ";
    let leak = "`typedSureOut` is not defined in module ";
    let root = ": it belongs to the root module, which no module can import";
    assert!(
        said.lines().any(|line| line.contains(&format!("{internal}{leak}")) && line.contains(root)),
        "{said}"
    );
    assert!(!top.join("out").exists(), "the refused build wrote an output:\n{said}");
}

/// A module with one `@route` and its call, as `ra` and `rb` are.
fn routed_module(suffix: &str, port: u32) -> String {
    format!(
        "import lsc/web

pub struct Acked{suffix}:
  acked: int

@route(post: \"/v1/{suffix}\", reply: Acked{suffix})
pub struct Ask{suffix}:
  lane: str

pub fn call{suffix}[clock, net]() -> int:
  c = web.Client(host: \"127.0.0.1\", port: {port}, token: \"\")
  got <= web.call<Ask{suffix}>(c, Ask{suffix}(lane: \"x\"), timeout_ms: 1000)
  if got is Acked{suffix}: return got.acked
  0
"
    )
}

const ROUTED_MAIN: &str = "import ra
import rb

fn main[log, clock, net]():
  log(\"main\")
  a <= ra.callA()
  log(a.text())
  b <= rb.callB()
  log(b.text())
";

/// Two modules before the root, each with a typed route and its call.
fn routed_program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), ROUTED_MAIN).unwrap();
    for (name, suffix, port) in [("ra", "A", 8490), ("rb", "B", 8491)] {
        std::fs::create_dir_all(directory.join(name)).unwrap();
        std::fs::write(directory.join(format!("{name}/{name}.lsc")), routed_module(suffix, port)).unwrap();
    }
}

/// The bytes of a build without any cache, and `LSC_LINK_CACHE=verify` clean.
fn routed_equal_fresh(directory: &Path, bytes: &[u8], step: &str) {
    let (fresh, _) = outcome(directory, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh.as_slice(), "{step}: the build with kept routes differs from a fresh one");
    let verify =
        build_with(directory, &["build", "main.lsc", "-o", "verified"], &[("LSC_LINK_CACHE", "verify")]);
    assert!(verify.status.success(), "{step}: verify failed: {}", text(&verify.stderr));
}

/// A module that touched a typed route keeps its link (`LinkEntry.routes`):
/// an edit to the root hits both routed modules, with a fresh build's bytes
/// and `LSC_LINK_CACHE=verify` clean; a duplicate call added to the earlier
/// one in a new function moves the later one's offset, so it misses too
/// (`a_changed_route_entry_count_before_a_routed_module_misses_it` covers a
/// change of route state alone); and `LSC_LINK_ROUTES_KEPT=off` hits
/// neither, with the reason on the line.
#[test]
fn a_typed_route_module_keeps_its_link() {
    let directory = scratch_dir("routes-kept");
    routed_program(&directory);
    let (cold_bytes, cold) = outcome(&directory, &[]);
    routed_equal_fresh(&directory, &cold_bytes, "cold");
    let said = modules_said(&cold);
    assert!(said.iter().all(|(_, hit)| !hit), "a cold build misses every module: {said:?}");

    // The root alone changes: both routed modules hit.
    edit(&directory, "main.lsc", "log(\"main\")", "log(\"main!\")");
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(said[place(&said, "ra")].1, "ra hits: {said:?}");
    assert!(said[place(&said, "rb")].1, "rb hits: {said:?}");
    assert!(!said[place(&said, "main.lsc")].1, "main misses: {said:?}");
    assert!(!text(&built.stderr).contains("route-touched"), "{}", text(&built.stderr));
    routed_equal_fresh(&directory, &bytes, "the root edited");

    // A second call of ra's own route: it adds a function, so rb's offset
    // moves and with it rb's key.
    let was = std::fs::read_to_string(directory.join("ra/ra.lsc")).unwrap();
    let again = was.replace("callA", "callA2")
        + &was.split_once("pub fn callA").map(|(_, rest)| format!("\npub fn callA{}", rest)).unwrap();
    std::fs::write(directory.join("ra/ra.lsc"), again).unwrap();
    edit(&directory, "main.lsc", "log(a.text())", "log(a.text())\n  a2 <= ra.callA2()\n  log(a2.text())");
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "ra")].1, "ra misses: {said:?}");
    assert!(!said[place(&said, "rb")].1, "rb's offset moves and it misses: {said:?}");
    routed_equal_fresh(&directory, &bytes, "a call added before");

    // And hits again with the routes as they are.
    edit(&directory, "main.lsc", "log(\"main!\")", "log(\"main!!\")");
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(said[place(&said, "ra")].1 && said[place(&said, "rb")].1, "{said:?}");
    routed_equal_fresh(&directory, &bytes, "hits again");

    // The kill switch: neither hits, and the line says why.
    edit(&directory, "main.lsc", "log(\"main!!\")", "log(\"main!!!\")");
    let (bytes, built) = outcome(&directory, &[("LSC_LINK_ROUTES_KEPT", "off")]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "ra")].1 && !said[place(&said, "rb")].1, "{said:?}");
    assert!(text(&built.stderr).contains("route-touched"), "{}", text(&built.stderr));
    routed_equal_fresh(&directory, &bytes, "switch off");
}

/// `LSC_LINK_ROUTES_KEPT=off` right after a default build, with no verify
/// build between them: the cold build stored the routed modules' entries
/// under keys without the route digest, and the key under `off` holds none
/// either, so only `linkDecide`'s own refusal of a routed entry under `off`
/// makes both modules miss.
#[test]
fn the_kill_switch_refuses_an_entry_stored_without_the_digest() {
    let directory = scratch_dir("routes-off-first");
    routed_program(&directory);
    outcome(&directory, &[]);
    // The root changes, so the build runs its link (an unchanged program is
    // no rebuild at all).
    edit(&directory, "main.lsc", "log(\"main\")", "log(\"main!\")");
    let (bytes, built) = outcome(&directory, &[("LSC_LINK_ROUTES_KEPT", "off")]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "ra")].1 && !said[place(&said, "rb")].1, "{said:?}");
    assert!(text(&built.stderr).contains("route-touched"), "{}", text(&built.stderr));
    routed_equal_fresh(&directory, &bytes, "switch off right after the cold build");
}

/// ra declares two routes and calls the first twice (one route entry); the
/// edit makes the second call the second route (two entries). The edit adds
/// no node and leaves rb's offset and text as they were, so only the route
/// state rb starts from moves: a fresh link of rb names its entry
/// `typedRoute2`, where a kept rb would replay `typedRoute1`. rb must miss,
/// with a fresh build's bytes.
#[test]
fn a_changed_route_entry_count_before_a_routed_module_misses_it() {
    let directory = scratch_dir("routes-entry-count");
    std::fs::write(directory.join("main.lsc"), ROUTED_MAIN).unwrap();
    for name in ["ra", "rb"] {
        std::fs::create_dir_all(directory.join(name)).unwrap();
    }
    std::fs::write(directory.join("rb/rb.lsc"), routed_module("B", 8491)).unwrap();
    let ra = "import lsc/web

pub struct AckedA:
  acked: int

pub struct AckedA2:
  acked: int

@route(post: \"/v1/A\", reply: AckedA)
pub struct AskA:
  lane: str

@route(post: \"/v1/A2\", reply: AckedA2)
pub struct AskA2:
  lane: str

pub fn callA[clock, net]() -> int:
  c = web.Client(host: \"127.0.0.1\", port: 8490, token: \"\")
  got <= web.call<AskA>(c, AskA(lane: \"x\"), timeout_ms: 1000)
  _ <= web.call<AskA>(c, AskA(lane: \"y\"), timeout_ms: 1000)
  if got is AckedA: return got.acked
  0
";
    std::fs::write(directory.join("ra/ra.lsc"), ra).unwrap();
    let (cold_bytes, _) = outcome(&directory, &[]);
    routed_equal_fresh(&directory, &cold_bytes, "cold");
    // The root alone changes: both hit, so the digest-keyed entries are kept.
    edit(&directory, "main.lsc", "log(\"main\")", "log(\"main!\")");
    let (_, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(said[place(&said, "ra")].1 && said[place(&said, "rb")].1, "{said:?}");
    // The second call becomes the second route.
    edit(
        &directory,
        "ra/ra.lsc",
        "web.call<AskA>(c, AskA(lane: \"y\")",
        "web.call<AskA2>(c, AskA2(lane: \"y\")",
    );
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    routed_equal_fresh(&directory, &bytes, "a second route entry before rb");
    assert!(!said[place(&said, "ra")].1, "ra misses: {said:?}");
    assert!(!said[place(&said, "rb")].1, "rb starts from other route entries and misses: {said:?}");
}

/// A kept entry of a routed module with rb's request name altered wherever
/// the entry holds it (its routes, names and codec requests alike) replays
/// another link: verify fails and names a module. A routed
/// module's key holds the route state only once a kept entry of it says it
/// is routed, so the first build's entry (made without it) misses once and
/// the second build stores the entry that the third reads: the forge is made
/// on that one.
#[test]
fn verify_names_a_routed_module_whose_kept_routes_differ() {
    let directory = scratch_dir("routes-verify");
    routed_program(&directory);
    outcome(&directory, &[]);
    outcome(&directory, &[]);
    let held = |path: &PathBuf| std::fs::read(path).unwrap().windows(4).any(|w| w == b"AskB");
    let holding: Vec<PathBuf> = link_entries(&directory).into_iter().filter(held).collect();
    assert!(!holding.is_empty(), "an entry holds rb's route");
    // The control: verify on the unaltered entries passes.
    let clean =
        build_with(&directory, &["build", "main.lsc", "-o", "clean"], &[("LSC_LINK_CACHE", "verify")]);
    assert!(clean.status.success(), "verify on whole entries: {}", text(&clean.stderr));
    for path in &holding {
        let mut bytes = std::fs::read(path).unwrap();
        for at in 0..bytes.len() - 3 {
            if &bytes[at..at + 4] == b"AskB" {
                bytes[at + 3] = b'C';
            }
        }
        rewrite_entry(path, &bytes);
    }
    let verify = build_with(&directory, &["build", "main.lsc", "-o", "out"], &[("LSC_LINK_CACHE", "verify")]);
    let err = text(&verify.stderr);
    assert!(!verify.status.success(), "verify passed kept routes that differ: {err}");
    assert!(err.contains("link cache kept another link for the module `"), "{err}");
}

/// Adding, editing, or deleting a private free function in a non-root module
/// leaves `G.all` unchanged so every other module keeps its link-cache entry,
/// while `pub(package)`, `pub`, private computed constants, private block
/// receivers, and private `callerLocation()` functions stay in `G.all` and
/// invalidate cleanly; `LSC_LINK_CACHE=verify` and cold parity pass at every
/// step.
#[test]
fn private_free_function_edit_keeps_other_modules_link_cache() {
    let directory = scratch_dir("private-free-fn-keeps-others");
    program(&directory);
    let (cold_bytes, _) = outcome(&directory, &[]);
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // Add a private free function to `late`: `early` and `shapes` stay kept.
    let late_path = directory.join("late/late.lsc");
    let late_orig = std::fs::read_to_string(&late_path).unwrap();
    let late_priv = format!("{late_orig}\nfn privateHelper(x: int) -> int:\n  x.add(1, saturate)\n");
    std::fs::write(&late_path, &late_priv).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(said[place(&said, "early")].1, "early should stay kept: {said:?}");
    assert!(said[place(&said, "shapes")].1, "shapes should stay kept: {said:?}");
    assert!(!said[place(&said, "late")].1, "late itself misses: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "add private free fn");

    // Edit the private free function signature: `early` and `shapes` stay kept,
    // and `late` itself misses.
    let late_priv2 = format!("{late_orig}\nfn privateHelper(x: int, y: int) -> int:\n  x.add(y, saturate)\n");
    std::fs::write(&late_path, &late_priv2).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(said[place(&said, "early")].1, "early stays kept on sig edit: {said:?}");
    assert!(said[place(&said, "shapes")].1, "shapes stays kept on sig edit: {said:?}");
    assert!(!said[place(&said, "late")].1, "late itself misses on sig edit: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "edit private free fn");

    // Remove the private free function (varying the string so the whole-build
    // cache misses and exercises `link_cache`): `early` and `shapes` stay kept.
    let late_removed = late_orig.replace("\"late\"", "\"late-removed\"");
    std::fs::write(&late_path, &late_removed).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(said[place(&said, "early")].1, "early stays kept on delete: {said:?}");
    assert!(said[place(&said, "shapes")].1, "shapes stays kept on delete: {said:?}");
    assert!(!said[place(&said, "late")].1, "late itself misses on delete: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "delete private free fn");

    // Each case below appends onto the previous `late` source and, for every
    // function-kind guard in `skip_priv`, then renames a parameter in place
    // (changing `l.params`, which `skip_priv` filters, while keeping
    // `info.public`, `l.block_receivers`, and `l.located` identical), so each
    // case shows that adding, and then editing, that one declaration moves
    // `G.all` and invalidates `early` and `shapes`.
    let mut late_acc = late_removed;

    // 1. `pub(package)` function: add, then re-sign (pins `not packageOnlyIn`).
    let pkg_v1 = "\npub(package) fn pkgHelper(x: int) -> int:\n  x.add(2, saturate)\n";
    let pkg_v2 = "\npub(package) fn pkgHelper(y: int) -> str:\n  f'${y}'\n";
    late_acc.push_str(pkg_v1);
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "early")].1, "pub(package) add must invalidate early: {said:?}");
    assert!(!said[place(&said, "shapes")].1, "pub(package) add must invalidate shapes: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "add pub(package) free fn");

    late_acc = late_acc.replace(pkg_v1, pkg_v2);
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "early")].1, "pub(package) re-sign must invalidate early: {said:?}");
    assert!(!said[place(&said, "shapes")].1, "pub(package) re-sign must invalidate shapes: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "re-sign pub(package) free fn");

    // 2. `pub fn`: add, then re-sign (pins `not info.public.has`).
    let pub_v1 = "\npub fn pubHelper(x: int) -> int:\n  x.add(3, saturate)\n";
    let pub_v2 = "\npub fn pubHelper(y: int) -> str:\n  f'${y}'\n";
    late_acc.push_str(pub_v1);
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "early")].1, "pub fn add must invalidate early: {said:?}");
    assert!(!said[place(&said, "shapes")].1, "pub fn add must invalidate shapes: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "add pub free fn");

    late_acc = late_acc.replace(pub_v1, pub_v2);
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "early")].1, "pub fn re-sign must invalidate early: {said:?}");
    assert!(!said[place(&said, "shapes")].1, "pub fn re-sign must invalidate shapes: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "re-sign pub free fn");

    // 3. Private computed constant stays in `G.all` (via `info.consts` / `l.computed`).
    late_acc.push_str("\nconst computed_priv: int = 1.add(2, saturate)\n");
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "early")].1, "private computed const must invalidate early: {said:?}");
    assert!(!said[place(&said, "shapes")].1, "private computed const must invalidate shapes: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "add private computed const");

    // 4. Private block receiver function: add, then rename its parameter while
    //    keeping the same receiver `shapes.Point` (pins `not l.block_receivers.has`).
    let block_v1 =
        "\nfn privBlock(body: (.shapes.Point) -> List<int>) -> List<int>:\n  body(shapes.Point(x: 1))\n";
    let block_v2 =
        "\nfn privBlock(render: (.shapes.Point) -> List<int>) -> List<int>:\n  render(shapes.Point(x: 1))\n";
    late_acc.push_str(block_v1);
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "early")].1, "private block receiver add must invalidate early: {said:?}");
    assert!(!said[place(&said, "shapes")].1, "private block receiver add must invalidate shapes: {said:?}");
    codecs_equal_fresh(&directory, &bytes, "add private block receiver");

    late_acc = late_acc.replace(block_v1, block_v2);
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "early")].1, "private block receiver re-sign must invalidate early: {said:?}");
    assert!(
        !said[place(&said, "shapes")].1,
        "private block receiver re-sign must invalidate shapes: {said:?}"
    );
    codecs_equal_fresh(&directory, &bytes, "re-sign private block receiver");

    // 5. Private `callerLocation()` function: add, then re-sign keeping arity 1
    //    so `l.located` stays identical (pins `not l.located.has`).
    let loc_v1 = "\nfn privLocated(a: int) -> str:\n  f'${a}:${callerLocation()}'\n";
    let loc_v2 = "\nfn privLocated(b: int) -> int:\n  b.add(callerLocation().length(), saturate)\n";
    late_acc.push_str(loc_v1);
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(!said[place(&said, "early")].1, "private callerLocation fn add must invalidate early: {said:?}");
    assert!(
        !said[place(&said, "shapes")].1,
        "private callerLocation fn add must invalidate shapes: {said:?}"
    );
    codecs_equal_fresh(&directory, &bytes, "add private callerLocation fn");

    late_acc = late_acc.replace(loc_v1, loc_v2);
    std::fs::write(&late_path, &late_acc).unwrap();
    let (bytes, built) = outcome(&directory, &[]);
    let said = modules_said(&built);
    assert!(
        !said[place(&said, "early")].1,
        "private callerLocation fn re-sign must invalidate early: {said:?}"
    );
    assert!(
        !said[place(&said, "shapes")].1,
        "private callerLocation fn re-sign must invalidate shapes: {said:?}"
    );
    codecs_equal_fresh(&directory, &bytes, "re-sign private callerLocation fn");
}

/// Inserting lines above an unannotated struct keeps the json codecs' link
/// (`link cache codecs: kept`) because `codecsAliases` and `codec_types` are
/// placed after replay and `adoptType` for struct fields / aliases is unplaced.
#[test]
fn moving_unannotated_struct_keeps_json_codecs_link() {
    let directory = scratch_dir("moved-struct-keeps-codecs");
    program(&directory);
    edit(
        &directory,
        "shapes/shapes.lsc",
        "pub fn describe",
        "pub fn pad(n: int) -> int:\n  n.add(1, saturate)\n\npub struct PlainMoved:\n  code: int\n  msg: str\n\npub fn describe",
    );
    let (cold_bytes, cold) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&cold).as_deref(), Some("linked"), "{}", text(&cold.stderr));
    codecs_equal_fresh(&directory, &cold_bytes, "cold");

    // Insert lines in `pad` above `PlainMoved`: codecs stay kept and verify passes.
    edit(
        &directory,
        "shapes/shapes.lsc",
        "pub fn pad(n: int) -> int:\n  n.add(1, saturate)\n",
        "pub fn pad(n: int) -> int:\n  _ = 10.add(20, saturate)\n  _ = 30.add(40, saturate)\n  n.add(1, saturate)\n",
    );
    let (bytes, built) = outcome(&directory, &[]);
    assert_eq!(codecs_said(&built).as_deref(), Some("kept"), "{}", text(&built.stderr));
    codecs_equal_fresh(&directory, &bytes, "moved unannotated struct");
}

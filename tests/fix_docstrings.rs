//! `lsc fix --docstrings` (the docstring-lift design, the `docstrings`
//! rule): each tests/fix_docstrings/<name>.in.lsc rewrites to
//! <name>.out.lsc, a second run changes nothing, and the summary line
//! counts the blocks it converted and those it left as comments, by why.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fix_docstrings")
}

fn fix(path: &Path) -> Output {
    Command::new(lsc_test_compiler::path()).args(["fix", "--docstrings"]).arg(path).output().unwrap()
}

/// A fresh copy of fixture `name`, in a folder of its own for each call, so
/// tests that run at once never share a file. `name` may
/// name a subfolder, as `unparsed/twodocs`: the copy takes its last part.
fn copy(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fix-docstrings-{}-{n}", std::process::id()));
    // Empty, as `fresh_dir` makes it: some tests pass this folder to the
    // tool, which would read a file left from an earlier run.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let base = name.rsplit('/').next().unwrap_or(name);
    let path = dir.join(format!("{base}.lsc"));
    std::fs::copy(fixtures().join(format!("{name}.in.lsc")), &path).unwrap();
    path
}

/// Whether this process runs as root, which writes in a 0o555 folder (as
/// tests/fs_exists.rs and tests/fs_make_atomic.rs ask).
fn is_root() -> bool {
    Command::new("id").arg("-u").output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
}

/// A new empty folder of its own for each call.
fn fresh_dir(label: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("fix-docstrings-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(fixtures().join(name)).unwrap()
}

fn fix_args(args: &[&str], paths: &[&Path]) -> Output {
    Command::new(lsc_test_compiler::path()).arg("fix").args(args).args(paths).output().unwrap()
}

#[test]
fn kinds_rewrite_to_their_out_file_once() {
    let path = copy("kinds");
    let first = fix(&path);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert_eq!(
        String::from_utf8_lossy(&first.stderr),
        "lsc fix --docstrings: 5 comment blocks became docstrings in 1 file; left as comments: 1 published, 1 directive, 1 todo, 1 code, 1 license, 1 banner, 1 quotes\n"
    );
    let want = std::fs::read_to_string(fixtures().join("kinds.out.lsc")).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    let second = fix(&path);
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    assert!(
        String::from_utf8_lossy(&second.stderr).contains(": 0 comment blocks became docstrings in 0 files")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    // The rewrite is formatted, and `--check` names nothing more to do.
    let fmt = Command::new(lsc_test_compiler::path()).args(["fmt", "--check"]).arg(&path).output().unwrap();
    assert!(fmt.status.success(), "{}", String::from_utf8_lossy(&fmt.stderr));
}

/// `--check` writes nothing and exits 3, as `lsc fix`'s help says and its
/// other modes do; `--exit-changed` exits 3 after it changed a file; 1 is
/// left for errors and refusals.
#[test]
fn check_writes_nothing_and_exits_3() {
    let path = copy("kinds");
    let before = std::fs::read_to_string(&path).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .args(["fix", "--docstrings", "--check"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("would make 5 docstrings"));
    // It converted nothing, so its summary says the blocks would become
    // docstrings, not that they became them.
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("lsc fix --docstrings: 5 comment blocks would become docstrings in 1 file;")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    let changed = fix_args(&["--docstrings", "--exit-changed"], &[&path]);
    assert_eq!(changed.status.code(), Some(3), "{}", String::from_utf8_lossy(&changed.stderr));
    assert!(
        String::from_utf8_lossy(&changed.stderr)
            .contains("lsc fix --docstrings: 5 comment blocks became docstrings in 1 file;")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("kinds.out.lsc"));
    let again = fix_args(&["--docstrings", "--check"], &[&path]);
    assert_eq!(again.status.code(), Some(0), "{}", String::from_utf8_lossy(&again.stderr));
}

#[test]
fn docstrings_does_not_mix_with_other_modes() {
    let path = copy("kinds");
    let out = Command::new(lsc_test_compiler::path())
        .args(["fix", "--prod", "--docstrings"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("`--docstrings` makes only the docstrings rewrite")
    );
}

/// The edges a review named: a directive behind a second marker, a
/// block the Catalog's section check would refuse as a doc, an empty
/// block, a block under an older `///` doc (across a blank line, or
/// across an annotation from a converted block), and a run of four
/// slashes, and a bare-path marker a tool reads (`// icons/archive.svg`).
/// The result parses, and a second run changes nothing. A block between
/// an item's annotation and its header, under a doc that starts above the
/// annotation, is counted too: the three `///` docs below `@wire` and
/// `@json` as published, and the block below `@noinline` as documented,
/// as are the two blocks under an older `///` doc across a blank line
/// (`apart`, `detail`).
#[test]
fn edges_keep_what_a_tool_or_a_check_reads() {
    let path = copy("edges");
    let out = fix(&path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "lsc fix --docstrings: 2 comment blocks became docstrings in 1 file; left as comments: 6 published, 3 documented, 2 directive, 1 marker, 1 sections, 1 empty\n"
    );
    let want = std::fs::read_to_string(fixtures().join("edges.out.lsc")).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    let again = fix(&path);
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    assert!(
        String::from_utf8_lossy(&again.stderr).contains(": 0 comment blocks became docstrings in 0 files")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
    assert!(ast.status.success(), "{}", String::from_utf8_lossy(&ast.stderr));
}

/// A generated file, whose first line says so, is its generator's: the
/// rule changes none of it and counts it (from
/// lib/icons/lucide.lsc, whose `# icons/` lines tests/lib_icons.rs reads).
#[test]
fn a_generated_file_keeps_its_comments() {
    let path = copy("generated");
    let out = fix(&path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 generated\n"
    );
    let want = std::fs::read_to_string(fixtures().join("generated.out.lsc")).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
}

/// The checked-in modules our generators write, whose comments are `#`
/// lines, are generated files too: the rule changes none of them, so the
/// flag day leaves each as its generator writes it.
#[test]
fn the_checked_in_generated_modules_keep_their_comments() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (n, file) in [
        "lib/icons/lucide.lsc",
        "lib/ui/builders.lsc",
        "tests/json_schema/mixed/schemas.lsc",
        "tests/json_schema/tagged/schemas.lsc",
        "examples/web-notes/schemas/schemas.lsc",
        "tests/catalog/diagnostics-api/dispatch/dispatch.lsc",
    ]
    .iter()
    .enumerate()
    {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(text.starts_with("# Generated by"), "{file} starts with a `#` header");
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("fix-docstrings-generated-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("module.lsc");
        std::fs::write(&path, &text).unwrap();
        let out = fix(&path);
        assert!(out.status.success(), "{file}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 generated\n",
            "{file}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{file} is unchanged");
    }
}

/// A block above an annotation, where a `'''` docstring below the
/// annotation already documents the item, stays a comment: made a doc, it
/// would be the item's second, which the parse refuses. Before this, the
/// whole file failed with that parse error and kept every comment. The
/// file's other blocks still convert, and the run passes.
#[test]
fn a_block_above_an_annotation_over_a_docstring_stays() {
    let path = copy("below");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 1 comment block became a docstring in 1 file; left as comments: 1 documented\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("below.out.lsc"));
    let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
    assert!(ast.status.success(), "{}", String::from_utf8_lossy(&ast.stderr));
}

/// A folder argument stands for the `.lsc` files in it and in every folder
/// below it, as `lsc fmt` takes them: each one found is rewritten.
#[test]
fn a_folder_rewrites_the_files_below_it() {
    let dir = fresh_dir("folder");
    std::fs::create_dir_all(dir.join("sub/deeper")).unwrap();
    std::fs::write(dir.join("top.lsc"), fixture("kinds.in.lsc")).unwrap();
    std::fs::write(dir.join("sub/deeper/below.lsc"), fixture("edges.in.lsc")).unwrap();
    let out = fix_args(&["--docstrings"], &[&dir]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(stderr.contains(": 7 comment blocks became docstrings in 2 files"), "{stderr}");
    assert_eq!(std::fs::read_to_string(dir.join("top.lsc")).unwrap(), fixture("kinds.out.lsc"));
    assert_eq!(std::fs::read_to_string(dir.join("sub/deeper/below.lsc")).unwrap(), fixture("edges.out.lsc"));
}

/// A `.lsc` link found through a folder is refused, never followed, as
/// `lsc fmt` refuses one (fmt_tool.lsc, `fmtWalk`): the file it leads to,
/// outside the folder, keeps its comments.
#[test]
fn a_link_found_through_a_folder_is_refused_not_followed() {
    let dir = fresh_dir("link");
    std::fs::create_dir_all(dir.join("tree/sub")).unwrap();
    std::fs::create_dir_all(dir.join("outside")).unwrap();
    std::fs::write(dir.join("outside/target.lsc"), fixture("kinds.in.lsc")).unwrap();
    std::fs::write(dir.join("tree/own.lsc"), fixture("kinds.in.lsc")).unwrap();
    std::os::unix::fs::symlink("../../outside/target.lsc", dir.join("tree/sub/link.lsc")).unwrap();
    let out = fix_args(&["--docstrings"], &[&dir.join("tree")]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("sub/link.lsc` is a link"), "{stderr}");
    assert_eq!(std::fs::read_to_string(dir.join("outside/target.lsc")).unwrap(), fixture("kinds.in.lsc"));
    // The refusal stops the whole run: the folder's own file isn't
    // rewritten either.
    assert_eq!(std::fs::read_to_string(dir.join("tree/own.lsc")).unwrap(), fixture("kinds.in.lsc"));
    assert!(std::fs::symlink_metadata(dir.join("tree/sub/link.lsc")).unwrap().file_type().is_symlink());
}

/// A file with a setuid or sticky bit is left as it is, with an error that
/// names it, and the run exits 1, as `lsc fmt --write` stands aside for one;
/// `--check` says the same, and the summary counts neither file nor blocks.
/// It needs a file system that keeps at least one of the two bits on a
/// file its user owns, and fails, rather than pass having tested nothing,
/// where neither is kept; any user, root included, can run it.
#[test]
fn a_setuid_or_sticky_file_is_left_as_it_is() {
    use std::os::unix::fs::PermissionsExt;
    let mut ran = Vec::new();
    for (label, mode) in [("setuid", 0o4644), ("sticky", 0o1644)] {
        let path = copy("kinds");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        if std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777 != mode {
            eprintln!("{label}: this file system drops the bit; skipped");
            continue;
        }
        ran.push(label);
        // A write, and `--check`, which says what the write would do, each
        // of the file named itself and of its folder: the error, exit 1,
        // and a summary that counts no file and no block.
        let dir = path.parent().unwrap().to_path_buf();
        for (via, arg) in [("file", &path), ("folder", &dir)] {
            for args in [&["--docstrings"][..], &["--docstrings", "--check"][..]] {
                let out = fix_args(args, &[arg]);
                let stderr = String::from_utf8_lossy(&out.stderr);
                let at = format!("{label} {via} {args:?}");
                assert_eq!(out.status.code(), Some(1), "{at}: {stderr}");
                assert!(
                    stderr.contains(
                        "kinds.lsc: error: lsc fix --docstrings leaves a file with a setuid, setgid or sticky bit as it is"
                    ),
                    "{at}: {stderr}"
                );
                assert!(!stderr.contains("would make"), "{at}: {stderr}");
                let became = if args.contains(&"--check") { "would become" } else { "became" };
                assert!(
                    stderr.contains(&format!(
                        "lsc fix --docstrings: 0 comment blocks {became} docstrings in 0 files;"
                    )),
                    "{at}: {stderr}"
                );
                // The 5 blocks it would have converted count as unwritten.
                assert!(stderr.ends_with(", 5 unwritten\n"), "{at}: {stderr}");
            }
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("kinds.in.lsc"), "{label}");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777, mode, "{label}");
    }
    // No silent pass: a file system that drops both bits tests nothing.
    assert!(
        !ran.is_empty(),
        "this file system kept neither the setuid nor the sticky bit: nothing was tested"
    );
}

/// A file it can't write, here in a folder it can't write in, gets the
/// write's error and exit 1, keeps its text, and counts in the summary
/// as no file written, its blocks as unwritten, whether named itself or
/// found through a folder argument. Root can write in a 0o555 folder, so
/// under root no write fails: the test then checks what is true there, that
/// each write goes through, exits 0 and counts the file and its 5 blocks,
/// as tests/fs_exists.rs and tests/fs_make_atomic.rs branch on `is_root`.
/// Our CI runs the tests on its PR hosts over ssh as the hosts' CI user,
/// not root (the CI service's docs, the opening paragraphs and the user
/// manager section), as do agents' runs through a host reservation, so there the failure
/// is what it tests.
#[test]
fn a_failed_write_counts_no_file_and_exits_1() {
    use std::os::unix::fs::PermissionsExt;
    let path = copy("kinds");
    let dir = path.parent().unwrap().to_path_buf();
    // Gives the folder back its 0o755 when the test ends, a panic included.
    struct Writable(PathBuf);
    impl Drop for Writable {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    let _restore = Writable(dir.clone());
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    if is_root() {
        // Root writes in the 0o555 folder: each write goes through.
        for (label, arg) in [("file", &path), ("folder", &dir)] {
            std::fs::write(&path, fixture("kinds.in.lsc")).unwrap();
            let out = fix(arg);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "root, {label}: {stderr}");
            assert!(
                stderr.contains(": 5 comment blocks became docstrings in 1 file;"),
                "root, {label}: {stderr}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("kinds.out.lsc"), "root, {label}");
        }
        return;
    }
    // Any other user who can still write in it would test nothing here:
    // fail, as the setuid/sticky test does when nothing ran.
    let probe = dir.join("probe");
    let writable = std::fs::write(&probe, "x").is_ok();
    let _ = std::fs::remove_file(&probe);
    assert!(!writable, "the 0o555 folder stayed writable for a user who is not root: nothing was tested");
    // The file named itself (a write by path), then found through its
    // folder (a write through the held folder): both writes fail.
    for (label, arg) in [("file", &path), ("folder", &dir)] {
        let out = fix(arg);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{label}: {stderr}");
        assert!(stderr.contains("kinds.lsc"), "{label}: {stderr}");
        // Read back after the failed write, the file holds its old text,
        // and the error line says so.
        assert!(stderr.contains(" (the file is unchanged)\n"), "{label}: {stderr}");
        assert!(stderr.contains(": 0 comment blocks became docstrings in 0 files;"), "{label}: {stderr}");
        assert!(stderr.ends_with(", 5 unwritten\n"), "{label}: {stderr}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("kinds.in.lsc"), "{label}");
    }
}

/// A block above an annotation whose item header shares its line, as
/// `@op("a.b") fn a():`, converts: the search for a doc below the
/// annotation ends at the header's line, so the next item's `'''`
/// docstring or `///` doc is not taken for this item's.
/// Where the next item has a `'''` docstring, main converted it too.
/// Where it has a `///` doc, main left the block a comment counted as
/// `published`, so this is a change from main, and the flag day's counts
/// differ from it.
#[test]
fn a_one_line_annotation_ends_the_search_for_a_doc_below() {
    let path = copy("oneline");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 2 comment blocks became docstrings in 1 file; left as comments: 1 published\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("oneline.out.lsc"));
    let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
    assert!(ast.status.success(), "{}", String::from_utf8_lossy(&ast.stderr));
}

/// The mirror cases: a `'''` docstring above an annotation with a `//`
/// block below it, and a docstring between two annotations with a block
/// above and one below. The docstring documents the item, so each block
/// stays a comment, is counted as `documented`, and the file is left as
/// it is and still parses.
#[test]
fn blocks_around_an_annotations_docstring_stay_and_are_counted() {
    let path = copy("mirror");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 3 documented\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("mirror.in.lsc"));
    let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
    assert!(ast.status.success(), "{}", String::from_utf8_lossy(&ast.stderr));
}

/// A block between an item's annotation and its header, under a block
/// above the annotation that stays a comment for its own reason (a TODO
/// note here), can't be the item's doc and nothing else documents the
/// item: it counts as annotated, not documented. The file is left as it
/// is.
#[test]
fn a_block_below_an_annotation_under_a_kept_block_counts_as_annotated() {
    let path = copy("annotated");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 annotated, 1 todo\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("annotated.in.lsc"));
}

/// The search for an item's doc stops at the item before, here one whose
/// annotation holds its header (`@noinline fn old():`): its TODO block is
/// not the next item's doc. `Current.` converts and is the next item's
/// doc, so `Detail.`, below that item's annotation, counts as documented,
/// not annotated.
#[test]
fn an_inline_annotated_item_before_ends_the_search_for_a_doc() {
    let path = copy("nextitem");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 1 comment block became a docstring in 1 file; left as comments: 1 documented, 1 todo\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("nextitem.out.lsc"));
    let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
    assert!(ast.status.success(), "{}", String::from_utf8_lossy(&ast.stderr));
}

/// A block inside an annotation's brackets, before its closing line, is
/// below the annotation: the item's doc search reads only what comes
/// before it, so the annotation, still open there, is the item's own and
/// its TODO block above is the item's doc, which stays a comment. The
/// block counts as annotated. The file is left as it is.
#[test]
fn a_block_inside_an_annotations_brackets_counts_as_annotated() {
    let path = copy("inbrackets");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 annotated, 1 todo\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("inbrackets.in.lsc"));
}

/// A block inside an annotation's brackets, above its closing line, with no
/// block above the annotation, stays a comment counted as annotated: made
/// a docstring there, as main made it, the file parsed but `lsc fmt` moved
/// the docstring into the annotation and refused it. A `///` block there
/// counts as published. The files are left as they are, and still parse.
#[test]
fn a_block_inside_an_annotations_brackets_stays_a_comment() {
    for (name, kept) in [("bracketonly", "1 annotated"), ("bracketpub", "1 published")] {
        let path = copy(name);
        let out = fix(&path);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {stderr}");
        assert_eq!(
            stderr,
            format!(
                "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: {kept}\n"
            ),
            "{name}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture(&format!("{name}.in.lsc")), "{name}");
        let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
        assert!(ast.status.success(), "{name}: {}", String::from_utf8_lossy(&ast.stderr));
    }
}

/// An item before whose annotation spans lines holds a TODO block inside
/// its brackets, before its closing line. The next item's doc search never
/// enters that annotation, so the TODO is not taken for the next item's
/// doc: `Current.` converts and is its doc, and `Detail.`, below its
/// annotation, counts as documented. The TODO block, inside brackets,
/// stays a comment counted by its own reason. For a struct, a fn and a
/// field before.
#[test]
fn a_block_inside_the_annotation_of_an_item_before_is_not_the_next_items_doc() {
    for name in ["prevstruct", "prevfn", "prevfield"] {
        let path = copy(name);
        let out = fix(&path);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {stderr}");
        assert_eq!(
            stderr,
            "lsc fix --docstrings: 1 comment block became a docstring in 1 file; left as comments: 1 documented, 1 todo\n",
            "{name}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture(&format!("{name}.out.lsc")), "{name}");
        let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
        assert!(ast.status.success(), "{name}: {}", String::from_utf8_lossy(&ast.stderr));
    }
}

/// A block inside nested brackets of an annotation's arguments stays a
/// comment counted as annotated: a list argument closing on the line with
/// `)` and the header, a list closing on its own line before `)` and the
/// header, and a list inside a field's one-line `@wire(...)`. Main made
/// each a docstring, which `lsc fmt` then refused. The files are left as
/// they are, and still parse.
#[test]
fn a_block_inside_nested_annotation_brackets_stays_a_comment() {
    for name in ["nestlist", "nestsplit", "nestfield"] {
        let path = copy(name);
        let out = fix(&path);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {stderr}");
        assert_eq!(
            stderr,
            "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 annotated\n",
            "{name}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture(&format!("{name}.in.lsc")), "{name}");
        let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
        assert!(ast.status.success(), "{name}: {}", String::from_utf8_lossy(&ast.stderr));
    }
}

/// In a braced body (`struct S { ... }`, `interface I { ... }`), a block
/// inside an annotation's arguments stays a comment counted as
/// annotated, as at the top: in a field's multi-line `@json(`, an
/// interface method's `@op(`, and a list inside a field's `@wire(`. Main
/// made each a docstring that `lsc fmt` then refused. The files are left
/// as they are, and parse.
#[test]
fn a_block_inside_annotation_brackets_in_a_braced_body_stays_a_comment() {
    for name in ["bracestruct", "braceiface", "bracenest"] {
        let path = copy(name);
        let out = fix(&path);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {stderr}");
        assert_eq!(
            stderr,
            "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 annotated\n",
            "{name}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture(&format!("{name}.in.lsc")), "{name}");
        let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
        assert!(ast.status.success(), "{name}: {}", String::from_utf8_lossy(&ast.stderr));
    }
}

/// In a braced body, a block above a field's annotation still converts,
/// as at the top.
#[test]
fn a_block_above_an_annotation_in_a_braced_body_converts() {
    let path = copy("bracedoc");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 1 comment block became a docstring in 1 file; left as comments: none\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("bracedoc.out.lsc"));
}

/// An annotation that starts on a body opener's line, after `{` or an
/// inline `:`, with a block inside its arguments: the parser's annotation
/// ranges place the block inside them, so it stays a comment counted as
/// annotated. A braced struct's first field, a braced interface's first
/// method, a field after an inline `:`, and a list argument. Main made
/// each a docstring that `lsc fmt` then refused. The files are left as
/// they are.
#[test]
fn a_block_inside_an_annotation_on_a_body_openers_line_stays_a_comment() {
    for name in ["openstruct", "openiface", "opencolon", "opennested"] {
        let path = copy(name);
        let out = fix(&path);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {stderr}");
        assert_eq!(
            stderr,
            "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 annotated\n",
            "{name}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture(&format!("{name}.in.lsc")), "{name}");
    }
}

/// Whatever `lsc fix --docstrings` makes of each fixture that parses and
/// whose original `lsc fmt --write` accepts, `lsc fmt --write` accepts
/// too: it formats the result, of the fixtures fmt_repo lists as
/// unformatted too, and its whole check of its own output passes (it
/// parses, to the same program), so no fixture's layout turns a file
/// `lsc fmt` formats into one it can't. (`--check` only compares texts,
/// so it would not catch a refusal.) The originals `lsc fmt` already
/// refuses are skipped, as `dsRefusal` does not blame the rewrite for
/// them; they are named here, so a new one fails until it is explained:
/// `bracketpub`, `argjoin` and `argjoinpub`, whose `///` inside an
/// annotation's arguments `lsc fmt` would lay out where it changes the
/// syntax tree. The two fixtures that don't parse, on purpose, sit in
/// `unparsed/`, which this reads no fixture from. Each run works on its
/// own copy.
#[test]
fn lsc_fmt_accepts_every_rewrite() {
    let mut names: Vec<String> = std::fs::read_dir(fixtures())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter_map(|n| n.strip_suffix(".in.lsc").map(str::to_string))
        .collect();
    names.sort();
    assert!(names.len() > 20, "{names:?}");
    let fmt_write = |path: &Path| {
        Command::new(lsc_test_compiler::path()).args(["fmt", "--write"]).arg(path).output().unwrap()
    };
    let mut checked = Vec::new();
    let mut refused_as_they_are = Vec::new();
    for name in names {
        if !fmt_write(&copy(&name)).status.success() {
            refused_as_they_are.push(name);
            continue;
        }
        let path = copy(&name);
        let out = fix(&path);
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let fmt = fmt_write(&path);
        assert!(
            fmt.status.success(),
            "{name}: lsc fmt refused the rewrite: {}",
            String::from_utf8_lossy(&fmt.stderr)
        );
        checked.push(name);
    }
    assert_eq!(
        refused_as_they_are,
        ["argjoin", "argjoinpub", "bracketpub"],
        "originals lsc fmt refuses, each to be explained above"
    );
    assert!(checked.len() > 20, "only these were checked: {checked:?}");
}

/// Every `///` block counts as published, wherever it sits, as one right above an item under an older `///` doc across a
/// blank line does. The file is left as it is.
#[test]
fn a_published_block_under_an_older_doc_counts_as_published() {
    let path = copy("twopublished");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 published\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("twopublished.in.lsc"));
}

/// A docstring written as an annotated function's first body line
/// documents it (the lexer's `liftDocstrings`), so a block above the
/// annotation stays a comment and counts as documented, with the
/// annotation on its own line or on the header's line. The file is left as
/// it is.
#[test]
fn a_body_docstring_keeps_the_block_above_the_annotation() {
    let path = copy("bodydoc");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 2 documented\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("bodydoc.in.lsc"));
}

/// A file that doesn't parse as it is, here with a `///` doc above an
/// annotation and a `'''` docstring below it, two docs for one item, gets
/// its parse error and the run exits 1. Its `///` line is a block on main
/// too, which is why main errored here as well; `syntaxerr` is the case
/// with no block, which main passed silently.
#[test]
fn a_file_that_does_not_parse_gets_its_error() {
    let path = copy("unparsed/twodocs");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(&format!("{}:3:1: error: a docstring documents", path.display())), "{stderr}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("unparsed/twodocs.in.lsc"));
}

/// A file with a syntax error and no comment block to convert gets its
/// parse error and exit 1, where main passed it with exit 0: the new path
/// the upgrade entry names.
#[test]
fn a_syntax_error_with_no_block_gets_its_error() {
    let path = copy("unparsed/syntaxerr");
    for args in [&["--docstrings"][..], &["--docstrings", "--check"][..]] {
        let out = fix_args(args, &[&path]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(stderr.contains(&format!("{}:1:12: error: expected a name", path.display())), "{stderr}");
        let became = if args.contains(&"--check") { "would become" } else { "became" };
        assert!(stderr.contains(&format!(": 0 comment blocks {became} docstrings in 0 files;")), "{stderr}");
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("unparsed/syntaxerr.in.lsc"));
}

/// A block above a `'''` docstring written above the item counts as
/// documented, as one above a body docstring does, for a docstring of one
/// line or several. The file is left as it is.
#[test]
fn a_block_above_a_docstring_above_the_item_counts_as_documented() {
    let path = copy("docabove");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 2 documented\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("docabove.in.lsc"));
}

/// A block below a `///` doc counts as documented only where that doc is
/// an item's: above `fn one` it does, but above a statement in the body,
/// where the `///` line documents nothing, the block is counted nowhere,
/// as on main. The file is left as it is.
#[test]
fn a_block_below_a_doc_above_a_statement_counts_nowhere() {
    let path = copy("bodystmt");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: 1 documented\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("bodystmt.in.lsc"));
}

/// A `///` line between an item's annotation and its header joins the
/// doc above the annotation in one doc node, which starts above the
/// annotation: a block under that line, above the header, still counts,
/// as documented. The file is left as it is.
#[test]
fn a_block_under_a_doc_line_that_joins_the_items_doc_counts_as_documented() {
    assert_left_as_it_is("annotjoin", "1 published, 1 documented");
}

/// As `annotjoin`, with a `///` block under that line: it counts as
/// published. The file is left as it is.
#[test]
fn a_doc_block_under_a_doc_line_that_joins_the_items_doc_counts_as_published() {
    assert_left_as_it_is("annotjoinpub", "2 published");
}

/// A `///` line inside an annotation's arguments, at the item's column,
/// joins the doc above the annotation too: a block under it, indented
/// with the arguments, counts as documented. The file is left as it is.
#[test]
fn a_block_in_arguments_under_a_doc_line_that_joins_the_items_doc_counts_as_documented() {
    assert_left_as_it_is("argjoin", "1 published, 1 documented");
}

/// As `argjoin`, with a `///` block under that line: it counts as
/// published. The file is left as it is.
#[test]
fn a_doc_block_in_arguments_under_a_doc_line_that_joins_the_items_doc_counts_as_published() {
    assert_left_as_it_is("argjoinpub", "2 published");
}

/// Runs `lsc fix --docstrings` on a copy of fixture `name`, which it leaves
/// as it is, and checks it exits 0 with `left` as the summary's kept counts.
fn assert_left_as_it_is(name: &str, left: &str) {
    let path = copy(name);
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{name}: {stderr}");
    assert_eq!(
        stderr,
        format!(
            "lsc fix --docstrings: 0 comment blocks became docstrings in 0 files; left as comments: {left}\n"
        ),
        "{name}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture(&format!("{name}.in.lsc")), "{name}");
}

/// An error beats `--check`'s 3: over a file it can't read (not UTF-8) and
/// one it would change, the run exits 1, writes nothing, and still names
/// the one it would change.
#[test]
fn an_error_beats_checks_exit_3() {
    let would = copy("kinds");
    let unreadable = would.with_file_name("unreadable.lsc");
    std::fs::write(&unreadable, [0x66u8, 0x6e, 0x20, 0xff, 0xfe, 0x0a]).unwrap();
    let out = fix_args(&["--docstrings", "--check"], &[&unreadable, &would]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(&unreadable.display().to_string()), "{stderr}");
    assert!(stderr.contains(&format!("{}: would make 5 docstrings", would.display())), "{stderr}");
    // The summary counts the one file it would write, not the unreadable one.
    let one_file = "lsc fix --docstrings: 5 comment blocks would become docstrings in 1 file;";
    assert!(stderr.contains(one_file), "{stderr}");
    assert_eq!(std::fs::read_to_string(&would).unwrap(), fixture("kinds.in.lsc"));
    // So does a write: the unreadable file is no file written.
    let out = fix_args(&["--docstrings"], &[&unreadable, &would]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("lsc fix --docstrings: 5 comment blocks became docstrings in 1 file;"),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&would).unwrap(), fixture("kinds.out.lsc"));
}

/// A file it can't read, found through a folder argument (read through the
/// held folder), gets its error too; the folder's other file is still
/// rewritten, and the summary counts only it.
#[test]
fn an_unreadable_file_found_through_a_folder_gets_its_error() {
    let would = copy("kinds");
    let dir = would.parent().unwrap().to_path_buf();
    std::fs::write(dir.join("unreadable.lsc"), [0x66u8, 0x6e, 0x20, 0xff, 0xfe, 0x0a]).unwrap();
    let out = fix(&dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("unreadable.lsc"), "{stderr}");
    assert!(
        stderr.contains("lsc fix --docstrings: 5 comment blocks became docstrings in 1 file;"),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&would).unwrap(), fixture("kinds.out.lsc"));
}

/// `// First.` above `@noinline fn first()` converts, as on main, and
/// `--check` reports it; the next item's `'''Second.'''` is not taken for
/// `first`'s doc.
#[test]
fn a_block_above_a_same_line_annotation_converts() {
    let checked = copy("sameline");
    let out = fix_args(&["--docstrings", "--check"], &[&checked]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(stderr.contains(&format!("{}: would make 1 docstring\n", checked.display())), "{stderr}");
    assert_eq!(std::fs::read_to_string(&checked).unwrap(), fixture("sameline.in.lsc"));
    let path = copy("sameline");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 1 comment block became a docstring in 1 file; left as comments: none\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("sameline.out.lsc"));
}

/// A block above a field annotated on the field's line converts though
/// the next field has a `'''` docstring, and a block above a struct
/// annotated on the struct's line converts though the struct's members
/// are documented, with `'''` or `///`.
#[test]
fn inline_annotated_fields_and_structs_stop_at_their_own_line() {
    let path = copy("inline");
    let out = fix(&path);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "lsc fix --docstrings: 2 comment blocks became docstrings in 1 file; left as comments: 1 published\n"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("inline.out.lsc"));
    let ast = Command::new(lsc_test_compiler::path()).arg("ast").arg(&path).output().unwrap();
    assert!(ast.status.success(), "{}", String::from_utf8_lossy(&ast.stderr));
}

/// `--docstrings` with `--str` refuses to run, and changes nothing.
#[test]
fn docstrings_with_str_refuses() {
    let path = copy("kinds");
    let out = fix_args(&["--docstrings", "--str"], &[&path]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("lsc fix: `--docstrings` makes only the docstrings rewrite and does not mix with `--prod`, `--fmt`, `--fluent`, `--flag-catch` or `--str`"),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture("kinds.in.lsc"));
}

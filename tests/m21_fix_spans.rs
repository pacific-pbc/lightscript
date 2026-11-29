//! `lsc fix` changes only the text it rewrites (RC3): every other byte of a
//! file stays as it was, whether or not the file is in `lsc fmt` form, so a
//! pin bump's diff holds only its fixes. A second fix changes nothing.
//! `lsc fix --fmt` also formats each file, as `lsc fix` did before.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

struct Workspace(PathBuf);

impl Workspace {
    /// A project of its own: its `.git` makes it the root `lsc fix` logs
    /// in (`.lightscript/fix.log`), not the checkout that holds it.
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("m21-fix-spans")
            .join(format!("{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        for (file, text) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self(dir)
    }

    /// `args` in the workspace, with `lsc fix`'s log in it, which
    /// .cargo/config.toml turns off for the tests (`LSC_FIX_LOG`).
    fn lsc(&self, args: &[&str]) -> Output {
        Command::new(lsc_test_compiler::path())
            .current_dir(&self.0)
            .args(args)
            .env("XDG_CACHE_HOME", self.0.join(".cache"))
            .env("LSC_RUN_CACHE", "off")
            .env_remove("LSC_FIX_LOG")
            .output()
            .unwrap()
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn assert_files(&self, files: &[(&str, &str)]) {
        for (file, text) in files {
            assert_eq!(self.read(file), *text, "{file}");
        }
    }

    /// `lsc fix <args>` succeeds and leaves the files as `fixed`; a second
    /// fix writes nothing, and `--check` then finds nothing to change.
    fn fix(&self, args: &[&str], fixed: &[(&str, &str)]) {
        let mut fix = vec!["fix"];
        fix.extend(args);
        let output = self.lsc(&fix);
        assert!(output.status.success(), "{}", stderr(&output));
        self.assert_files(fixed);
        let again = self.lsc(&fix);
        assert!(again.status.success(), "{}", stderr(&again));
        self.assert_files(fixed);
        fix.insert(1, "--check");
        let check = self.lsc(&fix);
        assert!(check.status.success(), "{}", stderr(&check));
        assert!(!stderr(&check).contains("would fix"), "{}", stderr(&check));
    }

    /// The program's standard output, natively and, where node is
    /// installed, on node: each must be `expected`.
    fn assert_runs(&self, args: &[&str], expected: &str) {
        let mut run = vec!["run"];
        run.extend(args);
        let native = self.lsc(&run);
        assert!(native.status.success(), "native: {}", stderr(&native));
        assert_eq!(String::from_utf8_lossy(&native.stdout), expected, "native");
        if !node_available() {
            eprintln!("node is not installed: the node run is skipped");
            return;
        }
        run.splice(1..1, ["--target", "node"]);
        let node = self.lsc(&run);
        assert!(node.status.success(), "node: {}", stderr(&node));
        assert_eq!(String::from_utf8_lossy(&node.stdout), expected, "node");
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn node_available() -> bool {
    Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success())
}

/// `text` as `lsc fmt` formats it, from a workspace named `name`.
fn formatted(name: &str, text: &str) -> String {
    let workspace = Workspace::new(name, &[("main.lsc", text)]);
    let output = workspace.lsc(&["fmt", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    String::from_utf8(output.stdout).unwrap()
}

/// Not in `lsc fmt` form: braces, runs of spaces, a tab, blank lines, a
/// trailing space, a CRLF line among LF lines and no line break at the end.
/// Each old spelling sits where the formatter would move or respace it, and
/// a comment and a string hold the same characters, which stay.
const MESSY: &str = "// helpers, not in `lsc fmt` form: ... and … and x -> x\n\
fn later():   ...\n\
fn get_label(  n: int ) -> str {   f'n=${n}'   }\n\
fn found() -> str | null:    \"found\"\n\
\n\
\n\
fn main[proc, log, task]()  {\n\
\x20   pid   =\tproc.pid()      // proc.pid() stays in a comment\n\
\x20 _ <= log.out( pid > 0 )   \r\n\
\x20 with tasks.all:\n\
\x20     pending  = task found()\n\
\x20     if label := <= pending: _ <= log.out(label)\n\
\x20 later( )\n\
\x20 xs = [1,2,3].map(n -> n)\n\
\x20 _ <= log.out(xs.length( ))\n\
\x20 _ <= log.out(f'${get_label(1)} ... … tasks:')\n\
}";

/// `MESSY` with each old spelling rewritten, and nothing else.
const MESSY_FIXED: &str = "// helpers, not in `lsc fmt` form: ... and … and x -> x\n\
fn later():   pass\n\
fn getLabel(  n: int ) -> str {   f'n=${n}'   }\n\
fn found() -> str | null:    \"found\"\n\
\n\
\n\
fn main[proc, log, task]()  {\n\
\x20   pid   =\tproc.selfPid()      // proc.pid() stays in a comment\n\
\x20 _ <= log.out( pid > 0 )   \r\n\
\x20 tasks.all:\n\
\x20     pending  = task found()\n\
\x20     if label <:= pending: _ <= log.out(label)\n\
\x20 later( )\n\
\x20 xs = [1,2,3].map(n => n)\n\
\x20 _ <= log.out(xs.length( ))\n\
\x20 _ <= log.out(f'${getLabel(1)} ... … tasks:')\n\
}";

const MESSY_OUTPUT: &str = "true\nfound\n3\nn=1 ... … tasks:\n";

#[test]
fn a_fix_changes_only_the_text_it_rewrites() {
    // The fixed file is still not in `lsc fmt` form: fix left its layout.
    assert_ne!(formatted("messy-formatted", MESSY_FIXED), MESSY_FIXED);
    let workspace = Workspace::new("messy", &[("main.lsc", MESSY)]);
    let check = workspace.lsc(&["fix", "--check", "main.lsc"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    // Each edit, at its line, and only the text each rewrites: the tab,
    // the runs of spaces and the CRLF line stay (src/fix_files/report.rs).
    let log = stderr(&check);
    let rules = log
        .strip_prefix(
            "main.lsc: would fix\n\
             main.lsc:2: `fn later():   ...` -> `fn later():   pass`  [pass-statement]\n\
             main.lsc:3: `fn get_label(  n: int ) -> str {   f'n=${n}'   }` -> `fn getLabel(  n: int ) -> str {   f'n=${n}'   }`  [camel-case-functions]\n\
             main.lsc:8: `pid   =\tproc.pid()      // proc.pid() stays in a comment` -> `pid   =\tproc.selfPid()      // proc.pid() stays in a comment`  [proc-self-pid]\n\
             main.lsc:10: `with tasks.all:` -> `tasks.all:`  [task-group-call]\n\
             main.lsc:12: `if label := <= pending: _ <= log.out(label)` -> `if label <:= pending: _ <= log.out(label)`  [wait-bind]\n\
             main.lsc:14: `xs = [1,2,3].map(n -> n)` -> `xs = [1,2,3].map(n => n)`  [arrow-closures]\n\
             main.lsc:16: `_ <= log.out(f'${get_label(1)} ... … tasks:')` -> `_ <= log.out(f'${getLabel(1)} ... … tasks:')`  [camel-case-functions]\n",
        )
        .and_then(|rest| rest.strip_suffix("lsc fix: would make 7 edits in 1 file; check only, so no files or logs were written\n"))
        .unwrap_or_else(|| panic!("{log}"));
    // The terminal has the file's line, then a line for each rule that made
    // an edit, as the log does, and the count.
    let ids: Vec<&str> = rules.lines().map(|line| line.split(' ').nth(2).unwrap()).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        [
            "arrow-closures",
            "camel-case-functions",
            "pass-statement",
            "proc-self-pid",
            "task-group-call",
            "wait-bind"
        ],
        "{rules}"
    );
    assert!(!workspace.0.join(".lightscript").exists());
    workspace.assert_files(&[("main.lsc", MESSY)]);
    workspace.fix(&["main.lsc"], &[("main.lsc", MESSY_FIXED)]);
    workspace.assert_runs(&["main.lsc"], MESSY_OUTPUT);
}

/// `--fmt` keeps the old behaviour: fix, then format each whole file.
#[test]
fn fmt_also_formats_each_file() {
    let workspace = Workspace::new("messy-fmt", &[("main.lsc", MESSY)]);
    let check = workspace.lsc(&["fix", "--check", "--fmt", "main.lsc"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    let listed = stderr(&check);
    assert!(listed.starts_with("main.lsc: would fix or format\nmain.lsc:2: "), "{listed}");
    assert!(
        listed.ends_with(
            "lsc fix: would make 4 edits in 1 file; check only, so no files or logs were written\n"
        ),
        "{listed}"
    );
    // The fixes and the formatting, as blocks and lines, and the line
    // breaks, which the formatter makes CRLF as the one CRLF line was.
    let log = stderr(&check);
    assert!(log.starts_with("main.lsc: would fix or format\nmain.lsc:2:  [pass-statement, camel-case-functions]\n  - fn later():   ...\n"), "{log}");
    assert!(log.contains("\nmain.lsc:1: the line breaks of 3 lines: LF -> CRLF\nlsc fix: "), "{log}");
    assert!(
        log.ends_with(
            "\nlsc fix: would make 4 edits in 1 file; check only, so no files or logs were written\n"
        ),
        "{log}"
    );
    let formatted = formatted("messy-fmt-formatted", MESSY_FIXED);
    workspace.fix(&["--fmt", "main.lsc"], &[("main.lsc", &formatted)]);
    workspace.assert_runs(&["main.lsc"], MESSY_OUTPUT);
    // A file with nothing to fix is left alone, unless `--fmt` formats it.
    let workspace = Workspace::new("clean-but-messy", &[("main.lsc", MESSY_FIXED)]);
    workspace.fix(&["main.lsc"], &[("main.lsc", MESSY_FIXED)]);
    let check = workspace.lsc(&["fix", "--fmt", "--check", "main.lsc"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    // Only formatting, which has no rule.
    let log = stderr(&check);
    assert!(log.starts_with("main.lsc: would fix or format\nmain.lsc:2:\n  - fn later():   pass\n"), "{log}");
    assert!(log.contains("\nmain.lsc:13: `later( )` -> `later()`\n"), "{log}");
    assert!(
        log.ends_with(
            "main.lsc:1: the line breaks of 10 lines: LF -> CRLF\nlsc fix: would make 10 edits in 1 file; check only, so no files or logs were written\n"
        ),
        "{log}"
    );
    workspace.assert_files(&[("main.lsc", MESSY_FIXED)]);
}

/// A program with imports: each file keeps every byte the fix did not
/// rewrite, a file without a final line break among them, and a dependency
/// that is current but not in `lsc fmt` form, as lsc's own lib/search is,
/// is not reported.
#[test]
fn files_of_a_linked_program_change_only_at_their_fixes() {
    let main = "import util\nimport ext\n\n\nfn main[log, proc]()  {\n  _ <= log.out(  util.twice( 3 ).bit_and(7) )   // bit_and stays\n  _ <= log.out(ext.size(  ))\n  _ <= log.out(proc.pid() > 0)\n}\n";
    let twice = "pub fn twice(n: int in 0..100) -> int:    n.bit_or(0) * 2";
    let helper = "fn helper() -> int:\r\n  [1].map(x -> x).length()\r\n";
    let dep = "pub fn size()->int   {  [1,  2].length()  }\n";
    let files = [
        ("app/main.lsc", main),
        ("app/util/a.lsc", twice),
        ("app/util/b.lsc", helper),
        ("dep/size.lsc", dep),
    ];
    let fixed = [
        ("app/main.lsc", main.replace(".bit_and(", ".bitAnd(").replace("proc.pid()", "proc.selfPid()")),
        ("app/util/a.lsc", twice.replace(".bit_or(", ".bitOr(")),
        ("app/util/b.lsc", helper.replace("x -> x", "x => x")),
        ("dep/size.lsc", dep.to_string()),
    ];
    let fixed: Vec<(&str, &str)> = fixed.iter().map(|(file, text)| (*file, text.as_str())).collect();
    let workspace = Workspace::new("linked", &files);
    let check = workspace.lsc(&["fix", "--check", "app", "--dep", "ext=dep"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    let listed = stderr(&check);
    for (file, _) in &files[..3] {
        assert!(listed.contains(&format!("{file}: would fix\n")), "{listed}");
    }
    assert!(!listed.contains("dep/size.lsc"), "{listed}");
    workspace.assert_files(&files);
    workspace.fix(&["app", "--dep", "ext=dep"], &fixed);
    workspace.assert_runs(&["app", "--dep", "ext=dep"], "6\n2\ntrue\n");
    // Optional formatting remains named-root-only; the dependency is neither
    // proposed for formatting nor changed.
    let check = workspace.lsc(&["fix", "--check", "--fmt", "app", "--dep", "ext=dep"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    assert!(!stderr(&check).contains("dep/size.lsc"), "{}", stderr(&check));
    workspace.assert_files(&fixed);
}

/// `--prod` rewrites each `print` token to `log.out`, and nothing else.
#[test]
fn prod_changes_only_each_print() {
    let source = "fn main[log]()  {\n    print( 1 )   // print stays\n  print(\"print\")}";
    let fixed = "fn main[log]()  {\n    _ <= log.out( 1 )   // print stays\n  _ <= log.out(\"print\")}";
    let workspace = Workspace::new("prod", &[("main.lsc", source)]);
    workspace.fix(&["main.lsc"], &[("main.lsc", source)]);
    workspace.fix(&["--prod", "main.lsc"], &[("main.lsc", fixed)]);
    workspace.assert_runs(&["main.lsc"], "1\nprint\n");
}

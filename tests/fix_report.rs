//! `lsc fix` logs each edit it makes (L1.3) to `.lightscript/fix.log` at
//! the project's root: a line for each file it changes, then each edit at
//! its line with the text before and after. The terminal gets a summary
//! (Nov 5): a line for each rule that made an edit, and a last line
//! that counts the edits and names the log (a `--check` run's last line says
//! instead that no files or logs were written). `--check` prints the same edits
//! to the terminal without creating metadata, numbered as the file on disk still is. It exits
//! 0 when nothing is left to fix, 3 when `--check` would change a file or,
//! with `--exit-changed`, when it changed one. `LSC_FIX_LOG=off`, which
//! .cargo/config.toml sets for the other tests, writes no log and prints
//! each edit.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

struct Workspace(PathBuf);

impl Workspace {
    /// A project of its own: its `.git` makes it the root `lsc fix` logs
    /// in, not the checkout that holds the test's folder.
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("fix-report")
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

    /// `args` in the workspace, with the log at the project's root, which
    /// .cargo/config.toml turns off for the tests (`LSC_FIX_LOG`).
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(lsc_test_compiler::path());
        command
            .current_dir(&self.0)
            .args(args)
            .env("XDG_CACHE_HOME", self.0.join(".cache"))
            .env("LSC_RUN_CACHE", "off")
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env_remove("LSC_FIX_LOG");
        command
    }

    fn lsc(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// `args` with `LSC_FIX_LOG` set to `value`.
    fn lsc_log(&self, value: &str, args: &[&str]) -> Output {
        self.command(args).env("LSC_FIX_LOG", value).output().unwrap()
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }

    /// The log, after its first line, which names the run, `lsc fix
    /// <args>`, and the folder it ran in.
    fn log(&self, args: &str) -> String {
        let log = self.read(".lightscript/fix.log");
        let (first, rest) = log.split_once('\n').unwrap();
        let here = std::fs::canonicalize(&self.0).unwrap();
        assert_eq!(
            first,
            format!("# `lsc fix {args}`, run in {}: each path below is from there", here.display())
        );
        rest.to_string()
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

const MAIN: &str = "import creds\n\nfn main[proc, log]():\n  _ <= log.out(creds.token() + helper())\n  _ <= log.out(selfId() > 0)\n";
const OTHER: &str =
    "fn helper() -> int in 0..50:\n  creds.token()\n\nfn selfId[proc]() -> int:\n  proc.pid()\n";
const CREDS: &str = "pub fn token() -> int in 0..50:\n  21\n";
const PROGRAM: &str = "fn main[proc, log]():\n  _ <= log.out(proc.pid() > 0)\n";

const IMPORTS: &str = "lsc fix: per-file-imports at 1 place: a file gets the imports it uses that another file of its module wrote\n";
const PID: &str = "lsc fix: proc-self-pid at 1 place: `proc.pid()` is `proc.selfPid()`\n";

/// A renamed built-in's old spelling, `proc.pid()`, and an import that
/// only another file of the folder wrote: `--check` prints both edits at
/// the lines the file has on disk, and `lsc fix` logs them at the lines
/// it wrote, below the import it added. A dry run creates no metadata.
#[test]
fn lsc_fix_logs_each_edit_and_prints_a_summary_with_and_without_check() {
    let workspace = Workspace::new(
        "edits",
        &[("app/main.lsc", MAIN), ("app/other.lsc", OTHER), ("app/creds/c.lsc", CREDS)],
    );
    let check = workspace.lsc(&["fix", "--check", "app"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    assert!(check.stdout.is_empty());
    assert_eq!(
        stderr(&check),
        format!(
            "app/other.lsc: would fix\n\
             lsc fix: would add 1 import to 1 file: an import applies only in the file that writes it\n\
             app/other.lsc:1:  [per-file-imports]\n\
             \x20 + import creds\n\
             \x20 +\n\
             app/other.lsc:5: `proc.pid()` -> `proc.selfPid()`  [proc-self-pid]\n\
             {IMPORTS}{PID}\
             lsc fix: would make 2 edits in 1 file; check only, so no files or logs were written\n"
        )
    );
    assert_eq!(workspace.read("app/other.lsc"), OTHER);
    assert!(!workspace.0.join(".lightscript").exists());
    let fixed = workspace.lsc(&["fix", "app"]);
    assert_eq!(fixed.status.code(), Some(0), "{}", stderr(&fixed));
    assert!(fixed.stdout.is_empty());
    assert_eq!(
        stderr(&fixed),
        format!(
            "lsc fix: added 1 import to 1 file: an import applies only in the file that writes it\n\
             {IMPORTS}{PID}\
             lsc fix: made 2 edits in 1 file; each edit is in .lightscript/fix.log\n"
        )
    );
    assert_eq!(workspace.read(".lightscript/.gitignore"), "*\n");
    let log = format!(
        "app/other.lsc: fixed\n\
         app/other.lsc:1:  [per-file-imports]\n\
         \x20 + import creds\n\
         \x20 +\n\
         app/other.lsc:7: `proc.pid()` -> `proc.selfPid()`  [proc-self-pid]\n\
         {IMPORTS}{PID}\
         lsc fix: made 2 edits in 1 file\n"
    );
    assert_eq!(workspace.log("app"), log);
    let other = workspace.read("app/other.lsc");
    assert_eq!(other, format!("import creds\n\n{}", OTHER.replace("proc.pid()", "proc.selfPid()")));
    // Line 7 of the file as written is the line the edit names.
    assert_eq!(other.lines().nth(6), Some("  proc.selfPid()"));
    assert_eq!(workspace.read("app/main.lsc"), MAIN);
    let checked = workspace.lsc(&["check", "app"]);
    assert!(checked.status.success(), "{}", stderr(&checked));

    // Nothing left to fix: nothing is printed, and the log of the run that
    // changed something stays.
    for args in [&["fix", "app"][..], &["fix", "--check", "app"], &["fix", "--exit-changed", "app"]] {
        let again = workspace.lsc(args);
        assert_eq!(again.status.code(), Some(0), "{}", stderr(&again));
        assert_eq!(stderr(&again), "", "{args:?}");
    }
    assert_eq!(workspace.log("app"), log);
}

/// Each edit names the rules that wrote it, and no other: the
/// imports put two lines in above two lines that two other rules rewrote,
/// two lines apart, and each keeps its own name, both as the file is on
/// disk (`--check`) and as written. A rule's line is followed through each
/// text the fix made, not compared across texts whose lines differ.
#[test]
fn each_edit_names_its_own_rule_where_another_rule_put_lines_in_above() {
    let other = "fn helper() -> int in 0..50:\n  creds.token()\nfn later(): ...\nfn selfId[proc]() -> int:\n  proc.pid()\n";
    let main = "import creds\n\nfn main[proc, log]():\n  later()\n  _ <= log.out(creds.token() + helper())\n  _ <= log.out(selfId() > 0)\n";
    let workspace = Workspace::new(
        "own-rules",
        &[("app/main.lsc", main), ("app/other.lsc", other), ("app/creds/c.lsc", CREDS)],
    );
    let pass = "lsc fix: pass-statement at 1 place: `...` as a statement is `pass`\n";
    let check = workspace.lsc(&["fix", "--check", "app"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    assert_eq!(
        stderr(&check),
        format!(
            "app/other.lsc: would fix\n\
             lsc fix: would add 1 import to 1 file: an import applies only in the file that writes it\n\
             app/other.lsc:1:  [per-file-imports]\n\
             \x20 + import creds\n\
             \x20 +\n\
             app/other.lsc:3: `fn later(): ...` -> `fn later(): pass`  [pass-statement]\n\
             app/other.lsc:5: `proc.pid()` -> `proc.selfPid()`  [proc-self-pid]\n\
             {pass}{IMPORTS}{PID}\
             lsc fix: would make 3 edits in 1 file; check only, so no files or logs were written\n"
        )
    );
    assert!(!workspace.0.join(".lightscript").exists());
    let fixed = workspace.lsc(&["fix", "app"]);
    assert_eq!(fixed.status.code(), Some(0), "{}", stderr(&fixed));
    assert_eq!(
        workspace.log("app"),
        format!(
            "app/other.lsc: fixed\n\
             app/other.lsc:1:  [per-file-imports]\n\
             \x20 + import creds\n\
             \x20 +\n\
             app/other.lsc:5: `fn later(): ...` -> `fn later(): pass`  [pass-statement]\n\
             app/other.lsc:7: `proc.pid()` -> `proc.selfPid()`  [proc-self-pid]\n\
             {pass}{IMPORTS}{PID}\
             lsc fix: made 3 edits in 1 file\n"
        )
    );
}

/// `--exit-changed` exits 3 when `lsc fix` changed a file, as `--check`
/// does when it would; it is a flag, before the sources, as the others.
#[test]
fn exit_changed_exits_3_when_lsc_fix_changed_a_file() {
    let workspace = Workspace::new("exit", &[("main.lsc", PROGRAM)]);
    for args in
        [&["fix", "main.lsc", "--exit-changed"][..], &["fix", "--exit-changed", "--exit-changed", "main.lsc"]]
    {
        let refused = workspace.lsc(args);
        assert_eq!(refused.status.code(), Some(1), "{}", stderr(&refused));
        assert!(stderr(&refused).starts_with("usage:"), "{args:?}: {}", stderr(&refused));
    }
    let both = workspace.lsc(&["fix", "--check", "--exit-changed", "main.lsc"]);
    assert_eq!(both.status.code(), Some(3), "{}", stderr(&both));
    let fixed = workspace.lsc(&["fix", "--exit-changed", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(3), "{}", stderr(&fixed));
    // The log names the run as it was typed.
    assert_eq!(
        workspace.log("--exit-changed main.lsc"),
        format!(
            "main.lsc: fixed\nmain.lsc:2: `_ <= log.out(proc.pid() > 0)` -> `_ <= log.out(proc.selfPid() > 0)`  [proc-self-pid]\n\
             {PID}lsc fix: made 1 edit in 1 file\n"
        )
    );
    assert_eq!(
        stderr(&fixed),
        format!("{PID}lsc fix: made 1 edit in 1 file; each edit is in .lightscript/fix.log\n")
    );
    assert_eq!(workspace.read("main.lsc"), PROGRAM.replace("proc.pid()", "proc.selfPid()"));
}

/// Where the log cannot be written, each edit goes to the terminal, as the
/// log would have it, and the last line says why.
#[test]
fn each_edit_goes_to_the_terminal_when_the_log_cannot_be_written() {
    let workspace = Workspace::new("unwritable", &[("app/main.lsc", PROGRAM)]);
    // The project log folder is a file, separate from app/ where the source
    // lock belongs. Writing sources still works; writing the root log fails.
    std::fs::write(workspace.0.join(".lightscript"), "").unwrap();
    let check = workspace.lsc(&["fix", "--check", "app/main.lsc"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    assert_eq!(
        stderr(&check),
        format!(
            "app/main.lsc: would fix\napp/main.lsc:2: `_ <= log.out(proc.pid() > 0)` -> `_ <= log.out(proc.selfPid() > 0)`  [proc-self-pid]\n{PID}lsc fix: would make 1 edit in 1 file; check only, so no files or logs were written\n"
        )
    );
    assert_eq!(workspace.read("app/main.lsc"), PROGRAM);
    let fixed = workspace.lsc(&["fix", "app/main.lsc"]);
    assert_eq!(fixed.status.code(), Some(0), "{}", stderr(&fixed));
    let text = stderr(&fixed);
    let (said, why) = text.trim_end().rsplit_once('\n').unwrap();
    assert_eq!(
        format!("{said}\n"),
        format!(
            "app/main.lsc: fixed\napp/main.lsc:2: `_ <= log.out(proc.pid() > 0)` -> `_ <= log.out(proc.selfPid() > 0)`  [proc-self-pid]\n{PID}lsc fix: made 1 edit in 1 file\n"
        )
    );
    assert_eq!(workspace.read("app/main.lsc"), PROGRAM.replace("proc.pid()", "proc.selfPid()"));
    let path = std::fs::canonicalize(&workspace.0).unwrap().join(".lightscript/fix.log");
    assert!(why.starts_with(&format!("lsc fix: cannot write {}: ", path.display())), "{why}");
    assert!(why.ends_with(", so each edit is above"), "{why}");
}

/// `LSC_FIX_LOG=off` writes no log. A fix of a file in a folder that is no
/// project of its own, as a test's scratch folder in a checkout, then
/// leaves the checkout's root, where the log would go, alone; the writing run still makes its source lock beside the file.
/// Each edit goes to the terminal, as the log would have it, and the count
/// says why. Unset or empty, the log is at the root as
/// before; any other value is an error before a source is read.
#[test]
fn lsc_fix_log_off_writes_no_log_and_prints_each_edit() {
    // The workspace is the checkout, with its `.git`; the source is in a
    // folder below it with none.
    let source = "scratch/case/main.lsc";
    let workspace = Workspace::new("off", &[(source, PROGRAM)]);
    let edit = format!(
        "{source}:2: `_ <= log.out(proc.pid() > 0)` -> `_ <= log.out(proc.selfPid() > 0)`  [proc-self-pid]\n"
    );
    let off = "LSC_FIX_LOG is off, so each edit is above";
    let check = workspace.lsc_log("off", &["fix", "--check", source]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    assert_eq!(
        stderr(&check),
        format!(
            "{source}: would fix\n{edit}{PID}lsc fix: would make 1 edit in 1 file; check only, so no files or logs were written\n"
        )
    );
    for folder in [".lightscript", "scratch/.lightscript", "scratch/case/.lightscript"] {
        assert!(!workspace.0.join(folder).exists(), "check created {folder}");
    }
    let fixed = workspace.lsc_log("off", &["fix", source]);
    assert_eq!(fixed.status.code(), Some(0), "{}", stderr(&fixed));
    assert!(fixed.stdout.is_empty());
    assert_eq!(
        stderr(&fixed),
        format!("{source}: fixed\n{edit}{PID}lsc fix: made 1 edit in 1 file; {off}\n")
    );
    assert_eq!(workspace.read(source), PROGRAM.replace("proc.pid()", "proc.selfPid()"));
    for folder in [".lightscript", "scratch/.lightscript"] {
        assert!(!workspace.0.join(folder).exists(), "{folder} was made");
    }
    // Writing requires a source-folder lock even when exact edit logging is off.
    assert!(workspace.0.join("scratch/case/.lightscript/local-fix.lock").exists());
    assert_eq!(workspace.read("scratch/case/.lightscript/.gitignore"), "*\n");
    assert!(!workspace.0.join("scratch/case/.lightscript/fix.log").exists());

    // Empty is unset: the log is at the project's root, the checkout's.
    std::fs::write(workspace.0.join(source), PROGRAM).unwrap();
    let logged = workspace.lsc_log("", &["fix", source]);
    assert_eq!(logged.status.code(), Some(0), "{}", stderr(&logged));
    assert_eq!(
        stderr(&logged),
        format!("{PID}lsc fix: made 1 edit in 1 file; each edit is in .lightscript/fix.log\n")
    );
    assert_eq!(
        workspace.log(source),
        format!("{source}: fixed\n{edit}{PID}lsc fix: made 1 edit in 1 file\n")
    );

    // A value meant as a path is refused, not passed over: no source is
    // read or changed, and the log stays as it was.
    std::fs::write(workspace.0.join(source), PROGRAM).unwrap();
    for value in ["elsewhere/fix.log", "on", "OFF"] {
        let refused = workspace.lsc_log(value, &["fix", source]);
        assert_eq!(refused.status.code(), Some(1), "{value}: {}", stderr(&refused));
        assert!(refused.stdout.is_empty());
        assert_eq!(
            stderr(&refused),
            format!(
                "error: LSC_FIX_LOG={value} is not a mode of lsc2's fix log: write off, or leave it unset for a log\n"
            )
        );
        assert_eq!(workspace.read(source), PROGRAM, "{value}");
    }
    assert_eq!(
        workspace.log(source),
        format!("{source}: fixed\n{edit}{PID}lsc fix: made 1 edit in 1 file\n")
    );
    assert!(!workspace.0.join("elsewhere").exists());
}

/// With `--fmt`, each file's line says whether it was fixed, formatted or
/// both, and its edits are its lines before and after, formatting and all.
/// Formatting has no rule in the summary.
#[test]
fn lsc_fix_fmt_says_what_it_did_to_each_file() {
    let files = [
        (
            "main.lsc",
            "fn main[proc, log]():\n  _ <= log.out( proc.pid() > 0 )\n  _ <= log.out(other())\n  _ <= log.out(third())\n",
        ),
        ("other.lsc", "fn other() -> int:  1\n"),
        ("third.lsc", "fn third() -> int:\n  [1].map(x -> x).length()\n"),
    ];
    let workspace = Workspace::new("fmt", &files);
    let sources = "main.lsc other.lsc third.lsc";
    let rules = format!("lsc fix: arrow-closures at 1 place: a closure's `x -> e` is `x => e`\n{PID}");
    let check = workspace.lsc(&["fix", "--check", "--fmt", "main.lsc", "other.lsc", "third.lsc"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    let edits = "main.lsc:2: `_ <= log.out( proc.pid() > 0 )` -> `_ <= log.out(proc.selfPid() > 0)`  [proc-self-pid]\n";
    let block = "other.lsc:1:\n  - fn other() -> int:  1\n  + fn other() -> int:\n  +   1\n";
    let third = "third.lsc:2: `[1].map(x -> x).length()` -> `[1].map(x => x).length()`  [arrow-closures]\n";
    assert_eq!(
        stderr(&check),
        format!(
            "main.lsc: would fix or format\nother.lsc: would fix or format\nthird.lsc: would fix or format\n\
             {edits}{block}{third}{rules}lsc fix: would make 3 edits in 3 files; check only, so no files or logs were written\n"
        )
    );
    assert!(!workspace.0.join(".lightscript").exists());
    let fixed = workspace.lsc(&["fix", "--fmt", "main.lsc", "other.lsc", "third.lsc"]);
    assert_eq!(fixed.status.code(), Some(0), "{}", stderr(&fixed));
    assert_eq!(
        stderr(&fixed),
        format!("{rules}lsc fix: made 3 edits in 3 files; each edit is in .lightscript/fix.log\n")
    );
    assert_eq!(
        workspace.log(&format!("--fmt {sources}")),
        format!(
            "main.lsc: fixed and formatted\n{edits}other.lsc: formatted\n{block}\
             third.lsc: fixed\n{third}{rules}lsc fix: made 3 edits in 3 files\n"
        )
    );
}

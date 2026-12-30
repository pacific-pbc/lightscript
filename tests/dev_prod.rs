//! Dev and prod builds (the rulings of Oct 11 2026):
//! `check`, `ir`, `build` and `run` are prod unless `--dev` asks for dev;
//! prod output goes through `log` and `stdio.output.write`; `print` needs no
//! capability; `lsc fix --prod` rewrites `print` to `log.out`; and the run
//! cache keeps the two builds apart. A prod build refuses `print`, once the
//! code that printed has moved to `log.out`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A prod program: `log`, then `stdio.output.write`, then `log` again.
const LOGS: &str =
    "fn main[log, stdio.output]():\n  log(\"one\")\n  _ <= stdio.output.write(\"two \".bytes())\n  log(3)\n";

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dev-prod").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Standard error without the run cache's log lines, which `lsc run` and
/// `lsc build` print.
fn errors(output: &Output) -> String {
    text(&output.stderr)
        .lines()
        .filter(|l| !l.starts_with("lsc run: cache") && !l.starts_with("lsc build: cache"))
        .map(|l| format!("{l}\n"))
        .collect()
}

fn node_available() -> bool {
    Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success())
}

/// A prod build refuses a `print` in a dependency too, and names its file.
#[test]
fn a_prod_build_refuses_a_print_in_a_dependency() {
    let dir = workspace("dependency");
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::create_dir_all(dir.join("shout")).unwrap();
    std::fs::write(dir.join("shout/shout.lsc"), "pub fn shout(n: int):\n  print(n)\n").unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import shout\n\nfn main():\n  shout.shout(1)\n").unwrap();
    let output = lsc(&dir, &["check", "app", "--dep", "shout=shout"]);
    assert!(!output.status.success());
    assert!(
        errors(&output).contains("shout.lsc:2:3: error: `print` is for dev builds"),
        "{}",
        errors(&output)
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "shout=shout"]);
    assert_eq!(text(&output.stdout), "1\n", "{}", errors(&output));
}

/// In a program of modules, the help for a missing `log` names the
/// function as it is declared, `fn show[log](...)`, not by its linked name
/// `util::show`, which does not parse.
#[test]
fn the_log_help_in_a_module_names_the_declaration() {
    let dir = workspace("module-help");
    std::fs::create_dir_all(dir.join("app/util")).unwrap();
    std::fs::write(dir.join("app/util/util.lsc"), "pub fn show(x: int):\n  log(x)\n").unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import util\n\nfn main[log]():\n  util.show(1)\n").unwrap();
    let output = lsc(&dir, &["check", "app"]);
    assert!(!output.status.success());
    assert!(
        errors(&output).contains(
            "error: `log.info` needs `log`; `util.show` does not hold it\n  \
             help: list it in the declaration, as in `fn show[log](...)`; each caller of `show` then needs `log` too\n"
        ),
        "{}",
        errors(&output)
    );
}

/// `log` and `stdio.output.write` write standard output in a prod build, in
/// order, on native and on node.
#[test]
fn log_out_writes_standard_output_in_a_prod_build() {
    let dir = workspace("log-out");
    std::fs::write(dir.join("main.lsc"), LOGS).unwrap();
    // `log.stdout` in place of `log` is enough (node once made no `log` root for it).
    std::fs::write(dir.join("stdout.lsc"), LOGS.replace("main[log, ", "main[log.stdout, ")).unwrap();
    let mut runs = vec![vec!["run", "main.lsc"], vec!["run", "stdout.lsc"]];
    if node_available() {
        runs.push(vec!["run", "--target", "node", "main.lsc"]);
        runs.push(vec!["run", "--target", "node", "stdout.lsc"]);
    }
    for args in runs {
        let output = lsc(&dir, &args);
        assert!(output.status.success(), "{args:?}: {}", text(&output.stderr));
        assert_eq!(text(&output.stdout), "one\ntwo 3\n", "{args:?}");
    }
    std::fs::write(dir.join("bare.lsc"), "fn main():\n  log(\"x\")\n").unwrap();
    let refused = lsc(&dir, &["check", "bare.lsc"]);
    assert_eq!(
        text(&refused.stderr),
        "`lsc fix bare.lsc` repairs this error\n\
         bare.lsc:2:3: error: `log.info` needs `log`; `main` does not hold it\n  \
         help: list it in `main`'s declaration: `fn main[log]():`\n  \
         help: `lsc fix <file>` makes this edit\n\
         the language reference on this error: `lsc doc capabilities`; all topics: `lsc doc`\n"
    );
    // `lsc run` names the same command above the error: its build stands
    // in for the check (compiler/lsc/main.lsc sets the command). A run's
    // own cache line ("lsc run: cache miss") may come first.
    let ran = lsc(&dir, &["run", "bare.lsc"]);
    assert!(
        text(&ran.stderr).contains("`lsc fix bare.lsc` repairs this error\nbare.lsc:2:3: error: "),
        "{}",
        text(&ran.stderr)
    );
}

/// For a number, a bool or a String, `log(x)` writes what `print(x)`
/// writes, so `lsc fix --prod` keeps what the program prints. L3.2: it is
/// no longer `print`'s code, since it gives the write's error.
#[test]
fn log_out_writes_what_print_writes() {
    let dir = workspace("same-ir");
    let body = |call: &str| {
        format!(
            "fn main[log]():\n  {call}(\"text\")\n  {call}(-7)\n  {call}(true)\n  {call}(2.5)\n  {call}(uint8(200))\n"
        )
    };
    std::fs::write(dir.join("print.lsc"), body("print")).unwrap();
    std::fs::write(dir.join("log.lsc"), body("log")).unwrap();
    let printed = lsc(&dir, &["run", "--dev", "print.lsc"]);
    let logged = lsc(&dir, &["run", "log.lsc"]);
    assert!(printed.status.success() && logged.status.success(), "{}", text(&logged.stderr));
    assert_eq!(text(&printed.stdout), "text\n-7\ntrue\n2.5\n200\n");
    assert_eq!(text(&printed.stdout), text(&logged.stdout));
}

/// `lsc fix --prod` rewrites each `print` to a log line, `log(x)`, which
/// never waits, so a call of a function that then logs takes no wait (step
/// B of the infallible-log-writes design); plain `lsc fix` leaves `print`
/// alone, since it is right in dev code.
#[test]
fn fix_prod_rewrites_print_to_log_out() {
    let dir = workspace("fix");
    let source = "fn show[log](n: int):\n  print(n)\n\nfn main[log]():\n  show(1)\n  print(\"print\")\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let plain = lsc(&dir, &["fix", "main.lsc"]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
    let check = lsc(&dir, &["fix", "--check", "--prod", "main.lsc"]);
    assert!(!check.status.success(), "--check lists the rewrite and fails");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
    let fixed = lsc(&dir, &["fix", "--prod", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn show[log](n: int):\n  log(n)\n\nfn main[log]():\n  show(1)\n  log(\"print\")\n"
    );
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert_eq!(text(&run.stdout), "1\nprint\n", "{}", text(&run.stderr));
}

/// What `lsc fix --prod` cannot rewrite, it names, and writes nothing: a
/// value a log line does not take. (A function that does not hold `log`
/// gets it: tests/prod_log_fix.rs.)
#[test]
fn fix_prod_names_what_it_cannot_rewrite() {
    let dir = workspace("fix-refused");
    let cases = [(
        "fn main[log]():\n  print([1, 2])\n",
        "main.lsc:2:9: error: cannot rewrite `print` of a `List<int>` value: a log line takes a number, a bool or a string; write its text, then run `lsc fix --prod` again\n",
    )];
    for (source, message) in cases {
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let output = lsc(&dir, &["fix", "--prod", "main.lsc"]);
        assert!(!output.status.success(), "{source}");
        assert_eq!(text(&output.stderr), message);
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
    }
}

/// A dev build and a prod build of one program are two cache entries.
#[test]
fn the_run_cache_keeps_dev_and_prod_apart() {
    let dir = workspace("cache");
    std::fs::write(dir.join("main.lsc"), LOGS).unwrap();
    let mut log = Vec::new();
    for args in [
        &["run", "main.lsc"][..],
        &["run", "--dev", "main.lsc"],
        &["run", "main.lsc"],
        &["run", "--dev", "main.lsc"],
    ] {
        let output = lsc(&dir, args);
        assert_eq!(text(&output.stdout), "one\ntwo 3\n", "{args:?}");
        log.push(text(&output.stderr));
    }
    assert_eq!(
        log,
        ["lsc run: cache miss\n", "lsc run: cache miss\n", "lsc run: cache hit\n", "lsc run: cache hit\n"]
    );
}

/// For `lsc run`, a `--dev` after the first source is the program's own
/// argument, and a script header can ask for a dev build.
#[test]
fn run_takes_dev_only_before_its_source() {
    let dir = workspace("run-args");
    std::fs::write(dir.join("main.lsc"), "fn main[args]():\n  for a in args.list(): print(a)\n").unwrap();
    let output = lsc(&dir, &["run", "--dev", "main.lsc", "--dev", "x"]);
    assert_eq!(text(&output.stdout), "--dev\nx\n", "{}", text(&output.stderr));
    if node_available() {
        let late = lsc(&dir, &["run", "--target", "node", "--dev", "main.lsc", "y"]);
        assert_eq!(
            text(&late.stdout),
            "y\n",
            "a `--dev` after a flag's value is lsc's: {}",
            text(&late.stderr)
        );
    }
    let twice = lsc(&dir, &["run", "--dev", "--dev", "main.lsc"]);
    assert_eq!(text(&twice.stderr), "error: `--dev` is given twice\n");

    let script = dir.join("script.lsc");
    std::fs::write(&script, "#!/usr/bin/env -S lsc run --dev\nfn main():\n  print([1, 2])\n").unwrap();
    let mut permissions = std::fs::metadata(&script).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    std::fs::set_permissions(&script, permissions).unwrap();
    let bin = Path::new(lsc_test_compiler::path()).parent().unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let output = Command::new(&script)
        .current_dir(&dir)
        .env("PATH", path)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE_LOG")
        .output()
        .unwrap();
    assert_eq!(text(&output.stdout), "[1, 2]\n", "{}", text(&output.stderr));
}

/// Node tells an integer from a float only by its JS type, which both may
/// share, so a union with both members prints only on native, as `==` on it
/// works only there. The node build says so; it never prints wrong text.
#[test]
fn node_names_the_int_and_float_union_it_cannot_print_yet() {
    let dir = workspace("int-float");
    std::fs::write(dir.join("main.lsc"), "fn main():\n  xs: List<int | float64> = [1, 2.5]\n  print(xs)\n")
        .unwrap();
    let native = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(native.status.success(), "{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), "[1, 2.5]\n");
    let node = lsc(&dir, &["build", "--dev", "--target", "node", "main.lsc", "-o", "main.mjs"]);
    assert!(!node.status.success());
    assert!(
        errors(&node).contains("printing a `float64 | int` value: not yet on the node target"),
        "{}",
        errors(&node)
    );
}

/// Inside a printed value, a String's C0 and C1 controls, DEL, and bidi
/// overrides and isolates are escaped, and the characters next to each
/// range are not. A top-level String is written as it is.
#[test]
fn print_escapes_c1_and_bidi_but_not_their_neighbors() {
    let dir = workspace("escapes");
    let source = r#"fn main():
  print(["\u{7e}\u{7f}\u{80}\u{9f}\u{a0}", "\u{2029}\u{202a}\u{202e}\u{202f}", "\u{2065}\u{2066}\u{2069}\u{206a}"])
  print("\u{9b}\u{202e}")
"#;
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let expected = "[\"~\\u{7f}\\u{80}\\u{9f}\u{a0}\", \"\u{2029}\\u{202a}\\u{202e}\u{202f}\", \"\u{2065}\\u{2066}\\u{2069}\u{206a}\"]\n\u{9b}\u{202e}\n";
    let mut runs = vec![vec!["run", "--dev", "main.lsc"]];
    if node_available() {
        runs.push(vec!["run", "--dev", "--target", "node", "main.lsc"]);
    }
    for args in runs {
        let output = lsc(&dir, &args);
        assert!(output.status.success(), "{args:?}: {}", errors(&output));
        assert_eq!(text(&output.stdout), expected, "{args:?}");
    }
}

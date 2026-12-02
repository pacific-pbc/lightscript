//! An overflow error at a site `lsc fix --saturate` rewrites (the shapes of its
//! design) says so: "help: `lsc fix --saturate <file>` writes
//! `saturate` here" (compiler/lsc/fix_saturate.lsc, `fxSaturateHelped`).
//! The sites are the fix's own, read from the check's errors, in a lone
//! file that `lsc fix` fixes on its own, in `lsc check`, `lsc build` and
//! `lsc run` alike. The diagnostics log marks such an error with
//! `"fix_flag":"saturate"` for the read after a release.
//! A counter's step that plain `lsc fix` writes takes "help: `lsc fix`
//! writes `saturate` here, with a note" instead, in lone files
//! (`fxSaturateHelped`), flat folders and programs of modules
//! (`fxCounterHelped`), marked `"fix_flag":"counter"`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LINE: &str = "  help: `lsc fix --saturate <file>` writes `saturate` here";

/// A fresh folder (its `.git` makes it a project root) holding `files`.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("saturate-help")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    for (path, text) in files {
        let at = directory.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    directory
}

fn lsc(directory: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

/// The error block (its first line and its help lines) that starts with
/// `at` (`main.lsc:5:5: error:`), or "".
fn block(said: &str, at: &str) -> String {
    let mut out = String::new();
    let mut open = false;
    for line in said.lines() {
        if line.starts_with(at) {
            open = true;
        } else if open && !line.starts_with("  ") {
            break;
        }
        if open {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// A deadline sum, one of `--saturate`'s shapes, at 5:5, and a plain
/// `a + b` of two parameters, which no shape takes, at 8:5.
const TWO: &str = "fn wait(d: int) -> int: d\n\nfn later[clock]() -> int:\n  t = clock.monoMs()\n  t + wait(5000)\n\nfn sum(a: int, b: int) -> int:\n  a + b\n\nfn main[clock]():\n  print(later() > sum(1, 2))\n";

/// Only the error at a `--saturate` shape takes the line; the other's
/// block is as it was.
#[test]
fn the_line_is_under_the_sites_lsc_fix_saturate_rewrites_only() {
    let directory = project("two", &[("main.lsc", TWO)]);
    let said = stderr(&lsc(&directory, &["check", "--dev", "main.lsc"]));
    let deadline = block(&said, "main.lsc:5:5: error: cannot prove that `+` does not overflow");
    let plain = block(&said, "main.lsc:8:5: error: cannot prove that `+` does not overflow");
    assert!(deadline.ends_with(&format!("{LINE}\n")), "{said}");
    assert!(!plain.is_empty() && !plain.contains("lsc fix --saturate"), "{said}");
    assert_eq!(said.matches(LINE).count(), 1, "{said}");
}

/// `lsc build` and `lsc run` print the line as `lsc check` does.
#[test]
fn build_and_run_print_the_line_too() {
    let directory = project("build-run", &[("main.lsc", TWO)]);
    let built = stderr(&lsc(&directory, &["build", "--dev", "main.lsc", "-o", "program"]));
    assert!(block(&built, "main.lsc:5:5: error:").contains(LINE), "{built}");
    let ran = stderr(&lsc(&directory, &["run", "--dev", "main.lsc"]));
    assert!(block(&ran, "main.lsc:5:5: error:").contains(LINE), "{ran}");
}

/// One gate case: its name, its files, whether the line shows, and
/// whether `lsc fix --saturate` rewrites the site.
type GateCase<'a> = (&'a str, Vec<(&'a str, String)>, bool, bool);

/// Where `lsc check` prints the line, `lsc fix --saturate` rewrites the
/// site: a lone file. A file with an `it` block gets no line, and the fix
/// leaves it. A file with an `import` gets no line, though the fix, which
/// reads it as a program of modules, does rewrite it: the line covers lone
/// files only (the PR file's Next steps).
#[test]
fn the_line_shows_where_lsc_fix_saturate_rewrites() {
    let deadline =
        "fn wait(d: int) -> int: d\n\nfn later[clock]() -> int:\n  t = clock.monoMs()\n  t + wait(5000)\n";
    // (name, files, the line shows, the fix rewrites)
    let cases: Vec<GateCase> = vec![
        (
            "lone",
            vec![("main.lsc", format!("{deadline}\nfn main[clock]():\n  print(later() > 0)\n"))],
            true,
            true,
        ),
        (
            "import",
            vec![
                (
                    "main.lsc",
                    format!("import util\n\n{deadline}\nfn main[clock]():\n  print(later() > util.one())\n"),
                ),
                ("util/util.lsc", "pub fn one() -> int: 1\n".to_string()),
            ],
            false,
            true,
        ),
        (
            "it-block",
            vec![(
                "main.lsc",
                format!(
                    "{deadline}\ndescribe \"later\":\n  it \"is after zero\" [clock]:\n    expect(later() > 0)\n"
                ),
            )],
            false,
            false,
        ),
    ];
    let mut failures = Vec::new();
    for (name, files, shown, rewrites) in cases {
        let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let directory = project(name, &refs);
        let said = stderr(&lsc(&directory, &["check", "--dev", "main.lsc"]));
        if said.contains(LINE) != shown {
            failures
                .push(format!("{name}: line shown {} but expected {shown}:\n{said}", said.contains(LINE)));
        }
        let before = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        let fixed = lsc(&directory, &["fix", "--saturate", "main.lsc"]);
        let after = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        let rewrote = after.contains("t.add(wait(5000), saturate)");
        if rewrote != rewrites || (!rewrote && after != before) {
            failures.push(format!(
                "{name}: `lsc fix --saturate` rewrote {rewrote}:\n{after}\n{}",
                stderr(&fixed)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The log marks the error that took the line with `fix_flag`, and a
/// coded error beside it keeps its code.
#[test]
fn the_log_marks_the_error_and_keeps_codes() {
    let source = "fn wait(d: int) -> int: d\n\nfn later[clock]() -> int:\n  t = clock.monoMs()\n  t + wait(5000)\n\nstruct Query:\n  city: str\n\n  fn collect(self, body: (str) -> str) -> List<str>:\n    [body(\"Ana\"), body(\"Cy\")]\n\nfn main():\n  q = Query(city: \"Paris\")\n  text = q.collect(): name => name.upper()\n  .join(\", \")\n  print(text)\n";
    let directory = project("log", &[("main.lsc", source)]);
    let log = directory.join("log/d.jsonl");
    let output = Command::new(lsc_test_compiler::path())
        .args(["check", "--dev", "main.lsc"])
        .current_dir(&directory)
        .env("LSC_DIAGNOSTICS_LOG", &log)
        .env("LSC_NODE_GAPS", "off")
        .env_remove("LSC_AGENT")
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .env_remove("CLIP_SESSION_ID")
        .output()
        .unwrap();
    let said = stderr(&output);
    assert!(block(&said, "main.lsc:5:5: error:").contains(LINE), "{said}");
    let raw = std::fs::read_to_string(&log).unwrap_or_default();
    let overflow = raw.lines().find(|l| l.contains("\"line\":5,") && l.contains("\"col\":5")).unwrap_or("");
    let coded = raw.lines().find(|l| l.contains("\"line\":16,")).unwrap_or("");
    assert!(overflow.contains("\"fix_flag\":\"saturate\""), "{raw}");
    assert!(coded.contains("\"code\":\"leading-dot\"") && !coded.contains("fix_flag"), "{raw}");
}

/// Over tests/help and tests/errors: each program whose `lsc check` prints
/// the line checks without that site's error once `lsc fix --saturate`
/// has run on a copy of it, so the line never names a site the flag
/// leaves.
#[test]
fn every_program_that_prints_the_line_loses_that_error_after_the_flag() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut failures = Vec::new();
    let mut shown = 0;
    for folder in ["tests/help", "tests/errors"] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(folder))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "lsc"))
            .filter(|p| !p.to_string_lossy().ends_with(".fixed.lsc"))
            .collect();
        files.sort();
        for path in files {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            let directory = project(&format!("sweep-{name}"), &[("main.lsc", &text)]);
            let said = stderr(&lsc(&directory, &["check", "--dev", "main.lsc"]));
            if !said.contains(LINE) {
                continue;
            }
            shown += 1;
            let sites: Vec<String> = said
                .lines()
                .filter(|l| l.starts_with("main.lsc:"))
                .filter(|l| block(&said, l).contains(LINE))
                .map(|l| l.split(": error:").next().unwrap_or("").to_string())
                .collect();
            lsc(&directory, &["fix", "--saturate", "main.lsc"]);
            let after = stderr(&lsc(&directory, &["check", "--dev", "main.lsc"]));
            for site in sites {
                if after.contains(&format!("{site}: error: cannot prove that")) {
                    failures.push(format!(
                        "{folder}/{name}: {site} keeps its overflow error after the flag:\n{after}"
                    ));
                }
            }
        }
    }
    assert!(shown >= 1, "no program in tests/help or tests/errors prints the line");
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The line at a counter's step that plain `lsc fix` writes (rule
/// `saturate-counter`; fix_saturate.lsc, `fxCounterHelped` and
/// `fxSaturateHelped`). Round 3 of the survey (Nov 23): such a
/// step said `--saturate` in a lone file and nothing in a program of
/// modules, so the check's first line never counted it.
const PLAIN: &str = "  help: `lsc fix` writes `saturate` here, with a note";

/// A counter's one step, at 5:23, the program's one error: the loop's
/// condition bounds nothing.
const COUNTER: &str = "fn count(xs: List<int>) -> int:\n  let total = 0\n  let more = xs.length() > 0\n  while more:\n    now total = total + 1\n    now more = total < 3\n  total\n";

/// In a lone file the step's error takes the plain line, not
/// `--saturate`'s, the first line counts it, and `lsc fix` repairs it.
#[test]
fn a_counter_step_in_a_lone_file_names_plain_lsc_fix() {
    let source = format!("{COUNTER}\nfn main():\n  print(count([1, 2]))\n");
    let directory = project("counter-lone", &[("main.lsc", &source)]);
    let said = stderr(&lsc(&directory, &["check", "--dev", "main.lsc"]));
    let step = block(&said, "main.lsc:5:23: error: cannot prove that `+` does not overflow");
    assert!(step.ends_with(&format!("{PLAIN}\n")), "{said}");
    assert!(!said.contains(LINE), "{said}");
    assert!(said.lines().next().unwrap_or("").ends_with("repairs this error"), "{said}");
    lsc(&directory, &["fix", "main.lsc"]);
    let after = lsc(&directory, &["check", "--dev", "main.lsc"]);
    assert!(after.status.success(), "{}", stderr(&after));
}

/// In a program of modules, a step in a module's file takes the line too,
/// the first line counts it, and `lsc fix` on the folder repairs it.
#[test]
fn a_counter_step_in_a_module_names_plain_lsc_fix() {
    let main = "import util\n\nfn main[log]():\n  log(util.count([1, 2]))\n";
    let util = format!("pub {COUNTER}");
    let directory = project(
        "counter-modules",
        &[
            ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log])\n"),
            ("app/main.lsc", main),
            ("app/util/util.lsc", &util),
        ],
    );
    let said = stderr(&lsc(&directory, &["check", "app"]));
    let step = block(&said, "app/util/util.lsc:5:23: error: cannot prove that `+` does not overflow");
    assert!(step.ends_with(&format!("{PLAIN}\n")), "{said}");
    assert!(said.lines().next().unwrap_or("").ends_with("repairs this error"), "{said}");
    lsc(&directory, &["fix", "app"]);
    let after = lsc(&directory, &["check", "app"]);
    assert!(after.status.success(), "{}", stderr(&after));
}

/// In a flat folder, with no import and no package.lsc, the step takes the
/// line too, and `lsc fix` on the folder repairs it.
#[test]
fn a_counter_step_in_a_flat_folder_names_plain_lsc_fix() {
    let main = format!("{COUNTER}\nfn main():\n  print(count([1, 2]))\n");
    let directory =
        project("counter-flat", &[("app/main.lsc", &main), ("app/more.lsc", "fn more() -> int: 1\n")]);
    let said = stderr(&lsc(&directory, &["check", "--dev", "app"]));
    let step = block(&said, "app/main.lsc:5:23: error: cannot prove that `+` does not overflow");
    assert!(step.ends_with(&format!("{PLAIN}\n")), "{said}");
    assert!(said.lines().next().unwrap_or("").ends_with("repairs this error"), "{said}");
    lsc(&directory, &["fix", "app"]);
    let after = lsc(&directory, &["check", "--dev", "app"]);
    assert!(after.status.success(), "{}", stderr(&after));
}

/// The log marks the error that took the plain line `"fix_flag":"counter"`.
#[test]
fn the_log_marks_a_counter_step() {
    let source = format!("{COUNTER}\nfn main():\n  print(count([1, 2]))\n");
    let directory = project("counter-log", &[("main.lsc", &source)]);
    let log = directory.join("log/d.jsonl");
    let output = Command::new(lsc_test_compiler::path())
        .args(["check", "--dev", "main.lsc"])
        .current_dir(&directory)
        .env("LSC_DIAGNOSTICS_LOG", &log)
        .env("LSC_NODE_GAPS", "off")
        .env_remove("LSC_AGENT")
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .env_remove("CLIP_SESSION_ID")
        .output()
        .unwrap();
    let said = stderr(&output);
    assert!(said.contains(PLAIN), "{said}");
    let raw = std::fs::read_to_string(&log).unwrap_or_default();
    let step = raw.lines().find(|l| l.contains("\"line\":5,") && l.contains("\"col\":23")).unwrap_or("");
    assert!(step.contains("\"fix_flag\":\"counter\""), "{raw}");
}

/// No line where plain `lsc fix` leaves the step: a counter that starts at
/// a parameter, not a literal; in a program of modules, a step beside a
/// function of the program's own named `add`, in another module; and a
/// step in a dependency's package, which `lsc fix` does not write.
#[test]
fn no_line_where_plain_lsc_fix_leaves_the_step() {
    let from = "fn count(xs: List<int>, start: int) -> int:\n  let total = start\n  for x in xs:\n    now total = total + 1\n  total\n\nfn main():\n  print(count([1, 2], 0))\n";
    let directory = project("counter-from", &[("main.lsc", from)]);
    let said = stderr(&lsc(&directory, &["check", "--dev", "main.lsc"]));
    assert!(said.contains("main.lsc:4:23: error: cannot prove that `+`"), "{said}");
    assert!(!said.contains(PLAIN), "{said}");
    let main = "import util\nimport more\n\nfn main[log]():\n  log(util.count([1, 2]) + more.add(1))\n";
    let util = format!("pub {COUNTER}");
    let directory = project(
        "counter-own-add",
        &[
            ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log])\n"),
            ("app/main.lsc", main),
            ("app/util/util.lsc", &util),
            ("app/more/more.lsc", "pub fn add(n: int in 0..10) -> int: n\n"),
        ],
    );
    let said = stderr(&lsc(&directory, &["check", "app"]));
    assert!(said.contains("app/util/util.lsc:5:23: error: cannot prove that `+`"), "{said}");
    assert!(!said.contains(PLAIN), "{said}");
    // A step in a dependency's package, whose files `lsc fix app` names and
    // does not write.
    let main = "import dep\n\nfn main[log]():\n  log(dep.count([1, 2]))\n";
    let dependency = format!("pub {COUNTER}");
    let directory = project(
        "counter-dependency",
        &[
            (
                "app/package.lsc",
                "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"dep\", path: \"../dep\")])\n",
            ),
            ("app/main.lsc", main),
            ("dep/package.lsc", "Package(name: \"demo/dep\", version: \"0.1.0\")\n"),
            ("dep/dep.lsc", &dependency),
        ],
    );
    let locked = lsc(&directory, &["pkg", "lock", "app"]);
    assert!(locked.status.success(), "{}", stderr(&locked));
    let said = stderr(&lsc(&directory, &["check", "app"]));
    assert!(said.contains("dep/dep.lsc:5:23: error: cannot prove that `+`"), "{said}");
    assert!(!said.contains(PLAIN), "{said}");
}

/// Over tests/help and tests/errors: each program whose `lsc check` prints
/// the plain line checks without that site's error once plain `lsc fix`
/// has run on a copy of it.
#[test]
fn every_program_that_prints_the_plain_line_loses_that_error_after_lsc_fix() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut failures = Vec::new();
    let mut shown = 0;
    for folder in ["tests/help", "tests/errors"] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(folder))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "lsc"))
            .filter(|p| !p.to_string_lossy().ends_with(".fixed.lsc"))
            .collect();
        files.sort();
        for path in files {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            let directory = project(&format!("plain-sweep-{name}"), &[("main.lsc", &text)]);
            let said = stderr(&lsc(&directory, &["check", "--dev", "main.lsc"]));
            if !said.contains(PLAIN) {
                continue;
            }
            shown += 1;
            let sites: Vec<String> = said
                .lines()
                .filter(|l| l.starts_with("main.lsc:"))
                .filter(|l| block(&said, l).contains(PLAIN))
                .map(|l| l.split(": error:").next().unwrap_or("").to_string())
                .collect();
            lsc(&directory, &["fix", "main.lsc"]);
            let after = stderr(&lsc(&directory, &["check", "--dev", "main.lsc"]));
            for site in sites {
                if after.contains(&format!("{site}: error: cannot prove that")) {
                    failures.push(format!(
                        "{folder}/{name}: {site} keeps its overflow error after `lsc fix`:\n{after}"
                    ));
                }
            }
        }
    }
    assert!(shown >= 1, "no program in tests/help or tests/errors prints the plain line");
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

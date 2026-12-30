//! The pure LightScript command-line package `lsc/flags` (docs/l8-flags.md),
//! exercised through the CLI natively and on node, plain and under
//! tests/golden_node.rs's poisoned prelude: the package's own test program,
//! a consumer's tools/test.lsc command line read with it beside the
//! hand-written loop it replaces, `import lsc/flags` from a script with no
//! manifest, and the help lines misuse gets.

#[path = "support/ci.rs"]
mod ci;
mod cpu_limit;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// A fresh directory for each call. Under `cargo test` the tests run as
/// threads of one process, so a name and the process id alone would give
/// two builds one directory, and one would read the other's half-written
/// files.
fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-flags")
        .join(format!("{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so the test package is copied
/// out of its library, its relative dependency paths are pointed at the
/// library and at lsc/json (`flags.values`' tests read through a codec), and it is locked there, as tests/l8_time.rs does.
fn workspace(name: &str, manifest: &str, source: &str) -> PathBuf {
    let directory = scratch(name);
    let library = root().join("lib/flags");
    let json = root().join("lib/json");
    let manifest = manifest
        .replace("path: \"../../json\"", &format!("path: \"{}\"", json.display()))
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// Runs the package in `directory` natively, then builds it for node and
/// runs it plain and poisoned. Every run must succeed, and node's standard
/// output must be native's byte for byte. Returns native's.
fn same_on_native_and_node(directory: &Path) -> String {
    let native = succeeded(invoke(directory, &["run", "--dev", "."]));
    if !node_available() {
        eprintln!("skipping the node runs: `node` does not run here");
        return native;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

/// `lib/flags/tests/main.lsc`: long and short flags, values of each kind,
/// `--`, positionals, subcommands, did-you-mean, every declaration
/// mistake and misread, whole help texts, and every list of 3 of 18 words
/// parsed against a command with subcommands, never a crash. The counts
/// pin how many of those parse, ask for help and are refused.
#[test]
fn flags_cases_on_native_and_node() {
    let directory = workspace(
        "cases",
        include_str!("../lib/flags/tests/package.lsc"),
        include_str!("../lib/flags/tests/main.lsc"),
    );
    assert_eq!(
        same_on_native_and_node(&directory),
        "never crashes: 181 parsed, 415 help, 5236 refused\nflags cases passed\n"
    );
}

/// A program built natively and for node (plain and poisoned), to run with
/// many argument lists.
struct Built {
    native: PathBuf,
    node: Vec<PathBuf>,
}

fn build(name: &str, source: &str) -> Built {
    let directory = scratch(name);
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    let native = directory.join("program");
    succeeded(invoke(&directory, &["build", "main.lsc", "-o", native.to_str().unwrap()]));
    let mut node = Vec::new();
    if node_available() {
        let script = directory.join("program.mjs");
        succeeded(invoke(
            &directory,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
        node.push(poisoned(&script));
        node.push(script);
    }
    Built { native, node }
}

/// How a run ended: its exit status, standard output and standard error.
#[derive(Debug, PartialEq)]
struct Ran {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Built {
    /// Runs the program with `arguments` on each target; every target must
    /// end the same way. Returns how.
    fn run(&self, arguments: &[&str]) -> Ran {
        let ran = |output: Output| Ran {
            status: output.status.code(),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        };
        let native = ran(Command::new(&self.native).args(arguments).output().unwrap());
        for script in &self.node {
            let node = ran(Command::new("node").arg(script).args(arguments).output().unwrap());
            assert_eq!(node, native, "{} {arguments:?}", script.display());
        }
        native
    }
}

fn reproduction() -> (Built, Built) {
    (
        build("handrolled", include_str!("l8_flags/handrolled.lsc")),
        build("test-tool", include_str!("l8_flags/test_tool.lsc")),
    )
}

/// a consumer's tools/test.lsc reads its command line with a hand-written
/// loop (tests/l8_flags/handrolled.lsc); tests/l8_flags/test_tool.lsc
/// reads the same command line with lsc/flags. Where the loop accepts an
/// argument list, lsc/flags reads the same values from it, and where it
/// refuses one with exit 2, so does lsc/flags, natively and on node.
#[test]
fn lsc_flags_reads_the_test_tool_command_line_as_its_hand_written_loop_does() {
    let (handrolled, flags) = reproduction();
    let accepted: &[&[&str]] = &[
        &[],
        &["--list"],
        &["--verbose"],
        &["--jobs=4"],
        &["--jobs=16", "--verbose", "--list"],
        &["--singleton-server=/tmp/singleton fixture"],
        &["--cli-binary=/tmp/app", "remote"],
        &["app/test_cli.lsc", "--jobs=2"],
        &["--verbose", "é", "--cli-binary=/x=y"],
    ];
    for arguments in accepted {
        let want = handrolled.run(arguments);
        assert_eq!(want.status, Some(0), "{arguments:?}: {want:?}");
        assert_eq!(flags.run(arguments), want, "{arguments:?}");
    }
    let refused: &[&[&str]] = &[
        &["--jobs=0"],
        &["--jobs=x"],
        &["--jobs="],
        &["--jobs=-1"],
        &["--jobs=99999999999999999999"],
        &["--bogus"],
        &["-x"],
        &["a", "b"],
        &["--singleton-server=relative"],
        &["--singleton-server="],
        &["--cli-binary=/a", "--cli-binary=/b"],
        &["--verbose=yes"],
        &["--help=me"],
    ];
    for arguments in refused {
        assert_eq!(handrolled.run(arguments).status, Some(2), "{arguments:?}");
        let got = flags.run(arguments);
        assert_eq!(got.status, Some(2), "{arguments:?}: {got:?}");
        assert!(got.stdout.is_empty(), "{arguments:?}: {got:?}");
    }
    assert_eq!(handrolled.run(&["--help"]).status, Some(0));
    assert_eq!(flags.run(&["--help"]).status, Some(0));
}

/// Where lsc/flags reads the command line differently, by design: it also
/// takes `--jobs 4`, `-j4`, `-v`, `--`, `-` as an argument and a leading
/// zero, and it refuses a flag given twice, which the loop takes twice.
#[test]
fn lsc_flags_differs_from_the_hand_written_loop_only_where_documented() {
    let (handrolled, flags) = reproduction();
    let line = |list: bool, verbose: bool, jobs: i32, selector: &str| {
        format!(
            "list={list} verbose={verbose} jobs={jobs} singleton-server= cli-binary= selector={selector}\n"
        )
    };
    let wider: &[(&[&str], String)] = &[
        (&["--jobs", "4"], line(false, false, 4, "")),
        (&["-j4", "-v"], line(false, true, 4, "")),
        (&["-vj", "8", "remote"], line(false, true, 8, "remote")),
        (&["--jobs=007"], line(false, false, 7, "")),
        (&["--", "-odd-selector"], line(false, false, 1, "-odd-selector")),
        (&["-"], line(false, false, 1, "-")),
    ];
    for (arguments, want) in wider {
        assert_eq!(handrolled.run(arguments).status, Some(2), "{arguments:?}");
        let got = flags.run(arguments);
        assert_eq!((got.status, &got.stdout), (Some(0), want), "{arguments:?}: {got:?}");
    }
    // `--no-list`: both refuse it; lsc/flags because `--list` defaults to
    // false, so leaving it out is the only no.
    assert_eq!(handrolled.run(&["--no-list"]).status, Some(2));
    assert_eq!(flags.run(&["--no-list"]).status, Some(2));
    for arguments in [&["--list", "--list"][..], &["--verbose", "--verbose"]] {
        assert_eq!(handrolled.run(arguments).status, Some(0), "{arguments:?}");
        assert_eq!(flags.run(arguments).status, Some(2), "{arguments:?}");
    }
}

/// Each refusal of the reproduction says what to write instead, then the
/// usage line, on standard error, the same natively and on node.
#[test]
fn the_test_tool_refusals_say_what_to_write_instead() {
    let (_, flags) = reproduction();
    let usage = "usage: lsc run tools/test.lsc -- [<flag>...] [<selector>]\n";
    let cases: &[(&[&str], &str)] = &[
        (&["--jobz=3"], "unknown flag `--jobz`: did you mean `--jobs`?\n"),
        (&["--verbos"], "unknown flag `--verbos`: did you mean `--verbose`?\n"),
        (&["--singleton"], "unknown flag `--singleton`: did you mean `--singleton-server`?\n"),
        (&["-jobs=4"], "`-jobs=4` has one `-`: write `--jobs=4`, with two\n"),
        (&["--jobs=0"], "`--jobs` must be at least 1, not 0: write `--jobs=1` or more\n"),
        (&["--jobs=four"], "`--jobs` takes an int, not `four`: write decimal digits, as in `--jobs=1`\n"),
        (&["--jobs"], "`--jobs` needs a value: write `--jobs=<n>`\n"),
        (
            &["--cli-binary", "--list"],
            "`--cli-binary` needs a value, and `--list` is not one: write `--cli-binary=<path>`, which also takes a value that begins with `-`\n",
        ),
        (&["--list", "--list"], "`--list` is given more than once: give it once\n"),
        (&["--verbose=yes"], "`--verbose` takes no value: write `--verbose`, or leave it out\n"),
        (
            &["a", "b"],
            "unexpected argument `b`: `lsc run tools/test.lsc --` takes one argument, <selector>\n",
        ),
        (&["--quiet"], "unknown flag `--quiet`: `lsc run tools/test.lsc -- --help` lists the flags\n"),
    ];
    for (arguments, message) in cases {
        let got = flags.run(arguments);
        assert_eq!(got.status, Some(2), "{arguments:?}");
        assert_eq!(got.stderr, format!("{message}{usage}"), "{arguments:?}");
    }
    // A check the program makes itself, after lsc/flags.
    assert_eq!(
        flags.run(&["--singleton-server=relative"]).stderr,
        "--singleton-server takes an absolute path, not `relative`: write `--singleton-server=/path`\n"
    );
    let help = flags.run(&["-h"]);
    assert_eq!(help.status, Some(0));
    assert_eq!(
        help.stdout,
        "Discovers direct app/test_*.lsc, recordings/test_*.lsc and tools/test-*.lsc entrypoints.\n\
         Native Linux-only suffixes _linux.lsc and -linux.lsc are skipped on Mac.\n\
         Tests default to one worker, with a five-minute process-group deadline each.\n\
         \n\
         usage: lsc run tools/test.lsc -- [<flag>...] [<selector>]\n\
         \n\
         arguments:\n  \
         <selector>  run only the paths that contain this\n\
         \n\
         flags:\n  \
         -h, --help                     show this help\n      \
         --list                     print the selected tests and stop\n  \
         -v, --verbose                  print every test's output\n  \
         -j, --jobs <n>                 how many tests run at once (default: 1; at least 1)\n      \
         --singleton-server <path>  a prebuilt singleton server\n      \
         --cli-binary <path>        a prebuilt app binary\n"
    );
}

const MANY: &str = "import lsc/flags

fn main[log]() -> null | flags.FlagError:
  program = flags.command(\"tag\", \"\").flag(flags.listFlag(\"tag\", \"\").short(\"t\")).arg(flags.restArgs(\"rest\", \"\"))
  mut short: List<str> = []
  mut long: List<str> = []
  mut words: List<str> = []
  let i = 0
  while i < 100000:
    now short.push(\"-t\")
    now short.push(\"x\")
    now long.push(\"--tag=v\" + i.text())
    now words.push(\"w\" + i.text())
    now i = i + 1
  for arguments in [short, long, words]:
    read = flags.parse(program, arguments)
    if read is flags.Parsed:
      log(read.getList(\"tag\")!.length().text() + \" \" + read.getList(\"rest\")!.length().text())
    else:
      log(\"not parsed\")
  null
";

/// 100,000 `-t x`, 100,000 `--tag=vN` and 100,000 positionals parse
/// within a budget of 20 s of CPU time, natively and on node (plain and
/// poisoned). When each value of a list flag copied the list so far, this
/// program with 50,000 of each took 9 s natively and 188 s on node on the
/// Mac, and with 100,000 it ran over the budget natively. The linear parse
/// takes 0.4 s natively and 1.9 s on poisoned node 22 on a build host, which leaves
/// room for a loaded machine. A run over the budget is killed. The budget
/// is on CPU time, not the clock, which the tests running beside it on a
/// loaded box stretch (tests/cpu_limit/mod.rs).
#[test]
fn a_long_command_line_parses_in_linear_time() {
    let built = build("many", MANY);
    let budget = std::time::Duration::from_secs(20);
    let mut runs = vec![Command::new(&built.native)];
    for script in &built.node {
        let mut node = Command::new("node");
        node.arg(script);
        runs.push(node);
    }
    for mut run in runs {
        run.stdin(Stdio::null());
        let output = cpu_limit::run(&mut run, budget).unwrap_or_else(|error| panic!("{run:?}: {error}"));
        assert_eq!(succeeded(output), "100000 0\n100000 0\n0 100000\n", "{run:?}");
    }
}

const SCRIPT: &str = "import lsc/flags

fn cli() -> flags.Command:
  run = (
    flags.command(\"run\", \"Run a prompt.\")
    .flag(flags.intFlag(\"max-steps\", 0, \"the most steps\").min(0))
    .arg(flags.restArgs(\"prompt\", \"the prompt\"))
  )
  program = (
    flags.command(\"app\", \"An example app.\")
    .flag(flags.boolFlag(\"json\", false, \"write JSON\").short(\"j\"))
    .subcommand(run)
  )
  program

fn main[args, log]() -> int in 0..255 | flags.FlagError:
  read = flags.parse(cli(), args.list())
  if read is flags.Help:
    log(read.text)
    return 0
  if read is flags.FlagError:
    log.error(read.message)
    return 2
  log(f'[${read.command}] json=${read.getBool(\"json\")!}')
  if read.command == \"run\":
    log(f'steps=${read.getInt(\"max-steps\")!} prompt=${read.getList(\"prompt\")!.join(\" \")}')
  0
";

/// A script with no manifest imports the package lsc carries as
/// `lsc/flags`, natively and on node, with no capability of its own.
#[test]
fn a_script_imports_lsc_flags_on_native_and_node() {
    let directory = scratch("script");
    std::fs::write(directory.join("main.lsc"), SCRIPT).unwrap();
    let mut targets = vec![vec!["run", "main.lsc", "--"]];
    if node_available() {
        targets.push(vec!["run", "--target", "node", "main.lsc", "--"]);
    }
    for target in targets {
        let with = |extra: &[&str]| {
            let mut arguments = target.clone();
            arguments.extend_from_slice(extra);
            invoke(&directory, &arguments)
        };
        assert_eq!(
            succeeded(with(&["-j", "run", "--max-steps", "3", "fix", "it"])),
            "[run] json=true\nsteps=3 prompt=fix it\n"
        );
        assert_eq!(succeeded(with(&[])), "[] json=false\n");
        let refused = with(&["rnu"]);
        assert_eq!(refused.status.code(), Some(2), "{target:?}");
        assert_eq!(
            String::from_utf8_lossy(&refused.stderr),
            "unknown command `rnu`: did you mean `app run`?\n",
            "{target:?}"
        );
        assert!(succeeded(with(&["run", "--help"])).starts_with("Run a prompt.\n\nusage: app run "));
    }
}

/// The first error and its help lines for `source`, a script with no
/// manifest, so `import lsc/flags` is the package lsc carries.
fn refused(name: &str, source: &str) -> String {
    let directory = scratch(name);
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    let output = invoke(&directory, &["check", "--dev", "main.lsc"]);
    assert!(!output.status.success(), "{source}");
    String::from_utf8(output.stderr).unwrap()
}

/// Names from Go's `flag`, Node's `util.parseArgs` and Python's argparse
/// name the item lsc/flags has instead.
#[test]
fn a_name_from_another_language_names_the_item() {
    for (wrote, call, item) in [
        ("Bool", "(\"v\", false, \"\")", "boolFlag"),
        ("Int", "(\"n\", 0, \"\")", "intFlag"),
        ("String", "(\"s\", \"\", \"\")", "stringFlag"),
        ("parseArgs", "()", "parse"),
        ("parse_args", "()", "parse"),
        ("Parse", "()", "parse"),
        ("NewFlagSet", "(\"tool\")", "command"),
        ("ArgumentParser", "()", "command"),
    ] {
        let stderr =
            refused(wrote, &format!("import lsc/flags\n\nfn main[log]():\n  x = flags.{wrote}{call}\n"));
        assert!(
            stderr.starts_with(&format!(
                "main.lsc:4:12: error: module `lsc/flags` has no item `{wrote}`: check the name, or import another module\n  \
                 help: `lsc/flags` names it `{item}`: write `flags.{item}`\n"
            )),
            "{wrote}: {stderr}"
        );
    }
}

/// `args` has no flag reading of its own: an operation named for one
/// names lsc/flags.
#[test]
fn a_flag_operation_on_args_names_lsc_flags() {
    for operation in ["flag(\"v\")", "flags()", "parse()", "option(\"o\")", "has(\"--v\")", "parseFlags()"] {
        let stderr = refused("args", &format!("fn main[args, log]():\n  x = args.{operation}\n"));
        assert!(
            stderr.contains(
                "\n  help: `args` has `args.list`, `args.executable`, `args.executableIdentity`, `args.script`; for flags such as `--verbose`, `import lsc/flags` and parse `args.list()` with it (`lsc doc flags`)\n"
            ),
            "{operation}: {stderr}"
        );
    }
}

/// A local named `flags` beside the import gets the alias that frees the
/// name.
#[test]
fn a_local_named_flags_beside_the_import_names_the_alias() {
    let stderr = refused(
        "clash",
        "import lsc/flags\n\nfn main[args, log]():\n  flags = args.list()\n  print(flags.length())\n",
    );
    assert!(
        stderr.contains("help: or keep the local and import the module under another name, as in `import lsc/flags as flagsModule`"),
        "{stderr}"
    );
}

const COMPLETED: &str = "import lsc/flags

fn cli() -> flags.Command:
  ship = flags.command(\"ship\", \"Ship it.\").flag(flags.stringFlag(\"mode\", \"\", \"how\").optionalValue(\"fast\").choices([\"fast\", \"slow\"]))
  (
    flags.command(\"tool\", \"A tool.\")
    .flag(flags.stringFlag(\"pack\", \"\", \"what to pack\").optionalValue(\"all\").choices([\"all\", \"none\"]))
    .flag(flags.stringFlag(\"format\", \"text\", \"the format\").choices([\"json\", \"text\"]))
    .subcommand(ship)
    .subcommand(flags.command(\"show\", \"Show it.\"))
  )

fn main[log]() -> null | flags.FlagError:
  log(flags.completion(cli(), \"bash\")!)
  null
";

/// The bash script lsc/flags writes, run by bash against COMP_WORDS as
/// bash splits them: COMP_WORDBREAKS holds `=`, so `--pack=n` is the
/// words `--pack`, `=` and `n`. An `.optionalValue(...)` flag's choices
/// come with the flags and after its `=`; a value flag's choices after its
/// `=` too; and a `--name=value` the walk has read leaves the subcommands
/// offered.
#[test]
fn bash_completes_after_a_flag_and_its_equals_sign() {
    if Command::new("bash").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        eprintln!("skipped: no bash");
        return;
    }
    let built = build("completed", COMPLETED);
    let ran = built.run(&[]);
    assert_eq!(ran.status, Some(0), "{ran:?}");
    let path = scratch("completed-bash").join("tool.bash");
    std::fs::write(&path, &ran.stdout).unwrap();
    for (words, want) in [
        (&["tool", "--pa"][..], "--pack\n--pack=all\n--pack=none\n"),
        (&["tool", "--pack", "="][..], "all\nnone\n"),
        (&["tool", "--pack", "=", "n"][..], "none\n"),
        (&["tool", "--pack", "=", "all", ""][..], "ship\nshow\n"),
        (&["tool", "--format", "=", "j"][..], "json\n"),
        (&["tool", "--format", "=", "json", "s"][..], "ship\nshow\n"),
        (&["tool", "--format", "json", "sh"][..], "ship\nshow\n"),
        (&["tool", "ship", "--mode", "="][..], "fast\nslow\n"),
        (&["tool", "ship", "--mo"][..], "--mode\n--mode=fast\n--mode=slow\n"),
        (&["tool", "--pack", ""][..], "ship\nshow\n"),
    ] {
        let quoted: Vec<String> = words.iter().map(|w| format!("'{w}'")).collect();
        let line = format!(
            "source '{}'; COMP_WORDS=({}); COMP_CWORD={}; _tool_complete; printf '%s\\n' \"${{COMPREPLY[@]}}\"",
            path.display(),
            quoted.join(" "),
            words.len() - 1
        );
        let output = Command::new("bash").arg("--norc").arg("-c").arg(&line).output().unwrap();
        let got = String::from_utf8(output.stdout).unwrap();
        assert_eq!(got, want, "{words:?}: {}", String::from_utf8_lossy(&output.stderr));
    }
}

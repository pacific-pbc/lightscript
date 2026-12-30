//! Built-in names and built-in methods (decisions of
//! Nov 4 2026; docs/reference.md, "Names"). No top-level item of any module
//! of a program may take a built-in name, and `lsc fix` renames each with
//! every use of it; a local or a parameter still may. A built-in method
//! wins over the program's function of its name: where the function takes
//! the receiver, the method call is an error, and `lsc migrate` writes it
//! as a plain call of the function. Each program runs natively and on node, and
//! the two print the same; each error is the same on both.

#[path = "support/ci.rs"]
mod ci;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

#[path = "support/fix_edit_heads.rs"]
mod fix_edit_heads;
use fix_edit_heads::edit_heads;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

mod cpu_limit;

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("builtin_names").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Fails a timed `lsc check` that read under a tenth of its wall time as
/// CPU time. Started as `lsc` without `LSC_TEST_COMPILER`, lsc runs `check`
/// in a child and returns once the child writes its status, without reaping
/// it, so `wait4` can miss the child's CPU (compiler/lsc/front.lsc,
/// `childWaitOn`). The callers set `LSC_CHILD_WAIT=on`; this fails the test
/// where the check's work still ran somewhere uncounted, rather than
/// letting it pass with nothing measured.
fn assert_cpu_counted(name: &str, label: &str, cpu: Duration, wall: Duration) {
    // Only where lsc wraps the command: with `LSC_TEST_COMPILER` set it runs in
    // the process itself, and a loaded host can read low CPU for real work.
    if std::env::var_os("LSC_TEST_COMPILER").is_some_and(|named| !named.is_empty()) {
        return;
    }
    assert!(
        cpu >= wall / 10,
        "{name} {label}: read {cpu:?} of CPU time for a check that took {wall:?} by the clock: the \
         check's work ran somewhere this test does not count (lsc's child, with LSC_CHILD_WAIT ignored?)"
    );
}

/// What `lsc fix` or `lsc migrate` printed on standard error, less its
/// report of each edit (L1.3, which tests/fix_report.rs tests): a file's
/// `<file>: fixed` line, each `<file>:<line>:` edit with its `+` and `-`
/// lines, and the count. This file's lines, a rename or a name written,
/// are at a line and a column, `<file>:<line>:<col>: lsc fix ...`.
fn ours(stderr: &str) -> String {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    // `<file>:<line>`, with no column after the file.
    let at_line = |at: &str| {
        at.rsplit_once(':')
            .is_some_and(|(file, line)| digits(line) && !file.rsplit(':').next().is_some_and(digits))
    };
    let report = |line: &str| {
        if ["  + ", "  - "].iter().any(|p| line.starts_with(p)) || line == "  +" || line == "  -" {
            return true;
        }
        if ["lsc fix: made ", "lsc fix: would make ", "lsc migrate: made ", "lsc migrate: would make "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            return true;
        }
        // The summary's line for each rule that made an edit, as
        // `lsc fix: builtin-names at 2 places: ...` (src/fix_files/report.rs).
        if let Some(rest) = line.strip_prefix("lsc fix: ")
            && let Some((id, at)) = rest.split_once(" at ")
            && !id.contains(' ')
            && at.split_once(' ').is_some_and(|(n, word)| digits(n) && word.starts_with("place"))
        {
            return true;
        }
        if let Some(at) = line.strip_suffix(':') {
            return at_line(at);
        }
        match line.split_once(": ") {
            Some((file, rest)) if !file.contains(':') => {
                ["fixed", "would fix", "formatted"].iter().any(|v| rest.starts_with(v))
            }
            Some((at, _)) => at_line(at),
            None => false,
        }
    };
    stderr.lines().filter(|line| !report(line)).map(|line| format!("{line}\n")).collect()
}

/// The program in `dir` runs with `lsc run --dev main.lsc`, natively and,
/// where node is on PATH, on node: each prints `want` and exits 0.
fn runs_in(name: &str, dir: &Path, want: &str) {
    let native = lsc(dir, &["run", "--dev", "main.lsc"]);
    assert!(native.status.success(), "{name}: native:\n{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), want, "{name}: native");
    if node_available() {
        let node = lsc(dir, &["run", "--dev", "--target", "node", "main.lsc"]);
        assert!(node.status.success(), "{name}: node:\n{}", text(&node.stderr));
        assert_eq!(text(&node.stdout), want, "{name}: node");
    }
}

fn runs_on_both(name: &str, files: &[(&str, &str)], want: &str) {
    let dir = workspace(name, files);
    runs_in(name, &dir, want);
}

/// The program in `dir` fails `lsc check --dev main.lsc` with `want` in
/// its standard error, and `lsc check --dev --target node` prints the same.
/// Gives the standard error.
fn refused_in(name: &str, dir: &Path, want: &str) -> String {
    let output = lsc(dir, &["check", "--dev", "main.lsc"]);
    assert!(!output.status.success(), "{name}: expected an error");
    let err = text(&output.stderr);
    assert!(err.contains(want), "{name}: expected\n{want}\nin:\n{err}");
    let node = lsc(dir, &["check", "--dev", "--target", "node", "main.lsc"]);
    assert_eq!(after_fix_line(&text(&node.stderr)), after_fix_line(&err), "{name}: node");
    err
}

#[path = "support/fix_first_line.rs"]
mod fix_first_line;
use fix_first_line::after_fix_line;

fn refused(name: &str, files: &[(&str, &str)], want: &str) -> String {
    let dir = workspace(name, files);
    refused_in(name, &dir, want)
}

/// `lsc fix main.lsc` in `dir` succeeds; gives its standard error.
fn fixed(name: &str, dir: &Path) -> String {
    let output = lsc(dir, &["fix", "main.lsc"]);
    assert!(output.status.success(), "{name}: lsc fix:\n{}", text(&output.stderr));
    ours(&text(&output.stderr))
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

/// An app's `service Watch` beside the built-in
/// `Watch` that `fs.watch` gives. The error names the built-in, and
/// `lsc fix` renames the service and its use, says so, and the program
/// runs on both targets.
#[test]
fn c18_a_service_named_watch() {
    let main = "service Watch:\n  let path = \"/tmp\"\n\n  fn where() -> str:\n    path\n\nfn main():\n  w = Watch()\n  p <= w.where()\n  print(p)\n";
    let dir = workspace("c18", &[("main.lsc", main)]);
    let err = refused_in(
        "c18",
        &dir,
        "main.lsc:1:1: error: `Watch` is a built-in name, so your `service Watch` cannot take it: rename yours\n  help: the built-in `Watch` is a type of the language, not a struct, and has no fields\n  help: `lsc fix` renames yours to `MyWatch`, with a number after it where that name is taken, and every use of it; a local or a parameter may still take a built-in name (`lsc doc names`)\nthe language reference on this error: `lsc doc names`; all topics: `lsc doc`\n",
    );
    assert!(!err.contains("defined twice"), "{err}");
    let said = fixed("c18", &dir);
    assert_eq!(
        said,
        "main.lsc:1:1: lsc fix renamed your `service Watch` to `MyWatch`, with its 1 use: `Watch` is a built-in name\n"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("Watch", "MyWatch"));
    runs_in("c18", &dir, "/tmp\n");
    // A second run finds nothing to rename.
    assert_eq!(fixed("c18", &dir), "");
}

/// S2-18 made `Ticker` and `Semaphore` built-in names after the
/// built-in-names change landed: a program's own `struct Ticker` and `fn Semaphore` are refused,
/// and `lsc fix` renames them `MyTicker` and `MySemaphore`.
#[test]
fn s2_18_ticker_and_semaphore_are_renamed() {
    let main = "struct Ticker:\n  n: int\n\nfn Semaphore(n: int) -> int: n\n\nfn main():\n  t = Ticker(n: 2)\n  print(Semaphore(t.n))\n";
    let dir = workspace("s2-18", &[("main.lsc", main)]);
    refused_in(
        "s2-18",
        &dir,
        "main.lsc:1:1: error: `Ticker` is a built-in name, so your `struct Ticker` cannot take it: rename yours\n",
    );
    refused(
        "s2-18-semaphore",
        &[("main.lsc", "fn Semaphore(n: int) -> int: n\n\nfn main():\n  print(Semaphore(2))\n")],
        "main.lsc:1:1: error: `Semaphore` is a built-in name, so your `fn Semaphore` cannot take it: rename yours\n",
    );
    let said = fixed("s2-18", &dir);
    for want in ["your `struct Ticker` to `MyTicker`", "your `fn Semaphore` to `MySemaphore`"] {
        assert!(said.contains(want), "{said}");
    }
    let renamed = main.replace("Ticker", "MyTicker").replace("Semaphore", "MySemaphore");
    assert_eq!(read(&dir, "main.lsc"), renamed);
    runs_in("s2-18", &dir, "2\n");
}

/// L7.4's `Port` is a built-in name too: a program's own `struct Port` is
/// refused, and `lsc fix` renames it `MyPort` with each use. (A one-argument
/// `Port(n)` is the built-in's literal, `Port(number: n)`, which the parser
/// reads before any name is linked, as on main, so `lsc fix` leaves it.)
#[test]
fn l7_4_port_is_renamed_with_its_uses() {
    let main = "struct Port:\n  host: str\n\nfn main():\n  p = Port(host: \"h\")\n  print(p.host)\n";
    let dir = workspace("l7-4", &[("main.lsc", main)]);
    refused_in(
        "l7-4",
        &dir,
        "main.lsc:1:1: error: `Port` is a built-in name, so your `struct Port` cannot take it: rename yours\n",
    );
    let said = fixed("l7-4", &dir);
    assert!(said.contains("your `struct Port` to `MyPort`"), "{said}");
    assert_eq!(read(&dir, "main.lsc"), main.replace("Port", "MyPort"));
    runs_in("l7-4", &dir, "h\n");
}

/// `StreamPeer`, `ProcessIds` and `TcpPeer`,
/// returned by `s.peer()`, `proc.selfIds()` and `s.peerAddress()`, are
/// built-in names too: a program's own struct of any is refused, and `lsc fix` renames
/// it with its uses.
#[test]
fn stream_peer_and_process_ids_are_renamed_with_their_uses() {
    for name in ["StreamPeer", "ProcessIds", "TcpPeer"] {
        let main = format!(
            "struct {name}:\n  host: str\n\nfn main():\n  p = {name}(host: \"h\")\n  print(p.host)\n"
        );
        let label = format!("s1-{name}");
        let dir = workspace(&label, &[("main.lsc", main.as_str())]);
        refused_in(
            &label,
            &dir,
            &format!(
                "main.lsc:1:1: error: `{name}` is a built-in name, so your `struct {name}` cannot take it: rename yours\n"
            ),
        );
        let said = fixed(&label, &dir);
        assert!(said.contains(&format!("your `struct {name}` to `My{name}`")), "{said}");
        assert_eq!(read(&dir, "main.lsc"), main.replace(name, &format!("My{name}")));
        runs_in(&label, &dir, "h\n");
    }
}

/// Every kind of top-level item is refused, in the root module and in a
/// module it imports, with the item's kind in the message, at its keyword
/// (`struct` in `pub error struct`).
#[test]
fn every_kind_of_top_level_item_is_refused() {
    let cases = [
        ("struct", "struct TimedOutError:\n  after_ms: int\n", "your `struct TimedOutError`"),
        ("error", "error struct ParseError:\n  line: int\n", "your `error struct ParseError`"),
        ("interface", "interface Equal:\n  fn same(self) -> bool\n", "your `interface Equal`"),
        ("alias", "type Set = List<int>\n", "your `type Set`"),
        ("function", "fn within(n: int) -> int: n\n", "your `fn within`"),
        ("constant", "fn Rng() -> int: 4\n", "your `fn Rng`"),
        ("namespace", "fn uuid() -> str: \"id\"\n", "your `fn uuid`"),
        ("reader", "struct Reader:\n  n: int\n", "your `struct Reader`"),
    ];
    for (name, item, want) in cases {
        let main = format!("{item}\nfn main(): pass\n");
        refused(&format!("root-{name}"), &[("main.lsc", &main)], want);
        let public = format!("pub {item}");
        let col = if item.starts_with("error ") { 11 } else { 5 };
        refused(
            &format!("module-{name}"),
            &[("main.lsc", "import m\n\nfn main(): pass\n"), ("m/m.lsc", &public)],
            &format!("m/m.lsc:1:{col}: error: `{}", want.rsplit(' ').next().unwrap().trim_matches('`')),
        );
    }
}

/// `lsc fix` renames an item of a built-in name and every use of it, in
/// every module: in its own, through `import m.{Name}`, as `m.name`, and a
/// method call of a renamed function. A module that imports none of them
/// keeps the built-in.
#[test]
fn lsc_fix_renames_in_every_module() {
    let main = "import m\nimport m.{TimedOutError}\nimport n\n\nfn late() -> int | TimedOutError:\n  TimedOutError(after_ms: 7)\n\nfn main():\n  r = late()\n  if r is TimedOutError: print(r.after_ms)\n  print(m.uuid(3))\n  print(m.tagged(4))\n  print(m.TimedOutError(after_ms: 2).after_ms)\n  print(n.message())\n";
    let module = "pub error struct TimedOutError:\n  after_ms: int\n\npub fn uuid(n: int) -> str:\n  \"id\" + n.text()\n\npub fn tagged(n: int) -> str:\n  n.uuid()\n";
    let other = "pub fn message() -> str:\n  t = TimedOutError()\n  t.message\n";
    let dir = workspace("modules", &[("main.lsc", main), ("m/m.lsc", module), ("n/n.lsc", other)]);
    refused_in("modules", &dir, "m/m.lsc:1:11: error: `TimedOutError` is a built-in name");
    let output = lsc(&dir, &["fix", "main.lsc"]);
    let raw = text(&output.stderr);
    assert!(output.status.success(), "modules: lsc fix:\n{raw}");
    // Each edit of the renames, in every module, names `builtin-names`.
    assert_eq!(
        edit_heads(&raw, "main.lsc"),
        [
            "main.lsc:2: `import m.{TimedOutError}` -> `import m.{MyTimedOutError}`  [builtin-names]",
            "main.lsc:5: `fn late() -> int | TimedOutError:` -> `fn late() -> int | MyTimedOutError:`  [builtin-names]",
            "main.lsc:6: `TimedOutError(after_ms: 7)` -> `MyTimedOutError(after_ms: 7)`  [builtin-names]",
            "main.lsc:10: `if r is TimedOutError: print(r.after_ms)` -> `if r is MyTimedOutError: print(r.after_ms)`  [builtin-names]",
            "main.lsc:11: `print(m.uuid(3))` -> `print(m.myUuid(3))`  [builtin-names]",
            "main.lsc:13: `print(m.TimedOutError(after_ms: 2).after_ms)` -> `print(m.MyTimedOutError(after_ms: 2).after_ms)`  [builtin-names]",
        ],
        "{raw}"
    );
    assert_eq!(
        edit_heads(&raw, "m/m.lsc"),
        [
            "m/m.lsc:1: `pub error struct TimedOutError:` -> `pub error struct MyTimedOutError:`  [builtin-names]",
            "m/m.lsc:4: `pub fn uuid(n: int) -> str:` -> `pub fn myUuid(n: int) -> str:`  [builtin-names]",
            "m/m.lsc:8: `n.uuid()` -> `n.myUuid()`  [builtin-names]",
        ],
        "{raw}"
    );
    let said = ours(&raw);
    assert!(
        said.contains("m/m.lsc:1:11: lsc fix renamed your `error struct TimedOutError` to `MyTimedOutError`, with its ")
            && said.contains("m/m.lsc:4:5: lsc fix renamed your `fn uuid` to `myUuid`, with its 2 uses: `uuid` is a built-in name\n"),
        "{said}"
    );
    let main_fixed = read(&dir, "main.lsc");
    assert!(
        main_fixed.contains("import m.{MyTimedOutError}")
            && main_fixed.contains("fn late() -> int | MyTimedOutError:\n  MyTimedOutError(after_ms: 7)")
            && main_fixed.contains("if r is MyTimedOutError:")
            && main_fixed.contains("print(m.myUuid(3))")
            && main_fixed.contains("m.MyTimedOutError(after_ms: 2)"),
        "{main_fixed}"
    );
    let module_fixed = read(&dir, "m/m.lsc");
    assert!(
        module_fixed.starts_with("pub error struct MyTimedOutError:\n")
            && module_fixed.contains("  n.myUuid()\n")
    );
    assert_eq!(read(&dir, "n/n.lsc"), other);
    runs_in("modules", &dir, "7\nid3\nid4\n2\ntimed out\n");
}

/// The rename takes the first number from 2 that no item of the program
/// has, so it never meets the program's own `MyWatch`.
#[test]
fn a_rename_that_is_taken_gets_a_number() {
    let main = "struct MyWatch:\n  n: int in 0..10\n\nstruct Watch:\n  n: int in 0..10\n\nfn main():\n  print(MyWatch(n: 1).n + Watch(n: 2).n)\n";
    let dir = workspace("taken", &[("main.lsc", main)]);
    let said = fixed("taken", &dir);
    assert!(said.contains("your `struct Watch` to `MyWatch2`, with its 1 use"), "{said}");
    assert!(read(&dir, "main.lsc").contains("MyWatch2(n: 2)"));
    runs_in("taken", &dir, "3\n");
}

/// A type of cases that takes a built-in name, `type Watch = .on | .off`:
/// `lsc fix` renames the type, the field that holds it
/// and each case written with it, `Watch.on`, and the program runs.
#[test]
fn a_type_of_cases_is_renamed_with_its_cases() {
    let main = "type Watch = .on | .off\n\nstruct Lamp:\n  state: Watch\n\nfn shown(lamp: Lamp) -> str:\n  if lamp.state:\n    | == .on: \"on\"\n    | == .off: \"off\"\n\nfn main():\n  print(shown(Lamp(state: Watch.on)))\n  w: Watch = Watch.off\n  print(shown(Lamp(state: w)))\n";
    let dir = workspace("cases", &[("main.lsc", main)]);
    refused_in(
        "cases",
        &dir,
        "main.lsc:1:1: error: `Watch` is a built-in name, so your `type Watch` cannot take it",
    );
    let said = fixed("cases", &dir);
    assert!(said.contains("your `type Watch` to `MyWatch`"), "{said}");
    assert_eq!(read(&dir, "main.lsc"), main.replace("Watch", "MyWatch"));
    runs_in("cases", &dir, "on\noff\n");
}

/// `cpu` and `tasks` are not built-in names: a
/// program's own `fn cpu` and `fn tasks` stand beside `cpu.noYield:`,
/// `cpu.cold:` and `tasks.all:`, which are the parser's syntax, and each
/// keeps its meaning. `lsc fix` renames neither.
#[test]
fn a_programs_own_cpu_and_tasks_keep_both_meanings() {
    let main = "fn cpu() -> int: 3\n\nfn tasks() -> int: 4\n\nfn work(n: int) -> int: n\n\nfn summed[cpu.noYield](xs: List<int>) -> int:\n  let sum = 0\n  cpu.noYield:\n    for x in xs:\n      now sum = sum.add(x, saturate)\n  sum.add(cpu(), saturate)\n\nfn counted[task](n: int) -> int:\n  let got = 0\n  if n > 100:\n    cpu.cold:\n      print(\"rare\")\n  tasks.all:\n    t = task work(n)\n    r <= t\n    now got = r\n  got.add(tasks(), saturate)\n\nfn main[task, cpu]():\n  print(summed([1, 2]))\n  c <= counted(5)\n  print(c)\n  print(cpu().add(tasks(), saturate))\n";
    let dir = workspace("cpu-tasks", &[("main.lsc", main)]);
    runs_in("cpu-tasks", &dir, "6\n9\n7\n");
    assert_eq!(fixed("cpu-tasks", &dir), "");
    assert_eq!(read(&dir, "main.lsc"), main);
}

/// Only the item's own module counts: module `a`'s own `myWithin`, as an
/// earlier `lsc fix` of another program leaves it, does not make module
/// `b`'s `within` take a number, since `b` does not write `myWithin`
/// (an app's rules library beside its own `within`).
#[test]
fn a_name_another_module_has_is_free() {
    let b = "fn within(n: int in 0..10) -> int in 0..20:\n  n + n\n\npub fn twice(n: int in 0..10) -> int in 0..20:\n  within(n)\n";
    let dir = workspace(
        "other-module",
        &[
            ("main.lsc", "import a\nimport b\n\nfn main():\n  print(a.myWithin(1))\n  print(b.twice(2))\n"),
            ("a/a.lsc", "pub fn myWithin(n: int in 0..10) -> int in 0..10:\n  n\n"),
            ("b/b.lsc", b),
        ],
    );
    let said = fixed("other-module", &dir);
    assert_eq!(
        said,
        "b/b.lsc:1:1: lsc fix renamed your `fn within` to `myWithin`, with its 1 use: `within` is a built-in name\n"
    );
    assert_eq!(read(&dir, "b/b.lsc"), b.replace("within", "myWithin"));
    runs_in("other-module", &dir, "1\n4\n");
}

/// Root-only checking excludes a deps.lsc dependency-file repair from
/// the first-line suggestion; default local scope is tested separately.
#[test]
fn a_deps_lsc_folders_error_names_no_lsc_fix_in_root_only_mode() {
    let main = "import util\n\nfn main():\n  print(util.within(1))\n";
    let util = "pub fn within(n: int) -> int:\n  n\n";
    let deps = "[\n  Dep(name: \"util\", path: \"../util\")\n]\n";
    let dir = workspace(
        "deps-lsc-dependency",
        &[("app/main.lsc", main), ("app/deps.lsc", deps), ("util/util.lsc", util)],
    );
    let check = lsc(&dir, &["check", "--dev", "--fix-root-only", "app"]);
    assert!(!check.status.success(), "{}", text(&check.stderr));
    assert!(text(&check.stderr).contains("util/util.lsc:1:5: error: "), "{}", text(&check.stderr));
    assert!(!text(&check.stderr).starts_with("`lsc fix "), "{}", text(&check.stderr));
}

/// A deps.lsc folder dependency inside the program's own folder, as
/// an app's `invoicecheck/icheck` is, is a dependency all the same:
/// root-only checking excludes a repair in that folder too.
#[test]
fn a_nested_deps_lsc_folders_error_names_no_lsc_fix_in_root_only_mode() {
    let main = "import util\n\nfn main():\n  print(util.within(1))\n";
    let util = "pub fn within(n: int) -> int:\n  n\n";
    let deps = "[\n  Dep(name: \"util\", path: \"inner\")\n]\n";
    let dir = workspace(
        "deps-lsc-nested",
        &[("app/main.lsc", main), ("app/deps.lsc", deps), ("app/inner/util.lsc", util)],
    );
    for source in ["app", "app/main.lsc"] {
        let check = lsc(&dir, &["check", "--dev", "--fix-root-only", source]);
        assert!(!check.status.success(), "{source}: {}", text(&check.stderr));
        assert!(
            text(&check.stderr).contains("app/inner/util.lsc:1:5: error: "),
            "{source}: {}",
            text(&check.stderr)
        );
        assert!(!text(&check.stderr).starts_with("`lsc fix "), "{source}: {}", text(&check.stderr));
    }
}

/// An item of a dependency's (`--dep`) that takes a built-in name: `lsc fix`
/// of the program with `--root-only` renames its own uses and says
/// that it would rename the item under `--root-only`; `lsc fix` of the
/// dependency renames it, and the program runs.
#[test]
fn a_dependency_s_item_is_renamed_by_its_own_fix() {
    let main = "import util\n\nfn main():\n  print(util.within(1))\n";
    let util = "pub fn within(n: int) -> int:\n  n\n";
    let dir = workspace("dependency", &[("app/main.lsc", main), ("util/util.lsc", util)]);
    // Root-only checking does not promise a dependency-file repair.
    let check = lsc(&dir, &["check", "--dev", "--fix-root-only", "--dep", "util=util", "app/main.lsc"]);
    assert!(!check.status.success(), "{}", text(&check.stderr));
    assert!(!text(&check.stderr).starts_with("`lsc fix "), "{}", text(&check.stderr));
    let output = lsc(&dir, &["fix", "--root-only", "--dep", "util=util", "app/main.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        ours(&text(&output.stderr)),
        "util/util.lsc:1:5: lsc fix would rename your `fn within` to `myWithin`, with its 1 use: `within` is a built-in name (dependency; not written: run `lsc fix` on the dependency too, since its uses here take the new name)\n"
    );
    assert!(
        text(&output.stderr).contains("\nutil/util.lsc: would fix (dependency; not written)\n"),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(read(&dir, "app/main.lsc"), main.replace("within", "myWithin"));
    assert_eq!(read(&dir, "util/util.lsc"), util);
    // The help explains the local default and its root-only escape hatch;
    // an explicit fix of the dependency remains another valid migration.
    let check = lsc(&dir, &["check", "--dev", "--fix-root-only", "--dep", "util=util", "app/main.lsc"]);
    let said = text(&check.stderr);
    assert!(!check.status.success(), "{said}");
    assert!(
        said.contains("`lsc fix` on this program repairs declared local dependency `util` by default; `--root-only` leaves its files unwritten. `lsc fix` in `util`'s own folder also renames yours to `myWithin`"),
        "{said}"
    );
    assert!(!said.starts_with("`lsc fix "), "{said}");
    assert!(!said.contains("once the errors `lsc fix` does not repair are fixed"), "{said}");
    let output = lsc(&dir, &["fix", "util"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        ours(&text(&output.stderr)),
        "util/util.lsc:1:5: lsc fix renamed your `fn within` to `myWithin`, with its 0 uses: `within` is a built-in name\n"
    );
    let output = lsc(&dir, &["run", "--dev", "--dep", "util=util", "app/main.lsc"]);
    assert_eq!(text(&output.stdout), "1\n", "{}", text(&output.stderr));
    // The dependency fixed first: the program's fix writes its uses of the
    // old name as the new one.
    let dir = workspace("dependency-first", &[("app/main.lsc", main), ("util/util.lsc", util)]);
    let output = lsc(&dir, &["fix", "util"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let output = lsc(&dir, &["fix", "--dep", "util=util", "app/main.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        ours(&text(&output.stderr)),
        "lsc fix: source folder app/\napp/main.lsc:4:13: lsc fix wrote `within` as `myWithin`, its module's new name for it, at 1 use in this file: `within` is a built-in name\n"
    );
    assert_eq!(read(&dir, "app/main.lsc"), main.replace("within", "myWithin"));
    // The ordinary default writes the dependency's folder too, as for a
    // module that no root module of its own package imports.
    let dir = workspace(
        "dependency-default",
        &[
            ("app/main.lsc", main),
            ("util/util.lsc", util),
            ("util/package.lsc", "Package(name: \"demo/util\", version: \"0.1.0\")\n"),
        ],
    );
    // Keep the initiating root explicit even in a build-host archive with no .git.
    std::fs::create_dir_all(dir.join("app/.git")).unwrap();
    let output = lsc(&dir, &["fix", "--dep", "util=util", "app/main.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        ours(&text(&output.stderr)),
        format!(
            "lsc fix: source folder app/\nutil/util.lsc:1:5: lsc fix renamed your `fn within` to `myWithin`, with its 1 use: `within` is a built-in name\nlsc fix: source folder util/\nlsc fix: repaired local source outside {}/app; origin notice: {}/util/.lightscript/fix-origin; LSC_FIX_LOG=off: exact edits were printed to the initiating terminal\n",
            dir.display(),
            dir.display()
        )
    );
    // Path dependency locks do not hash source trees, even in a folder
    // holding a manifest: an ordinary source repair needs no re-lock.
    assert!(!text(&output.stderr).contains("re-lock"), "{}", text(&output.stderr));
    assert_eq!(read(&dir, "util/util.lsc"), util.replace("within", "myWithin"));
    let output = lsc(&dir, &["run", "--dev", "--dep", "util=util", "app/main.lsc"]);
    assert_eq!(text(&output.stdout), "1\n", "{}", text(&output.stderr));
}

/// A struct's own methods take it as `self` without writing its name:
/// `lsc fix` renames the struct and each written use, and runs past each
/// `self` (lsc-sqlite's `struct Rng` with `fn below(mut self, n: int)`).
#[test]
fn a_struct_with_methods_is_renamed() {
    let main = "struct Rng:\n  s: int in 0..100\n\n  fn get(self) -> int in 0..100:\n    self.s\n\n  fn same(self, other: Rng) -> bool:\n    self.s == other.s\n\nfn main():\n  r = Rng(s: 4)\n  print(r.get())\n  print(r.same(r))\n";
    let dir = workspace("methods", &[("main.lsc", main)]);
    let said = fixed("methods", &dir);
    assert_eq!(
        said,
        "main.lsc:1:1: lsc fix renamed your `struct Rng` to `MyRng`, with its 2 uses: `Rng` is a built-in name\n"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("Rng", "MyRng"));
    runs_in("methods", &dir, "4\ntrue\n");
}

/// A use of a module's item by the built-in name that `lsc fix` renamed
/// it from, as `m.Writer` once a re-copied `m` has `MyWriter`, or that a
/// release of lsc's lib renamed, as lsc/json's `Writer()`, names the new
/// name, and `lsc fix` writes it: as `m.Writer`, as a type,
/// and imported by name with its bare uses, so a program fixed after its
/// dependency (by its own fix, or another program's default local fix)
/// needs nothing by hand.
#[test]
fn a_renamed_item_s_old_name_names_the_new_one() {
    let m = "pub struct MyWriter:\n  n: int\n";
    let main = "import m\n\nfn main(): print(m.Writer(n: 1).n)\n";
    let dir = workspace("old-name", &[("main.lsc", main), ("m/m.lsc", m)]);
    refused_in(
        "old-name",
        &dir,
        "main.lsc:3:18: error: module `m` has no item `Writer`: check the name, or import another module\n  help: `m` names it `MyWriter`: write `m.MyWriter`; `lsc fix` writes it so\n",
    );
    let said = fixed("old-name", &dir);
    assert_eq!(
        said,
        "main.lsc:3:18: lsc fix wrote `Writer` as `MyWriter`, its module's new name for it, at 1 use in this file: `Writer` is a built-in name\n"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("Writer", "MyWriter"));
    runs_in("old-name", &dir, "1\n");
    // Imported by name: the import, and each bare use as a type and a value.
    let main =
        "import m.{Writer}\n\nfn first(w: Writer) -> int: w.n\n\nfn main():\n  print(first(Writer(n: 2)))\n";
    let dir = workspace("old-name-imported", &[("main.lsc", main), ("m/m.lsc", m)]);
    refused_in(
        "old-name-imported",
        &dir,
        "main.lsc:1:11: error: `Writer` is a builtin and cannot be imported: remove it from the braces\n  help: `m` names it `MyWriter`: import `MyWriter`; `lsc fix` writes it so\n",
    );
    let said = fixed("old-name-imported", &dir);
    assert_eq!(
        said,
        "main.lsc:1:11: lsc fix wrote `Writer` as `MyWriter`, its module's new name for it, at 3 uses in this file: `Writer` is a built-in name\n"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("Writer", "MyWriter"));
    runs_in("old-name-imported", &dir, "2\n");
    // lsc/path's `within`, which the release renamed `isWithin`.
    let main = "import lsc/path\n\nfn main():\n  print(path.within(\"/a\", \"/a/b\"))\n";
    let dir = workspace("path-within", &[("main.lsc", main)]);
    let said = fixed("path-within", &dir);
    assert_eq!(
        said,
        "main.lsc:4:13: lsc fix wrote `within` as `isWithin`, its module's new name for it, at 1 use in this file: `within` is a built-in name\n"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("within", "isWithin"));
    // lsc/json's `Writer()`, which the release renamed `jsonWriter()`.
    let main = "import lsc/json\n\nfn main():\n  mut w = json.Writer()\n  now w.int(3)\n  print(w.text())\n";
    let dir = workspace("json-writer", &[("main.lsc", main)]);
    refused_in(
        "json-writer",
        &dir,
        "main.lsc:4:15: error: module `lsc/json` has no item `Writer`: check the name, or import another module\n  help: `lsc/json` names it `jsonWriter`: write `json.jsonWriter`; `lsc fix` writes it so\n",
    );
    let said = fixed("json-writer", &dir);
    assert_eq!(
        said,
        "main.lsc:4:15: lsc fix wrote `Writer` as `jsonWriter`, its module's new name for it, at 1 use in this file: `Writer` is a built-in name\n"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("Writer", "jsonWriter"));
    runs_in("json-writer", &dir, "3\n");
    // A project's own copy of lib/json, which its `lsc fix` renamed to
    // `MyWriter`, copied again from the release, which has `jsonWriter`.
    let main = "import json\n\nfn main(): print(json.MyWriter())\n";
    let dir =
        workspace("json-copy", &[("main.lsc", main), ("json/json.lsc", "pub fn jsonWriter() -> int: 3\n")]);
    refused_in(
        "json-copy",
        &dir,
        "help: `json` names it `jsonWriter`: write `json.jsonWriter`; `lsc fix` writes it so\n",
    );
    let said = fixed("json-copy", &dir);
    assert_eq!(
        said,
        "main.lsc:3:22: lsc fix wrote `MyWriter` as `jsonWriter`, its module's new name for it, at 1 use in this file\n"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("MyWriter", "jsonWriter"));
    runs_in("json-copy", &dir, "3\n");
}

/// A rename's new name comes from its own module alone, so a program's
/// `lsc fix` and its dependency's own `lsc fix` pick the same one in
/// either order, root-only or default-local: its own `MyWatch`
/// does not number util's `Watch`, which the program names `util.Watch`
/// (review of 70bd399b, e01). Where util has a `MyWatch` of its own, both
/// orders give `MyWatch2`, and a use of `util.Watch` after util's fix,
/// which cannot tell which of util's two items was `Watch`, stays an error
/// that names both.
#[test]
fn a_rename_is_the_same_whichever_fix_runs_first() {
    let main = "import util\n\nstruct MyWatch:\n  n: int\n\nfn main():\n  w = util.Watch(n: 1)\n  m = MyWatch(n: 2)\n  print(w.n.add(m.n, saturate))\n";
    let util = "pub struct Watch:\n  n: int\n";
    let fix = |dir: &Path, args: &[&str]| {
        let output = lsc(dir, args);
        assert!(output.status.success(), "{args:?}:\n{}", text(&output.stderr));
        text(&output.stderr)
    };
    let runs = |dir: &Path, want: &str| {
        for target in [&[][..], &["--target", "node"][..]] {
            if !target.is_empty() && !node_available() {
                continue;
            }
            let mut args = vec!["run", "--dev"];
            args.extend_from_slice(target);
            args.extend_from_slice(&["--dep", "util=util", "app/main.lsc"]);
            let output = lsc(dir, &args);
            assert_eq!(text(&output.stdout), want, "{args:?}: {}", text(&output.stderr));
        }
    };
    for (util, new, want) in [
        (util, "MyWatch", "3\n"),
        ("pub struct Watch:\n  n: int\n\npub struct MyWatch:\n  n: int\n", "MyWatch2", "3\n"),
    ] {
        // The program first, then the dependency.
        let dir = workspace("order-program-first", &[("app/main.lsc", main), ("util/util.lsc", util)]);
        let said = fix(&dir, &["fix", "--root-only", "--dep", "util=util", "app/main.lsc"]);
        assert!(said.contains(&format!("would rename your `struct Watch` to `{new}`")), "{said}");
        let said = fix(&dir, &["fix", "util"]);
        assert!(said.contains(&format!("renamed your `struct Watch` to `{new}`")), "{said}");
        assert!(read(&dir, "app/main.lsc").contains(&format!("w = util.{new}(n: 1)")));
        assert!(read(&dir, "util/util.lsc").starts_with(&format!("pub struct {new}:\n")));
        runs(&dir, want);
        // Default local scope: both in one run.
        let dir = workspace("order-deps", &[("app/main.lsc", main), ("util/util.lsc", util)]);
        fix(&dir, &["fix", "--dep", "util=util", "app/main.lsc"]);
        assert!(read(&dir, "app/main.lsc").contains(&format!("w = util.{new}(n: 1)")));
        assert!(read(&dir, "util/util.lsc").starts_with(&format!("pub struct {new}:\n")));
        runs(&dir, want);
        // The dependency first, then the program.
        let dir = workspace("order-dependency-first", &[("app/main.lsc", main), ("util/util.lsc", util)]);
        fix(&dir, &["fix", "util"]);
        if new == "MyWatch" {
            let said = fix(&dir, &["fix", "--dep", "util=util", "app/main.lsc"]);
            assert!(said.contains("wrote `Watch` as `MyWatch`"), "{said}");
            assert!(read(&dir, "app/main.lsc").contains("w = util.MyWatch(n: 1)"));
            runs(&dir, want);
        } else {
            let output = lsc(&dir, &["check", "--dev", "--dep", "util=util", "app/main.lsc"]);
            let err = text(&output.stderr);
            assert!(
                err.contains("module `util` has no item `Watch`")
                    && err.contains("`lsc fix` may have renamed `Watch` to `MyWatch` or `MyWatch2`"),
                "{err}"
            );
        }
    }
}

/// A module that imports an item of a built-in name by name, and writes
/// the item's new name itself, cannot take the new name there: `lsc fix`
/// says so and changes no file.
#[test]
fn a_rename_that_an_importing_module_already_names_is_refused() {
    let main = "import util.{Watch}\n\nstruct MyWatch:\n  n: int\n\nfn main():\n  print(Watch(n: 1).n + MyWatch(n: 2).n)\n";
    let util = "pub struct Watch:\n  n: int in 0..10\n";
    let dir = workspace("import-clash", &[("main.lsc", main), ("util/util.lsc", util)]);
    let output = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!output.status.success(), "{}", text(&output.stderr));
    assert!(
        text(&output.stderr).contains(
            "main.lsc:1:14: error: `lsc fix` renames the built-in name `Watch` of `util` to `MyWatch`, which this module already names; no files changed"
        ),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(read(&dir, "main.lsc"), main);
    assert_eq!(read(&dir, "util/util.lsc"), util);
}

/// The root module's own item of a built-in name, beside another module
/// that names the built-in bare: `lsc fix` renames the root's item and
/// leaves the other module's name the built-in's, and the program runs as
/// it did at 97eb94d0. As a type: a root `type Order` with lsc/time, whose
/// calendar names the built-in `Order` (review of 70bd399b, e05). As a
/// value: a root `struct TimedOutError` beside a module whose `TimedOutError(message:
/// "x")` is the built-in error (e02).
#[test]
fn a_root_item_of_a_built_in_name_beside_a_module_that_names_the_built_in() {
    let order = "import lsc/time\n\ntype Order = int\n\nfn bump(o: Order) -> Order: o.add(1, saturate)\n\nfn main():\n  print(bump(1))\n  print(time.formatMs(0))\n";
    let dir = workspace("root-order", &[("main.lsc", order)]);
    refused_in(
        "root-order",
        &dir,
        "main.lsc:3:1: error: `Order` is a built-in name, so your `type Order` cannot take it",
    );
    let said = fixed("root-order", &dir);
    assert_eq!(
        said,
        "main.lsc:3:1: lsc fix renamed your `type Order` to `MyOrder`, with its 2 uses: `Order` is a built-in name\n"
    );
    assert_eq!(read(&dir, "main.lsc"), order.replace("Order", "MyOrder"));
    runs_in("root-order", &dir, "2\n1970-01-01T00:00:00.000Z\n");
    let main = "import m\n\nstruct TimedOutError:\n  after: int\n\nfn main():\n  t = TimedOutError(after: 2)\n  print(t.after)\n  print(m.msg())\n";
    let m = "fn mk() -> TimedOutError: TimedOutError(message: \"x\")\n\npub fn msg() -> str: mk().message\n";
    let dir = workspace("root-timed-out", &[("main.lsc", main), ("m/m.lsc", m)]);
    refused_in("root-timed-out", &dir, "main.lsc:3:1: error: `TimedOutError` is a built-in name");
    let said = fixed("root-timed-out", &dir);
    assert_eq!(
        said,
        "main.lsc:3:1: lsc fix renamed your `struct TimedOutError` to `MyTimedOutError`, with its 1 use: `TimedOutError` is a built-in name\n"
    );
    assert_eq!(read(&dir, "main.lsc"), main.replace("TimedOutError", "MyTimedOutError"));
    assert_eq!(read(&dir, "m/m.lsc"), m);
    runs_in("root-timed-out", &dir, "2\nx\n");
}

/// A folder joined into several programs, as a downstream project's `lsc check lib
/// tests/prefill.lsc`: the first program's `lsc fix` renames the folder's
/// item and that program's uses, and another program's bare uses of the
/// old name are then an error, since they may mean either. `lsc fix` of
/// that program writes them as the item's new name where that checks. It
/// leaves a bare name that only checks as the built-in, as c's
/// `TimedOutError(message: ...)`, which lib's `TimedOutError` never took, and ends
/// with the error, which names the item: c's writer chooses.
#[test]
fn a_bare_name_that_an_earlier_fix_left_is_written_where_the_check_needs_it() {
    let lib = "struct TimedOutError:\n  after: int\n";
    let a = "fn main():\n  t = TimedOutError(after: 2)\n  print(t.after)\n";
    let b = "fn main():\n  t = TimedOutError(after: 3)\n  print(t.after)\n";
    let c = "fn main():\n  t = TimedOutError(message: \"late\")\n  print(t.message)\n";
    let dir = workspace(
        "joined",
        &[("lib/run.lsc", lib), ("tests/a.lsc", a), ("tests/b.lsc", b), ("tests/c.lsc", c)],
    );
    let output = lsc(&dir, &["fix", "lib", "tests/a.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        ours(&text(&output.stderr)),
        "lib/run.lsc:1:1: lsc fix renamed your `struct TimedOutError` to `MyTimedOutError`, with its 1 use: `TimedOutError` is a built-in name\n"
    );
    let output = lsc(&dir, &["check", "--dev", "lib", "tests/b.lsc"]);
    assert!(!output.status.success(), "b checks with the built-in `TimedOutError`");
    let output = lsc(&dir, &["fix", "lib", "tests/b.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        ours(&text(&output.stderr)),
        "tests/b.lsc:2:7: lsc fix wrote `TimedOutError` as `MyTimedOutError`, its module's new name for it, at 1 use in this file: `TimedOutError` is a built-in name\n"
    );
    assert_eq!(read(&dir, "tests/b.lsc"), b.replace("TimedOutError", "MyTimedOutError"));
    let output = lsc(&dir, &["check", "--dev", "lib", "tests/b.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let output = lsc(&dir, &["fix", "lib", "tests/c.lsc"]);
    assert!(!output.status.success(), "{}", text(&output.stderr));
    assert!(
        text(&output.stderr).starts_with(
            "tests/c.lsc:2:7: error: `TimedOutError` is a built-in name, and this module's `MyTimedOutError` in lib/run.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `MyTimedOutError` where it means that item\n"
        ),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(read(&dir, "tests/c.lsc"), c);
}

/// Beside a joined folder
/// whose `debugText` and `TimedOutError` another program's `lsc fix` renamed, a
/// bare `debugText(30)`, and `x is TimedOutError` through a type parameter,
/// checked as the built-in in the file that fix never saw, and changed
/// what the program prints without a word. Each is an error, on native
/// and node. Both meanings check, so `lsc fix` leaves the error for the
/// file's writer. A bare built-in name
/// in the item's own file was written after the rename, and is the
/// built-in.
#[test]
fn a_bare_built_in_name_in_another_file_than_its_renamed_item_is_an_error() {
    let lib = "fn debugText(ms: int) -> str: f'late by ${ms} ms'\n\nerror struct TimedOutError:\n  message: str\n\nfn slow() -> TimedOutError: TimedOutError(message: \"slow\")\n";
    let a = "fn main():\n  print(debugText(30))\n  print(shown(4))\n";
    let b = "fn main():\n  print(debugText(1))\n  print(slow().message)\n";
    let c = "fn late<T>(x: T) -> bool: x is TimedOutError\n\nfn main():\n  print(late(slow()))\n";
    let dir = workspace(
        "joined-blockers",
        &[("lib/util.lsc", lib), ("tests/a.lsc", a), ("tests/b.lsc", b), ("tests/c.lsc", c)],
    );
    let output = lsc(&dir, &["fix", "lib", "tests/b.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let renamed = lib.replace("debugText", "myDebugText").replace("TimedOutError", "MyTimedOutError");
    assert_eq!(read(&dir, "lib/util.lsc"), renamed);
    // A use of the built-in in the item's own file, written after the
    // rename: no error.
    std::fs::write(dir.join("lib/util.lsc"), format!("{renamed}\nfn shown(n: int) -> str: debugText(n)\n"))
        .unwrap();
    let errors = [
        (
            "tests/a.lsc",
            "tests/a.lsc:2:9: error: `debugText` is a built-in name, and this module's `myDebugText` in lib/util.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `myDebugText` where it means that item\n",
        ),
        (
            "tests/c.lsc",
            "tests/c.lsc:1:32: error: `TimedOutError` is a built-in name, and this module's `MyTimedOutError` in lib/util.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `MyTimedOutError` where it means that item\n",
        ),
    ];
    for target in [&[][..], &["--target", "node"][..]] {
        for (file, error) in errors {
            let output = lsc(&dir, &[&["check", "--dev"][..], target, &["lib", file]].concat());
            assert!(!output.status.success(), "{file} checks with the built-in");
            assert!(text(&output.stderr).starts_with(error), "{}", text(&output.stderr));
        }
    }
    // Both meanings check, so `lsc fix` cannot tell which the file means
    // (nor whether the program named `myDebugText` so itself): it writes
    // nothing and ends with the error.
    for (file, error) in errors {
        let output = lsc(&dir, &["fix", "lib", file]);
        assert!(!output.status.success(), "{}", text(&output.stderr));
        assert!(text(&output.stderr).starts_with(error), "{}", text(&output.stderr));
    }
    assert_eq!(read(&dir, "tests/a.lsc"), a);
    assert_eq!(read(&dir, "tests/c.lsc"), c);
    // Written by hand as the item, each prints what it did before.
    std::fs::write(dir.join("tests/a.lsc"), a.replace("debugText", "myDebugText")).unwrap();
    std::fs::write(dir.join("tests/c.lsc"), c.replace("TimedOutError", "MyTimedOutError")).unwrap();
    for target in [&[][..], &["--target", "node"][..]] {
        if !target.is_empty() && !node_available() {
            continue;
        }
        for (file, want) in [("tests/a.lsc", "late by 30 ms\n4\n"), ("tests/c.lsc", "true\n")] {
            let output = lsc(&dir, &[&["run", "--dev"][..], target, &["lib", file]].concat());
            assert_eq!(text(&output.stdout), want, "{file} {target:?}: {}", text(&output.stderr));
        }
    }
    // Two items that may each be the renamed one, as a program's own
    // `MyTimedOutError` beside the `MyTimedOutError2` a fix gave lib's `TimedOutError`:
    // the error names both, and `lsc fix` writes neither, even where only
    // one of them would check.
    std::fs::write(dir.join("lib/extra.lsc"), "struct MyTimedOutError2:\n  n: int\n").unwrap();
    std::fs::write(dir.join("tests/d.lsc"), "fn main():\n  print(TimedOutError(n: 2).n)\n").unwrap();
    let error = "tests/d.lsc:2:9: error: `TimedOutError` is a built-in name, and this module's `MyTimedOutError` in lib/util.lsc and `MyTimedOutError2` in lib/extra.lsc may each be your item that `lsc fix` renamed from it: this file may mean the built-in or one of them, so write the one it means\n";
    for args in [&["check", "--dev", "lib", "tests/d.lsc"][..], &["fix", "lib", "tests/d.lsc"][..]] {
        let output = lsc(&dir, args);
        assert!(!output.status.success(), "{args:?}: {}", text(&output.stderr));
        assert!(text(&output.stderr).starts_with(error), "{args:?}: {}", text(&output.stderr));
    }
}

/// The link's own error, apart from `lsc fix`: beside a joined folder
/// whose `debugText` and `TimedOutError` an earlier fix renamed in
/// lib/util.lsc, a bare `debugText(30)` in tests/a.lsc, and `x is
/// TimedOutError` in tests/c.lsc, are errors on `lsc check`, and a bare
/// use in lib/util.lsc itself is the built-in (`Scope::note_bare`).
#[test]
fn a_joined_folders_bare_built_in_name_is_a_check_error() {
    let lib = "fn myDebugText(ms: int) -> str: f'late by ${ms} ms'\n\nerror struct MyTimedOutError:\n  message: str\n\nfn slow() -> MyTimedOutError: MyTimedOutError(message: \"slow\")\n\nfn shown(n: int) -> str: debugText(n)\n";
    let a = "fn main():\n  print(debugText(30))\n  print(shown(4))\n";
    let c = "fn late<T>(x: T) -> bool: x is TimedOutError\n\nfn main():\n  print(late(slow()))\n";
    let b = "fn main():\n  print(myDebugText(1))\n  print(shown(2))\n";
    let dir = workspace(
        "joined-check",
        &[("lib/util.lsc", lib), ("tests/a.lsc", a), ("tests/b.lsc", b), ("tests/c.lsc", c)],
    );
    let help = "  help: where a program that joins this folder had its `lsc fix` rename the folder's `{name}`, and this file was not one it fixed, this `{name}` meant the folder's item; `lsc fix` writes the item's name here only where the built-in does not check\n  help: where this file means the built-in, rename yours: beside it, a bare `{name}` in another file of its module is this error\n";
    for (file, name, error) in [
        (
            "tests/a.lsc",
            "debugText",
            "tests/a.lsc:2:9: error: `debugText` is a built-in name, and this module's `myDebugText` in lib/util.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `myDebugText` where it means that item\n",
        ),
        (
            "tests/c.lsc",
            "TimedOutError",
            "tests/c.lsc:1:32: error: `TimedOutError` is a built-in name, and this module's `MyTimedOutError` in lib/util.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `MyTimedOutError` where it means that item\n",
        ),
    ] {
        let output = lsc(&dir, &["check", "--dev", "lib", file]);
        assert!(!output.status.success(), "{file} checks with the built-in");
        let want = format!("{error}{}", help.replace("{name}", name));
        assert!(text(&output.stderr).starts_with(&want), "{file}: {}", text(&output.stderr));
    }
    let output = lsc(&dir, &["run", "--dev", "lib", "tests/b.lsc"]);
    assert_eq!(text(&output.stdout), "late by 1 ms\n2\n", "{}", text(&output.stderr));
}

/// A shared library's shape: two programs
/// join lib/, whose `error struct TimedOutError` one program's `lsc fix`
/// renames to `MyTimedOutError`. The other's `if r is TimedOutError:` would then
/// test for the built-in, which `r`, an `int | MyTimedOutError`, never is: that
/// is an error (a bare built-in name beside the renamed item in another
/// file), never a test that is false without a word, and the other
/// program's `lsc fix` writes it as `MyTimedOutError`, so the program prints
/// `late` as it did before, on native and node. `is not`, an `is` in an
/// expression and a pipe case alike.
#[test]
fn a_type_test_left_bare_beside_a_renamed_folder_item_is_an_error_lsc_fix_repairs() {
    let lib = "error struct TimedOutError:\n  message: str\n\nfn attempt(n: int) -> int | TimedOutError:\n  if n > 2: return TimedOutError(message: \"slow\")\n  n\n";
    let a = "fn main():\n  r = attempt(5)\n  if r is TimedOutError: print(\"late\") else: print(\"ok\")\n  print(attempt(9) is not TimedOutError)\n  if attempt(1):\n    | is TimedOutError: print(\"late\")\n    | else: print(\"on time\")\n";
    let b = "fn late(r: int | TimedOutError) -> str:\n  if r is TimedOutError: \"late\" else: \"ok\"\n\nfn main():\n  print(late(attempt(5)))\n";
    let dir = workspace("forge-mirror", &[("lib/run.lsc", lib), ("tests/a.lsc", a), ("tests/b.lsc", b)]);
    let output = lsc(&dir, &["fix", "lib", "tests/b.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(read(&dir, "lib/run.lsc"), lib.replace("TimedOutError", "MyTimedOutError"));
    for target in [&[][..], &["--target", "node"][..]] {
        let output = lsc(&dir, &[&["check", "--dev"][..], target, &["lib", "tests/a.lsc"]].concat());
        assert!(!output.status.success(), "a checks with the built-in `TimedOutError`");
        assert!(
            text(&output.stderr).starts_with(
                "tests/a.lsc:3:11: error: `TimedOutError` is a built-in name, and this module's `MyTimedOutError` in lib/run.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `MyTimedOutError` where it means that item\n  help: where a program that joins this folder had its `lsc fix` rename the folder's `TimedOutError`, and this file was not one it fixed, this `TimedOutError` meant the folder's item; `lsc fix` writes the item's name here only where the built-in does not check\n  help: where this file means the built-in, rename yours: beside it, a bare `TimedOutError` in another file of its module is this error\n"
            ),
            "{}",
            text(&output.stderr)
        );
    }
    let output = lsc(&dir, &["fix", "lib", "tests/a.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        ours(&text(&output.stderr)),
        "tests/a.lsc:3:11: lsc fix wrote `TimedOutError` as `MyTimedOutError`, its module's new name for it, at 3 uses in this file: `TimedOutError` is a built-in name\n"
    );
    assert_eq!(read(&dir, "tests/a.lsc"), a.replace("TimedOutError", "MyTimedOutError"));
    let native = lsc(&dir, &["run", "--dev", "lib", "tests/a.lsc"]);
    assert_eq!(text(&native.stdout), "late\nfalse\non time\n", "{}", text(&native.stderr));
    if node_available() {
        let node = lsc(&dir, &["run", "--dev", "--target", "node", "lib", "tests/a.lsc"]);
        assert_eq!(text(&node.stdout), "late\nfalse\non time\n", "{}", text(&node.stderr));
    }
}

/// `lsc fix` weighs each bare name, and each
/// function's uses of it, alone. a's `r is TimedOutError`, which fails as the
/// built-in, is written as lib's renamed `MyTimedOutError`; its `debugText(5)`,
/// which checks as the built-in, is not written as the program's own
/// `myDebugText`, which nothing renamed, as it was when the fix wrote
/// every bare name at once, and a printed `n=5` for main's `5`. The fix
/// ends with that name's error. c's generic `x is TimedOutError` checks either
/// way, so it is not written along with its `main`'s, which fails.
#[test]
fn lsc_fix_writes_a_bare_name_only_where_its_own_uses_need_the_item() {
    let run = "error struct TimedOutError:\n  ms: int\n\nfn attempt(n: int) -> int | TimedOutError:\n  if n > 3: return TimedOutError(ms: n)\n  n\n";
    let mine = "fn myDebugText(n: int) -> str: f'n=${n}'\n";
    let b = "fn main():\n  r = attempt(5)\n  if r is TimedOutError: print(\"late\") else: print(\"ok\")\n";
    let a = format!("{b}  print(debugText(5))\n  print(myDebugText(5))\n");
    let c = "fn late<T>(x: T) -> bool: x is TimedOutError\n\nfn main():\n  r = attempt(5)\n  if r is TimedOutError: print(\"late\") else: print(\"ok\")\n  print(late(r))\n";
    let dir = workspace(
        "f5j",
        &[
            ("lib/run.lsc", run),
            ("lib/mine.lsc", mine),
            ("tests/a.lsc", a.as_str()),
            ("tests/b.lsc", b),
            ("tests/c.lsc", c),
        ],
    );
    let output = lsc(&dir, &["fix", "lib", "tests/b.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(read(&dir, "lib/run.lsc"), run.replace("TimedOutError", "MyTimedOutError"));
    let output = lsc(&dir, &["fix", "lib", "tests/a.lsc"]);
    assert!(!output.status.success(), "{}", text(&output.stderr));
    assert!(
        text(&output.stderr).starts_with(
            "tests/a.lsc:4:9: error: `debugText` is a built-in name, and this module's `myDebugText` in lib/mine.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `myDebugText` where it means that item\n"
        ),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(read(&dir, "tests/a.lsc"), a);
    // The file means the built-in, so its writer renames their own item.
    std::fs::write(dir.join("lib/mine.lsc"), mine.replace("myDebugText", "ownText")).unwrap();
    std::fs::write(dir.join("tests/a.lsc"), a.replace("myDebugText", "ownText")).unwrap();
    let output = lsc(&dir, &["fix", "lib", "tests/a.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        ours(&text(&output.stderr)),
        "tests/a.lsc:3:11: lsc fix wrote `TimedOutError` as `MyTimedOutError`, its module's new name for it, at 1 use in this file: `TimedOutError` is a built-in name\n"
    );
    // The bare name the chosen trial wrote names `builtin-names`.
    assert_eq!(
        edit_heads(&text(&output.stderr), "tests/a.lsc"),
        [
            "tests/a.lsc:3: `if r is TimedOutError: print(\"late\") else: print(\"ok\")` -> `if r is MyTimedOutError: print(\"late\") else: print(\"ok\")`  [builtin-names]"
        ]
    );
    assert_eq!(
        read(&dir, "tests/a.lsc"),
        a.replace("myDebugText", "ownText").replace("TimedOutError", "MyTimedOutError")
    );
    for target in [&[][..], &["--target", "node"][..]] {
        if !target.is_empty() && !node_available() {
            continue;
        }
        let output = lsc(&dir, &[&["run", "--dev"][..], target, &["lib", "tests/a.lsc"]].concat());
        assert_eq!(text(&output.stdout), "late\n5\nn=5\n", "{target:?}: {}", text(&output.stderr));
    }
    let output = lsc(&dir, &["fix", "lib", "tests/c.lsc"]);
    assert!(!output.status.success(), "{}", text(&output.stderr));
    assert!(
        text(&output.stderr).starts_with(
            "tests/c.lsc:1:32: error: `TimedOutError` is a built-in name, and this module's `MyTimedOutError` in lib/run.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `MyTimedOutError` where it means that item\n"
        ),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(read(&dir, "tests/c.lsc"), c);
}

/// Round-3 review, minors 2 and 5. The new name of a function is no
/// method of its first parameter's type, which a method-syntax use would
/// then call: `myWithin2` beside `q.P`'s `fn myWithin(self)` (x01). And a
/// method-syntax use that no pin let reach the root module's own
/// function, `s.hash()` beside `fn hash(s: String)`, which every pin
/// refused (String's `hash` won), stays as it was, an error still, where
/// `lsc fix` would otherwise invent a call (x11); one of a function
/// imported by name, which five of the seven pins called, takes the new
/// name (x04).
#[test]
fn a_rename_avoids_the_receivers_methods_and_leaves_calls_that_never_reached_it() {
    let files = [
        (
            "main.lsc",
            "import q\n\nfn within(p: q.P) -> str:\n  \"function\"\n\nfn main():\n  p = q.P(n: 1)\n  print(p.within())\n",
        ),
        ("q/q.lsc", "pub struct P:\n  n: int\n\n  fn myWithin(self) -> str:\n    \"method\"\n"),
    ];
    let dir = workspace("x01", &files);
    let stderr = fixed("x01", &dir);
    assert!(stderr.contains("your `fn within` to `myWithin2`, with its 1 use"), "{stderr}");
    assert_eq!(read(&dir, "main.lsc"), files[0].1.replace("within", "myWithin2"));
    runs_in("x01", &dir, "function\n");

    let x11 = "fn hash(s: str) -> int:\n  42\n\nfn main():\n  s = \"x\"\n  print(hash(s))\n  print(s.hash() == 42)\n";
    let dir = workspace("x11", &[("main.lsc", x11)]);
    let output = lsc(&dir, &["fix", "main.lsc"]);
    let stderr = text(&output.stderr);
    assert!(stderr.contains("your `fn hash` to `myHash`, with its 1 use"), "{stderr}");
    assert!(stderr.contains("main.lsc:7:10: error: `str.hash` takes 2 arguments, found 1"), "{stderr}");
    assert_eq!(
        read(&dir, "main.lsc"),
        x11.replacen("hash", "myHash", 1).replace("print(hash(s))", "print(myHash(s))")
    );

    let files = [
        (
            "main.lsc",
            "import util.{hash}\n\nfn main():\n  s = \"x\"\n  print(hash(s))\n  print(s.hash() == 42)\n",
        ),
        ("util/util.lsc", "pub fn hash(s: str) -> int:\n  42\n"),
    ];
    let dir = workspace("x04", &files);
    let stderr = fixed("x04", &dir);
    assert!(stderr.contains("your `fn hash` to `myHash`, with its 3 uses"), "{stderr}");
    assert_eq!(read(&dir, "main.lsc"), files[0].1.replace("hash", "myHash"));
    runs_in("x04", &dir, "42\ntrue\n");
}

/// Round-3 review, nit 4 (b07): a program's `interface Text`, which
/// `lsc fix` renames to `MyText`, does not make its struct a built-in
/// `Text`, which an interpolation needs; the error says which is which,
/// as RC3's help on the hidden built-in did. It failed before the fix too.
#[test]
fn a_struct_that_impls_the_renamed_interface_is_told_so() {
    let main = "interface Text:\n  fn text(self) -> str\n\nstruct Point impl Text:\n  x: int\n\n  fn text(self) -> str: f'P${self.x}'\n\nfn main():\n  p = Point(x: 3)\n  print(f'${p}')\n";
    let dir = workspace("b07", &[("main.lsc", main)]);
    let output = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!output.status.success(), "{}", text(&output.stderr));
    refused_in(
        "b07",
        &dir,
        "main.lsc:11:13: error: `Point` does not impl `Text`\n  help: `Point` impls your `MyText`, which `lsc fix` renamed from `Text`, and not the built-in `Text` that this needs: add `Text` to its `impl` list, as in `impl MyText, Text`\n",
    );
    // Its help names `lsc fix` only for a past rename, which promises no
    // edit, and `lsc fix` refuses it (above): the check prints no "`lsc fix
    // ... repairs this error`" first line (tool_output.lsc,
    // `fixRepairsHelp`).
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let err = text(&check.stderr);
    assert!(
        !err.lines().any(|l| l.starts_with("`lsc fix ")),
        "b07: a past rename's help promises no fix:\n{err}"
    );
}

/// The check's own help, apart from `lsc fix`: a struct that impls only
/// the program's `MyText`, `MyText2` or `MyText4294967295` (the largest
/// u32) is told which is the built-in, on native and node. One that
/// impls an interface of another name gets no help, and one that impls
/// the built-in too runs.
#[test]
fn the_check_tells_a_struct_that_impls_only_the_renamed_interface() {
    let help = |own: &str| {
        format!(
            "main.lsc:11:13: error: `Point` does not impl `Text`\n  help: `Point` impls your `{own}`, which `lsc fix` renamed from `Text`, and not the built-in `Text` that this needs: add `Text` to its `impl` list, as in `impl {own}, Text`\n"
        )
    };
    let main = |own: &str| {
        format!(
            "interface {own}:\n  fn text(self) -> str\n\nstruct Point impl {own}:\n  x: int\n\n  fn text(self) -> str: f'P${{self.x}}'\n\nfn main():\n  p = Point(x: 3)\n  print(f'${{p}}')\n"
        )
    };
    for own in ["MyText", "MyText2", "MyText4294967295"] {
        let dir = workspace(&format!("b07-{own}"), &[("main.lsc", main(own).as_str())]);
        refused_in("b07-check", &dir, &help(own));
    }
    let dir = workspace("b07-other", &[("main.lsc", main("Shown").as_str())]);
    let err = refused_in("b07-other", &dir, "main.lsc:11:13: error: `Point` does not impl `Text`\n");
    assert!(!err.contains("help: `Point` impls"), "{err}");
    let both = main("MyText").replace("impl MyText:", "impl MyText, Text:");
    runs_on_both("b07-both", &[("main.lsc", both.as_str())], "P3\n");
}

/// A type test of a built-in's name that the value is never, where the
/// value may be an item that `lsc fix` renamed from that name, is an
/// error: `r is TimedOutError` where `r` is `int | MyTimedOutError` is always false,
/// and `r is not TimedOutError` always true; the help names the item. Any other
/// test that never passes compiles as before and is false, as lsc's own
/// test programs show (tests/programs/m22-interfaces.lsc), and so are the
/// test of an interface, one beside a type parameter, and one that may
/// pass. In a loop, a test that a later pass passes, once a name narrowed
/// before the loop takes a wider value in it, is no error: the shape that
/// `lsc fix --wait-on-error` writes (tests/cancellation.rs,
/// `narrowedLoop`); one that no pass passes is.
#[test]
fn a_type_test_that_never_passes_is_an_error() {
    let mine = "error struct MyTimedOutError:\n  message: str\n\n";
    let help = "  help: `TimedOutError` here is the built-in, and `MyTimedOutError` is yours, which `lsc fix` renamed from `TimedOutError`: to test for yours, write `is MyTimedOutError`, which `lsc fix` writes where yours is in scope\n";
    let never = format!(
        "{mine}fn f(r: int | MyTimedOutError) -> bool:\n  r is TimedOutError\n\nfn main():\n  print(f(3))\n"
    );
    refused(
        "is-never",
        &[("main.lsc", &never)],
        &format!(
            "main.lsc:5:5: error: this `is TimedOutError` is always false: `r` is `MyTimedOutError | int`, never `TimedOutError`\n{help}"
        ),
    );
    let always = format!(
        "{mine}fn main():\n  y: int | MyTimedOutError = 4\n  if y is not TimedOutError: print(\"no\")\n"
    );
    refused(
        "is-not-always",
        &[("main.lsc", &always)],
        "main.lsc:6:8: error: this `is not TimedOutError` is always true: `y` is `MyTimedOutError | int`, never `TimedOutError`\n  help: `TimedOutError` here is the built-in, and `MyTimedOutError` is yours, which `lsc fix` renamed from `TimedOutError`: to test for yours, write `is not MyTimedOutError`",
    );
    let call = format!(
        "{mine}fn g() -> int | MyTimedOutError: MyTimedOutError(message: \"x\")\n\nfn main():\n  print(g() is TimedOutError)\n"
    );
    refused(
        "is-call",
        &[("main.lsc", &call)],
        "error: this `is TimedOutError` is always false: the value is `MyTimedOutError | int`, never `TimedOutError`\n",
    );
    let types = "struct A:\n  n: int\n\nstruct B:\n  n: int\n\n";
    // A test that may pass, through a type parameter, after a narrowing
    // and of the built-in beside the renamed item. A test that never
    // passes of a name that is not a renamed built-in's is N24's error
    // (tests/dead_type_tests.rs).
    let fine = format!(
        "{types}{mine}fn first<T>(x: T | A) -> bool:\n  x is A\n\nfn main():\n  x: int | A = A(n: 1)\n  print(x is A)\n  print(first(2))\n  v: int | A | B = B(n: 2)\n  if v is A: return\n  print(v is B)\n  w: int | MyTimedOutError | TimedOutError = TimedOutError(message: \"built-in\")\n  print(w is TimedOutError)\n"
    );
    runs_on_both("is-fine", &[("main.lsc", &fine)], "true\nfalse\ntrue\ntrue\n");
    let looped = format!(
        "{mine}fn slow(n: int) -> int | MyTimedOutError | TimedOutError:\n  if n > 1: return TimedOutError(message: \"built-in\")\n  if n > 0: return MyTimedOutError(message: \"mine\")\n  n\n\nfn bound(n: int) -> int:\n  let x = slow(0)\n  if x is TimedOutError: return 0\n  for k in [n, 0]:\n    y = x\n    if y is TimedOutError: return 1\n    now x = slow(k)\n  2\n\nfn tested(n: int) -> int:\n  let x = slow(0)\n  if x is TimedOutError: return 0\n  let i = 0\n  while i < 2:\n    if x is TimedOutError: return 3\n    now x = slow(n)\n    now i = i.add(1, saturate)\n  4\n\nfn main():\n  print(bound(2))\n  print(bound(1))\n  print(tested(2))\n  print(tested(0))\n"
    );
    runs_on_both("is-loop", &[("main.lsc", &looped)], "1\n2\n3\n4\n");
    let looped_never = format!(
        "{mine}fn main():\n  let x: int | MyTimedOutError = 1\n  for k in [1, 2]:\n    if x is TimedOutError: print(\"b\")\n    now x = MyTimedOutError(message: k.text())\n"
    );
    refused(
        "is-loop-never",
        &[("main.lsc", &looped_never)],
        &format!(
            "main.lsc:7:10: error: this `is TimedOutError` is always false: `x` is `MyTimedOutError | int`, never `TimedOutError`\n{help}"
        ),
    );
}

/// Locals, parameters, closure parameters and loop bindings may still take
/// a built-in name inside their own scope; outside it the name is the
/// built-in again. The reference's example, and friction Compiler 9's
/// `fn get` beside a List's `get` (c09e), which prints `a` and `1`.
#[test]
fn locals_parameters_and_c09e() {
    let main = "struct MyWatch:\n  path: str\n\nfn get(path: str) -> int:\n  path.length()\n\nfn label(uuid: str) -> str:\n  \"id \" + uuid\n\nfn main():\n  w = MyWatch(path: \"/tmp\")\n  xs = [\"a\", \"b\"]\n  print(xs.get(0) ?: \"none\")\n  print(get(\"x\"))\n  hash = 7\n  print(label(w.path))\n  print(hash)\n";
    runs_on_both("reference", &[("main.lsc", main)], "a\n1\nid /tmp\n7\n");
    let c09e = "fn get(path: str) -> int: path.length()\n\nfn main():\n  xs = [\"a\", \"b\"]\n  print(xs.get(0) ?: \"none\")\n  print(get(\"x\"))\n";
    runs_on_both("c09e", &[("main.lsc", c09e)], "a\n1\n");
    let scopes = "fn twice(math: int) -> int: math.mul(2, saturate)\n\nfn main():\n  for uuid in [1, 2]:\n    print(twice(uuid))\n  print([3].map(hmac => hmac.add(1, saturate)))\n  hkdf = \"local\"\n  print(hkdf)\n  print(math.pi > 3.0)\n";
    runs_on_both("scopes", &[("main.lsc", scopes)], "2\n4\n[4]\nlocal\ntrue\n");
}

/// An import that binds a built-in name is an error, which `lsc fix`
/// repairs as it does an item of the name: `as hash` becomes `as myHash`,
/// and an import with no `as`, `import util/uuid`, takes `as myUuid`, with
/// every use of the name in the module. `import lsc/json as uuid`
/// compiled before `uuid` was a built-in name.
#[test]
fn an_import_that_binds_a_built_in_name_is_renamed_by_lsc_fix() {
    let files = [
        ("main.lsc", "import m as hash\n\nfn main(): print(hash.f())\n"),
        ("m/m.lsc", "pub fn f() -> int: 1\n"),
    ];
    let dir = workspace("import-as", &files);
    let err = refused_in(
        "import-as",
        &dir,
        "`hash` is a built-in name, so this import cannot take it after `as`: write another name",
    );
    assert!(err.contains("help: `lsc fix` renames it to `myHash`"), "{err}");
    let stderr = fixed("import-as", &dir);
    assert!(
        stderr.contains("lsc fix renamed your import's name `hash` to `myHash`, with its 1 use"),
        "{stderr}"
    );
    assert_eq!(read(&dir, "main.lsc"), "import m as myHash\n\nfn main(): print(myHash.f())\n");
    runs_in("import-as", &dir, "1\n");

    // lsc/json bound as `uuid`, its type and its functions, and a module
    // bound by its path's last part, in a module that names `myUuid`.
    let files = [
        (
            "main.lsc",
            "import lsc/json as uuid\nimport util/hash\n\nfn main():\n  w: uuid.JsonWriter = uuid.jsonWriter()\n  myHash = 2\n  print(uuid.quote(\"a\"))\n  print(hash.f())\n  print(myHash)\n",
        ),
        ("util/hash/hash.lsc", "pub fn f() -> int: 1\n"),
    ];
    let dir = workspace("import-bare", &files);
    let err = refused_in(
        "import-bare",
        &dir,
        "`uuid` is a built-in name, so this import cannot take it after `as`: write another name",
    );
    assert!(!err.contains("import util/hash"), "{err}");
    let stderr = fixed("import-bare", &dir);
    assert!(stderr.contains("your import's name `uuid` to `myUuid`, with its 3 uses"), "{stderr}");
    assert!(stderr.contains("your import's name `hash` to `myHash2`, with its 1 use"), "{stderr}");
    assert_eq!(
        read(&dir, "main.lsc"),
        "import lsc/json as myUuid\nimport util/hash as myHash2\n\nfn main():\n  w: myUuid.JsonWriter = myUuid.jsonWriter()\n  myHash = 2\n  print(myUuid.quote(\"a\"))\n  print(myHash2.f())\n  print(myHash)\n"
    );
    runs_in("import-bare", &dir, "\"a\"\n1\n2\n");
}

/// Where the function does not take the receiver the built-in method takes
/// the call with no error; where the type has no built-in method of the
/// name the function takes it, as it always did; and a method that every
/// pin called beside the function (`BUILT_IN_FIRST`) keeps its call.
#[test]
fn the_built_in_method_takes_only_what_is_its_own() {
    let main = "fn join(n: int) -> int: n\n\nfn twice(xs: List<int>) -> int: xs.length() * 2\n\nfn bytes(s: str) -> int: 99\n\nfn main():\n  print([\"a\", \"b\"].join(\"-\"))\n  print(join(4))\n  print([1, 2, 3].twice())\n  print(\"ab\".bytes().length())\n  print(bytes(\"ab\"))\n";
    runs_on_both("own", &[("main.lsc", main)], "a-b\n4\n6\n2\n99\n");
}

/// A nest of closures, each a call beside a function of its name that does
/// not take it, at the receiver or in a branch, checks in time: a receiver
/// that has one type in any context is not tried again with the function's
/// parameter as its context (compiler/lsc/typer_receivers.lsc,
/// `contextFree`), nor is a receiver of another kind than the parameter's
/// (`fixedKind`), and each probe is made once (`own_probes`). It must check
/// in under 1 s of CPU time, or in under three times the CPU time the same
/// nest takes with no such function, checked just before it: at most 1.76
/// times in 57 such pairs on a build host (Nov 14), quiet, beside 40
/// spinning threads on 8 CPUs, steady or on and off, and beside the suite
/// on both hyperthreads of 4 cores. With those three taken out of
/// `ownFunctionTakes` each level took 3 to 5 times as long: the 12-deep
/// nest at the receiver and the 10-deep one at a literal passed 60 s of CPU
/// (0.83 s and 0.13 s without the function), and the 7-deep one in a branch
/// took 5.2 to 5.8 times its time without it, quiet or loaded. One round
/// within the bound passes a case, so keep the bound well below 5.2, and
/// check again with those three taken out before raising it.
#[test]
fn a_nest_of_closures_beside_a_function_of_their_name_checks_in_time() {
    let mut inner = "xs.get(0) ?: 0".to_string();
    for level in 0..12 {
        inner = format!("(xs.map(a{level} => {inner}).get(0) ?: 0)");
    }
    let mut branched = "xs.get(0) ?: 0".to_string();
    for level in 0..7 {
        branched = format!("((if flag: xs.map(a{level} => {branched}) else: xs).get(0) ?: 0)");
    }
    let mut literal = "xs.get(0) ?: 0".to_string();
    for _ in 0..10 {
        literal = format!("([{literal}, 1].get(0) ?: 0)");
    }
    for (name, function, inner) in [
        ("at_the_receiver", "struct Config:\n  n: int\n\nfn get(c: Config, s: int) -> int: 0\n", &inner),
        ("at_a_branch", "fn get(xs: Set<int>, s: str) -> int: 0\n", &branched),
        ("at_a_literal", "struct Config:\n  n: int\n\nfn get(c: Config, s: int) -> int: 0\n", &literal),
    ] {
        let main =
            format!("fn main[log]():\n  xs = [0, 1]\n  flag = xs.length() > 1\n  log({inner}.text())\n");
        // CPU time, user plus system, of `lsc check` and what it reaps
        // (tests/cpu_limit, `run_timed`): a 60 s limit by the clock failed
        // on loaded CI hosts, where the tests beside a check stretch its
        // clock time most. They stretch its CPU time too, through shared
        // hyperthreads, cache and memory (`cpu_limit::LOADED_SMT_FACTOR`),
        // and the load can change from one run to the next. So each round
        // checks the nest without the function and then with it, back to
        // back, and compares the two; the test passes on the first round
        // within the bound and fails only when three rounds in a row are
        // not. Each run keeps 60 s as a limit on its CPU time, for the
        // nest's own cost with or without the function: on a build host
        // (Nov 14) 2.5 s at most quiet and 3.5 s with hyperthreads shared, so
        // six times the quiet figure, a loaded host's stretch, stays well
        // inside it.
        let without_dir = workspace(&format!("{name}-without"), &[("main.lsc", &main)]);
        let with_dir = workspace(&format!("{name}-with"), &[("main.lsc", &format!("{function}\n{main}"))]);
        let check = |dir: &Path, label: &str| {
            let mut command = Command::new(lsc_test_compiler::path());
            command.current_dir(dir).args(["check", "--dev", "main.lsc"]).env("LSC_CHILD_WAIT", "on");
            let started = Instant::now();
            let (output, took) = cpu_limit::run_timed(&mut command, Duration::from_secs(60))
                .unwrap_or_else(|e| panic!("{name} {label}: {e}"));
            let wall = started.elapsed();
            assert!(output.status.success(), "{name} {label}:\n{}", text(&output.stderr));
            assert_cpu_counted(name, label, took, wall);
            took
        };
        let mut rounds = vec![];
        let passed = (0..3).any(|_| {
            let without = check(&without_dir, "without");
            let with = check(&with_dir, "with");
            rounds.push(format!("{with:?} beside the function, {without:?} without it"));
            with < Duration::from_secs(1) || with < without * 3
        });
        assert!(
            passed,
            "{name}: `lsc check` took 1 s of CPU or more and three times or more as long as without the function in each round: {}",
            rounds.join("; ")
        );
    }
}

/// A nest of calls beside the program's own function of their name, whose
/// first parameter is of the receivers' kind, so that each level must be
/// tried with the parameter as its context: `own_function_takes` probes
/// each call once (`own_methods::OwnProbes`), so the nest checks in about
/// the time it takes without the function. Each level doubled the time
/// before: a 16-deep `.get(0) ?: []` chain beside `fn get(m: Map<String,
/// int>, k: String)` took over 2 minutes (review of 70bd399b). It must
/// check in under 1 s of CPU time, or in under six times the CPU time the
/// same nest takes with no such function (about twice, on an idle
/// machine); doubling at each level would make it a thousand times.
#[test]
fn a_nest_beside_the_programs_function_checks_in_linear_time() {
    let mut chain = "xs".to_string();
    let mut list = "0".to_string();
    for level in 0..16 {
        chain = if level < 15 { format!("({chain}.get(0) ?: [])") } else { format!("{chain}.get(0)") };
        list = format!("[{list}]");
    }
    let mut literal = "xs.get(0) ?: 0".to_string();
    for _ in 0..10 {
        literal = format!("[{literal}, 1].get(0) ?: 0");
    }
    let mut branched = "xs.get(0) ?: 0".to_string();
    for level in 0..6 {
        branched = format!("(if xs.length() > {level}: [{branched}] else: xs).get(0) ?: 0");
    }
    let cases = [
        (
            "chain",
            "fn get(m: Map<str, int>, k: str) -> int: 0\n",
            format!("fn main[log]():\n  xs = {list}\n  log({chain} ?: 0)\n"),
        ),
        (
            "literal",
            "fn get(xs: List<str>, s: int) -> int: 0\n",
            format!("fn main[log]():\n  xs = [0, 1]\n  log({literal})\n"),
        ),
        (
            "branched",
            "fn get(xs: Set<int>, s: str) -> int: 0\n",
            format!("fn main[log]():\n  xs = [0, 1]\n  log({branched})\n"),
        ),
    ];
    for (name, function, main) in cases {
        // The best of three runs by CPU time, user plus system, of `lsc
        // check` and what it reaps (tests/cpu_limit, `run_timed`): the tests
        // beside it slow it far more by the clock than by its CPU time, which
        // they stretch too (shared hyperthreads, cache and memory, as the
        // closures test above says), but the ratio arm absorbs that, since
        // both sides of it stretch together. By the clock this failed at a
        // load of up to 989 on 192 cores (main's run at de00a0c9: 1.04 s
        // beside the function, 0.16 s without it).
        let time = |source: &str, label: &str| {
            let dir = workspace(&format!("linear-{name}-{label}"), &[("main.lsc", source)]);
            (0..3)
                .map(|_| {
                    let mut command = Command::new(lsc_test_compiler::path());
                    command.current_dir(&dir).args(["check", "main.lsc"]).env("LSC_CHILD_WAIT", "on");
                    let started = Instant::now();
                    let (output, took) = cpu_limit::run_timed(&mut command, Duration::from_secs(120))
                        .unwrap_or_else(|e| panic!("{name} {label}: {e}"));
                    let wall = started.elapsed();
                    assert!(output.status.success(), "{name} {label}:\n{}", text(&output.stderr));
                    assert_cpu_counted(name, label, took, wall);
                    took
                })
                .min()
                .unwrap()
        };
        let without = time(&main, "without");
        let with = time(&format!("{function}\n{main}"), "with");
        assert!(
            with < Duration::from_secs(1) || with < without * 6,
            "{name}: `lsc check` took {with:?} beside the function, {without:?} without it"
        );
    }
}

/// A folder of two files whose item takes a built-in name. The fix links
/// the folder before it renames anything (src/fix_loops.rs,
/// `linked_renamed`), which renames the item once already: its place is
/// the same file's line both times, so the count is one place.
#[test]
fn a_folder_s_rename_counts_one_place() {
    let a = "fn main[log](): log(within(2).text())\n";
    let b = "fn within(n: int) -> int: n.add(1, saturate)\n";
    let dir = workspace("folder-place", &[("app/a.lsc", a), ("app/b.lsc", b)]);
    let output = lsc(&dir, &["fix", "app"]);
    let said = text(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("lsc fix: builtin-names at 1 place: "), "{said}");
    assert!(read(&dir, "app/b.lsc").starts_with("fn myWithin(n: int)"), "{said}");
    assert!(read(&dir, "app/a.lsc").contains("myWithin(2)"), "{said}");
}

/// A package whose root needs a capability repair, beside a module the
/// root does not import that calls an engine function of lsc's own crypto
/// module, as compiler/lsc/carried/crypto.lsc does, and declares a name
/// that takes a built-in name. `lsc fix` renames such a name by linking
/// the module with no package.lsc's rules, and that link fails there
/// (`crypto.engineX25519` is not defined). Before, that one failure ended
/// the whole fix with "lsc does not support ... yet" and wrote nothing,
/// though `lsc check` said "`lsc fix app` repairs this error" (in
/// a survey, Nov 23: a capability refactor of
/// compiler/lsc, 100 errors, was one such `lsc fix` run). Now it leaves
/// that module as it is, says why and what to do, and makes the root's
/// repair.
#[test]
fn a_failed_rename_link_leaves_its_module_and_the_rest_is_fixed() {
    // compiler/lsc/carried/crypto.lsc's call, inline, so the case holds
    // whatever that file becomes.
    let crypto =
        "pub fn shared(scalar: Bytes, u: Bytes) -> Bytes | null:\n  crypto.engineX25519(scalar, u)\n";
    let main = "fn stamp() -> int:\n  clock.monoMs()\n\nfn main[log, clock]():\n  log(stamp())\n";
    let extra = "fn within(n: int) -> bool:\n  n < 1\n";
    let dir = workspace(
        "rename-link-left",
        &[
            (
                "app/package.lsc",
                "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  capabilities: [clock, log]\n)\n",
            ),
            ("app/main.lsc", main),
            ("app/carried/crypto.lsc", crypto),
            ("app/carried/extra.lsc", extra),
        ],
    );
    let check = lsc(&dir, &["check", "app"]);
    assert!(text(&check.stderr).contains("`lsc fix app` repairs this error"), "{}", text(&check.stderr));
    // `--check` still exits 3 where it would make an edit, with the left
    // line among its summary's lines, and writes nothing.
    let checked = lsc(&dir, &["fix", "--check", "app"]);
    let would = text(&checked.stderr);
    assert_eq!(checked.status.code(), Some(3), "{would}");
    assert!(would.contains("lsc fix: left `app/carried` as it is:"), "{would}");
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main);
    let fixed = lsc(&dir, &["fix", "app"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert!(!err.contains("does not support"), "{err}");
    assert!(
        err.contains("lsc fix: left `app/carried` as it is: its rename links it without the package.lsc's rules, and that link fails (")
            && err.contains("`crypto.engineX25519` is not defined")
            && err.contains("If `lsc check` then reports an error in it, fix that by hand"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(),
        "fn stamp[clock]() -> int:\n  clock.monoMs()\n\nfn main[log, clock]():\n  log(stamp())\n",
        "{err}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("app/carried/extra.lsc")).unwrap(), extra);
    assert_eq!(std::fs::read_to_string(dir.join("app/carried/crypto.lsc")).unwrap(), crypto);
}

/// A second run after lsc wrote a module's use of a `path` dependency's
/// renamed item and named the dependency's file, not written: the module,
/// which the root does not reach and `lsc check` does not link, fails its
/// renaming link (`demo/dep` has no item `MyWatch`). That once ended the
/// whole fix, as lsc's own did; now the module is left, said once with
/// what to do, and nothing else changes. A failed rename link of the
/// program the root reaches still stands aside, as before
/// (compiler_lsc_fix.rs, `rename-skip-retry-modules`).
#[test]
fn an_unreached_module_whose_rename_link_fails_is_left() {
    let extra = "import dep\n\npub fn count(w: dep.MyWatch) -> int: w.n\n";
    let dep = "pub struct Watch:\n  n: int\n\npub fn make() -> Watch: Watch(n: 1)\n";
    let dir = workspace(
        "rename-link-left-dep",
        &[
            (
                "app/package.lsc",
                "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"dep\", path: \"../dep\")])\n",
            ),
            ("app/main.lsc", "fn main[log](): log(\"hi\")\n"),
            ("app/extra/extra.lsc", extra),
            ("dep/package.lsc", "Package(name: \"demo/dep\", version: \"0.1.0\")\n"),
            ("dep/dep.lsc", dep),
        ],
    );
    let fixed = lsc(&dir, &["fix", "app"]);
    let err = text(&fixed.stderr);
    assert!(fixed.status.success(), "{err}");
    assert!(
        err.contains("lsc fix: left `app/extra` as it is: its rename links it without the package.lsc's rules, and that link fails (")
            && err.contains("module `demo/dep` has no item `MyWatch`"),
        "{err}"
    );
    assert_eq!(err.matches("lsc fix: left").count(), 1, "{err}");
    assert_eq!(std::fs::read_to_string(dir.join("app/extra/extra.lsc")).unwrap(), extra);
    assert_eq!(std::fs::read_to_string(dir.join("dep/dep.lsc")).unwrap(), dep);
}

/// An accessor whose chain ends in a built-in method that the module also
/// names, `.name.trim()` beside its own `fn trim(n: int)`, calls the
/// built-in, natively and on node: the linker names the call
/// `words::trim`, the checker records it as String's `trim` by the written
/// closure's node, and lowering writes the accessor's closure before it
/// names the call back (typer_spreads.lsc, `wireRestLists`; node_build.lsc).
#[test]
fn an_accessor_ending_in_a_built_in_method_a_module_names_calls_the_built_in() {
    runs_on_both(
        "accessor-builtin-named",
        &[
            ("main.lsc", "import words\n\nfn main[log]():\n  print(words.clean().get(0) ?: \"none\")\n"),
            (
                "words/words.lsc",
                "fn trim(n: int) -> int:\n  n\n\nstruct User:\n  name: str\n\npub fn clean() -> List<str>:\n  [User(name: \" a \")].map(.name.trim())\n",
            ),
        ],
        "a\n",
    );
}

/// A module of the program's own whose item still takes a built-in name,
/// where another of its modules already calls it by the new name: the
/// fix's renaming link stops at that new name and the fix stands aside, so
/// the help says the rename waits, and `lsc fix` writes nothing
/// (compiler/lsc/modules.lsc, `renameWaits`).
#[test]
fn an_own_module_s_rename_that_stops_at_its_new_name_waits() {
    let main = "import core\n\nfn main():\n  print(core.myWithin(1))\n";
    let core = "pub fn within(n: int) -> int:\n  n\n";
    let dir = workspace("own-module-new-name", &[("main.lsc", main), ("core/core.lsc", core)]);
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(!check.status.success(), "{said}");
    assert!(
        said.contains(
            "once the errors `lsc fix` does not repair are fixed, `lsc fix` renames yours to `myWithin`"
        ),
        "{said}"
    );
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let fix_said = format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        fixed.status.code(),
        text(&fixed.stdout),
        text(&fixed.stderr)
    );
    assert!(fix_said.contains("cannot rename here yet"), "lsc fix main.lsc said:\n{fix_said}");
    assert_eq!(read(&dir, "core/core.lsc"), core, "lsc fix main.lsc said:\n{fix_said}");
    assert_eq!(read(&dir, "main.lsc"), main, "lsc fix main.lsc said:\n{fix_said}");
}

/// The bare-name trial of a program that imports one of lsc's own
/// libraries asks no edit in that library, as the first check does
/// (fix_sources.lsc, `fxBareTrial`; typer_errors.lsc, `fixWrites`):
/// a bare `TimedOutError` that checks only as the module's
/// renamed item is written as `MyTimedOutError`, and no library function
/// is set aside or rewritten in memory.
#[test]
fn a_bare_name_trial_asks_no_edit_in_lscs_own_libraries() {
    let lib = "struct MyTimedOutError:\n  after: int\n";
    let a = "import lsc/jobs\n\nfn main():\n  t = TimedOutError(after: 3)\n  print(t.after)\n";
    let dir = workspace("bare-jobs", &[("lib/run.lsc", lib), ("tests/a.lsc", a)]);
    let output = lsc(&dir, &["fix", "lib", "tests/a.lsc"]);
    let said = text(&output.stderr);
    assert!(!said.contains("would rewrite in memory"), "{said}");
    assert!(output.status.success(), "{said}");
    assert!(said.contains("lsc fix wrote `TimedOutError` as `MyTimedOutError`"), "{said}");
    assert_eq!(read(&dir, "tests/a.lsc"), a.replace("TimedOutError", "MyTimedOutError"));
}

//! A survey of Nov 21 2026: keywords and built-in method
//! names used as names. `lsc fix`'s `keyword-names` rule (compiler/lsc2/
//! fix_keywords.lsc) renames a keyword used as a binding's, a parameter's
//! or a loop variable's name, with its uses in its function; and a call of
//! a module's own function named like a built-in method takes its own
//! labels, while a built-in's mistyped label names the built-in's
//! (parser.lsc, `mayBeOwnLabels` and `builtinTableHelp`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `files`, each a path and its text.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("keyword-names")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, body) in files {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, body).unwrap();
    }
    dir
}

/// What the program in `dir`'s main.lsc writes to standard output.
fn ran(dir: &Path) -> String {
    let exe = dir.join("main");
    let build = lsc(dir, &["build", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "run: {}", text(&out.stderr));
    text(&out.stdout)
}

const BEFORE: &str = "struct Job:
  task: str
  error: str

fn describe(service: str, task: Job) -> str:
  service + \": \" + task.task + \" \" + task.error

fn main[log]():
  error = Job(task: \"build\", error: \"none\")
  for type in [\"a\", \"b\"]:
    _ <= log.out(type)
  _ <= log.out(describe(\"ci\", error))
";

const AFTER: &str = "struct Job:
  task: str
  error: str

fn describe(server: str, job: Job) -> str:
  server + \": \" + job.task + \" \" + job.error

fn main[log]():
  failure = Job(task: \"build\", error: \"none\")
  for kind in [\"a\", \"b\"]:
    _ <= log.out(kind)
  _ <= log.out(describe(\"ci\", failure))
";

/// Keywords as a parameter, a binding and a loop variable: the parse
/// error's help names `lsc fix`, which renames each with its uses and
/// leaves the struct's fields, their reads and the literal's labels, which
/// may take a keyword; the program then runs.
#[test]
fn lsc_fix_renames_keywords_used_as_names() {
    let dir = workspace("rename", &[("main.lsc", BEFORE)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(!check.status.success(), "checks:\n{}", text(&check.stderr));
    let said = text(&check.stderr);
    assert!(said.contains("`service` is a keyword, not a name: rename it, as in `server`"), "{said}");
    assert!(
        said.contains("`lsc fix <file>` makes this edit, with every use of it in its function"),
        "{said}"
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("keyword-names"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), AFTER);
    assert_eq!(ran(&dir), "a\nb\nci: build none\n");
}

/// Where the file already writes the suggested name, the keyword takes
/// `my` and its own name, so no binding is taken twice.
#[test]
fn lsc_fix_picks_a_name_the_file_does_not_write() {
    let source = "fn count(job: int, task: int) -> int:\n  job.add(task, saturate)\n\nfn main[log]():\n  _ <= log.out(count(1, 2).text())\n";
    let dir = workspace("taken", &[("main.lsc", source)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        source.replace("task: int", "myTask: int").replace("add(task,", "add(myTask,")
    );
    assert_eq!(ran(&dir), "3\n");
}

/// A module's own function named like a built-in method, called with its
/// own labels: `kg.open(dir, floor: 1)` and `ledger.lock(path, w,
/// wait_ms: 0)` (Nov 23 2026). The parser reads the
/// call again as one that may be the program's own, and the typer matches
/// the labels to the function's parameters; a mistyped one gets the
/// function's own "did you mean".
#[test]
fn a_modules_own_function_named_like_a_built_in_method_takes_its_labels() {
    let dir = workspace(
        "own",
        &[
            (
                "kg/kg.lsc",
                "pub fn open(dir: str, floor: int = 0) -> int:\n  dir.length().add(floor, saturate)\n",
            ),
            (
                "ledger/ledger.lsc",
                "pub fn lock(path: str, w: int, wait_ms: int) -> int:\n  path.length().add(w, saturate).add(wait_ms, saturate)\n",
            ),
            (
                "main.lsc",
                "import kg\nimport ledger\n\nfn main[log]():\n  _ <= log.out(kg.open(\"x\", floor: 1).text())\n  _ <= log.out(ledger.lock(\"ab\", 1, wait_ms: 2).text())\n",
            ),
        ],
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "checks:\n{}", text(&check.stderr));
    assert_eq!(ran(&dir), "2\n5\n");
    // A label the built-in table has, in another place: `shared:` is the
    // built-in `lock`'s third argument, and the module's own `lock` takes
    // it second; `timeout_ms:`, a wait's first, as a module's `wait`'s second.
    let dir = workspace(
        "own-placed",
        &[
            (
                "ledger/ledger.lsc",
                "pub fn lock(path: str, shared: bool) -> int:\n  if shared: path.length() else: 0\n\npub fn wait(id: int, timeout_ms: int) -> int:\n  id.add(timeout_ms, saturate)\n",
            ),
            (
                "main.lsc",
                "import ledger\n\nfn main[log]():\n  _ <= log.out(ledger.lock(\"ab\", shared: true).text())\n  _ <= log.out(ledger.wait(1, timeout_ms: 5).text())\n",
            ),
        ],
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "checks:\n{}", text(&check.stderr));
    assert_eq!(ran(&dir), "2\n6\n");
    // One argument per line, no commas: the places count by line.
    let dir = workspace(
        "own-lines",
        &[
            (
                "ledger/ledger.lsc",
                "pub fn lock(path: str, shared: bool) -> int:\n  if shared: path.length() else: 0\n",
            ),
            (
                "main.lsc",
                "import ledger\n\nfn main[log]():\n  n = ledger.lock(\n    \"abc\"\n    shared: true\n  )\n  _ <= log.out(n.text())\n",
            ),
        ],
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "checks:\n{}", text(&check.stderr));
    assert_eq!(ran(&dir), "3\n");
    // The formatter's layout of a module's own `wait`, whose label the
    // built-in table has first: written one a line, and as `lsc fmt
    // --write` lays out a call over 100 columns.
    let long = "fn main[log]():\n  n = ledger.wait(1, timeout_ms: 5)\n  m = ledger.wait(ledger.wait(ledger.wait(ledger.wait(1, timeout_ms: 2), timeout_ms: 3), timeout_ms: 4), timeout_ms: 5)\n  _ <= log.out(n.add(m, saturate).text())\n";
    let dir = workspace(
        "own-wait-lines",
        &[
            (
                "ledger/ledger.lsc",
                "pub fn wait(id: int, timeout_ms: int) -> int:\n  id.add(timeout_ms, saturate)\n",
            ),
            (
                "main.lsc",
                &format!("import ledger\n\n{long}").replace(
                    "  n = ledger.wait(1, timeout_ms: 5)\n",
                    "  n = ledger.wait(\n    1\n    timeout_ms: 5\n  )\n",
                ),
            ),
        ],
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "checks:\n{}", text(&check.stderr));
    let fmt = lsc(&dir, &["fmt", "--write", "main.lsc"]);
    assert!(fmt.status.success(), "fmt: {}{}", text(&fmt.stdout), text(&fmt.stderr));
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(
        check.status.success(),
        "checks after fmt:\n{}\n{}",
        text(&check.stderr),
        std::fs::read_to_string(dir.join("main.lsc")).unwrap()
    );
    assert_eq!(ran(&dir), "21\n");
    let dir = workspace(
        "own-typo",
        &[
            (
                "ledger/ledger.lsc",
                "pub fn lock(path: str, w: int, wait_ms: int) -> int:\n  path.length().add(w, saturate).add(wait_ms, saturate)\n",
            ),
            (
                "main.lsc",
                "import ledger\n\nfn main[log]():\n  _ <= log.out(ledger.lock(\"ab\", 1, wiat_ms: 2).text())\n",
            ),
        ],
    );
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(said.contains("unexpected argument label `wiat_ms`"), "{said}");
    assert!(said.contains("did you mean `wait_ms:`?"), "{said}");
}

/// Each shape `lsc fix` takes the whole way: a `service` binding that
/// starts its statement, with a use on the next line; a keyword parameter
/// in a header over several lines, with uses in the body; a `<=` wait's
/// binding; and a one-line function whose body names a field with the
/// keyword. Each fixed program runs.
#[test]
fn lsc_fix_renames_each_shape_the_whole_way() {
    let cases: [(&str, &str, &str, &str); 7] = [
        (
            "statement",
            "fn main[log]():\n  service = \"a\"\n  _ <= log.out(service + \"!\")\n",
            "fn main[log]():\n  server = \"a\"\n  _ <= log.out(server + \"!\")\n",
            "a!\n",
        ),
        (
            "header",
            "fn describe(\n  task: str,\n  n: int,\n) -> str:\n  task + n.text()\n\nfn main[log]():\n  _ <= log.out(describe(\"t\", 1))\n",
            "fn describe(\n  job: str,\n  n: int,\n) -> str:\n  job + n.text()\n\nfn main[log]():\n  _ <= log.out(describe(\"t\", 1))\n",
            "t1\n",
        ),
        (
            "wait-bind",
            "fn pick[clock]() -> int:\n  await clock.sleepMs(0)\n  1\n\nfn main[clock, log]():\n  task <= pick()\n  _ <= log.out(task.text())\n",
            "fn pick[clock]() -> int:\n  await clock.sleepMs(0)\n  1\n\nfn main[clock, log]():\n  job <= pick()\n  _ <= log.out(job.text())\n",
            "1\n",
        ),
        (
            "one-line",
            "struct Job:\n  task: int\n\nfn mk(task: int) -> Job: Job(task: task)\n\nfn main[log]():\n  _ <= log.out(mk(3).task.text())\n",
            "struct Job:\n  task: int\n\nfn mk(job: int) -> Job: Job(task: job)\n\nfn main[log]():\n  _ <= log.out(mk(3).task.text())\n",
            "3\n",
        ),
        // A header with a capability list, with type parameters, and with
        // both: each `(` follows `fn name` across them.
        (
            "header-capabilities",
            "fn show[log](task: int):\n  _ <= log.out(task.text())\n\nfn main[log]():\n  await show(2)\n",
            "fn show[log](job: int):\n  _ <= log.out(job.text())\n\nfn main[log]():\n  await show(2)\n",
            "2\n",
        ),
        (
            "header-type-parameters",
            "fn same<T>(task: T) -> T: task\n\nfn main[log]():\n  _ <= log.out(same(4).text())\n",
            "fn same<T>(job: T) -> T: job\n\nfn main[log]():\n  _ <= log.out(same(4).text())\n",
            "4\n",
        ),
        (
            "header-both",
            "fn tell<T: Equal>[log](task: T, n: int):\n  _ <= log.out(n.text())\n\nfn main[log]():\n  await tell(1, 5)\n",
            "fn tell<T: Equal>[log](job: T, n: int):\n  _ <= log.out(n.text())\n\nfn main[log]():\n  await tell(1, 5)\n",
            "5\n",
        ),
    ];
    for (name, before, after, output) in cases {
        let dir = workspace(name, &[("main.lsc", before)]);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}");
        assert_eq!(ran(&dir), output, "{name}");
    }
}

/// A mistyped label on a built-in value's method in the table is told the
/// built-in's labels; a built-in namespace's call keeps its own help.
#[test]
fn a_mistyped_label_on_a_built_in_value_names_its_labels() {
    let dir = workspace(
        "typo",
        &[(
            "main.lsc",
            "fn main[log]():\n  xs = [1, 2]\n  ys = xs.parallelMap(x => x, limits: 2)\n  _ <= log.out(ys.length().text())\n",
        )],
    );
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(said.contains("unexpected argument label `limits`"), "{said}");
    assert!(
        said.contains("`xs.parallelMap` is a built-in method here, which takes `limit:`, not `limits:`"),
        "{said}"
    );
    let dir = workspace(
        "namespace",
        &[(
            "main.lsc",
            "fn main[net, log]():\n  c <= net.connect(\"h\", 1, timeout: 1)\n  _ <= log.out(\"x\")\n",
        )],
    );
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(said.contains("unexpected argument label `timeout`"), "{said}");
    assert!(!said.contains("is a built-in method"), "{said}");
}

/// Each built-in value's table method keeps refusing a label it doesn't
/// take, now in the typer, naming its own labels: `lock`, a `DirHandle`'s
/// `open` (the mistyped one of several labels, not the first), a
/// `Channel`'s `receive` and a `Process`' `kill`. A label the table has, in
/// another place, keeps the parser's error, which says where it goes.
#[test]
fn built_in_values_refuse_a_label_they_do_not_take() {
    let cases: [(&str, &str, &[&str]); 5] = [
        (
            "lock",
            "fn main[fs]() -> null | IoError:\n  f <= fs.open(\"/tmp/x\", write: true)!\n  _ = f.lock(0, 0, sharde: true)\n",
            &[
                "unexpected argument label `sharde`",
                "`f.lock` is a built-in method here, which takes `shared:`, not `sharde:`",
            ],
        ),
        (
            "open",
            "fn main[fs]() -> null | IoError:\n  d <= fs.openDir(\"/tmp\", write: true, search: false)!\n  _ = d.open(\"f\", write: true, craete: true)\n",
            &[
                "unexpected argument label `craete`",
                "`d.open` is a built-in method here, which takes `write:`",
                "not `craete:`",
            ],
        ),
        (
            "receive",
            "fn main[log]():\n  ch = Channel<int>(capacity: 1)\n  v <= ch.receive(timeot_ms: 5)\n  _ <= log.out(\"x\")\n",
            &["unexpected argument label `timeot_ms`", "which takes `timeout_ms:`, not `timeot_ms:`"],
        ),
        (
            "kill",
            "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/true\", args: [])!\n  now p.kill(forse: true)\n",
            &["unexpected argument label `forse`", "which takes `force:`, not `forse:`"],
        ),
        (
            "out-of-place",
            "fn main[fs]() -> null | IoError:\n  f <= fs.open(\"/tmp/x\", write: true)!\n  _ = f.lock(0, shared: true)\n",
            &[
                "unexpected argument label `shared`",
                "`f.lock` takes `shared:` as argument 3: write each argument before it first",
            ],
        ),
    ];
    for (name, source, wants) in cases {
        let dir = workspace(name, &[("main.lsc", source)]);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr);
        assert!(!check.status.success(), "{name}: checks");
        for want in wants {
            assert!(said.contains(want), "{name}: {said}");
        }
    }
}

/// A built-in call whose argument goes on over a line that continues it
/// (a leading `?:`, `and` or `.`) still takes its labels in their places:
/// the look-ahead doesn't count such a line as an argument.
#[test]
fn a_built_in_call_with_a_continued_argument_keeps_its_labels() {
    let dir = workspace(
        "continued",
        &[(
            "main.lsc",
            "fn opened[fs](given: str | null) -> null | IoError:\n  d <= fs.openDir(\"/tmp\", write: true, search: false)!\n  f <= d.open(\n    given\n    ?: \"lsc-continued-test\",\n    write: true\n  )!\n  now f.close()\n  null\n\nfn main[fs]():\n  _ <= opened(null)\n",
        )],
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "checks:\n{}", text(&check.stderr));
}

/// A built-in call whose first argument is a block `if`: its `else:` line
/// goes on with the `if`, so the label after it is in its own place.
#[test]
fn a_built_in_call_with_a_block_if_argument_keeps_its_labels() {
    let dir = workspace(
        "block-if",
        &[(
            "main.lsc",
            "fn opened[fs](given: str | null) -> null | IoError:\n  d <= fs.openDir(\"/tmp\", write: true, search: false)!\n  f <= d.open(\n    if given == null:\n      \"lsc-block-if-test\"\n    elif given == \"\":\n      \"lsc-block-if-empty\"\n    else:\n      given\n    write: true\n  )!\n  now f.close()\n  null\n\nfn main[fs]():\n  _ <= opened(null)\n",
        )],
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "checks:\n{}", text(&check.stderr));
}

/// A call of a module's own `lock` with its labels, nested in another call
/// and followed by another such call and a loop: the parse after it
/// is as before, the program runs, and `lsc fmt` leaves the file as it is.
#[test]
fn a_module_call_with_its_own_labels_leaves_the_rest_of_the_block_alone() {
    let main = "import ledger\n\nfn main[log]():\n  _ <= log.out(ledger.lock(\"ab\", 1, wait_ms: 2).text())\n  total = ledger.lock(\"c\", 1, wait_ms: 0)\n  for x in [1, 2]:\n    _ <= log.out(x.add(total, saturate).text())\n";
    let dir = workspace(
        "nested",
        &[
            (
                "ledger/ledger.lsc",
                "pub fn lock(path: str, w: int, wait_ms: int) -> int:\n  path.length().add(w, saturate).add(wait_ms, saturate)\n",
            ),
            ("main.lsc", main),
        ],
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "checks:\n{}", text(&check.stderr));
    assert_eq!(ran(&dir), "5\n3\n4\n");
    let fmt = lsc(&dir, &["fmt", "--check", "main.lsc"]);
    assert!(fmt.status.success(), "fmt --check: {}{}", text(&fmt.stdout), text(&fmt.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main);
}

/// A service's state named `service`, in a service after another one:
/// the walk stops at its own `service` line, so the state and its bare
/// uses in the methods are renamed, and the file then checks.
#[test]
fn lsc_fix_renames_a_service_state_named_service() {
    let before = "service A:\n  let n = 1\n\n  fn get() -> int:\n    n\n\nservice B:\n  let service = false\n\n  fn stop():\n    now service = true\n\n  fn on() -> bool:\n    service\n\nfn main[log]():\n  _ <= log.out(\"x\")\n";
    let after = "service A:\n  let n = 1\n\n  fn get() -> int:\n    n\n\nservice B:\n  let server = false\n\n  fn stop():\n    now server = true\n\n  fn on() -> bool:\n    server\n\nfn main[log]():\n  _ <= log.out(\"x\")\n";
    let dir = workspace("service-state", &[("main.lsc", before)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
}

/// A `service:` label on its own line in a literal is no holder, and a
/// `pub fn` is one: the binding in a nested block and its uses are
/// renamed, and the file then checks.
#[test]
fn lsc_fix_takes_a_declaration_as_the_holder() {
    let before = "struct Cfg:\n  service: str\n\npub fn run(xs: List<str>) -> str:\n  cfg = Cfg(\n    service: \"note\"\n  )\n  let last = cfg.service\n  for x in xs:\n    service = x + \"!\"\n    now last = service\n  last\n\nfn main[log]():\n  _ <= log.out(run([\"a\"]))\n";
    let after = "struct Cfg:\n  service: str\n\npub fn run(xs: List<str>) -> str:\n  cfg = Cfg(\n    service: \"note\"\n  )\n  let last = cfg.service\n  for x in xs:\n    server = x + \"!\"\n    now last = server\n  last\n\nfn main[log]():\n  _ <= log.out(run([\"a\"]))\n";
    let dir = workspace("label", &[("main.lsc", before)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after);
    assert_eq!(ran(&dir), "a!\n");
}

/// A function whose line starts with `gpu` is the holder, not the struct
/// before it: the parameter and its use are renamed, the struct's field
/// and the literal's label stay, and the file then checks. (An annotation
/// on the `fn`'s line, as `@noinline fn`, takes the same path, the lexer's
/// `startsFunction`; outside runtime/ no annotation goes on that line.)
#[test]
fn lsc_fix_takes_a_gpu_function_as_the_holder() {
    let before = "struct Job:\n  task: int\n\ngpu fn run(task: int) -> int:\n  task.add(1, saturate)\n\nfn main[log]():\n  j = Job(task: 1)\n  _ <= log.out(j.task.text())\n";
    let after = "struct Job:\n  task: int\n\ngpu fn run(job: int) -> int:\n  job.add(1, saturate)\n\nfn main[log]():\n  j = Job(task: 1)\n  _ <= log.out(j.task.text())\n";
    let dir = workspace("gpu", &[("main.lsc", before)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
}

/// the tuning arm's bank-teller-sim sample (Nov 23): `service = ...` at a
/// statement's start binds (a keyword that reads as a name there), and the
/// first error is its read, "expected an expression, found `service`". That
/// read is now the keyword error, so `lsc fix`'s `keyword-names` rule
/// renames the binding and each read in its function, and leaves the
/// struct field and the field label `service:` as they are.
#[test]
fn lsc_fix_renames_a_keyword_bound_at_a_statements_start_and_read_later() {
    let source = "struct Customer:\n  name: str\n  service: int\n\nfn main[log]():\n  service = int.parse(\"3\")\n  if service is ParseError:\n    return\n  if service < 1:\n    return\n  c = Customer(name: \"a\", service: service)\n  _ <= log.out(f'${c.service}')\n";
    let dir = workspace("service-read", &[("main.lsc", source)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(said.contains("`service` is a keyword, not a name"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{fixed}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(after.contains("  service: int\n"), "the field changed:\n{after}");
    assert!(after.contains("Customer(name: \"a\", service: server)"), "{after}");
    assert!(
        after.contains("  server = int.parse(\"3\")\n") && after.contains("if server is ParseError:"),
        "{after}"
    );
    assert_eq!(ran(&dir), "3\n");
}

/// A keyword before `catch` or `!` reads a value too: `keyword-names`
/// renames both reads, in one function, in the same pass as the binding.
#[test]
fn lsc_fix_renames_a_keyword_read_before_catch_and_bang() {
    let source = "fn pick() -> int | ParseError:\n  int.parse(\"7\")\n\nfn total() -> int | ParseError:\n  service = pick()\n  a = service catch 0\n  b = service!\n  a.add(b, saturate)\n\nfn main[log]():\n  _ <= log.out(f'${total() catch 0}')\n";
    let dir = workspace("catch-bang", &[("main.lsc", source)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(after.contains("  a = server catch 0\n") && after.contains("  b = server!\n"), "{after}");
    assert!(!after.contains("myService"), "a second pass renamed a read: {after}");
    assert_eq!(ran(&dir), "14\n");
}

/// A keyword as a call's argument label names the callee's parameter:
/// `.input(type: "checkbox")` in a ui block, which the parser refuses as a
/// keyword in a name's place, keeps its text and its error, where
/// `keyword-names` once wrote `kind:` and broke the call (the tuning arm's
/// replay on lsc-a8ae6bb0). A keyword local in the same file still takes
/// a new name.
#[test]
fn lsc_fix_leaves_a_keyword_used_as_a_calls_label() {
    let source = "import lsc/ui\n\nfn v() -> ui.Node<int>:\n  ui.section():\n    .input(type: \"checkbox\", label: \"x\")\n";
    let dir = workspace("label", &[("main.lsc", source)]);
    // Its error promises no edit: the rule leaves a label (the tuning arm's
    // promise count at 43fb15c8, todo-view).
    let check = lsc(&dir, &["check", "main.lsc"]);
    let checked = text(&check.stdout) + &text(&check.stderr);
    assert!(checked.contains("`type` is a keyword, not a name"), "{checked}");
    assert!(!checked.contains("makes this edit"), "{checked}");
    // A keyword local read before a `:` that is no label, as an `if`
    // head, keeps the promise, which the rule keeps.
    let dir = workspace(
        "read-before-colon",
        &[("main.lsc", "fn main[log]():\n  error = false\n  if error:\n    return\n")],
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    let checked = text(&check.stdout) + &text(&check.stderr);
    assert!(checked.contains("is a keyword, not a name"), "{checked}");
    assert!(checked.contains("makes this edit"), "{checked}");
    let dir = workspace("label", &[("main.lsc", source)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!fix.status.success(), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{said}");
    assert!(!said.contains("keyword-names at"), "{said}");
    // A one-line function's body calls with a keyword label: a `fn` earlier on
    // the line does not make the call's list a header. The call keeps its text
    // and its error.
    let one_line = "fn g(t: int) -> int: t\n\nfn f() -> int: g(type: 1)\n\nfn main[log]():\n  _ <= log.out(f().text())\n";
    let dir = workspace("label-one-line", &[("main.lsc", one_line)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!fix.status.success(), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), one_line, "{said}");
    assert!(!said.contains("keyword-names at"), "{said}");
    let dir = workspace(
        "label-and-local",
        &[(
            "main.lsc",
            "fn f(kind: str) -> str: kind\n\nfn main[log]():\n  type = \"a\"\n  _ <= log.out(f(kind: type))\n",
        )],
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn f(kind: str) -> str: kind\n\nfn main[log]():\n  myType = \"a\"\n  _ <= log.out(f(kind: myType))\n",
        "{said}"
    );
    assert_eq!(ran(&dir), "a\n");
}

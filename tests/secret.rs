//! `Secret<T>`: no
//! path writes a secret's value by accident. A canary program holds a
//! marker in secrets at every depth (a struct in a list in a map in a
//! union, and an error that `main` returns) and writes them every way a
//! value is written: `print`, `log.debug`, `debugText`, `${...}`,
//! `.text()`, `json.encode` and `main`'s error report. Natively and on
//! node, neither output may hold the marker, and both must be the same.
//! tests/programs/secret.lsc holds each text form's line, which lsc's
//! compare test holds lsc to, and tests/errors/secret-*.lsc the misuses.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("secret")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What `source` writes, natively: standard output, standard error and the
/// exit status; on node too, when node is on PATH, which must write the
/// same. Neither build may warn: a warning from the hidden module would
/// point into the program's file.
fn run(name: &str, source: &str) -> (String, String, Option<i32>) {
    let dir = workspace(name, source);
    let native = dir.join("main");
    let build = lsc(&dir, &["build", "--dev", "main.lsc", "-o", native.to_str().unwrap()]);
    assert!(build.status.success(), "{name}: native build: {}", text(&build.stderr));
    assert!(!text(&build.stderr).contains("warning"), "{name}: native build warns: {}", text(&build.stderr));
    let out = Command::new(&native).current_dir(&dir).output().unwrap();
    let ran = (text(&out.stdout), text(&out.stderr), out.status.code());
    if node_available() {
        let script = dir.join("main.mjs");
        let build = lsc(
            &dir,
            &["build", "--dev", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        );
        assert!(build.status.success(), "{name}: node build: {}", text(&build.stderr));
        assert!(
            !text(&build.stderr).contains("warning"),
            "{name}: node build warns: {}",
            text(&build.stderr)
        );
        let node = Command::new("node").arg(&script).current_dir(&dir).output().unwrap();
        assert_eq!(text(&node.stdout), ran.0, "{name}: node's standard output");
        assert_eq!(text(&node.stderr), ran.1, "{name}: node's standard error");
        assert_eq!(node.status.code(), ran.2, "{name}: node's exit status");
    }
    ran
}

/// The marker every secret of the canary holds, in a few forms.
const MARKER: &str = "CANARY-7f3a";

const CANARY: &str = r#"import lsc/json

struct Card:
  holder: str
  number: Secret<str>

struct Wallet:
  cards: List<Card>
  pins: Map<str, Secret<int>>
  backup: Secret<Bytes> | null

type Held = Wallet | str

error struct Refused:
  message: str
  token: Secret<str>
  wallet: Wallet

fn shown<T: Text>(value: T) -> str:
  f'${value}'

fn main[log]() -> null | Refused | json.JsonError:
  number = Secret("CANARY-7f3a")
  code: Secret<int> = Secret(731731)
  card = Card(holder: "ada", number: number)
  wallet = Wallet(
    cards: [card, card]
    pins: Map([("CANARY-key", code)])
    backup: Secret("CANARY-7f3a".bytes())
  )
  held: Held = wallet
  shelf = Map([("a", [held])])
  print(number)
  print(card)
  print(shelf)
  log.debug(shelf)
  log(debugText(held))
  if pin := wallet.pins.get("CANARY-key"): log(f'number ${number} pin ${pin}')
  log(number.text() + " " + shown(number))
  log(json.encode<Wallet>(wallet))
  log(json.encode<Card>(card))
  Refused(message: "declined", token: number, wallet: wallet)
"#;

/// Every way a value is written leaves the secrets out, at every depth, on
/// both targets.
#[test]
fn no_text_form_shows_a_secret() {
    let (stdout, stderr, status) = run("canary", CANARY);
    assert_eq!(status, Some(1), "{stdout}{stderr}");
    for (what, out) in [("standard output", &stdout), ("standard error", &stderr)] {
        assert!(!out.contains(MARKER), "{what} shows a secret:\n{out}");
        assert!(!out.contains("731731"), "{what} shows a secret pin:\n{out}");
        // Base64 and hex of the marker's bytes, as `Bytes` would show.
        assert!(!out.contains("Q0FOQVJZ"), "{what} shows a secret's base64:\n{out}");
        assert!(!out.contains("43414e415259"), "{what} shows a secret's hex:\n{out}");
    }
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        [
            "(secret)",
            "Card(holder: \"ada\", number: (secret))",
            "{\"a\": [Wallet(cards: [Card(holder: \"ada\", number: (secret)), Card(holder: \"ada\", number: (secret))], pins: {\"CANARY-key\": (secret)}, backup: (secret))]}",
            "Wallet(cards: [Card(holder: \"ada\", number: (secret)), Card(holder: \"ada\", number: (secret))], pins: {\"CANARY-key\": (secret)}, backup: (secret))",
            "number (secret) pin (secret)",
            "(secret) (secret)",
            "{\"cards\":[{\"holder\":\"ada\"},{\"holder\":\"ada\"}]}",
            "{\"holder\":\"ada\"}",
        ],
        "{stdout}"
    );
    assert!(
        stderr.starts_with("{\"a\": [Wallet(cards: [Card(holder: \"ada\", number: (secret))"),
        "{stderr}"
    );
    assert!(stderr.contains("Refused: declined\n  token: (secret)\n  wallet: Wallet("), "{stderr}");
}

/// `Secret` is a built-in name (by design): a program's own `Secret`,
/// as an app's `extensions.Secret`, is an error, and `lsc fix` renames
/// it `MySecret`, after which its fields read and print as any struct's.
#[test]
fn a_programs_own_secret_is_renamed_by_lsc_fix() {
    let source = "struct Secret:\n  reference: str\n  value: str\n\n\
                  fn main[log]():\n  \
                  s = Secret(reference: \"token\", value: \"literal\")\n  \
                  log(s.value)\n  \
                  print(s)\n";
    let dir = workspace("own", source);
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(!check.status.success(), "{}", text(&check.stdout));
    assert!(
        text(&check.stderr).contains("`Secret` is a built-in name, so your `struct Secret` cannot take it"),
        "{}",
        text(&check.stderr)
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(fixed, source.replace("Secret", "MySecret"));
    let (stdout, stderr, status) = run("own-fixed", &fixed);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(stdout, "literal\nMySecret(reference: \"token\", value: \"literal\")\n");
}

/// The hidden module's two halves are formatted as `lsc fmt` writes them,
/// so that each reads the same as a lone file.
#[test]
fn the_secret_module_is_formatted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for half in ["compiler/lsc/carried/secret.lsc", "compiler/lsc/carried/secret_write.lsc"] {
        let out = lsc(root, &["fmt", "--check", half]);
        assert!(out.status.success(), "{half}: {}{}", text(&out.stdout), text(&out.stderr));
    }
}

/// `stdio.output.writeSecret(s)` writes a `Secret<Bytes>`'s bytes to
/// standard output on purpose, as `stdio.output.write` writes bytes; the
/// same on node. With scrub-on-write on, it goes through the scan's
/// permit, so a registered value is written, not refused
/// (tests/secret_scan.rs, the switch-on canaries). A line that holds a
/// secret is one `Secret`, built with `${x.reveal()}` inside `Secret(...)`.
/// `log.outSecret`, which wrote a `Secret<str>` and a line feed, is gone
/// since step B of the infallible-log-writes design.
#[test]
fn write_secret_writes_the_value_on_purpose() {
    let source = "fn main[stdio]():\n  \
                  key = Secret(\"made-up-value\")\n  \
                  _ <= stdio.output.writeSecret(Secret((key.reveal() + \"\\n\").bytes()))\n  \
                  _ <= stdio.output.writeSecret(Secret(f'password=${key.reveal()}\\n'.bytes()))\n  \
                  raw: Secret<Bytes> = Secret(\"raw bytes\\n\".bytes())\n  \
                  _ <= stdio.output.writeSecret(raw)\n";
    let (stdout, stderr, status) = run("write-secret", source);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(stdout, "made-up-value\npassword=made-up-value\nraw bytes\n");
    assert_eq!(stderr, "");
}

/// `writeSecret` takes a `Secret<Bytes>`: a secret of another kind is a
/// compile error. It is standard output's alone: `stdio.error` has none,
/// since no secret goes to standard error on purpose. `log.outSecret` is
/// an error that names `writeSecret`.
#[test]
fn write_secret_takes_only_secret_bytes() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "string",
            "fn main[stdio]():\n  _ <= stdio.output.writeSecret(Secret(\"s\"))\n",
            "expected `Secret<Bytes>`, found `Secret<str in 1..1>`",
        ),
        (
            "stderr",
            "fn main[stdio]():\n  _ <= stdio.error.writeSecret(Secret(\"s\".bytes()))\n",
            "unknown method `writeSecret` for `Stream`",
        ),
        (
            "out-secret-gone",
            "fn main[log]():\n  _ <= log.outSecret(Secret(\"s\"))\n",
            "`log.outSecret` is gone: write the secret's bytes with `_ <= stdio.output.writeSecret(...)`, which takes a `Secret<Bytes>`",
        ),
    ];
    for (name, source, error) in cases {
        let dir = workspace(&format!("write-secret-{name}"), source);
        let check = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
        assert!(!check.status.success(), "{name}: checks:\n{}", text(&check.stderr));
        assert!(text(&check.stderr).contains(error), "{name}: {}", text(&check.stderr));
    }
}

/// The call waits, as the write in it does, and needs `stdio.output`. Its
/// errors name the call as written, not the hidden `secret` module's
/// function behind it.
#[test]
fn write_secret_waits_and_needs_its_capability() {
    // Each case: the program, its error, and the program as the error
    // says to write it, which checks and writes the secret.
    let cases: [(&str, &str, &str, &str, &str); 2] = [
        (
            "write-wait",
            "fn main[stdio]():\n  key = Secret(\"made-up\\n\".bytes())\n  wrote = stdio.output.writeSecret(key)\n",
            "`stdio.output.writeSecret` waits for I/O; write `x <= stdio.output.writeSecret(...)`",
            "fn main[stdio]():\n  key = Secret(\"made-up\\n\".bytes())\n  wrote <= stdio.output.writeSecret(key)\n",
            "made-up\n",
        ),
        (
            "write-capability",
            "fn main():\n  key = Secret(\"made-up\\n\".bytes())\n  _ <= stdio.output.writeSecret(key)\n",
            "`stdio.output.writeSecret` needs `stdio.output`; `main` does not hold it\n  help: list it in `main`'s declaration: `fn main[stdio.output]():`",
            "fn main[stdio.output]():\n  key = Secret(\"made-up\\n\".bytes())\n  _ <= stdio.output.writeSecret(key)\n",
            "made-up\n",
        ),
    ];
    for (name, source, error, repaired, written) in cases {
        let dir = workspace(&format!("secret-write-{name}"), source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        assert!(!check.status.success(), "{name}: checks:\n{}", text(&check.stderr));
        assert!(text(&check.stderr).contains(error), "{name}: {}", text(&check.stderr));
        assert!(!text(&check.stderr).contains("lsc-builtin"), "{name}: {}", text(&check.stderr));
        let (stdout, stderr, status) = run(&format!("secret-write-{name}-repaired"), repaired);
        assert_eq!(status, Some(0), "{name}: {stderr}");
        assert_eq!(stdout, written, "{name}");
    }
}

/// A local or a parameter named `log` or `stdio` hides the capability, so
/// its own `outSecret` or `writeSecret` method is the one called, not the
/// hidden `secret` module's (modules.lsc, the `isLocal` test).
#[test]
fn a_local_named_log_or_stdio_keeps_its_own_secret_methods() {
    let source = "struct Own:\n  tag: str\n\n  \
                  fn outSecret(self, s: Secret<str>) -> str:\n    \
                  f'${self.tag} ${s}'\n\n\
                  struct Out:\n  tag: str\n\n  \
                  fn writeSecret(self, s: Secret<Bytes>) -> str:\n    \
                  f'${self.tag} ${s}'\n\n\
                  struct Io:\n  output: Out\n\n\
                  fn localLog() -> str:\n  \
                  log = Own(tag: \"a local log\")\n  \
                  log.outSecret(Secret(\"made-up-value\"))\n\n\
                  fn paramLog(log: Own) -> str:\n  \
                  log.outSecret(Secret(\"made-up-value\"))\n\n\
                  fn localStdio() -> str:\n  \
                  stdio = Io(output: Out(tag: \"a local stdio\"))\n  \
                  stdio.output.writeSecret(Secret(\"made-up\".bytes()))\n\n\
                  fn paramStdio(stdio: Io) -> str:\n  \
                  stdio.output.writeSecret(Secret(\"made-up\".bytes()))\n\n\
                  fn main[log]():\n  \
                  log(localLog())\n  \
                  log(paramLog(Own(tag: \"a parameter log\")))\n  \
                  log(localStdio())\n  \
                  log(paramStdio(Io(output: Out(tag: \"a parameter stdio\"))))\n";
    let (stdout, stderr, status) = run("own-secret-methods", source);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(
        stdout,
        "a local log (secret)\na parameter log (secret)\na local stdio (secret)\na parameter stdio (secret)\n"
    );
    assert_eq!(stderr, "");
}

/// In a
/// program of modules, which builds through link.lsc's
/// `linkLoadedReusing`, one module's own `stdio` does not drop the hidden
/// `secret` module's second half, compiler/lsc/carried/secret_write.lsc,
/// while another module calls the built-in `stdio.output.writeSecret`: the
/// program builds and writes the value natively, and its wasm32 build meets
/// that half's StackCheck refusal, so the half is there.
/// tests/programs/secret-shadowed-stdio-modules.lsc is the other side: no
/// built-in call, no half, and a wasm32 build.
#[test]
fn a_program_of_modules_keeps_secret_write_for_another_modules_call() {
    let main = "import shout\n\n\
                struct Out:\n  tag: str\n\n  \
                fn writeSecret(self, s: Secret<Bytes>) -> str:\n    \
                f'${self.tag} ${s}'\n\n\
                struct Io:\n  output: Out\n\n\
                fn localStdio() -> str:\n  \
                stdio = Io(output: Out(tag: \"a local stdio\"))\n  \
                stdio.output.writeSecret(Secret(\"made-up\".bytes()))\n\n\
                fn main[log, stdio]():\n  \
                log(localStdio())\n  \
                _ <= shout.say[stdio]()\n";
    let dir = workspace("modules-mixed", main);
    std::fs::create_dir_all(dir.join("shout")).unwrap();
    std::fs::write(
        dir.join("shout").join("shout.lsc"),
        "pub fn say[stdio]() -> null | IoError:\n  \
         wrote <= stdio.output.writeSecret(Secret(\"made-up-value\\n\".bytes()))\n  \
         wrote\n",
    )
    .unwrap();
    let native = dir.join("main");
    let build = lsc(&dir, &["build", "--dev", "main.lsc", "-o", native.to_str().unwrap()]);
    assert!(build.status.success(), "native build: {}", text(&build.stderr));
    let out = Command::new(&native).current_dir(&dir).output().unwrap();
    assert_eq!(text(&out.stdout), "a local stdio (secret)\nmade-up-value\n", "{}", text(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let wasm = dir.join("main.wasm");
    let build =
        lsc(&dir, &["build", "--dev", "--target", "wasm32", "main.lsc", "-o", wasm.to_str().unwrap()]);
    assert!(
        !build.status.success(),
        "the wasm32 build passed: wasm32 no longer refuses the half's Stream write, so this build no longer shows that the half was linked"
    );
    assert!(text(&build.stderr).contains("StackCheck"), "{}", text(&build.stderr));
}

/// A revealed secret passed straight to a log line, in any shape of the
/// call (a trailing `,`, parentheses around the argument, which make no
/// node, or the call's own capability list), or to the error line or a
/// raw write, keeps its error, whose help says what to write: `lsc fix`
/// fails and leaves the file as it was. Its `reveal-out-secret` rule, which
/// wrote `log.outSecret(x)`, is retired with `log.outSecret`; the help
/// names `stdio.output.writeSecret`, and an f-string or a raw write may
/// mean the value to show as `(secret)`. (`print` is refused before this in
/// the prod build that `lsc fix` checks; tests/help/secret-reveal-print.lsc
/// holds its error.)
#[test]
fn lsc_fix_leaves_each_revealed_write() {
    let help = "`_ <= stdio.output.writeSecret(Secret((key.reveal() + \"\\n\").bytes()))`";
    let cases: [(&str, &str, &str); 7] = [
        ("log", "fn main[log]():\n  key = Secret(\"made-up-value\")\n  log(key.reveal())\n", help),
        (
            "comma",
            "fn main[log]():\n  key = Secret(\"made-up-value\")\n  log(key.reveal(),)\n",
            "is given `key.reveal()`",
        ),
        (
            "parens",
            "fn main[log]():\n  key = Secret(\"made-up-value\")\n  log((key.reveal()))\n",
            "is given `key.reveal()`",
        ),
        (
            "int",
            "fn main[log]():\n  pin: Secret<int in 0..9999> = Secret(7)\n  log(pin.reveal())\n",
            "is given `pin.reveal()`",
        ),
        (
            "error",
            "fn main[log]():\n  key = Secret(\"v\")\n  log.error(key.reveal())\n",
            "`log.error` is given",
        ),
        (
            "f-string",
            "fn main[log]():\n  key = Secret(\"v\")\n  log(f'k=${key.reveal()}')\n",
            "an f-string that holds `key.reveal()`",
        ),
        (
            "raw",
            "fn main[stdio]():\n  key = Secret(\"v\".bytes())\n  _ <= stdio.output.write(key.reveal())\n",
            "`stdio.output.write` is given",
        ),
    ];
    for (name, source, error) in cases {
        let dir = workspace(&format!("fix-left-{name}"), source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fix.status.success(), "{name}: `lsc fix` succeeded:\n{}", text(&fix.stderr));
        assert!(text(&fix.stderr).contains(error), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
    }
}

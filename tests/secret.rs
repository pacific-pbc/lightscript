//! `Secret<T>`: no
//! path writes a secret's value by accident. A canary program holds a
//! marker in secrets at every depth (a struct in a list in a map in a
//! union, and an error that `main` returns) and writes them every way a
//! value is written: `print`, `log.debug`, `debugText`, `${...}`,
//! `.text()`, `json.encode` and `main`'s error report. Natively and on
//! node, neither output may hold the marker, and both must be the same.
//! tests/programs/secret.lsc holds each text form's line, which lsc2's
//! compare test holds lsc2 to, and tests/errors/secret-*.lsc the misuses.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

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
  _ <= log.debug(shelf)
  _ <= log.out(debugText(held))
  if pin := wallet.pins.get("CANARY-key"): _ <= log.out(f'number ${number} pin ${pin}')
  _ <= log.out(number.text() + " " + shown(number))
  _ <= log.out(json.encode<Wallet>(wallet))
  _ <= log.out(json.encode<Card>(card))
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
                  _ <= log.out(s.value)\n  \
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
    for half in ["compiler/lsc2/carried/secret.lsc", "compiler/lsc2/carried/secret_write.lsc"] {
        let out = lsc(root, &["fmt", "--check", half]);
        assert!(out.status.success(), "{half}: {}{}", text(&out.stdout), text(&out.stderr));
    }
}

/// `log.outSecret(s)` writes a
/// `Secret<String>`'s value and a line feed to standard output on purpose,
/// as `log.out` writes a String, and `stdio.output.writeSecret(s)` a
/// `Secret<Bytes>`'s bytes, as `log.outBytes` does; the same on node. With
/// scrub-on-write on, both go through the scan's permit, so a
/// registered value is written, not refused (tests/secret_scan.rs, the
/// switch-on canaries). A credential helper's line is one `Secret`, built with
/// `${x.reveal()}` inside `Secret(...)`.
#[test]
fn out_secret_and_write_secret_write_the_value_on_purpose() {
    let source = "fn main[log, stdio]():\n  \
                  key = Secret(\"made-up-value\")\n  \
                  _ <= log.outSecret(key)\n  \
                  _ <= log.outSecret(Secret(f'password=${key.reveal()}'))\n  \
                  raw: Secret<Bytes> = Secret(\"raw bytes\\n\".bytes())\n  \
                  _ <= stdio.output.writeSecret(raw)\n";
    let (stdout, stderr, status) = run("out-secret", source);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(stdout, "made-up-value\npassword=made-up-value\nraw bytes\n");
    assert_eq!(stderr, "");
}

/// `log.outSecret` takes a `Secret<String>` and `writeSecret` a
/// `Secret<Bytes>`: a plain value, or a secret of the other kind, is a
/// compile error. `writeSecret` is standard output's alone: `stdio.error`
/// has none, since no secret goes to standard error on purpose.
#[test]
fn out_secret_and_write_secret_take_only_their_secret() {
    let cases: [(&str, &str, &str); 4] = [
        (
            "plain",
            "fn main[log]():\n  _ <= log.outSecret(\"plain\")\n",
            "expected `Secret<str>`, found `str`",
        ),
        (
            "bytes",
            "fn main[log]():\n  _ <= log.outSecret(Secret(\"b\".bytes()))\n",
            "expected `Secret<str>`, found `Secret<Bytes>`",
        ),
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
    ];
    for (name, source, error) in cases {
        let dir = workspace(&format!("out-secret-{name}"), source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        assert!(!check.status.success(), "{name}: checks:\n{}", text(&check.stderr));
        assert!(text(&check.stderr).contains(error), "{name}: {}", text(&check.stderr));
    }
}

/// Each call waits, as the write in it does, and needs the capability of
/// that write: `log.outSecret` `log.stdout` and `stdio.output.writeSecret`
/// `stdio.output`. Their errors name the calls as written, not the hidden
/// `secret` module's functions behind them.
#[test]
fn out_secret_and_write_secret_wait_and_need_their_capability() {
    // Each case: the program, its error, and the program as the error
    // says to write it, which checks and writes the secret.
    let cases: [(&str, &str, &str, &str, &str); 4] = [
        (
            "out-wait",
            "fn main[log]():\n  key = Secret(\"made-up-value\")\n  wrote = log.outSecret(key)\n",
            "`log.outSecret` waits for I/O; write `x <= log.outSecret(...)`",
            "fn main[log]():\n  key = Secret(\"made-up-value\")\n  wrote <= log.outSecret(key)\n",
            "made-up-value\n",
        ),
        (
            "write-wait",
            "fn main[stdio]():\n  key = Secret(\"made-up\\n\".bytes())\n  wrote = stdio.output.writeSecret(key)\n",
            "`stdio.output.writeSecret` waits for I/O; write `x <= stdio.output.writeSecret(...)`",
            "fn main[stdio]():\n  key = Secret(\"made-up\\n\".bytes())\n  wrote <= stdio.output.writeSecret(key)\n",
            "made-up\n",
        ),
        (
            "out-capability",
            "fn main():\n  key = Secret(\"made-up-value\")\n  _ <= log.outSecret(key)\n",
            "`log.outSecret` needs `log.stdout`; `main` does not hold it\n  help: list it in `main`'s declaration: `fn main[log.stdout]():`",
            "fn main[log.stdout]():\n  key = Secret(\"made-up-value\")\n  _ <= log.outSecret(key)\n",
            "made-up-value\n",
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
                  _ <= log.out(localLog())\n  \
                  _ <= log.out(paramLog(Own(tag: \"a parameter log\")))\n  \
                  _ <= log.out(localStdio())\n  \
                  _ <= log.out(paramStdio(Io(output: Out(tag: \"a parameter stdio\"))))\n";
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
/// `secret` module's second half, compiler/lsc2/carried/secret_write.lsc,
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
                _ <= log.out(localStdio())\n  \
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

/// `lsc fix`'s `reveal-out-secret` writes
/// `log.out(x.reveal())` of a `Secret<String>` `x` as `log.outSecret(x)`, which
/// writes the same line, and the program then checks and runs.
#[test]
fn lsc_fix_writes_log_out_secret_for_a_revealed_log_out() {
    let source = "struct Login:\n  user: str\n  password: Secret<str>\n\n\
                  fn main[log]():\n  \
                  key = Secret(\"made-up-value\")\n  \
                  login = Login(user: \"ada\", password: Secret(\"pw-made-up\"))\n  \
                  _ <= log.out(key.reveal())\n  \
                  _ <= log.out(login.password.reveal())\n";
    let dir = workspace("fix-out-secret", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(!check.status.success(), "{}", text(&check.stderr));
    assert!(text(&check.stderr).contains("`log.out` is given `key.reveal()`"), "{}", text(&check.stderr));
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("reveal-out-secret"), "{}", text(&fix.stderr));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(
        fixed,
        source
            .replace("log.out(key.reveal())", "log.outSecret(key)")
            .replace("log.out(login.password.reveal())", "log.outSecret(login.password)")
    );
    let (stdout, stderr, status) = run("fix-out-secret-fixed", &fixed);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(stdout, "made-up-value\npw-made-up\n");
}

/// The same call written another way that the check refuses as well:
/// with a trailing `,`, with parentheses around the argument, which make
/// no node, and with the call's own capability list. `lsc fix` writes each
/// as `log.outSecret`, keeping the rest of what was written, and the
/// program then checks and runs.
#[test]
fn lsc_fix_writes_log_out_secret_for_each_shape_of_the_call() {
    let cases: [(&str, &str, &str); 4] = [
        ("comma", "_ <= log.out(key.reveal(),)", "_ <= log.outSecret(key,)"),
        ("parens", "_ <= log.out((key.reveal()))", "_ <= log.outSecret((key))"),
        ("parens-comma", "_ <= log.out(((key.reveal())),)", "_ <= log.outSecret(((key)),)"),
        ("capabilities", "_ <= log.out[log.stdout](key.reveal())", "_ <= log.outSecret[log.stdout](key)"),
    ];
    for (name, call, fixed_call) in cases {
        let source = format!("fn main[log]():\n  key = Secret(\"made-up-value\")\n  {call}\n");
        let dir = workspace(&format!("fix-shape-{name}"), &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        assert!(!check.status.success(), "{name}: checks:\n{}", text(&check.stderr));
        assert!(
            text(&check.stderr).contains("`log.out` is given `key.reveal()`"),
            "{name}: {}",
            text(&check.stderr)
        );
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("reveal-out-secret"), "{name}: {}", text(&fix.stderr));
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert_eq!(fixed, source.replace(call, fixed_call), "{name}");
        let (stdout, stderr, status) = run(&format!("fix-shape-{name}-fixed"), &fixed);
        assert_eq!(status, Some(0), "{name}: {stderr}");
        assert_eq!(stdout, "made-up-value\n", "{name}");
    }
}

/// Every other refused form keeps its error, whose help says what to
/// write: `lsc fix` fails and leaves the file as it was. `log.outSecret`
/// takes only a `Secret<String>`, the writes to standard error have no
/// `outSecret` twin, and an f-string or a raw write may mean the value to
/// show as `(secret)`. (`print` is refused before this in the prod build
/// that `lsc fix` checks; tests/help/secret-reveal-print.lsc holds its
/// error.)
#[test]
fn lsc_fix_leaves_each_other_revealed_write() {
    let cases: [(&str, &str, &str); 4] = [
        (
            "int",
            "fn main[log]():\n  pin: Secret<int in 0..9999> = Secret(7)\n  _ <= log.out(pin.reveal())\n",
            "`log.out` is given `pin.reveal()`",
        ),
        (
            "err",
            "fn main[log]():\n  key = Secret(\"v\")\n  _ <= log.err(key.reveal())\n",
            "`log.err` is given",
        ),
        (
            "f-string",
            "fn main[log]():\n  key = Secret(\"v\")\n  _ <= log.out(f'k=${key.reveal()}')\n",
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

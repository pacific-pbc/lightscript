//! Stdlib S1-02: text is strict UTF-8, with explicit lossy variants.
//! Decoding Bytes the program holds, `b.text()`, gives
//! `Utf8Error(message: "invalid UTF-8", validUpTo: n)` for bytes that are
//! not UTF-8. Reading text from I/O fails with `IoError`: `fs.readTextStrict`
//! keeps its type, `String | IoError`, and gives an `IoError` of kind
//! `invalidData`, "invalid UTF-8 at byte <n>", naming the path, as Rust's
//! `fs::read_to_string` gives `InvalidData` (the lightscript lead, November
//! 2026). `fs.readTextLossy` and `b.textLossy()` put one U+FFFD in place of
//! each maximal subpart of a bad sequence (the Unicode Standard, section
//! 3.9, which the WHATWG decoder and Rust's `String::from_utf8_lossy`
//! follow). The `lsc/utf8` package decodes text that comes in pieces. Each
//! test runs natively, then on node, plain and under tests/golden_node.rs's
//! poisoned prelude, and holds all three to Rust's own decoder or to one
//! expected output.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("s1-strict-text")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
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

/// The program `program` (`.` for a package, or a file) in `directory`:
/// built natively, then for node. Each run gets `arguments`, after
/// `before` readies anything it reads; each must succeed and print what
/// native prints. Returns native's standard output.
fn same_on_native_and_node(
    directory: &Path,
    program: &str,
    arguments: &[&str],
    before: &dyn Fn() -> Vec<std::thread::JoinHandle<()>>,
) -> String {
    let exe = directory.join("program");
    succeeded(invoke(directory, &["build", "--dev", program, "-o", exe.to_str().unwrap()]));
    let run = |mut command: Command| {
        let feeders = before();
        let output = command.args(arguments).current_dir(directory).output().unwrap();
        for feeder in feeders {
            feeder.join().unwrap();
        }
        succeeded(output)
    };
    let native = run(Command::new(&exe));
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", program, "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let mut command = Command::new("node");
        command.arg(&script);
        assert_eq!(run(command), native, "{}: standard output", script.display());
    }
    native
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Inputs for the decoders: the Unicode Standard's maximal-subpart
/// examples and each kind of bad sequence, then pseudo-random strings
/// drawn mostly from the bytes where UTF-8 goes wrong.
fn vectors() -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = [
        "61",
        "c3a9",
        "e282ac",
        "f09f9880",
        "efbfbd",
        "80",
        "bf",
        "c0af",
        "c1bf",
        "c3",
        "c328",
        "e080af",
        "e09fbf",
        "e282",
        "e28228",
        "eda080",
        "edbfbf",
        "ed9fbf",
        "f08080af",
        "f08fbfbf",
        "f09f98",
        "f09f9828",
        "f4908080",
        "f48fbfbf",
        "f5808080",
        "f880808080",
        "fe",
        "ff",
        "61f09f9880ff62",
        "61e282ff62",
        "e282f09f",
        "c3a9c3",
        "f1808080",
        "f3bfbfbf",
        "ee8080",
        "dfbf",
        "c280",
    ]
    .iter()
    .map(|h| (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect())
    .collect();
    // xorshift64, seeded, so every run draws the same strings.
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let interesting: &[u8] = &[
        0x00, 0x41, 0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xbf, 0xc0, 0xc2, 0xdf, 0xe0, 0xed, 0xef, 0xf0, 0xf4,
        0xf5, 0xff,
    ];
    for _ in 0..400 {
        let length = (next() % 9) as usize;
        let bytes = (0..length)
            .map(|_| {
                let r = next();
                if r % 4 == 0 {
                    (r >> 8) as u8
                } else {
                    interesting[((r >> 8) % interesting.len() as u64) as usize]
                }
            })
            .collect();
        out.push(bytes);
    }
    out
}

/// What the program below prints for `bytes`, from Rust's decoder: the
/// file's strict read is an `IoError` whose message counts what
/// `b.text()`'s `validUpTo` counts.
fn expected_line(bytes: &[u8]) -> String {
    let lossy = hex(String::from_utf8_lossy(bytes).as_bytes());
    let (strict, read) = match std::str::from_utf8(bytes) {
        Ok(_) => ("ok".to_string(), "ok".to_string()),
        Err(e) => {
            (e.valid_up_to().to_string(), format!("invalidData: invalid UTF-8 at byte {}", e.valid_up_to()))
        }
    };
    format!("{} text:{lossy} {strict} file:{lossy} {read}\n", hex(bytes))
}

/// For each line of hex in its first argument, the bytes' `textLossy()`
/// and `text()`, then the same file's `fs.readTextLossy` and
/// `fs.readTextStrict`: the file `<n>.bin` in its second argument holds them.
const DECODE: &str = concat!(
    r#"fn strict(text: str | Utf8Error) -> str:
  if text:
    | is Utf8Error: text.validUpTo.text()
    | else: "ok"

fn read(text: str | IoError) -> str:
  if text:
    | is IoError: f'${kindOf(text)}: ${text.message}'
    | else: "ok"

fn lossy(text: str | IoError) -> str:
  if text is IoError: return "error " + text.message
  text.bytes().hex()

fn main[args, fs, log]() -> null | IoError:
  arguments = args.list()
  list <= fs.readTextStrict(arguments.get(0) ?: "")
  dir = arguments.get(1) ?: ""
  let n = 0
  for line in list!.split("\n"):
    if line == "": continue
    data = Bytes.fromHex(line) ?: Bytes.withCapacity(0)
    path = dir + "/" + n.text() + ".bin"
    whole <= fs.readTextStrict(path)
    replaced <= fs.readTextLossy(path)
    _ <= log.out(f'${line} text:${data.textLossy().bytes().hex()} ${strict(data.text())} file:${lossy(replaced)} ${read(whole)}')
    now n = n.add(1, saturate)
  null
"#,
    kind_of!()
);

/// `b.textLossy()`, `b.text()`, `fs.readTextLossy` and `fs.readTextStrict` agree
/// with Rust's `from_utf8_lossy` and `from_utf8` on every vector, on both
/// targets: the same U+FFFD for each maximal subpart, and the same
/// `validUpTo`, which `fs.readTextStrict`'s `IoError` names in its message.
#[test]
fn text_and_lossy_text_match_rusts_decoder_on_native_and_node() {
    let directory = scratch("decode");
    std::fs::write(directory.join("main.lsc"), DECODE).unwrap();
    let files = directory.join("files");
    std::fs::create_dir_all(&files).unwrap();
    // An empty vector would be a blank line, which the program skips.
    let vectors: Vec<Vec<u8>> = vectors().into_iter().filter(|v| !v.is_empty()).collect();
    let mut list = String::new();
    let mut want = String::new();
    for (n, bytes) in vectors.iter().enumerate() {
        std::fs::write(files.join(format!("{n}.bin")), bytes).unwrap();
        list.push_str(&hex(bytes));
        list.push('\n');
        want.push_str(&expected_line(bytes));
    }
    let list_path = directory.join("vectors.txt");
    std::fs::write(&list_path, list).unwrap();
    let got = same_on_native_and_node(
        &directory,
        "main.lsc",
        &[list_path.to_str().unwrap(), files.to_str().unwrap()],
        &Vec::new,
    );
    assert_eq!(got, want);
}

/// A FIFO, `/dev/stdin` and the like are read to their end, then checked
/// as a file is: a strict read of bytes that are not UTF-8 is an `IoError`
/// of kind `invalidData`, and a lossy one replaces them. A writer thread
/// feeds each FIFO.
const FIFO: &str = concat!(
    r#"fn main[args, fs, log]():
  dir = args.list().get(0) ?: ""
  strict <= fs.readTextStrict(dir + "/strict")
  if strict:
    | is IoError: _ <= log.out(f'strict: ${kindOf(strict)}: ${strict.message}')
    | else: _ <= log.out("strict: " + strict)
  lossy <= fs.readTextLossy(dir + "/lossy")
  if lossy:
    | is IoError: _ <= log.out("lossy: " + lossy.message)
    | else: _ <= log.out("lossy: " + lossy.bytes().hex())
  good <= fs.readTextStrict(dir + "/good")
  if good:
    | is IoError: _ <= log.out("good: " + good.message)
    | else: _ <= log.out("good: " + good)
"#,
    kind_of!()
);

fn mkfifo(path: &Path) {
    let _ = std::fs::remove_file(path);
    let status = Command::new("mkfifo").arg(path).status().unwrap();
    assert!(status.success(), "mkfifo {}", path.display());
}

/// Writes `bytes` to the FIFO at `path` once a reader opens it, in two
/// writes that split a character, so the reader sees it arrive in pieces.
fn feed(path: PathBuf, bytes: &'static [u8]) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut fifo = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        let half = bytes.len() / 2;
        fifo.write_all(&bytes[..half]).unwrap();
        fifo.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fifo.write_all(&bytes[half..]).unwrap();
    })
}

#[test]
fn fifo_text_is_strict_or_lossy_on_native_and_node() {
    let directory = scratch("fifo");
    std::fs::write(directory.join("main.lsc"), FIFO).unwrap();
    let pipes = directory.join("pipes");
    std::fs::create_dir_all(&pipes).unwrap();
    let ready = || {
        for name in ["strict", "lossy", "good"] {
            mkfifo(&pipes.join(name));
        }
        vec![
            feed(pipes.join("strict"), b"caf\xc3\xa9 \xe2\x82\xac \xff!"),
            feed(pipes.join("lossy"), b"caf\xc3\xa9 \xe2\x82\xac \xff\xe2\x82!"),
            feed(pipes.join("good"), "caf\u{e9} \u{20ac}".as_bytes()),
        ]
    };
    let got = same_on_native_and_node(&directory, "main.lsc", &[pipes.to_str().unwrap()], &ready);
    assert_eq!(
        got,
        "strict: invalidData: invalid UTF-8 at byte 10\n\
         lossy: 636166c3a920e282ac20efbfbdefbfbd21\n\
         good: caf\u{e9} \u{20ac}\n"
    );
}

/// A program written for 0672d078's `fs.readTextStrict -> String | IoError`
/// compiles unchanged (in RC2 each of these shapes failed to type-check
/// for a `Utf8Error`): a function declared `-> String | IoError` that
/// returns the read, `text!` in one declared `-> int | IoError`, an `if`
/// with only `IoError` and `String` cases, and `main` returning
/// `null | IoError`. Bad bytes are an `InvalidDataError` that
/// names the path, which `main` reports with its fields and status 1, the
/// same on native and on node.
const OLD_SHAPES: &str = concat!(
    r#"fn load[fs.read](path: str) -> str | IoError:
  text <= fs.readTextStrict(path)
  text

fn words[fs.read](path: str) -> int | IoError:
  text <= fs.readTextStrict(path)
  text!.split(" ").length()

fn main[args, fs, log]() -> null | IoError:
  for path in args.list():
    t <= load(path)
    if t:
      | is IoError: _ <= log.out(f'${kindOf(t)}: ${t.message}: ${(t.path ?: "") == path}')
      | is str: _ <= log.out(f'text ${t.trim()}')
    n <= words(path)
    if n is int: _ <= log.out(f'words ${n}')
  last <= fs.readTextStrict(args.list().get(0) ?: "")
  _ <= log.out(last!.trim())
  null
"#,
    kind_of!()
);

#[test]
fn read_text_keeps_its_type_and_names_bad_bytes_with_invalid_data() {
    let directory = scratch("old-shapes");
    std::fs::write(directory.join("main.lsc"), OLD_SHAPES).unwrap();
    std::fs::write(directory.join("good.txt"), "a b c\n").unwrap();
    std::fs::write(directory.join("bad.txt"), b"h\xc3\xa9\xff\n").unwrap();
    succeeded(invoke(&directory, &["check", "main.lsc"]));
    let got = same_on_native_and_node(&directory, "main.lsc", &["good.txt", "bad.txt"], &Vec::new);
    assert_eq!(got, "text a b c\nwords 3\ninvalidData: invalid UTF-8 at byte 3: true\na b c\n");
    // `main` returns the error: its report, and status 1, on both targets.
    let exe = directory.join("program");
    let native = Command::new(&exe).arg("bad.txt").current_dir(&directory).output().unwrap();
    // L3.3: an I/O error is an `IoError` member, and the report ends with
    // the trace, the read's place then the `!`'s.
    let report = "InvalidDataError: invalid UTF-8 at byte 3\n  path: bad.txt\n  at main (main.lsc:17)\n  at main (main.lsc:18)\n";
    assert_eq!(native.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&native.stdout), "invalidData: invalid UTF-8 at byte 3: true\n");
    assert_eq!(String::from_utf8_lossy(&native.stderr), report);
    if node_available() {
        let script = directory.join("program.mjs");
        let node = Command::new("node").arg(&script).arg("bad.txt").current_dir(&directory).output().unwrap();
        assert_eq!(node.status.code(), Some(1));
        assert_eq!(node.stdout, native.stdout);
        assert_eq!(String::from_utf8_lossy(&node.stderr), report);
    }
}

/// lib/utf8's own test program: every split of each vector, and each
/// push's answer. A package hash covers nested test files, so the test
/// package is copied out of lib/utf8, pointed at the library, and locked
/// there, as tests/lib_url.rs does.
#[test]
fn lsc_utf8_decoders_split_anywhere_on_native_and_node() {
    let directory = scratch("package");
    let library = root().join("lib/utf8");
    let manifest = include_str!("../lib/utf8/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/utf8/tests/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    assert_eq!(
        same_on_native_and_node(&directory, ".", &[], &Vec::new),
        "every split: 345 ways\n\
         pushes: complete characters only\n\
         errors: offsets from the stream's start, sticky until finish\n\
         utf8 cases passed\n"
    );
}

/// A script imports the embedded package with no manifest, and decodes
/// bytes that come one at a time, as a Stream's reads may give them.
const SCRIPT: &str = "import lsc/utf8

fn main[log]():
  data = Bytes.fromHex(\"68c3a9e282acff21f09f\") ?: Bytes.withCapacity(0)
  mut strict = utf8.decoder()
  mut lossy = utf8.lossyDecoder()
  let text = \"\"
  let i = 0
  while i < data.length():
    piece = data.slice(i, i.add(1, saturate)) ?: data
    got = now strict.push(piece)
    if got is Utf8Error:
      _ <= log.out(f'strict: error at ${got.validUpTo}')
    else:
      _ <= log.out(f'strict: [${got}]')
    now text = text + now lossy.push(piece)
    now i = i.add(1, saturate)
  ended = now strict.finish()
  if ended is Utf8Error: _ <= log.out(f'finish: error at ${ended.validUpTo}')
  last = now lossy.finish()
  _ <= log.out(text.bytes().hex() + \" \" + last.bytes().hex())
";

#[test]
fn a_script_imports_lsc_utf8_on_native_and_node() {
    let directory = scratch("script");
    std::fs::write(directory.join("main.lsc"), SCRIPT).unwrap();
    assert_eq!(
        same_on_native_and_node(&directory, "main.lsc", &[], &Vec::new),
        "strict: [h]\n\
         strict: []\n\
         strict: [\u{e9}]\n\
         strict: []\n\
         strict: []\n\
         strict: [\u{20ac}]\n\
         strict: error at 6\n\
         strict: error at 6\n\
         strict: error at 6\n\
         strict: error at 6\n\
         finish: error at 6\n\
         68c3a9e282acefbfbd21 efbfbd\n"
    );
}

//! Q11 (S1-10): `math.sin` and the other `math` functions, and a float's
//! `compare` and sorting, give the same bits on every target. Natively, on
//! Linux and on macOS, they are runtime/math.lsc's ports of musl (the math
//! unit); on node they are the same ports in JavaScript
//! (compiler/lsc2/carried/jsgen-runtime-math.js).
//!
//! 1. tests/runtime-math/functions.lsc, every function at both widths on
//!    special arguments (NaN, -0.0, infinities, subnormals) and on
//!    pseudo-random ones, about 119,000 calls, prints the same bits on node
//!    as natively, and under tests/golden_node.rs's poisoned prelude,
//!    which makes V8's `Math.sin` and the rest throw.
//! 2. Natively it prints the same bits on every host: the output's digest
//!    is pinned here, so a Linux run and a macOS run check each other.
//! 3. The JavaScript tables, and the copyright and licence notices, are
//!    runtime/math.lsc's.
//! 4. `compare`, `sorted`, `sortedBy`, `min` and `max` on floats of both
//!    widths agree with each other on both targets and with the order of
//!    `float_compare`: `-inf < ... < -0.0 < 0.0 < ... < inf < NaN`, every
//!    NaN equal to every other.
//! 5. In a `gpu` function the operands and the result flush on node as
//!    natively; a library build carries the `math` runtime too.
//!
//! A NaN's sign and payload are not compared: x86_64's default NaN is
//! negative and arm64's positive, and V8 may make a NaN quiet. Off CI the
//! node tests skip when `node` is not on PATH.

#[path = "support/comments.rs"]
mod comments;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory under this test binary's temporary directory.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_math")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `source` built as a node library by the lsc under test.
fn library_js(source: &str) -> String {
    let dir = fresh("library-build");
    let src = dir.join("lib.lsc");
    std::fs::write(&src, source).unwrap();
    let out = dir.join("lib.mjs");
    let built = lsc(&["build", "--target", "node", src.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(built.status.success(), "library build: {}", text(&built.stderr));
    std::fs::read_to_string(out).unwrap()
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

/// `script` with the poisoned prelude after its runtime.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// Runs `cmd` with its standard output written to the file `stdout`, and
/// fails after 300 seconds. The output goes to a file, not a pipe: the
/// functions run prints about 5 MB, and a full pipe makes node's write fail
/// with `EAGAIN`, whose error node builds by reading `message` off an
/// object that lacks one, which the poisoned prelude's
/// `Object.prototype.message` getter turns into another error, and the
/// runtime then loses the line (review of S1-10).
fn run(mut cmd: Command, stdout: &Path) -> Output {
    let file = std::fs::File::create(stdout).unwrap();
    cmd.stdin(Stdio::null()).stdout(Stdio::from(file)).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let mut out = match receive.recv_timeout(Duration::from_secs(300)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 300 seconds");
        }
    };
    out.stdout = std::fs::read(stdout).unwrap();
    out
}

/// Builds `source` (a path) natively, with `--dev`, and runs it: its
/// standard output.
fn native_output(source: &Path, dir: &Path) -> String {
    let exe = dir.join("native");
    let out = lsc(&["build", "--dev", source.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let ran = run(Command::new(&exe), &dir.join("native.out"));
    assert!(ran.status.success(), "native run: {}", text(&ran.stderr));
    text(&ran.stdout)
}

/// Builds `source` for node, with `--dev`, and runs it plain and under the
/// poisoned prelude: the two standard outputs.
fn node_outputs(source: &Path, dir: &Path) -> [String; 2] {
    let script = dir.join("program.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        source.to_str().unwrap(),
        "-o",
        script.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    [script.clone(), poisoned(&script)].map(|script| {
        let mut cmd = Command::new("node");
        cmd.arg(&script);
        let ran = run(cmd, &script.with_extension("out"));
        assert!(ran.status.success(), "{}: {}", script.display(), text(&ran.stderr));
        text(&ran.stdout)
    })
}

fn is_nan64(bits: u64) -> bool {
    bits & 0x7ff0_0000_0000_0000 == 0x7ff0_0000_0000_0000 && bits & 0x000f_ffff_ffff_ffff != 0
}

fn is_nan32(bits: u64) -> bool {
    bits & 0x7f80_0000 == 0x7f80_0000 && bits & 0x007f_ffff != 0
}

/// A line of functions.lsc's output (`name argument... result`, each as
/// decimal bits) with each NaN written `NaN`; with `arguments`, each
/// argument's too.
fn without_nans(line: &str, arguments: bool) -> String {
    let words: Vec<&str> = line.split(' ').collect();
    let name = words[0].strip_prefix("m24.").unwrap_or(words[0]);
    let single = name.ends_with('f');
    let last = words.len() - 1;
    let mut out = vec![words[0].to_string()];
    for (i, word) in words.iter().enumerate().skip(1) {
        let bits: u64 = word.parse().unwrap_or_else(|_| panic!("`{line}`"));
        let nan = if single { is_nan32(bits) } else { is_nan64(bits) };
        out.push(if nan && (arguments || i == last) { "NaN".to_string() } else { word.to_string() });
    }
    out.join(" ")
}

/// The first line where `a` and `b` differ.
fn first_difference(a: &[String], b: &[String]) -> String {
    for i in 0..a.len().max(b.len()) {
        if a.get(i) != b.get(i) {
            return format!("line {}: native {:?}, node {:?}", i + 1, a.get(i), b.get(i));
        }
    }
    "no line differs".to_string()
}

/// tests/runtime-math/functions.lsc's standard output, built natively.
fn native_functions(dir: &Path) -> String {
    native_output(&root().join("tests/runtime-math/functions.lsc"), dir)
}

#[test]
fn every_math_call_gives_the_native_bits_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("functions");
    let native = native_functions(&dir);
    let want: Vec<String> = native.lines().map(|l| without_nans(l, true)).collect();
    assert!(want.len() > 100_000, "functions.lsc printed {} calls", want.len());
    for (label, output) in ["node", "poisoned node"]
        .iter()
        .zip(node_outputs(&root().join("tests/runtime-math/functions.lsc"), &dir))
    {
        let got: Vec<String> = output.lines().map(|l| without_nans(l, true)).collect();
        assert!(got == want, "{label}: {}", first_difference(&want, &got));
    }
    eprintln!("node and poisoned node give native's bits on {} calls", want.len());
}

/// The sha256 of functions.lsc's native output, each NaN result written
/// `NaN`: the same on Linux (x86_64 and arm64) and macOS. A change to
/// runtime/math.lsc that changes a result changes it; then update it here,
/// and in compiler/lsc2/carried/jsgen-runtime-math.js, which the test above holds to native.
const FUNCTIONS_DIGEST: &str = "415304f44def72269c3d33a56193f15a5b78f621f76f4376acac34631003315f";

#[test]
fn native_math_gives_the_same_bits_on_every_host() {
    let dir = fresh("digest");
    let native = native_functions(&dir);
    let mut normal = String::new();
    for line in native.lines() {
        normal += &without_nans(line, false);
        normal.push('\n');
    }
    let digest = sha256::hex(&sha256::digest(normal.as_bytes()));
    assert_eq!(
        digest,
        FUNCTIONS_DIGEST,
        "functions.lsc's native bits changed on {} {} ({} lines)",
        std::env::consts::OS,
        std::env::consts::ARCH,
        normal.lines().count()
    );
}

/// The table `name` of runtime/math.lsc, `fn name() -> Addr: rt.table(T,
/// [...])`: its numbers, and whether they are `int32`s.
fn lsc_table(source: &str, name: &str) -> (Vec<u64>, bool) {
    let head = format!("fn {name}() -> Addr:");
    let at = source.find(&head).unwrap_or_else(|| panic!("runtime/math.lsc has no `{head}`"));
    let rest = &source[at + head.len()..];
    let open = rest.find("rt.table(").unwrap() + "rt.table(".len();
    let (ty, rest) = rest[open..].split_once(',').unwrap();
    let start = rest.find('[').unwrap() + 1;
    let end = rest.find(']').unwrap();
    let numbers = rest[start..end]
        .split_whitespace()
        .map(|w| {
            u64::from_str_radix(w.trim_start_matches("0x"), 16).unwrap_or_else(|_| panic!("{name}: {w}"))
        })
        .collect();
    (numbers, ty.trim() == "int32")
}

/// The table `js` of compiler/lsc2/carried/jsgen-runtime-math.js: its hex text, `const
/// {js}Text = "..." + ...;`, read as numbers of `width` hex digits, and the
/// count that its decoding (`$muslTable` or `$muslHexWords`) gives.
fn js_table(source: &str, js: &str, width: usize) -> (Vec<u64>, usize) {
    let head = format!("const {js}Text =");
    let at = source.find(&head).unwrap_or_else(|| panic!("no `{head}`"));
    let rest = &source[at + head.len()..];
    let body = &rest[..rest.find(';').unwrap()];
    let hex: String = body.split('"').skip(1).step_by(2).collect();
    assert_eq!(hex.len() % width, 0, "{js}: {} hex digits", hex.len());
    let numbers = (0..hex.len() / width)
        .map(|i| u64::from_str_radix(&hex[i * width..(i + 1) * width], 16).unwrap())
        .collect();
    let decode = format!("const {js} = ");
    let at = source.find(&decode).unwrap_or_else(|| panic!("no `{decode}`"));
    let line = &source[at..at + source[at..].find('\n').unwrap()];
    let count = line.rsplit_once(", ").unwrap().1.trim_end_matches(");").parse().unwrap();
    (numbers, count)
}

#[test]
fn the_node_tables_are_the_math_units() {
    let lsc_source = std::fs::read_to_string(root().join("runtime/math.lsc")).unwrap();
    let js_source =
        std::fs::read_to_string(root().join("compiler/lsc2/carried/jsgen-runtime-math.js")).unwrap();
    let tables = [
        ("twoOverPi", "$muslTwoOverPi"),
        ("piOverTwo", "$muslPiOverTwo"),
        ("expTable", "$muslExpTable"),
        ("logTable", "$muslLogTable"),
        ("log2Table", "$muslLog2Table"),
        ("powTable", "$muslPowTable"),
        ("exp2fTable", "$muslExp2fTable"),
        ("logfTable", "$muslLogfTable"),
        ("log2fTable", "$muslLog2fTable"),
    ];
    let mut tables_in_lsc = lsc_source.matches("rt.table(").count();
    for (name, js) in tables {
        let (want, words) = lsc_table(&lsc_source, name);
        let (got, count) = js_table(&js_source, js, if words { 8 } else { 16 });
        assert_eq!(got, want, "{js} is not runtime/math.lsc's `{name}`");
        assert_eq!(count, want.len(), "{js} decodes {count} entries of {}", want.len());
        tables_in_lsc -= 1;
    }
    assert_eq!(tables_in_lsc, 0, "runtime/math.lsc has a table that this test does not compare");
}

/// runtime/math.lsc's copyright and licence notices for the FreeBSD msun,
/// Arm and musl code it ports: from its "FreeBSD msun's notices" line to
/// the end of musl's licence. Its comments may start with `#` or `//`; each
/// comes back after `//`, as the JS files carry them, one per line.
fn math_notices(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let start = lines
        .iter()
        .position(|line| comments::directive(line, " FreeBSD msun's notices").is_some())
        .expect("runtime/math.lsc's notices");
    let last = " SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.";
    let end = start
        + lines[start..]
            .iter()
            .position(|line| comments::comment_body(line) == Some(last))
            .expect("the end of musl's licence");
    lines[start..=end]
        .iter()
        .map(|line| format!("//{}\n", comments::comment_body(line).expect("a notice's comment line")))
        .collect()
}

#[test]
fn math_notices_read_either_comment_marker_as_slashes() {
    let slashes = "x\n// FreeBSD msun's notices:\n//\n// Rich Felker\n// SOFTWARE OR THE USE OR OTHER \
                   DEALINGS IN THE SOFTWARE.\n\nfn f():\n";
    let want = "// FreeBSD msun's notices:\n//\n// Rich Felker\n// SOFTWARE OR THE USE OR OTHER DEALINGS IN \
                THE SOFTWARE.\n";
    assert_eq!(math_notices(slashes), want);
    assert_eq!(math_notices(&slashes.replace("//", "#")), want);
}

/// compiler/lsc2/carried/jsgen-runtime-math.js ports the same code, so it carries the same
/// notices, word for word, and so does each module that includes it.
#[test]
fn the_node_runtime_carries_the_math_units_notices() {
    let lsc_source = std::fs::read_to_string(root().join("runtime/math.lsc")).unwrap();
    let notices = math_notices(&lsc_source);
    let notices = notices.as_str();
    for line in ["Developed at SunPro", "Copyright (c) 2018, Arm Limited.", "Rich Felker", "Ian Lance Taylor"]
    {
        assert!(notices.contains(line), "runtime/math.lsc's notices name {line:?}");
    }
    let js_source =
        std::fs::read_to_string(root().join("compiler/lsc2/carried/jsgen-runtime-math.js")).unwrap();
    assert!(
        js_source.contains(notices),
        "compiler/lsc2/carried/jsgen-runtime-math.js lacks runtime/math.lsc's notices"
    );
    let js = library_js("pub fn f(x: float32) -> float32:\n  math.sin(x)\n");
    assert!(js.contains(notices), "a build that carries the `math` runtime lacks its notices");
}

/// The float64 values of the order test, as bits: zeros, subnormals,
/// normals, infinities and NaNs of each sign, quiet and signaling.
const ORDER64: [u64; 18] = [
    0x0000_0000_0000_0000,
    0x8000_0000_0000_0000,
    0x0000_0000_0000_0001,
    0x8000_0000_0000_0001,
    0x000f_ffff_ffff_ffff,
    0x800f_ffff_ffff_ffff,
    0x0010_0000_0000_0000,
    0x3ff0_0000_0000_0000,
    0xbff0_0000_0000_0000,
    0x7fef_ffff_ffff_ffff,
    0xffef_ffff_ffff_ffff,
    0x7ff0_0000_0000_0000,
    0xfff0_0000_0000_0000,
    0x7ff8_0000_0000_0000,
    0xfff8_0000_0000_0000,
    0x7ff0_0000_0000_0001,
    0xfff0_0000_0000_0001,
    0x7ff8_0000_0000_0001,
];

/// The float32 values, as ORDER64's.
const ORDER32: [u64; 18] = [
    0x0000_0000,
    0x8000_0000,
    0x0000_0001,
    0x8000_0001,
    0x007f_ffff,
    0x807f_ffff,
    0x0080_0000,
    0x3f80_0000,
    0xbf80_0000,
    0x7f7f_ffff,
    0xff7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0xffc0_0000,
    0x7f80_0001,
    0xff80_0001,
    0x7fc0_0001,
];

/// The order program: per width, the values of `bits`, then three NaNs
/// made at run time (`0.0 / 0.0`, the CPU's own, which is negative on
/// x86_64; `inf - inf`; and a negated quiet NaN). It prints a line of
/// `<`, `=` and `>` per value, its `compare` with each value; the values'
/// indices in `sorted()` order of (value, index) pairs; the values as
/// `sorted()` and `sortedBy` give them; and each pair's `min` and `max`.
fn order_program() -> String {
    let list = |bits: &[u64]| bits.iter().map(|b| format!("0x{b:x}")).collect::<Vec<_>>().join(", ");
    let width = |ty: &str, int: &str, bits: &[u64]| {
        let name = &ty["float".len()..];
        format!(
            "fn order{name}():
  raw: List<{int}> = [{}]
  mut values: List<{ty}> = []
  for b in raw:
    now values.push({ty}.fromBits(b))
  zero = values.get(0) ?: 1.0
  inf = values.get(11) ?: 0.0
  nan = values.get(13) ?: 0.0
  now values.push(zero / zero)
  now values.push(inf - inf)
  now values.push(-nan)
  for a in values:
    let row = \"\"
    for b in values:
      now row = row + sign(a.compare(b))
    print(row)
  mut pairs: List<({ty}, int)> = []
  let k = 0
  for v in values:
    now pairs.push((v, k))
    now k = k + 1
  let order = \"\"
  for _, index in pairs.sorted():
    now order = order + \" \" + index.text()
  print(order)
  let sorted = \"\"
  for v in values.sorted():
    now sorted = sorted + \" \" + v.text()
  print(sorted)
  let by = \"\"
  for v in values.sortedBy(x => x):
    now by = by + \" \" + v.text()
  print(by)
  for a in values:
    let row = \"\"
    for b in values:
      now row = row + \" \" + a.min(b).text() + \"/\" + a.max(b).text()
    print(row)
",
            list(bits)
        )
    };
    format!(
        "fn sign(c: Ordering) -> str:
  if c < 0: return \"<\"
  if c > 0: return \">\"
  \"=\"

{}
{}
fn main():
  order64()
  order32()
",
        width("float64", "uint64", &ORDER64),
        width("float32", "uint32", &ORDER32)
    )
}

/// `float_compare`'s order of floats of `width` bits: IEEE 754
/// `totalOrder` with every NaN taken as the positive quiet one.
fn model_key(bits: u64, width: u32) -> i64 {
    let (nan, quiet) =
        if width == 64 { (is_nan64(bits), 0x7ff8_0000_0000_0000) } else { (is_nan32(bits), 0x7fc0_0000) };
    let raw = if nan { quiet } else { bits };
    // Sign-extended to 64 bits, so a float32's order is an i64's too.
    let signed = if width == 64 { raw as i64 } else { i64::from(raw as u32 as i32) };
    signed ^ ((signed >> 63) as u64 >> 1) as i64
}

/// The lines the order program's `compare` rows and sorted indices should
/// be for one width, by the model.
fn model_lines(bits: &[u64], width: u32) -> Vec<String> {
    let nan = if width == 64 { 0x7ff8_0000_0000_0000 } else { 0x7fc0_0000 };
    let mut values: Vec<u64> = bits.to_vec();
    values.extend([nan, nan, nan]);
    let keys: Vec<i64> = values.iter().map(|&b| model_key(b, width)).collect();
    let mut lines: Vec<String> = keys
        .iter()
        .map(|a| {
            keys.iter()
                .map(|b| match a.cmp(b) {
                    std::cmp::Ordering::Less => '<',
                    std::cmp::Ordering::Equal => '=',
                    std::cmp::Ordering::Greater => '>',
                })
                .collect()
        })
        .collect();
    let mut indices: Vec<usize> = (0..keys.len()).collect();
    indices.sort_by_key(|&i| (keys[i], i));
    lines.push(indices.iter().map(|i| format!(" {i}")).collect());
    lines
}

#[test]
fn float_order_is_the_same_on_every_target() {
    let dir = fresh("order");
    let source = dir.join("order.lsc");
    std::fs::write(&source, order_program()).unwrap();
    let native = native_output(&source, &dir);
    let lines: Vec<&str> = native.lines().collect();
    let rows = ORDER64.len() + 3;
    let block = rows + 3 + rows;
    assert_eq!(lines.len(), 2 * block, "{native}");
    for (at, bits, width) in [(0, &ORDER64[..], 64), (block, &ORDER32[..], 32)] {
        let want = model_lines(bits, width);
        assert_eq!(lines[at..at + rows + 1], want, "float{width}: native's order is not `float_compare`'s");
        // `sorted()` and `sortedBy` give one order, and NaNs sort last.
        assert_eq!(lines[at + rows + 1], lines[at + rows + 2], "float{width}");
        assert!(
            lines[at + rows + 1].ends_with(" inf NaN NaN NaN NaN NaN NaN NaN NaN"),
            "{}",
            lines[at + rows + 1]
        );
        assert!(lines[at + rows + 1].starts_with(" -inf -"), "{}", lines[at + rows + 1]);
    }
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    for (label, output) in ["node", "poisoned node"].iter().zip(node_outputs(&source, &dir)) {
        assert!(output == native, "{label}:\n{output}\nnative:\n{native}");
    }
}

/// In a `gpu` function a `math` call flushes its subnormal operands and
/// result to zero, keeping the sign, as native's CPU build does
/// (docs/g1-gpu.md, "Numbers in a kernel"); outside one it does not.
#[test]
fn gpu_math_flushes_on_node_as_natively() {
    let source = "gpu fn flushing(i: uint32, input: GpuBuffer<float32>, mut output: GpuBuffer<float32>):
  x = input.get(i) ?: 0.0
  at = i.to(int64, wrap) * 3
  now output.set(at, math.exp(x))
  now output.set(at + 1, math.sin(x))
  now output.set(at + 2, math.pow(x, 0.5))

fn main():
  raw: List<uint32> = [0x1, 0x80000001, 0x7fffff, 0xc2c80000, 0x3f800000, 0x42c80000, 0x0, 0x80000000]
  mut input: List<float32> = []
  for b in raw:
    now input.push(float32.fromBits(b))
  mut output: List<float32> = []
  for _ in input:
    now output.push(0.0)
    now output.push(0.0)
    now output.push(0.0)
  let i: uint32 = 0
  for x in input:
    r = flushing(i, input, mut output)
    now i = i + 1
  let k = 0
  for x in input:
    flushed = (output.get(k) ?: 0.0, output.get(k + 1) ?: 0.0, output.get(k + 2) ?: 0.0)
    (e, s, p) = flushed
    print(f'${math.exp(x).bits()} ${e.bits()} ${math.sin(x).bits()} ${s.bits()} ${math.pow(x, 0.5).bits()} ${p.bits()}')
    now k = k + 3
";
    let dir = fresh("gpu");
    let path = dir.join("gpu.lsc");
    std::fs::write(&path, source).unwrap();
    // Each line's bits, with each NaN as the positive quiet one: the
    // square root of a negative number is x86_64's negative NaN natively,
    // and V8 may give another.
    let bits = |output: &str| -> Vec<Vec<u32>> {
        let quiet = |b: u32| if is_nan32(u64::from(b)) { 0x7fc0_0000 } else { b };
        output.lines().map(|l| l.split(' ').map(|w| quiet(w.parse().unwrap())).collect()).collect()
    };
    let native = native_output(&path, &dir);
    let rows = bits(&native);
    // sin of the least subnormal is itself, and 0.0 in a kernel; of its
    // negation, -0.0.
    assert_eq!(rows[0][2..4], [0x1, 0x0], "{native}");
    assert_eq!(rows[1][2..4], [0x8000_0001, 0x8000_0000], "{native}");
    // exp(-100) is a subnormal float32, 0.0 in a kernel.
    assert!(rows[3][0] != 0 && rows[3][0] < 0x0080_0000, "{native}");
    assert_eq!(rows[3][1], 0, "{native}");
    // exp(1) is the same in both.
    assert_eq!(rows[4][0], rows[4][1], "{native}");
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    for (label, output) in ["node", "poisoned node"].iter().zip(node_outputs(&path, &dir)) {
        assert!(bits(&output) == rows, "{label}:\n{output}\nnative:\n{native}");
    }
}

/// Only a build that calls a `math` function carries the runtime, before
/// the runtime-ready marker; a library build carries it too, and gives a
/// program's bits, through the large-argument reduction of `sin` and
/// `cos` among the rest.
#[test]
fn library_builds_carry_the_math_runtime() {
    const MARKER: &str = "// --- runtime ready ---";
    let library = "pub fn wave(x: float64) -> float64:
  math.sin(x) + math.cos(x) * math.atan2(x, 3.0) - math.log10(x.abs() + 1.0)

pub fn wavef(x: float32) -> float32:
  math.tan(x) + math.exp2(x.min(100.0)) / math.hypot(x, 2.0)
";
    let plain = library_js("pub fn f(x: float64) -> float64:\n  x.sqrt()\n");
    assert!(!plain.contains("function $muslSin("), "a build without `math` calls has no `math` runtime");
    let js = library_js(library);
    let runtime = js.find("function $muslSin(").expect("the `math` runtime");
    assert!(runtime < js.find(MARKER).unwrap(), "the `math` runtime loads before the marker");
    let arguments64 = ["1e300", "-7.5", "0.5", "1e22", "-0.0", "5e-324"];
    let arguments32 = ["1e30", "-7.5", "0.5", "88.0", "-0.0", "1e-45"];
    let dir = fresh("library");
    let program = format!(
        "{library}
fn main():
{}{}",
        arguments64.iter().map(|a| format!("  print(wave({a}).bits())\n")).collect::<String>(),
        arguments32.iter().map(|a| format!("  print(wavef({a}).bits())\n")).collect::<String>()
    );
    let path = dir.join("program.lsc");
    std::fs::write(&path, &program).unwrap();
    let native = native_output(&path, &dir);
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    std::fs::write(dir.join("library.mjs"), &js).unwrap();
    let driver = format!(
        "import * as m from \"./library.mjs\";
const d = new Float64Array(1);
const w = new BigUint64Array(d.buffer);
const f = new Float32Array(1);
const u = new Uint32Array(f.buffer);
for (const x of [{}]) {{ d[0] = m.wave(x); console.log(w[0].toString()); }}
for (const x of [{}]) {{ f[0] = m.wavef(Math.fround(x)); console.log(u[0].toString()); }}
",
        arguments64.join(", "),
        arguments32.join(", ")
    );
    std::fs::write(dir.join("driver.mjs"), driver).unwrap();
    let mut cmd = Command::new("node");
    cmd.arg(dir.join("driver.mjs"));
    let ran = run(cmd, &dir.join("driver.out"));
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), native);
}

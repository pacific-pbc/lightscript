//! G1 `gpu` functions, as G0 a, b and c build them (docs/g1-gpu.md): every
//! program in tests/gpu/ passes `lsc check` with exactly the warnings its
//! `// warning: line:col: text` lines name, and the CPU build compiles it.
//! The MSL goldens, which only the Rust lsc's `lsc msl` made, and the
//! parser's check of `gpu fn` marks went with the Rust lsc's sources
//! when it was deleted. tests/gpu/e2e.lsc's kernels
//! run through the CPU build natively and on node, with the same bits and
//! the same fault kinds. Until the GPU milestone (the project plan, part 3, item
//! 4.6), every target refuses `gpu.run` and GPU buffers, macOS included, so
//! no kernel runs on a Metal device here. The subset's errors are cases in
//! tests/errors/g1-*.lsc.

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

/// Every refusal these builds take runs the old scans too and fails where
/// they differ from the fast ones (`LSC_REFUSAL_SCANS=verify`).
fn lsc() -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.env("LSC_REFUSAL_SCANS", "verify");
    command
}

fn gpu_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("gpu")
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sources() -> Vec<PathBuf> {
    let dir = gpu_dir();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "lsc"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no programs in {}", dir.display());
    files
}

#[test]
fn kernels_check_with_their_expected_warnings() {
    for path in sources() {
        let source = std::fs::read_to_string(&path).unwrap();
        let expected: Vec<&str> =
            source.lines().filter_map(|l| comments::directive(l, " warning: ")).collect();
        // Only the G1 subset's warnings: a kernel's node gaps, if it has
        // any, are tests/node_gap_warnings.rs' case.
        let check = lsc().args(["check", "--dev"]).arg(&path).env("LSC_NODE_GAPS", "off").output().unwrap();
        let stderr = String::from_utf8_lossy(&check.stderr);
        assert!(check.status.success(), "{}: `lsc check` failed:\n{stderr}", path.display());
        let warnings: Vec<&str> = stderr.lines().filter(|l| l.contains(": warning: ")).collect();
        assert_eq!(warnings.len(), expected.len(), "{}: warnings:\n{stderr}", path.display());
        for (warning, want) in warnings.iter().zip(&expected) {
            let (at, text) = want.split_once(": ").unwrap();
            assert!(
                warning.contains(&format!(":{at}: warning: {text}")),
                "{}: expected {want:?}, got {warning:?}",
                path.display()
            );
        }
    }
}

/// G0 c lifts G0 a's build refusal: every kernel program builds for the
/// CPU natively and runs its `main`.
#[test]
fn kernels_build_and_run_on_the_cpu() {
    let dir = scratch("g1-cpu-builds");
    for path in sources() {
        let exe = dir.join(path.file_stem().unwrap());
        let build = lsc().args(["build", "--dev"]).arg(&path).arg("-o").arg(&exe).output().unwrap();
        assert!(build.status.success(), "{}: {}", path.display(), String::from_utf8_lossy(&build.stderr));
        let run = Command::new(&exe).output().unwrap();
        assert!(run.status.success(), "{}: {}", path.display(), String::from_utf8_lossy(&run.stderr));
    }
}

/// `gpu.run` takes a kernel by its module path, `kernels.fill`, as a call
/// names a module's function.
#[test]
fn gpu_run_takes_a_kernel_by_its_module_path() {
    let dir = scratch("g1-host-module");
    std::fs::create_dir_all(dir.join("app/kernels")).unwrap();
    std::fs::write(
        dir.join("app/kernels/fill.lsc"),
        "pub gpu fn fill(i: uint32, mut output: GpuBuffer<uint32>):\n  now output.set(i, i)\n\npub gpu fn twice(x: uint32) -> uint32:\n  x.mul(2, wrap)\n",
    )
    .unwrap();
    let main = |kernel: &str| {
        format!(
            "import kernels\n\nfn main[gpu]() -> null | GpuError | GpuFault:\n  out: GpuBuffer<uint32> | GpuError <= gpu.zeros(4)\n  output = out!\n  r <= gpu.run({kernel}, uint32(4), mut output)\n  r!\n"
        )
    };
    std::fs::write(dir.join("app/main.lsc"), main("kernels.fill")).unwrap();
    let check = lsc().current_dir(&dir).args(["check", "--dev", "app"]).output().unwrap();
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
    std::fs::write(dir.join("app/main.lsc"), main("kernels.twice")).unwrap();
    let check = lsc().current_dir(&dir).args(["check", "--dev", "app"]).output().unwrap();
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(
        !check.status.success()
            && stderr.contains("is a `gpu` helper: `gpu.run` takes an entry-point `gpu fn`"),
        "{stderr}"
    );
}

/// One input of every float class: zeros, infinities, NaNs (quiet,
/// negative, signaling), subnormals, the smallest normals, values whose
/// product or quotient lands just below 2^-126, and ordinary values,
/// `-0.3` and `0.49999997` included.
const FLOATS: [u32; 29] = [
    0x0000_0000,
    0x8000_0000,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0xffc0_0001,
    0x7f80_0001,
    0x0000_0001,
    0x8000_0001,
    0x007f_ffff,
    0x807f_ffff,
    0x0002_9299,
    0x8002_9299,
    0x0080_0000,
    0x8080_0000,
    0x00ff_fffe,
    0x3f00_0001,
    0x3f7f_ffff,
    0x0de2_fbb3,
    0x2f39_b284,
    0x3f80_0000,
    0xbf80_0000,
    0xbe99_999a,
    0x3eff_ffff,
    0x4020_0000,
    0xc020_0000,
    0x7f7f_ffff,
    0x5f80_0000,
    0x1f80_0000,
];

/// Outputs per thread of e2e.lsc's `arith` and `toint`.
const ARITH: usize = 16;
const TOINT: usize = 4;

fn is_nan(bits: u32) -> bool {
    bits & 0x7f80_0000 == 0x7f80_0000 && bits & 0x007f_ffff != 0
}

/// Two float32 results agree: the same bits, or both NaN, since a kernel's
/// NaN payloads are unspecified (docs/g1-gpu.md).
fn same_float(a: u32, b: u32) -> bool {
    a == b || is_nan(a) && is_nan(b)
}

fn from_bits(values: &[u32]) -> String {
    let items: Vec<String> = values.iter().map(|b| format!("float32.fromBits(0x{b:08x})")).collect();
    format!("[{}]", items.join(", "))
}

/// The `main` that runs `kernel` of e2e.lsc on the CPU, once per thread
/// index below `threads`: `setup` binds the kernel's buffers, `args` is the
/// argument list after the index, and `out` is the output buffer it prints.
/// Each call's fault kind prints as `fault: <kind>`, then each output
/// element as a decimal (a float as its bits).
fn cpu_main(setup: &str, kernel: &str, threads: usize, args: &str, out: &str, float_out: bool) -> String {
    let print = if float_out { "print(x.bits())" } else { "print(x)" };
    format!(
        "fn main[log]():\n{setup}  let i: uint32 = 0\n  while i < {threads}:\n    r = {kernel}(i, {args})\n    if r:\n      | is GpuFault:\n        if r.kind:\n          | is WritePastEnd: print(\"fault: WritePastEnd\")\n          | is ScalarOutOfRange: print(\"fault: ScalarOutOfRange\")\n          | is BufferTooLong: print(\"fault: BufferTooLong\")\n      | is null: print(\"fault: none\")\n    now i = i + 1\n  for x in {out}:\n    {print}\n"
    )
}

/// A zero-filled list binding of `n` elements.
fn zeros(name: &str, ty: &str, zero: &str, n: usize) -> String {
    format!(
        "  mut {name}: List<{ty}> = []\n  let k = 0\n  while k < {n}:\n    now {name}.push({zero})\n    now k = k + 1\n"
    )
}

/// One CPU build's run: its fault kind over every call (the lowest kind any
/// call gave, as one dispatch's flag names it), and the output values.
#[derive(Debug)]
struct CpuRun {
    build: &'static str,
    fault: String,
    values: Vec<String>,
}

fn node_available() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// tests/gpu/e2e.lsc with its `main` replaced by `main`, built and run on
/// the CPU: natively, and on node when `node` is on PATH. `env` is set for
/// the compiler.
fn cpu_runs(name: &str, main: &str, flags: &[&str]) -> Vec<CpuRun> {
    let dir = scratch("g1-cpu-runs");
    let source = std::fs::read_to_string(gpu_dir().join("e2e.lsc")).unwrap();
    let original = "fn main[log]():\n  print(1)\n";
    assert!(source.contains(original), "tests/gpu/e2e.lsc's `main` changed");
    let path = dir.join(format!("{name}.lsc"));
    std::fs::write(&path, source.replace(original, main)).unwrap();
    let mut runs = Vec::new();
    let exe = dir.join(name);
    let script = dir.join(format!("{name}.mjs"));
    let mut builds: Vec<(&'static str, Vec<&str>, PathBuf)> = vec![
        ("native", vec!["build", "--dev"], exe.clone()),
        ("node", vec!["build", "--dev", "--target", "node", "--main"], script.clone()),
    ];
    if !node_available() {
        eprintln!("note: no `node`, so the node build is skipped");
        builds.pop();
    }
    for (build, args, output) in builds {
        let mut cmd = lsc();
        cmd.args(&args).args(flags).arg(&path).arg("-o").arg(&output);
        let built = cmd.output().unwrap();
        assert!(
            built.status.success(),
            "{build} build of {name}: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        let run = if build == "native" {
            Command::new(&output).output().unwrap()
        } else {
            Command::new("node").arg(&output).output().unwrap()
        };
        assert!(run.status.success(), "{build} run of {name}: {}", String::from_utf8_lossy(&run.stderr));
        let stdout = String::from_utf8(run.stdout).unwrap();
        let mut fault = "none".to_string();
        let mut values = Vec::new();
        for line in stdout.lines() {
            if let Some(kind) = line.strip_prefix("fault: ") {
                fault = lowest(&fault, kind).to_string();
            } else {
                values.push(line.to_string());
            }
        }
        runs.push(CpuRun { build, fault, values });
    }
    runs
}

/// The lower of two fault kinds, in their order (`src/lower_gpu.rs`).
fn lowest<'a>(a: &'a str, b: &'a str) -> &'a str {
    let rank =
        |k: &str| ["WritePastEnd", "ScalarOutOfRange", "BufferTooLong", "none"].iter().position(|n| *n == k);
    if rank(b) < rank(a) { b } else { a }
}

fn float_values(values: &[String]) -> Vec<u32> {
    values
        .iter()
        .map(|v| match v.strip_prefix("0x") {
            Some(hex) => u32::from_str_radix(hex, 16).unwrap(),
            None => v.parse().unwrap(),
        })
        .collect()
}

fn assert_floats_agree(what: &str, a: &[u32], b: &[u32], outputs: usize) {
    assert_eq!(a.len(), b.len(), "{what}: lengths");
    for (k, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(
            same_float(*x, *y),
            "{what}: thread {}, output {}: 0x{x:08x} against 0x{y:08x}",
            k / outputs,
            k % outputs
        );
    }
}

/// Every pair of FLOATS, as the `a` and `b` buffers of `arith`.
fn pairs() -> (Vec<u32>, Vec<u32>) {
    FLOATS.iter().flat_map(|&x| FLOATS.iter().map(move |&y| (x, y))).unzip()
}

/// G0 c's bit identity: `+ - * /`, `sqrt` and the float methods over every
/// float class, in the CPU build natively and on node. `round(-0.3)` is
/// `-0.0` everywhere. The Metal device joins this comparison at the GPU
/// milestone (the project plan, part 3, item 4.6).
#[test]
fn native_and_node_cpu_builds_give_the_same_bits() {
    let (a, b) = pairs();
    let n = a.len();
    let setup = format!(
        "  a: List<float32> = {}\n  b: List<float32> = {}\n{}",
        from_bits(&a),
        from_bits(&b),
        zeros("out", "float32", "0.0", n * ARITH)
    );
    let runs = cpu_runs("arith", &cpu_main(&setup, "arith", n, "a, b, mut out", "out", true), &[]);
    let native = float_values(&runs[0].values);
    for run in &runs {
        assert_eq!(run.fault, "none", "{}", run.build);
        assert_floats_agree(
            &format!("arith, native against {}", run.build),
            &native,
            &float_values(&run.values),
            ARITH,
        );
    }
    // round(-0.3) is -0.0 (M24), and stays so in a kernel.
    let at = FLOATS.iter().position(|&f| f == 0xbe99_999a).unwrap() * FLOATS.len() * ARITH + 8;
    for run in &runs {
        assert_eq!(float_values(&run.values)[at], 0x8000_0000, "{}: round(-0.3)", run.build);
    }
    // The flush itself: 0x0de2fbb3 * 0x2f39b284 is the subnormal 0x00029299
    // in IEEE 754, and +0.0 in a kernel; 0x3f000001 * 0x00fffffe is just
    // below 2^-126 before it rounds, so it flushes too (measured on the GPU).
    let pair = |x: u32, y: u32| {
        let i = FLOATS.iter().position(|&f| f == x).unwrap();
        let j = FLOATS.iter().position(|&f| f == y).unwrap();
        (i * FLOATS.len() + j) * ARITH
    };
    assert_eq!(native[pair(0x0de2_fbb3, 0x2f39_b284) + 2], 0);
    assert_eq!(native[pair(0x3f00_0001, 0x00ff_fffe) + 2], 0);
    assert_eq!(native[pair(0x8002_9299, 0x3f80_0000) + 2], 0x8000_0000, "a flushed product keeps its sign");

    let setup = format!(
        "  a: List<float32> = {}\n{}",
        from_bits(&FLOATS),
        zeros("out", "int32", "0", FLOATS.len() * TOINT)
    );
    let ints = cpu_runs("toint", &cpu_main(&setup, "toint", FLOATS.len(), "a, mut out", "out", false), &[]);
    for run in &ints {
        assert_eq!(run.values, ints[0].values, "toint: native against {}", run.build);
    }
}

/// The flush tests the double-precision result
/// before it rounds to float32. For `*`, `+` and `-` near 2^-126 that result
/// is exact, but a quotient is rounded, so a quotient at or next to 2^-126
/// could classify differently. These are quotients at, just below and just
/// above 2^-126, natively and on node; the device joins at the GPU
/// milestone. `sqrt` cannot land near 2^-126 (the square root of the least
/// subnormal is about 2^-74.5); its boundary is the flush of a subnormal
/// operand, so it gets operands at and next to the least normal, 0x00800000.
#[test]
fn quotients_and_square_roots_at_the_flush_boundary_match_on_the_cpu() {
    // x / y near 2^-126: x near 2^-125 over y near 2, and x near 3 * 2^-126
    // over y near 3.
    let xs2 = [0x00ff_ffffu32, 0x0100_0000, 0x0100_0001, 0x80ff_ffff, 0x8100_0000];
    let ys2 = [0x3fff_ffffu32, 0x4000_0000, 0x4000_0001];
    let xs3 = [0x013f_ffffu32, 0x0140_0000, 0x0140_0001];
    let ys3 = [0x403f_ffffu32, 0x4040_0000, 0x4040_0001];
    let roots = [0x007f_ffffu32, 0x0080_0000, 0x0080_0001, 0x807f_ffff, 0x8080_0000, 0x0000_0001];
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (xs, ys) in [(&xs2[..], &ys2[..]), (&xs3[..], &ys3[..])] {
        for &x in xs {
            for &y in ys {
                a.push(x);
                b.push(y);
            }
        }
    }
    for &r in &roots {
        a.push(r);
        b.push(0x3f80_0000);
    }
    let n = a.len();
    let setup = format!(
        "  a: List<float32> = {}\n  b: List<float32> = {}\n{}",
        from_bits(&a),
        from_bits(&b),
        zeros("out", "float32", "0.0", n * ARITH)
    );
    let runs = cpu_runs("boundary", &cpu_main(&setup, "arith", n, "a, b, mut out", "out", true), &[]);
    let native = float_values(&runs[0].values);
    for run in &runs {
        assert_eq!(run.fault, "none", "{}", run.build);
        assert_floats_agree(
            &format!("boundary, native against {}", run.build),
            &native,
            &float_values(&run.values),
            ARITH,
        );
    }
    // An exact quotient of 2^-126 stays the least normal.
    let exact = xs2.iter().position(|&x| x == 0x0100_0000).unwrap() * ys2.len() + 1;
    assert_eq!(native[exact * ARITH + 3], 0x0080_0000, "2^-125 / 2 is the least normal");
}

//! Stdlib S2-15 (numbers-more): integer `pow`, `remEuclid`, `clamp`,
//! `countOnes`, `leadingZeros` and `trailingZeros` at every integer width,
//! and the seeded `Rng` (PCG64, the hidden module `compiler/lsc2/carried/rng.lsc`), on both
//! targets. Each program runs natively and on node; both must print what
//! Rust's own integer methods, and a PCG64 written here from pcg-c, give.
//! tests/numbers_more/numbers-more.lsc holds the named limits, the float
//! parse grammar and a run of each method, with the lines it prints, and
//! tests/help/ the misuse errors. tests/programs/numbers-edges.lsc holds the
//! edges that lsc2 must build to match too (tests/compiler_lsc2_compare.rs,
//! natively, and tests/compiler_lsc2_n13.rs, on node).

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("numbers_more")
        .join(format!("{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `source`'s standard output, built natively and, when node is on PATH, for
/// node: the two must match. Neither build may warn: a warning from the
/// hidden module would point into the program's file.
fn outputs(name: &str, source: &str) -> String {
    let dir = fresh(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    let run = Command::new(&native).output().unwrap();
    assert!(run.status.success(), "{name}: native run: {}", text(&run.stderr));
    let printed = text(&run.stdout);
    if node_available() {
        let script = dir.join(format!("{name}.mjs"));
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            script.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
        assert!(!text(&out.stderr).contains("warning"), "{name}: node build warns: {}", text(&out.stderr));
        let run = Command::new("node").arg(&script).output().unwrap();
        assert!(run.status.success(), "{name}: node run: {}", text(&run.stderr));
        let on_node = text(&run.stdout);
        if on_node != printed {
            let at = printed.lines().zip(on_node.lines()).position(|(a, b)| a != b);
            panic!("{name}: node differs from native at line {at:?}");
        }
    }
    printed
}

/// splitmix64, for the arguments.
struct Mix(u64);

impl Mix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A 128-bit value of a random magnitude: small ones overflow no
    /// power, and every bit width shows up.
    fn wide(&mut self) -> u128 {
        let raw = (u128::from(self.next()) << 64) | u128::from(self.next());
        let negative = self.next() & 1 == 1;
        let value = raw >> (self.next() % 128);
        if negative { value.wrapping_neg() } else { value }
    }

    fn exponent(&mut self) -> u32 {
        match self.next() % 4 {
            0 => (self.next() % 200) as u32,
            _ => (self.next() % 12) as u32,
        }
    }
}

/// One type's checks: its LightScript functions, its calls, and the lines
/// they print.
struct Width {
    functions: String,
    calls: String,
    expected: String,
}

macro_rules! width {
    ($t:ty, $name:literal, $signed:literal, $lo:literal, $hi:literal) => {{
        let cap = format!("{}{}", $name[..1].to_ascii_uppercase(), &$name[1..]);
        let functions = format!(
            "fn checked{cap}(v: {t} | null) -> str:\n  if v is {t}: return v.text()\n  \"null\"\n\n\
             fn line{cap}(a: {t}, b: {t}, n: int in 0..199) -> str:\n  \
             r = if b != 0: a.remEuclid(b).text() else: \"-\"\n  \
             f'${{a.pow(n, wrap)}} ${{a.pow(n, saturate)}} ${{checked{cap}(a.pow(n, checked))}} ${{r}} ${{a.clamp({lo}, {hi})}} ${{a.countOnes()}} ${{a.leadingZeros()}} ${{a.trailingZeros()}}'\n\n",
            t = $name,
            lo = $lo,
            hi = $hi,
        );
        let mut mix = Mix(0x5eed_0000 + $name.len() as u64 * 977 + u64::from($signed));
        let specials: [$t; 7] = [0, 1, 2, 3, <$t>::MIN, <$t>::MAX, <$t>::MAX - 1];
        let mut calls = String::new();
        let mut expected = String::new();
        for i in 0..400 {
            let a: $t = if i < 49 { specials[i % 7] } else { mix.wide() as $t };
            let b: $t = if i < 49 { specials[i / 7] } else { mix.wide() as $t };
            let n = if i < 49 { (i % 5) as u32 } else { mix.exponent() };
            let a = if $signed && i % 11 == 3 { a.wrapping_neg() } else { a };
            calls.push_str(&format!("  print(line{cap}({a}, {b}, {n}))\n"));
            let checked = a.checked_pow(n).map_or("null".to_string(), |v| v.to_string());
            let rem = if b == 0 { "-".to_string() } else { a.wrapping_rem_euclid(b).to_string() };
            expected.push_str(&format!(
                "{} {} {checked} {rem} {} {} {} {}\n",
                a.wrapping_pow(n),
                a.saturating_pow(n),
                a.clamp($lo, $hi),
                a.count_ones(),
                a.leading_zeros(),
                a.trailing_zeros(),
            ));
        }
        Width { functions, calls, expected }
    }};
}

/// `pow` in each mode, `remEuclid`, `clamp` and the three bit counts, on
/// 400 argument triples for each integer type, edge values first: native
/// and node print what Rust's `wrapping_pow`, `saturating_pow`,
/// `checked_pow`, `rem_euclid`, `clamp`, `count_ones`, `leading_zeros` and
/// `trailing_zeros` give.
#[test]
fn integer_methods_match_rust_at_every_width() {
    let widths = [
        width!(i8, "int8", true, -100, 100),
        width!(u8, "uint8", false, 10, 200),
        width!(i16, "int16", true, -100, 100),
        width!(u16, "uint16", false, 10, 200),
        width!(i32, "int32", true, -100, 100),
        width!(u32, "uint32", false, 10, 200),
        width!(i64, "int64", true, -100, 100),
        width!(u64, "uint64", false, 10, 200),
        width!(i128, "int128", true, -100, 100),
        width!(u128, "uint128", false, 10, 200),
    ];
    let mut source = String::new();
    for w in &widths {
        source.push_str(&w.functions);
    }
    source.push_str("fn main[log]():\n");
    for w in &widths {
        source.push_str(&w.calls);
    }
    let expected: String = widths.iter().map(|w| w.expected.as_str()).collect();
    let printed = outputs("integer_methods", &source);
    for (index, (got, want)) in printed.lines().zip(expected.lines()).enumerate() {
        assert_eq!(got, want, "line {index}");
    }
    assert_eq!(printed.lines().count(), expected.lines().count());
}

/// PCG64 from pcg-c 0.94 (`pcg_setseq_128_xsl_rr_64`), as compiler/lsc2/carried/rng.lsc's
/// comment specifies it, to hold the module to.
struct Pcg64 {
    state: u128,
    increment: u128,
}

impl Pcg64 {
    const MULTIPLIER: u128 = 0x2360_ed05_1fc6_5da4_4385_df64_9fcc_f645;

    fn new(seed: i64, stream: i64) -> Self {
        let mut rng = Pcg64 { state: 0, increment: (u128::from(stream as u64) << 1) | 1 };
        rng.step();
        rng.state = rng.state.wrapping_add(u128::from(seed as u64));
        rng.step();
        rng
    }

    fn step(&mut self) {
        self.state = self.state.wrapping_mul(Self::MULTIPLIER).wrapping_add(self.increment);
    }

    fn draw(&mut self) -> u64 {
        self.step();
        ((self.state >> 64) as u64 ^ self.state as u64).rotate_right((self.state >> 122) as u32)
    }

    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        let span = (hi as u64).wrapping_sub(lo as u64).wrapping_add(1);
        if span == 0 {
            return self.draw() as i64;
        }
        let threshold = span.wrapping_neg() % span;
        loop {
            let r = self.draw();
            if r >= threshold {
                return (lo as u64).wrapping_add(r % span) as i64;
            }
        }
    }

    fn float(&mut self) -> f64 {
        (self.draw() >> 11) as f64 * f64::powi(2.0, -53)
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        while out.len() < n {
            let word = self.draw().to_le_bytes();
            out.extend_from_slice(&word[..(n - out.len()).min(8)]);
        }
        out
    }

    fn shuffle<T>(&mut self, xs: &mut [T]) {
        for i in (1..xs.len()).rev() {
            let j = self.int(0, i as i64) as usize;
            xs.swap(i, j);
        }
    }
}

/// The published PCG64 outputs for seed 42 and stream 54, as pcg-c's demo
/// and Rust rand_pcg's `Lcg128Xsl64::new(42, 54)` give them.
#[test]
fn the_reference_pcg64_gives_the_published_outputs() {
    let mut rng = Pcg64::new(42, 54);
    let drawn: Vec<u64> = (0..6).map(|_| rng.draw()).collect();
    assert_eq!(
        drawn,
        [
            0x86b1_da1d_7206_2b68,
            0x1304_aa46_c985_3d39,
            0xa367_0e9e_0dd5_0358,
            0xf909_0e52_9a7d_ae00,
            0xc85b_9fd8_3799_6f2c,
            0x6061_21f8_e391_9196,
        ]
    );
}

/// Each method of an `Rng`, for several seeds and streams and bounds, on
/// both targets: the bits of every draw are the reference's.
#[test]
fn seeded_draws_match_the_reference() {
    let seeds: [(i64, Option<i64>); 6] =
        [(42, Some(54)), (0, None), (-1, Some(-1)), (2026, None), (i64::MIN, Some(i64::MAX)), (7, Some(3))];
    let bounds: [(i64, i64); 7] =
        [(1, 6), (0, 0), (-5, 5), (0, 1 << 40), (i64::MIN, i64::MAX), (i64::MIN, 0), (-1, 1 << 62)];
    let mut source = String::from("fn main[log]():\n");
    let mut expected = String::new();
    for (index, (seed, stream)) in seeds.iter().enumerate() {
        let made = match stream {
            Some(stream) => format!("random.seeded({seed}, {stream})"),
            None => format!("random.seeded({seed})"),
        };
        let name = format!("r{index}");
        source.push_str(&format!("  mut {name} = {made}\n"));
        let mut rng = Pcg64::new(*seed, stream.unwrap_or(0));
        source.push_str(&format!("  print((now {name}.bytes(19)).hex())\n"));
        expected
            .push_str(&format!("{}\n", rng.bytes(19).iter().map(|b| format!("{b:02x}")).collect::<String>()));
        for (k, (lo, hi)) in bounds.into_iter().enumerate() {
            for d in 0..3 {
                source.push_str(&format!("  d{index}x{k}x{d} = now {name}.int({lo}, {hi})\n"));
            }
            source.push_str(&format!(
                "  print(f'${{d{index}x{k}x0}} ${{d{index}x{k}x1}} ${{d{index}x{k}x2}}')\n"
            ));
            let drawn: Vec<String> = (0..3).map(|_| rng.int(lo, hi).to_string()).collect();
            expected.push_str(&format!("{}\n", drawn.join(" ")));
        }
        source.push_str(&format!("  print((now {name}.float()).bits())\n"));
        expected.push_str(&format!("{}\n", rng.float().to_bits()));
        source.push_str(&format!(
            "  mut xs{index} = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]\n  now {name}.shuffle(mut xs{index})\n  print(xs{index})\n"
        ));
        let mut xs: Vec<i64> = (0..12).collect();
        rng.shuffle(&mut xs);
        expected
            .push_str(&format!("[{}]\n", xs.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")));
        source.push_str(&format!("  print((now {name}.bytes(0)).length())\n"));
        expected.push_str("0\n");
    }
    // A long run of one stream: 20,000 draws of a small range.
    source.push_str("  mut long = random.seeded(99)\n  let total = 0\n  let i = 0\n  while i < 20000:\n    d = now long.int(0, 999)\n    now total = total.add(d, wrap)\n    now i = i + 1\n  print(total)\n");
    let mut rng = Pcg64::new(99, 0);
    expected.push_str(&format!("{}\n", (0..20_000).map(|_| rng.int(0, 999)).sum::<i64>()));
    assert_eq!(outputs("seeded_draws", &source), expected);
}

/// tests/numbers_more/numbers-more.lsc prints its `// expect:` lines, natively
/// and on node, as tests/golden.rs runs a program of tests/programs.
#[test]
fn the_numbers_program_prints_its_expect_lines() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/numbers_more/numbers-more.lsc");
    let source = std::fs::read_to_string(path).unwrap();
    let expected: String = source
        .lines()
        .filter_map(|line| {
            comments::directive(line, " expect: ")
                .or_else(|| (comments::directive(line, " expect:") == Some("")).then_some(""))
        })
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(expected.lines().count() > 80, "only {} expect lines", expected.lines().count());
    let printed = outputs("numbers_more", &source);
    if printed != expected {
        let at = expected.lines().zip(printed.lines()).position(|(a, b)| a != b);
        panic!("numbers-more.lsc prints other lines than it expects, first at line {at:?}:\n{printed}");
    }
}

/// The hidden module is formatted as `lsc fmt` writes it, so that it reads
/// the same as a lone file.
#[test]
fn the_rng_module_is_formatted() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/compiler/lsc2/carried/rng.lsc");
    let out = lsc(&["fmt", "--check", path]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
}

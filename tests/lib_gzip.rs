//! The pure LightScript compression package, lsc/gzip (docs/lib-gzip.md),
//! natively and on node, plain and under tests/golden_node.rs's poisoned
//! prelude: its own test program (known answers from zlib and GNU gzip,
//! every refusal and limit, zlib's inflate coverage vectors, round trips
//! at every level, damaged streams, and the CRC-32 of each level's output,
//! which pins the bytes); its output read back by the system's `gzip`, and
//! `gzip`'s read by it; and a script that imports the embedded `lsc/gzip`
//! with no manifest, the friction log's item 7 as it was found. The help
//! for compression names from other languages is in tests/help/gzip-*.lsc.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn available(program: &str) -> bool {
    Command::new(program).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

fn node_available() -> bool {
    let found = available("node");
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib-gzip")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so the test package is copied
/// out of lib/gzip, its dependency path is pointed at the library, and it
/// is locked there, as tests/lib_csv.rs does.
fn test_package(name: &str) -> PathBuf {
    let directory = scratch(name);
    let library = root().join("lib/gzip");
    let manifest = include_str!("../lib/gzip/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/gzip/tests/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// A constant of `tests/golden_node.rs`, read from that file so that every
/// node test poisons exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

/// The script with the poisoned prelude after its runtime-ready marker.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", golden_const("POISON_PRELUDE"))).unwrap();
    out
}

/// A program built once for each target: the native executable, and
/// node's script plain and poisoned (none when node is missing).
struct Built {
    directory: PathBuf,
    native: PathBuf,
    node: Vec<PathBuf>,
}

fn built(directory: &Path, program: &str) -> Built {
    let native = directory.join("program");
    succeeded(invoke(directory, &["build", program, "-o", native.to_str().unwrap()]));
    let mut node = Vec::new();
    if node_available() {
        let script = directory.join("program.mjs");
        succeeded(invoke(
            directory,
            &["build", "--target", "node", "--main", program, "-o", script.to_str().unwrap()],
        ));
        node = vec![poisoned(&script), script];
    } else {
        eprintln!("skipping the node runs: `node` is not on PATH");
    }
    Built { directory: directory.to_path_buf(), native, node }
}

/// `command` run with `input` on stdin; its stdout.
fn piped(mut command: Command, input: &[u8]) -> Vec<u8> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&data));
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    succeeded(output)
}

/// `command` run with `input` on stdin, killed if it runs past `limit`;
/// its stdout and how long it took.
fn piped_within(mut command: Command, input: &[u8], limit: Duration) -> (Vec<u8>, Duration) {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let started = Instant::now();
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&data));
    let mut stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut stdout, &mut out).map(|_| out)
    });
    let mut stderr = child.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut stderr, &mut out).map(|_| out)
    });
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > limit {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{command:?} ran past {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let took = started.elapsed();
    // The writer may fail with a broken pipe when the program refuses its
    // input early; the status says whether it did.
    let _ = writer.join().unwrap();
    let stdout = reader.join().unwrap().unwrap();
    let stderr = errors.join().unwrap().unwrap();
    assert!(
        status.success(),
        "{status:?}\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
    (stdout, took)
}

impl Built {
    /// The commands that run the program on each target: native, then
    /// node poisoned and plain, or plain only where `poisoned` is false.
    fn commands(&self, arguments: &[&str], poisoned: bool) -> Vec<(String, Command)> {
        let mut commands = Vec::new();
        let mut native = Command::new(&self.native);
        native.args(arguments).current_dir(&self.directory);
        commands.push(("native".to_string(), native));
        for script in &self.node {
            if !poisoned && script.to_string_lossy().ends_with(".poisoned.mjs") {
                continue;
            }
            let mut command = Command::new("node");
            command.arg(script).args(arguments).current_dir(&self.directory);
            commands.push((script.display().to_string(), command));
        }
        commands
    }

    /// Runs the program on every target with `arguments` and `input` on
    /// stdin. Every run must succeed, and node's standard output must be
    /// native's byte for byte. Returns native's.
    fn everywhere(&self, arguments: &[&str], input: &[u8]) -> Vec<u8> {
        self.on_targets(arguments, input, true)
    }

    /// `everywhere` but under the poisoned prelude, which checks the
    /// generated code's built-ins, not the input: a test of many inputs
    /// runs it on one of them.
    fn everywhere_but_poisoned(&self, arguments: &[&str], input: &[u8]) -> Vec<u8> {
        self.on_targets(arguments, input, false)
    }

    fn on_targets(&self, arguments: &[&str], input: &[u8], poisoned: bool) -> Vec<u8> {
        let mut native = None;
        for (name, command) in self.commands(arguments, poisoned) {
            let out = piped(command, input);
            match &native {
                None => native = Some(out),
                Some(native) => assert!(&out == native, "{name}: standard output differs from native's"),
            }
        }
        native.unwrap()
    }

    /// `everywhere`, with each run killed and failed past `limit`.
    fn everywhere_within(&self, arguments: &[&str], input: &[u8], limit: Duration) -> Vec<u8> {
        let mut native = None;
        for (name, command) in self.commands(arguments, true) {
            let (out, took) = piped_within(command, input, limit);
            eprintln!("{name} {arguments:?} on {} bytes: {took:?}", input.len());
            match &native {
                None => native = Some(out),
                Some(native) => assert!(&out == native, "{name}: standard output differs from native's"),
            }
        }
        native.unwrap()
    }
}

/// The known answers, refusals, zlib's inflate vectors, round trips at
/// every level, 1,000 damaged streams, the streaming gunzip against
/// `gunzip` (566 cases and 300 damaged streams) and the pinned CRC-32 of
/// each level's output, the same on each target.
#[test]
fn gzip_cases_on_native_and_node() {
    let directory = test_package("tests");
    let out = built(&directory, ".").everywhere(&[], b"");
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "known answers passed: 23\n\
         refusals passed: 17\n\
         unzlibAt cases passed: 18\n\
         zlib inflate vectors passed: 46\n\
         round trips: 85 passed\n\
         fuzz: 1000 damaged streams, 133 decoded, 867 refused, digest d0a2790b\n\
         streaming cases passed: 566\n\
         stream fuzz: 300 of 300 agree with gunzip\n\
         pinned: a592f60e 052b30db a2d1d1d5 05888d48 d78eb469 e481f97c ef3133bf f49f3cbd 617483a2 d50244e1\n"
    );
}

/// About 200 KiB of source-like text with long and short repeats.
fn generated() -> Vec<u8> {
    let words =
        ["fn", "let", "now", "while", "return", "gzip", "deflate", "(", ")", ":", "\n  ", "x", "0", "255"];
    let mut state: u32 = 2463534242;
    let mut text = Vec::new();
    while text.len() < 200_000 {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        text.extend_from_slice(words[state as usize % words.len()].as_bytes());
        text.push(b' ');
    }
    text
}

/// `pack <level>` gives the same bytes on every target, which the system's
/// `gzip -d` reads back; `unpack` reads what `gzip -9 -n` writes. The
/// level 9 output is within 1% of `gzip -9`'s size.
#[test]
fn gzip_reads_back_what_the_system_gzip_writes_and_the_reverse() {
    let directory = test_package("system");
    let program = built(&directory, ".");
    let text = generated();
    let gzip = available("gzip");
    if !gzip {
        eprintln!("skipping the system `gzip` checks: `gzip` is not on PATH");
    }
    for level in ["0", "1", "6", "9"] {
        let packed = program.everywhere(&["pack", level], &text);
        assert_eq!(&packed[..3], &[0x1f, 0x8b, 8], "level {level}");
        assert_eq!(&packed[4..8], &[0, 0, 0, 0], "level {level}: MTIME");
        assert_eq!(packed[9], 255, "level {level}: OS");
        if gzip {
            let mut command = Command::new("gzip");
            command.arg("-dc");
            assert!(piped(command, &packed) == text, "gzip -d of level {level}");
            if level == "9" {
                let mut command = Command::new("gzip");
                command.args(["-9", "-n", "-c"]);
                let theirs = piped(command, &text);
                assert!(
                    packed.len() * 100 <= theirs.len() * 101,
                    "level 9: {} bytes, gzip -9: {}",
                    packed.len(),
                    theirs.len()
                );
                assert!(program.everywhere(&["unpack", "1000000"], &theirs) == text, "unpack of gzip -9");
                assert!(
                    program.everywhere(&["unpackstream", "1000000"], &theirs) == text,
                    "unpackstream of gzip -9"
                );
            }
        }
    }
}

/// `gunzipStream`'s error item, through `unpackstream`: a member cut in
/// half and one over the limit fail on every target, naming why.
#[test]
fn unpackstream_refuses_on_native_and_node() {
    let directory = test_package("streamerr");
    let program = built(&directory, ".");
    let text = generated();
    let packed = program.everywhere(&["pack", "6"], &text);
    let cut = packed[..packed.len() / 2].to_vec();
    let cases: [(&[&str], &[u8], &str); 2] = [
        (&["unpackstream", "1000000"], &cut, "the deflate data ends early"),
        (&["unpackstream", "1000"], &packed, "the output is over the limit of 1000 bytes"),
    ];
    for (arguments, input, want) in cases {
        for (name, mut command) in program.commands(arguments, false) {
            // The input goes in on a thread of its own, as `piped`'s does:
            // `unpackstream` writes as it reads, so a stdin written whole
            // before its stdout is read can fill both pipes and hang.
            let mut child =
                command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            let mut stdin = child.stdin.take().unwrap();
            let data = input.to_vec();
            let writer = std::thread::spawn(move || stdin.write_all(&data).ok());
            let output = child.wait_with_output().unwrap();
            writer.join().unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                !output.status.success() && stderr.contains(want),
                "{name} {arguments:?}: {:?}\nstderr:\n{stderr}",
                output.status
            );
        }
    }
}

/// A deterministic xorshift64* stream.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number in `low..=high`.
    fn within(&mut self, low: usize, high: usize) -> usize {
        low + (self.next() % (high - low + 1) as u64) as usize
    }
}

/// Input whose only matches are planned copies, with distance codes 4 on
/// up at frequencies that fall by 1.75 a code, and codes 28 and 29 once
/// each: the rare far codes get Huffman codes of 13 bits or more, which
/// with their 13 extra bits passed the encoder's 32-bit accumulator before
/// round 2's fix, so `deflate` wrote corrupt bytes with no error (the
/// review's adv/a7 generator, made deterministic here). Fresh bytes never
/// repeat a 3-byte sequence, so nothing else matches.
fn skewed(seed: u64, codes: usize) -> Vec<u8> {
    const BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049,
        3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut data: Vec<u8> = Vec::new();
    let mut seen = vec![0u64; 1 << 18];
    let key = |a: u8, b: u8, c: u8| (a as usize) << 16 | (b as usize) << 8 | c as usize;
    let fresh = |data: &mut Vec<u8>, seen: &mut Vec<u64>, random: &mut Random| loop {
        let b = random.next() as u8;
        if data.len() < 2 {
            data.push(b);
            return;
        }
        let k = key(data[data.len() - 2], data[data.len() - 1], b);
        if seen[k / 64] & (1 << (k % 64)) == 0 {
            seen[k / 64] |= 1 << (k % 64);
            data.push(b);
            return;
        }
    };
    for _ in 0..32768 {
        fresh(&mut data, &mut seen, &mut random);
    }
    let mut plan = Vec::new();
    for (i, code) in (4..4 + codes).enumerate() {
        let count = 1.75f64.powi((codes - 1 - i) as i32).round().max(1.0) as usize;
        plan.extend(std::iter::repeat_n(code, count));
    }
    plan.extend([28, 29]);
    for i in (1..plan.len()).rev() {
        plan.swap(i, random.within(0, i));
    }
    for code in plan {
        let high = if code + 1 < 30 { BASE[code + 1] - 1 } else { 32768 };
        let distance = if code >= 20 { high } else { random.within(BASE[code], high.min(32000)) };
        let length = if distance > 4096 { 12 } else { random.within(3, distance.min(5)) };
        let start = data.len();
        for k in 0..length {
            data.push(data[start - distance + k]);
        }
        for i in start.saturating_sub(2)..data.len() - 2 {
            let k = key(data[i], data[i + 1], data[i + 2]);
            seen[k / 64] |= 1 << (k % 64);
        }
        fresh(&mut data, &mut seen, &mut random);
    }
    data
}

/// Round 2's blocker: inputs whose rare far distance codes are long. Raw
/// DEFLATE at levels 6 and 9 gives the same bytes on every target, reads
/// back to the input everywhere, and `gzip -d` reads the gzip form. Before
/// the fix, 8 of the seeds 0 to 39 corrupted at both levels, the 8 here
/// after 0: `inflate` read each raw stream back as other bytes of the same
/// length with no error, and `gzip -d` refused each gzip member with
/// "invalid compressed data--crc error". Node runs under the poisoned
/// prelude for the first seed only: the test took 226 s on a loaded build host
/// with it for every seed (round 3 review).
#[test]
fn skewed_distance_codes_round_trip_on_native_and_node() {
    let directory = test_package("skewed");
    let program = built(&directory, ".");
    let gzip = available("gzip");
    for seed in [0u64, 7, 12, 15, 16, 30, 32, 36, 37] {
        let input = skewed(seed, 15 + (seed % 2) as usize);
        let cap = input.len().to_string();
        let run = |arguments: &[&str], input: &[u8]| {
            if seed == 0 {
                program.everywhere(arguments, input)
            } else {
                program.everywhere_but_poisoned(arguments, input)
            }
        };
        for level in ["6", "9"] {
            let raw = run(&["deflate", level], &input);
            assert!(run(&["inflate", &cap], &raw) == input, "seed {seed} level {level}: inflate");
            let packed = run(&["pack", level], &input);
            assert!(run(&["unpack", &cap], &packed) == input, "seed {seed} level {level}: gunzip");
            assert!(
                run(&["unpackstream", &cap], &packed) == input,
                "seed {seed} level {level}: gunzipStream"
            );
            if gzip {
                let mut command = Command::new("gzip");
                command.arg("-dc");
                assert!(piped(command, &packed) == input, "seed {seed} level {level}: gzip -d");
            }
        }
    }
}

/// LSB-first bits for a hand-made DEFLATE stream.
#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    acc: u64,
    held: u32,
}

impl BitWriter {
    fn put(&mut self, value: u64, count: u32) {
        self.acc |= value << self.held;
        self.held += count;
        while self.held >= 8 {
            self.bytes.push(self.acc as u8);
            self.acc >>= 8;
            self.held -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.held > 0 {
            self.bytes.push(self.acc as u8);
        }
        self.bytes
    }
}

/// A gzip member of empty output around the raw stream `body`.
fn member(body: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    out.extend_from_slice(body);
    out.extend_from_slice(&[0; 8]);
    out
}

/// Round 2's major: input that costs the decoder much more than its size
/// says. Each must decode on every target within a limit, where before
/// round 2 a flood of empty fixed blocks took 1.8 s natively and 89 s on
/// node a 100 KB (each block rebuilt both fixed codes), and a run of one
/// byte was copied a byte at a time. The limits are loose, for a loaded
/// machine; the times print with `--nocapture`. Round 3's major: the fixed
/// blocks have a limit of their own, 15 s. Each block bound its decode
/// tables to locals, which node copies, and under the poisoned prelude
/// those copies made 300 KB of fixed blocks take 32.5 s; now 0.23 s.
#[test]
fn floods_decode_in_bounded_time_on_native_and_node() {
    let directory = test_package("floods");
    let program = built(&directory, ".");
    let limit = Duration::from_secs(60);
    let fixed_limit = Duration::from_secs(15);
    // 300 KB of empty fixed blocks, 10 bits each: BFINAL, BTYPE 01, and
    // the 7-bit end code 0000000.
    let blocks = 240_000;
    let mut bits = BitWriter::default();
    for i in 0..blocks {
        bits.put(if i == blocks - 1 { 1 } else { 0 }, 1);
        bits.put(1, 2);
        bits.put(0, 7);
    }
    let fixed = bits.finish();
    assert_eq!(program.everywhere_within(&["inflate", "0"], &fixed, fixed_limit), b"");
    assert_eq!(program.everywhere_within(&["unpack", "0"], &member(&fixed), fixed_limit), b"");
    // 300 KB of gzip members, each an empty fixed block (03 00).
    let members: Vec<u8> = (0..15_000).flat_map(|_| member(&[3, 0])).collect();
    assert_eq!(program.everywhere_within(&["unpack", "0"], &members, limit), b"");
    // 16 MiB of one byte, from 106 KB of fixed-code matches of 258 at
    // distance 1: the literal 0 (8-bit code 00110000), then each match is
    // length symbol 285 (8-bit code 11000101) and distance code 0 (5 bits
    // 00000), the codes written most significant bit first.
    let size = 16 << 20;
    let reversed = |code: u64, count: u32| (0..count).fold(0, |r, i| r << 1 | (code >> i) & 1);
    let mut bits = BitWriter::default();
    bits.put(1, 1);
    bits.put(1, 2);
    bits.put(reversed(0b0011_0000, 8), 8);
    let mut made = 1;
    while made + 258 <= size {
        bits.put(reversed(0b1100_0101, 8), 8);
        bits.put(0, 5);
        made += 258;
    }
    while made < size {
        bits.put(reversed(0b0011_0000, 8), 8);
        made += 1;
    }
    bits.put(0, 7);
    let zeros = bits.finish();
    let cap = size.to_string();
    assert!(program.everywhere_within(&["inflate", &cap], &zeros, limit) == vec![0u8; size]);
}

/// With the scrub's switch on, node's
/// standard output that its reader has not caught up with waits on this
/// thread, as main's writer waits, when `Array.prototype` has an index
/// setter (`$scrubTimerSafe`): a node timer's dispatch writes array
/// indices through `Array.prototype` (node's `pushAsyncContext`), which
/// the poisoned prelude stops. A pack of 4,000,000 bytes at level 0
/// gives as many out, more than a pipe holds. Its mutant always takes the
/// retry timer, and the poisoned run fails.
///
/// The mutant must meet a full pipe to reach the timer, so the test
/// reads none of its standard output until the mutant says on standard
/// error that its write stalled: the mutant writes `RETRY_ARMED` once,
/// where the retry's choice was, which `$scrubArmRetry` reaches only
/// after `$scrubDirectStalled()` (a write that met EAGAIN). That is the
/// signal, not a wait: a reader that kept up, as `wait_with_output`'s
/// did, never stalled the write, and the mutant survived by timing alone
/// (wide run a63438cc94bc795d). A mutant that never says it is a failure
/// of the test, and so is one still running after 60 s.
#[test]
fn a_large_output_never_waits_on_a_node_timer_under_the_poisoned_prelude() {
    const RETRY_ARMED: &str = "lsc-test: the retry timer is armed\n";
    let directory = test_package("large-output");
    let program = built(&directory, ".");
    let data: Vec<u8> = (0..4_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    let packed = program.everywhere(&["pack", "0"], &data);
    assert!(packed.len() > data.len(), "{} bytes", packed.len());
    let Some(poisoned) = program.node.iter().find(|s| s.to_string_lossy().ends_with(".poisoned.mjs")) else {
        return;
    };
    let js = std::fs::read_to_string(poisoned).unwrap();
    let from = "  if (!$scrubTimerSafe()) return $scrubBlockDrain();\n";
    assert_eq!(js.matches(from).count(), 1, "the script holds the retry's choice once");
    let mark = format!(
        "  if (globalThis.lscTestArmed !== 1) {{ globalThis.lscTestArmed = 1; $fsWriteSync(2, {:?}); }}\n",
        RETRY_ARMED
    );
    let mutant = directory.join("program.always-timer.poisoned.mjs");
    std::fs::write(&mutant, js.replacen(from, &mark, 1)).unwrap();
    let mut command = Command::new("node");
    command.arg(&mutant).args(["pack", "0"]).current_dir(&directory);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(&data));
    let (armed, stalled) = std::sync::mpsc::channel();
    let errors = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut told = false;
        while let Ok(n) = std::io::Read::read(&mut stderr, &mut chunk) {
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..n]);
            if !told && String::from_utf8_lossy(&bytes).contains(RETRY_ARMED) {
                told = true;
                let _ = armed.send(());
            }
        }
        bytes
    });
    let limit = Duration::from_secs(60);
    let start = Instant::now();
    let said = stalled.recv_timeout(limit).is_ok();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut bytes);
        bytes
    });
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let out = reader.join().unwrap();
    let err = errors.join().unwrap();
    let _ = writer.join().unwrap();
    assert!(said, "the mutant's write never stalled: {}", String::from_utf8_lossy(&err));
    assert!(
        !status.is_some_and(|s| s.success()) || out != packed,
        "mutant always-timer survived: {}",
        String::from_utf8_lossy(&err)
    );
    println!("mutant always-timer: caught (status {status:?})");
}

const SCRIPT: &str = concat!(
    "import lsc/gzip

fn main[log]() -> null | ParseError | IoError:
  bundle = \"{\\\"messages\\\": [\\\"hello\\\", \\\"hello again\\\", \\\"hello once more\\\"]}\".bytes()
  packed = gzip.gzip(bundle, 9)
  log(packed.length())
  log(gzip.gunzip(packed, 1048576)!.textLossy())
  log(gzip.crc32(\"123456789\".bytes()).text(radix: 16))
  log(gzip.inflate(gzip.deflate(bundle, 1), 1000)! == bundle)
  log(gzip.unzlib(gzip.zlib(bundle, 6), 1000)! == bundle)
  small = gzip.gunzip(packed, 10)
  if small is IoError: log(kindOf(small) + \": \" + small.message)
  bad = gzip.gunzip(\"not gzip\".bytes(), 100)
  if bad is ParseError: log(bad.at.text() + \": \" + bad.message)
  null
",
    kind_of!()
);

/// A prod script imports the embedded package by its name, with no
/// manifest, and gets the same answers on both targets: the friction
/// log's item 7, "no compression: no gzip/deflate, no CRC32", as found.
#[test]
fn a_script_imports_lsc_gzip_on_native_and_node() {
    let directory = scratch("script");
    std::fs::write(directory.join("main.lsc"), SCRIPT).unwrap();
    let out = built(&directory, "main.lsc").everywhere(&[], b"");
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "64\n\
         {\"messages\": [\"hello\", \"hello again\", \"hello once more\"]}\n\
         cbf43926\n\
         true\n\
         true\n\
         tooLarge: the output is over the limit of 10 bytes\n\
         0: not gzip data: it does not start with the bytes 1f 8b\n"
    );
}

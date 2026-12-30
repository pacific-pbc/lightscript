//! `hash.sha256` in hardware (with a macOS follow-up):
//! on x86_64 and arm64 Linux and arm64 macOS, `Sha256.update`'s whole blocks go to runtime/bytes.lsc's
//! `lsc_sha256_blocks`, which folds them with the CPU's SHA-256
//! instructions (SHA-NI, or arm64's SHA2) where it has them; the
//! LightScript compression of compiler/lsc/carried/hash.lsc runs where it
//! has none, where the kill switch, `LSC_SHA256_SCALAR=1`, asks for it,
//! and on every other target. On a Linux host whose CPU has the
//! instructions, and on an arm64 Mac, both paths run here, through the
//! switch, and give the same digests (on an x86_64 or arm64 Linux CPU
//! without them, both runs are the LightScript's; on other targets these
//! native runs are skipped):
//!
//! 1. FIPS 180-4's examples (and NIST's CAVP short and long messages'
//!    first answers): "abc", the empty message, the 448-bit and 896-bit
//!    messages and the million `a`s, each fed whole and in pieces.
//! 2. 1,000 lengths from 0 to 10,000 bytes, drawn from a fixed seed, with
//!    the padding's edges and 1 MB, each message fed whole and in pieces
//!    of changing sizes: both paths agree, and agree with `sha256sum`
//!    where it is on PATH (else with tests/support/sha256.rs).
//! 3. The same program built for arm64 Linux, run where the kernel runs
//!    it (natively, or through qemu-user's binfmt handler), or through
//!    `qemu-aarch64` on PATH; else skipped, unless `LSC_ARM64_RUNS` (as
//!    tests/compiler_lsc_n9.rs's arm64 runs) or `LSC_QEMU_AARCH64_RUNS`
//!    (tests/runtime_byte_scan_arm64.rs) is set.
//! 4. Each build holds its loop: the x86_64 build SHA-NI's `sha256rnds2`,
//!    the arm64 build SHA2's `sha256h`, wherever the test runs. Where the
//!    build runs on a CPU with the instructions (`sha_ni` on x86_64; an
//!    arm64 host whose CPU has SHA2), the hardware path is the faster one,
//!    so the switch's two sides are different code, not one path twice;
//!    under qemu-user, on another host's CPU, qemu's own log shows the
//!    arm64 build's `sha256h` running without the switch and not with it,
//!    as a speed ratio there is qemu's, not the CPU's.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The kill switch's variable (runtime/bytes.lsc, `sha256SwitchName`).
const SWITCH: &str = "LSC_SHA256_SCALAR";

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hash_hardware").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn succeeded(what: &str, output: Output) -> String {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    );
    text(&output.stdout)
}

/// `source` built with `lsc build` (for `target`, where one is given) in a
/// fresh directory `name`: the executable's path.
fn built(name: &str, source: &str, target: Option<&str>) -> PathBuf {
    let dir = workspace(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let mut args = vec!["build"];
    if let Some(target) = target {
        args.extend(["--target", target]);
    }
    args.extend(["main.lsc", "-o", "main"]);
    let output = Command::new(lsc_test_compiler::path()).current_dir(&dir).args(&args).output().unwrap();
    succeeded(&format!("{name}: lsc build"), output);
    dir.join("main")
}

/// `program` run with `args`, with the kill switch set (`scalar`) or
/// not: its standard output, or null where nothing here runs it. Where
/// the kernel refuses it (ENOEXEC, os error 8: an arm64 build on a host
/// with no binfmt_misc handler), it runs through `qemu-aarch64` or
/// `qemu-aarch64-static` on PATH, as our CI's hosts carry it
/// (tests/runtime_byte_scan_arm64.rs). `arm64` with
/// `LSC_QEMU_AARCH64_RUNS` set goes through qemu on PATH alone.
fn run(program: &Path, args: &[String], scalar: bool) -> Option<String> {
    let what = format!("{} (scalar: {scalar})", program.display());
    // An ELF whose e_machine is AArch64 (183).
    let arm64 = std::fs::read(program)
        .is_ok_and(|b| b.len() > 19 && b[..4] == *b"\x7fELF" && b[18] == 183 && b[19] == 0);
    if !(arm64 && std::env::var_os("LSC_QEMU_AARCH64_RUNS").is_some()) {
        let mut command = Command::new(program);
        command.args(args).env_remove(SWITCH);
        if scalar {
            command.env(SWITCH, "1");
        }
        match command.output() {
            Ok(output) => return Some(succeeded(&what, output)),
            Err(error) if error.raw_os_error() == Some(8) => {}
            Err(error) => panic!("{}: {error}", program.display()),
        }
    }
    for qemu in ["qemu-aarch64", "qemu-aarch64-static"] {
        let mut command = Command::new(qemu);
        command.arg(program).args(args).env_remove(SWITCH);
        if scalar {
            command.env(SWITCH, "1");
        }
        match command.output() {
            Ok(output) => return Some(succeeded(&format!("{qemu} {what}"), output)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("{qemu} {}: {error}", program.display()),
        }
    }
    None
}

/// Item 1's program: each message's digest fed whole, then fed in pieces
/// of 1, 3, 7, 63, 64, 65 and 129 bytes going round.
const VECTORS: &str = "fn pieces(data: Bytes) -> str:
  sizes = [1, 3, 7, 63, 64, 65, 129]
  mut h = hash.sha256()
  let at = 0
  let k = 0
  while at < data.length():
    step = sizes.get(k % sizes.length()) ?: 1
    end = if at.add(step, saturate) > data.length(): data.length() else: at.add(step, saturate)
    now h.update(data.slice(at, end) ?: Bytes())
    now at = end
    now k = k.add(1, saturate)
  h.finish().hex()

fn shown(data: Bytes) -> str:
  f'${hash.sha256(data).finish().hex()} ${pieces(data)}'

fn main[log]():
  log(shown(\"abc\".bytes()))
  log(shown(\"\".bytes()))
  log(shown(\"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq\".bytes()))
  log(shown(\"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu\".bytes()))
  mut million = Bytes.withCapacity(1000000)
  let i = 0
  while i < 1000000:
    now million.push(uint8(97))
    now i = i.add(1, saturate)
  log(shown(million))
";

/// FIPS 180-4's (and its examples') SHA-256 digests of `VECTORS`'
/// messages, in order.
const VECTOR_DIGESTS: [&str; 5] = [
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
    "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1",
    "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
];

/// What `VECTORS` should print: each digest twice, whole and in pieces.
fn vector_lines() -> String {
    VECTOR_DIGESTS.iter().map(|d| format!("{d} {d}\n")).collect()
}

/// Item 2's program: for each length its arguments name, the message
/// `message(n)`, then its digest fed whole and in pieces.
const LENGTHS: &str = "fn message(n: int) -> Bytes:
  mut out = Bytes.withCapacity(n)
  let x = uint32(n.bitAnd(65535).to(uint32, wrap))
  let i = 0
  while i < n:
    now x = x.mul(uint32(1103515245), wrap).add(uint32(12345), wrap)
    now out.push(x.shiftRight(16).bitAnd(255).to(uint8, wrap))
    now i = i.add(1, saturate)
  out

fn pieces(data: Bytes) -> str:
  mut h = hash.sha256()
  let at = 0
  let step = 1
  while at < data.length():
    end = if at.add(step, saturate) > data.length(): data.length() else: at.add(step, saturate)
    now h.update(data.slice(at, end) ?: Bytes())
    now at = end
    now step = step.mul(5, saturate).add(3, saturate) % 9973
  h.finish().hex()

fn main[args, log]():
  for word in args.list():
    n = int.parse(word)
    if n is int:
      data = message(n)
      log(f'${n} ${hash.sha256(data).finish().hex()} ${pieces(data)}')
";

/// `LENGTHS`' `message(n)`.
fn message(n: usize) -> Vec<u8> {
    let mut x = (n & 65535) as u32;
    (0..n)
        .map(|_| {
            x = x.wrapping_mul(1103515245).wrapping_add(12345);
            (x >> 16) as u8
        })
        .collect()
}

/// Item 2's lengths: the padding's and the blocks' edges, 1,000 drawn
/// from 0 to 10,000 with a fixed seed, and 1 MB.
fn lengths() -> Vec<usize> {
    let mut out = vec![0, 1, 55, 56, 63, 64, 65, 119, 120, 127, 128, 129, 191, 192, 1023, 1024, 10000];
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    for _ in 0..1000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push((x % 10001) as usize);
    }
    out.push(1_000_000);
    out
}

/// The SHA-256 of each of `messages`, by `sha256sum` where it runs, else
/// by tests/support/sha256.rs.
fn reference_digests(name: &str, messages: &[Vec<u8>]) -> Vec<String> {
    let dir = workspace(&format!("{name}-files"));
    let paths: Vec<PathBuf> = messages
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let path = dir.join(format!("m{i}"));
            std::fs::write(&path, m).unwrap();
            path
        })
        .collect();
    let summed = Command::new("sha256sum")
        .current_dir(&dir)
        .args(paths.iter().map(|p| p.file_name().unwrap()))
        .output();
    match summed {
        Ok(output) if output.status.success() => {
            let lines = text(&output.stdout);
            let digests: Vec<String> =
                lines.lines().map(|line| line.split_whitespace().next().unwrap_or("").to_string()).collect();
            assert_eq!(digests.len(), messages.len(), "sha256sum's lines:\n{lines}");
            digests
        }
        _ => {
            eprintln!("hash_hardware: no sha256sum here, so the digests are tests/support/sha256.rs's");
            messages.iter().map(|m| sha256::hex(&sha256::digest(m))).collect()
        }
    }
}

/// What `LENGTHS` should print for `lengths`.
fn length_lines(name: &str, lengths: &[usize]) -> String {
    let messages: Vec<Vec<u8>> = lengths.iter().map(|&n| message(n)).collect();
    let digests = reference_digests(name, &messages);
    lengths.iter().zip(digests).map(|(n, d)| format!("{n} {d} {d}\n")).collect()
}

/// The lines of `got` that differ from `want`'s, for a short message.
fn first_difference(got: &str, want: &str) -> String {
    for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        if g != w {
            return format!("line {}: got\n  {g}\nwant\n  {w}", i + 1);
        }
    }
    format!("{} lines, want {}", got.lines().count(), want.lines().count())
}

/// Runs `program` both ways and checks each against `want`.
fn both_ways(program: &Path, args: &[String], want: &str) -> bool {
    let Some(hardware) = run(program, args, false) else { return false };
    let scalar = run(program, args, true).expect("the program ran once, then not");
    assert!(hardware == want, "the hardware path: {}", first_difference(&hardware, want));
    assert!(scalar == want, "the scalar path: {}", first_difference(&scalar, want));
    true
}

/// Where nothing here runs an arm64 build (the kernel refuses it and no
/// qemu-aarch64 is on PATH): a skip, unless `LSC_ARM64_RUNS` or
/// `LSC_QEMU_AARCH64_RUNS` says this host runs them.
fn arm64_skipped(what: &str) {
    for var in ["LSC_ARM64_RUNS", "LSC_QEMU_AARCH64_RUNS"] {
        assert!(
            std::env::var_os(var).is_none(),
            "{what}: nothing here runs the arm64 build (no binfmt_misc entry, no qemu-aarch64 on PATH), and {var} says this host runs them"
        );
    }
    eprintln!("hash_hardware: {what}: this host runs no arm64 build, so it is skipped");
}

/// Whether this host's own target has the hardware path built in: x86_64
/// and arm64 Linux and arm64 macOS (runtime/bytes.lsc's head).
fn native() -> bool {
    cfg!(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))
        || cfg!(all(target_os = "macos", target_arch = "aarch64"))
}

/// Item 1, natively.
#[test]
fn fips_180_4s_examples_hash_the_same_both_ways() {
    if !native() {
        return;
    }
    let program = built("vectors", VECTORS, None);
    assert!(both_ways(&program, &[], &vector_lines()));
}

/// Item 2, natively.
#[test]
fn every_length_hashes_as_sha256sum_does_both_ways() {
    if !native() {
        return;
    }
    let program = built("lengths", LENGTHS, None);
    let lengths = lengths();
    let args: Vec<String> = lengths.iter().map(|n| n.to_string()).collect();
    assert!(both_ways(&program, &args, &length_lines("lengths", &lengths)));
}

/// Item 3: items 1 and 2 built for arm64 Linux.
#[test]
fn the_arm64_build_hashes_the_same_both_ways() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let vectors = built("vectors-arm64", VECTORS, Some("arm64-linux"));
    if !both_ways(&vectors, &[], &vector_lines()) {
        return arm64_skipped("vectors");
    }
    let program = built("lengths-arm64", LENGTHS, Some("arm64-linux"));
    // A tenth of the lengths, and 1 MB: under qemu each run is slower.
    let lengths: Vec<usize> = lengths().into_iter().step_by(10).chain([1_000_000]).collect();
    let args: Vec<String> = lengths.iter().map(|n| n.to_string()).collect();
    assert!(both_ways(&program, &args, &length_lines("lengths-arm64", &lengths)));
}

/// Item 4 for x86_64: what the build holds, and on a CPU with SHA-NI, that its
/// hardware path is the faster one. The program hashes 64 MiB three times
/// and prints the fastest in microseconds; the hardware path ran at about
/// 9 times the scalar's on a build host (AMD EPYC, Nov 24 2026), and this asks
/// only for 2 times, the best of three runs each, so a loaded host still
/// passes.
#[test]
fn the_x86_64_build_runs_sha_ni_where_the_cpu_has_it() {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return;
    }
    let program = built("speed", SPEED, None);
    let bytes = std::fs::read(&program).unwrap();
    // `sha256rnds2 %xmm0, %xmm1, %xmm2`, the loop's first round's.
    assert!(bytes.windows(4).any(|w| w == [0x0f, 0x38, 0xcb, 0xd1]), "the x86_64 build holds no SHA-NI loop");
    let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    if !cpuinfo.split_whitespace().any(|word| word == "sha_ni") {
        eprintln!("hash_hardware: this CPU has no sha_ni, so only the scalar path runs here");
        return;
    }
    let hardware = speed(&program, &[], SPEED_DIGEST, false).unwrap();
    let scalar = speed(&program, &[], SPEED_DIGEST, true).unwrap();
    assert!(
        hardware.saturating_mul(2) <= scalar,
        "the hardware path took {hardware} us and the scalar {scalar} us, under twice as fast"
    );
}

/// Item 4's program: `n` bytes of `i % 251` (its argument; 64 MiB where it
/// has none), hashed three times; the digest and the fastest time in
/// microseconds.
const SPEED: &str = "fn main[args, log, clock]():
  n = int.parse(args.list().get(0) ?: \"67108864\") catch 67108864
  mut data = Bytes.withCapacity(n)
  let i = 0
  while i < n:
    now data.push((i % 251).to(uint8, wrap))
    now i = i.add(1, saturate)
  let best = 9223372036854775807
  let digest = \"\"
  let k = 0
  while k < 3:
    start = clock.monoNs()
    now digest = hash.sha256(data).finish().hex()
    took = clock.monoNs().sub(start, saturate) / 1000
    if took < best: now best = took
    now k = k.add(1, saturate)
  log(f'${digest} ${best}')
";

/// Item 4's program that parks: `SPEED` after a `clock.sleepMs(1)`. It was
/// the one of the three scheduled on macOS before the change that schedules
/// every Mac program, so it runs `lsc.start` as the other two now do.
const SCHEDULED: &str = "fn main[args, log, clock]():
  await clock.sleepMs(1)
  n = int.parse(args.list().get(0) ?: \"67108864\") catch 67108864
  mut data = Bytes.withCapacity(n)
  let i = 0
  while i < n:
    now data.push((i % 251).to(uint8, wrap))
    now i = i.add(1, saturate)
  let best = 9223372036854775807
  let digest = \"\"
  let k = 0
  while k < 3:
    start = clock.monoNs()
    now digest = hash.sha256(data).finish().hex()
    took = clock.monoNs().sub(start, saturate) / 1000
    if took < best: now best = took
    now k = k.add(1, saturate)
  log(f'${digest} ${best}')
";

/// SHA-256 of `SPEED`'s 64 MiB, and of its 16 MiB (`ARM64_SPEED_BYTES`).
const SPEED_DIGEST: &str = "98dc891b284e4d84ac25b0c0a24fdbe39a7f0dbd643ad5e8aa06e02fc6258254";
const SPEED_DIGEST_16: &str = "287507f403176f1f5b22b9a4d9cb49f7d7f88ac19e406b5ae87ce109564846bd";

/// The bytes the arm64 run of `SPEED` hashes: under qemu, 64 MiB takes
/// seconds a run.
const ARM64_SPEED_BYTES: &str = "16777216";

/// The bytes `SPEED` hashes under qemu's instruction log
/// (qemu_shows_sha256h): 64 whole blocks.
const QEMU_LOG_BYTES: &str = "4096";

/// `program` (`SPEED`) run with `args` one way: the fastest time it gives,
/// after its digest is checked against `digest`; null where nothing here
/// runs it (`run`).
fn speed(program: &Path, args: &[String], digest: &str, scalar: bool) -> Option<u64> {
    let out = run(program, args, scalar)?;
    let mut words = out.split_whitespace();
    assert_eq!(words.next().unwrap_or(""), digest, "{}'s digest (scalar: {scalar})", program.display());
    Some(words.next().and_then(|w| w.parse().ok()).unwrap_or(u64::MAX))
}

/// The qemu-user that runs arm64 builds here, for its instruction log: the
/// binary binfmt_misc's `qemu-aarch64` entry names, with its links
/// resolved (the entry's own name, `aarch64-binfmt-P`, makes qemu read its
/// arguments the binfmt way, so it can't be run by that name), else
/// `qemu-aarch64` or `qemu-aarch64-static` on PATH.
fn qemu_aarch64() -> Option<PathBuf> {
    let entry = std::fs::read_to_string("/proc/sys/fs/binfmt_misc/qemu-aarch64").unwrap_or_default();
    if let Some(path) = entry.lines().find_map(|l| l.strip_prefix("interpreter "))
        && let Ok(real) = std::fs::canonicalize(path)
    {
        return Some(real);
    }
    for qemu in ["qemu-aarch64", "qemu-aarch64-static"] {
        let found = Command::new("sh").args(["-c", &format!("command -v {qemu}")]).output().ok()?;
        let path = text(&found.stdout).trim().to_string();
        if found.status.success() && !path.is_empty() {
            return Some(PathBuf::from(path));
        }
    }
    None
}

/// Whether qemu-user's log of the code it translated (`-d in_asm`) shows
/// `sha256h q22, q23, v25.4s`, the SHA2 loop's first round's: by name,
/// where qemu has a disassembler, or else as its word, 0x5e1942f6, in the
/// `OBJD-T:` lines' hex of each block's bytes, read a whole 4-byte word at
/// a time from the line's start (an instruction's), so no word is matched
/// across two instructions. qemu translates a block only when it runs, so
/// this shows the instruction ran, not just that the build holds it.
fn qemu_ran_sha256h(log: &str) -> bool {
    let word = hex4(&0x5e19_42f6u32.to_le_bytes());
    log.lines().any(|line| {
        if line.contains("sha256h") {
            return true;
        }
        let Some(hex) = line.trim().strip_prefix("OBJD-T:") else { return false };
        let hex = hex.trim();
        (0..hex.len() / 8).any(|i| hex.get(i * 8..i * 8 + 8) == Some(word.as_str()))
    })
}

fn hex4(bytes: &[u8; 4]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `program` run once under `qemu` with its instruction log, the kill
/// switch set (`scalar`) or not: its digest, and whether the log shows
/// `sha256h` ran.
fn qemu_shows_sha256h(qemu: &Path, program: &Path, args: &[String], scalar: bool) -> (String, bool) {
    let log = program.with_extension(if scalar { "scalar.in_asm" } else { "hardware.in_asm" });
    let mut command = Command::new(qemu);
    command.args(["-d", "in_asm", "-D"]).arg(&log).arg(program).args(args).env_remove(SWITCH);
    if scalar {
        command.env(SWITCH, "1");
    }
    let what = format!("{} -d in_asm {} (scalar: {scalar})", qemu.display(), program.display());
    let out = succeeded(&what, command.output().unwrap_or_else(|e| panic!("{what}: {e}")));
    let digest = out.split_whitespace().next().unwrap_or("").to_string();
    let ran =
        qemu_ran_sha256h(&std::fs::read_to_string(&log).unwrap_or_else(|e| panic!("{}: {e}", log.display())));
    (digest, ran)
}

/// Item 4 for arm64 Linux: the build holds the SHA2 loop, wherever this
/// runs; and where it runs, the hardware path is the one that runs it.
/// On an arm64 host it is also faster: 1.2 times, the best of three
/// hashes each. Under qemu-user a speed ratio says little: qemu runs
/// `sha256h` through a helper, so the gain is qemu's and the host's, not
/// the CPU's. On a build host (Nov 24 2026) 16 MiB took 291 ms with the
/// instructions and 423 ms with the switch, 1.45 times, but loaded CI
/// hosts measured 1.10 to 1.19 times on Nov 27 and 28 (runs f9ebc1ef,
/// e3f55175 and 81df3afc), so the 1.2 bar failed one run in a few and
/// our CI quarantined the test. So under qemu the test reads qemu's own
/// log instead (qemu_ran_sha256h): `sha256h` runs without the switch and
/// not with it. That needs no timing, so a loaded host passes too.
#[test]
fn the_arm64_build_runs_sha2_where_it_runs() {
    let program = built("speed-arm64", SPEED, Some("arm64-linux"));
    let bytes = std::fs::read(&program).unwrap();
    // `sha256h q22, q23, v25.4s`, the loop's first round's: the word
    // 0x5e1942f6, as clang 18 (`-march=armv8-a+sha2`) encodes it.
    assert!(
        bytes.windows(4).any(|w| w == 0x5e19_42f6u32.to_le_bytes()),
        "the arm64 build holds no SHA2 loop"
    );
    if !cfg!(target_os = "linux") {
        return;
    }
    let args = [ARM64_SPEED_BYTES.to_string()];
    if !cfg!(target_arch = "aarch64") {
        let Some(qemu) = qemu_aarch64() else {
            return arm64_skipped("sha256h under qemu");
        };
        // 4 KiB, 64 blocks, is enough for the loop to run: the log shows
        // what ran, however long it took, and 16 MiB under the log took
        // about two minutes on a build host.
        let small = [QEMU_LOG_BYTES.to_string()];
        let (hardware, ran) = qemu_shows_sha256h(&qemu, &program, &small, false);
        assert!(ran, "{}: qemu's log shows no sha256h ran without {SWITCH}", program.display());
        let (scalar, ran) = qemu_shows_sha256h(&qemu, &program, &small, true);
        assert!(!ran, "{}: qemu's log shows sha256h ran with {SWITCH}=1", program.display());
        assert_eq!(
            hardware,
            scalar,
            "{}: the two paths' digests of {QEMU_LOG_BYTES} bytes",
            program.display()
        );
        return;
    }
    let Some(hardware) = speed(&program, &args, SPEED_DIGEST_16, false) else {
        return arm64_skipped("speed");
    };
    let scalar = speed(&program, &args, SPEED_DIGEST_16, true).expect("the program ran once, then not");
    assert!(
        hardware.saturating_mul(6) <= scalar.saturating_mul(5),
        "the arm64 hardware path took {hardware} us and the scalar {scalar} us, under 1.2 times as fast"
    );
}

/// qemu_ran_sha256h reads whole words from each `OBJD-T:` line's start, and
/// a disassembler's name.
#[test]
fn the_qemu_log_reader_matches_whole_words() {
    assert!(qemu_ran_sha256h("IN:\nOBJD-T: 290300d0f642195e29013b91\n"));
    assert!(qemu_ran_sha256h("0x00400160:  sha256h  q22, q23, v25.4s\n"));
    // The word's hex across two instructions, at a nibble or byte offset; a
    // block without it; and its hex outside an `OBJD-T:` line.
    assert!(!qemu_ran_sha256h("OBJD-T: 2f642195e0000000\n"));
    assert!(!qemu_ran_sha256h("OBJD-T: 00f642195e000000\n"));
    assert!(!qemu_ran_sha256h("OBJD-T: 290300d029013b9149d01bd5\n"));
    assert!(!qemu_ran_sha256h("f642195e\n"));
}

/// Item 4 for arm64 macOS, where the kill switch now reaches every
/// program (runtime/bytes.lsc, `switchValue`). Three programs that name no `env`, each of whose arm64
/// macOS builds must hold the SHA2 loop, wherever this runs. Since the scheduling change
/// every arm64 macOS program is scheduled (compiler/lsc/units.lsc,
/// `schedulesEveryProgram`), so all three run `lsc.start`, their `getenv`
/// is the weak null function, and each reads the switch through
/// `lsc.environment_value`, from what `lsc.start` recorded:
/// - `PLAIN` (`main[log]` alone) and `SPEED`, which lsc scheduled on
///   macOS only from that change on; before, neither ran `lsc.start`, and each
///   read the switch through lsc's own `getenv`.
/// - `SCHEDULED`, `SPEED` with a `clock.sleepMs(1)` first, which parks its
///   task and so was scheduled before that change too (`isScheduled`). It is
///   now redundant with `SPEED`, and kept so that the test still covers a
///   program that parks.
///
/// Each program's lowering for arm64 macOS calls the scheduler,
/// `lsc_scheduler_run`. On an arm64 Mac each runs both ways and must be
/// slower with the switch, the digest the same. Were the switch not to
/// reach a program, both its runs would take the hardware path, at the
/// same speed.
#[test]
fn the_arm64_macos_build_holds_the_sha2_loop_and_its_switch_works() {
    let mut programs = Vec::new();
    for (name, source, scheduled) in
        [("plain", PLAIN, true), ("speed", SPEED, true), ("scheduled", SCHEDULED, true)]
    {
        let program = built(&format!("{name}-macos"), source, Some("arm64-macos"));
        let bytes = std::fs::read(&program).unwrap();
        assert!(
            bytes.windows(4).any(|w| w == 0x5e19_42f6u32.to_le_bytes()),
            "{name}'s arm64 macOS build holds no SHA2 loop"
        );
        let dir = program.parent().unwrap();
        let lowered = Command::new(lsc_test_compiler::path())
            .current_dir(dir)
            .args(["--lower", "--target", "arm64-macos", "main.lsc"])
            .output()
            .unwrap();
        let lowered = succeeded(&format!("{name}: lsc --lower"), lowered);
        assert_eq!(
            lowered.contains("lsc_scheduler_run"),
            scheduled,
            "{name}'s arm64 macOS build: scheduled should be {scheduled}"
        );
        programs.push((name, program));
    }
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return;
    }
    for (name, program) in &programs {
        if *name == "plain" {
            continue;
        }
        let hardware = speed(program, &[], SPEED_DIGEST, false).unwrap();
        let scalar = speed(program, &[], SPEED_DIGEST, true).unwrap();
        assert!(
            hardware.saturating_mul(2) <= scalar,
            "{name} on this Mac: the hardware path took {hardware} us and the scalar {scalar} us, under twice as fast"
        );
    }
    let plain = &programs[0].1;
    let wall = |scalar: bool| -> std::time::Duration {
        (0..2)
            .map(|_| {
                let start = std::time::Instant::now();
                let out = run(plain, &[], scalar).unwrap();
                let took = start.elapsed();
                assert_eq!(out.trim(), SPEED_DIGEST, "PLAIN's digest (scalar: {scalar})");
                took
            })
            .min()
            .unwrap()
    };
    let (hardware, scalar) = (wall(false), wall(true));
    assert!(
        hardware * 3 <= scalar * 2,
        "PLAIN on this Mac: {hardware:?} without the switch and {scalar:?} with it: the switch didn't reach it"
    );
}

/// Item 4's program that names nothing but `log`, the shape a review
/// named, scheduled on macOS like every program since the scheduling change: `SPEED`'s
/// 64 MiB, hashed three times; the digest.
const PLAIN: &str = "fn main[log]():
  n = 67108864
  mut data = Bytes.withCapacity(n)
  let i = 0
  while i < n:
    now data.push((i % 251).to(uint8, wrap))
    now i = i.add(1, saturate)
  let digest = \"\"
  let k = 0
  while k < 3:
    now digest = hash.sha256(data).finish().hex()
    now k = k.add(1, saturate)
  log(digest)
";

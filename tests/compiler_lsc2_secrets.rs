//! Risk 4 of lsc2's register-allocation design
//! ("Secrets left on the stack", S2) on lsc2's own code: the guarantees that
//! tests/ed25519.rs and tests/l8_crypto.rs once checked on clang's build of
//! the ed25519 and `crypto` units, checked on the code lsc2 makes of them, with
//! its register allocator on and off. Its checks of clang's build, which
//! the Rust lsc compiled, went with the Rust lsc's sources.
//!
//! lsc2 writes no object to link into a Rust driver, so each check is a
//! program that lsc2 builds against a copy of runtime/ in which each entry's
//! export is taken by an entry of the test's own
//! (tests/compiler_lsc2_secrets/): the program's calls go the way every
//! program's go, through `lsc_system_call` to an I/O thread's stack.
//!
//! The stack probe, for x86_64 and arm64 Linux: its entry runs the step
//! alone and then the real entry, each on a region of stack painted with
//! one byte, in one `asm` block that also stores the registers just before
//! and just after the call. Each run's record, on standard error, holds the
//! region and the registers. For each run the test finds:
//! 1. its peak: how far below the call's stack pointer it wrote;
//! 2. the secret 8-byte words left anywhere in the region, in either byte
//!    order (`ed25519_secrets`, `crypto_secrets`);
//! 3. the general registers that hold a secret word, or the 4 bytes of one
//!    with the top half clear, and the vector registers that hold a secret
//!    word;
//! 4. for an entry, each register the wipe should have changed and did not
//!    (`wipe_breaks`): it must leave every register a call may change 0,
//!    or as it was before the call, and every one a call keeps as it was
//!    before the call, d8 to d15 on arm64 among them. This finds a secret
//!    in any form, as the stack's check does. Before each call the probe
//!    seeds each register a call may change with a value of its own
//!    (`seed`), on x86_64 and on arm64, so that one left as it was is told
//!    from 0 and from the paint.
//!
//! The first key or X25519 also runs a control, which leaves 8 secret words
//! at the bottom of a 4 KiB frame, leaves the second in xmm0 or v0, a word
//! of its own in each other vector register, and returns the first in rax
//! or x0, so the record shows that the searches and the rule find what is
//! there, in every vector register's place, on every build. lsc2's programs also
//! show where `hiddenMask` and `hiddenMask64` are, and the test reads their
//! code (`check_mask`).
//!
//! The constant-time check, for x86_64 Linux under Valgrind: its entry
//! marks the secrets undefined, runs the real entry and marks the results
//! defined (`the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_*`, one test for each control and unit). Its
//! copy of the tasks unit registers each task stack with Valgrind
//! (`TASKS_CTGRIND`), so a task switch never reads as a new frame.

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "ed25519/reference.rs"]
mod reference;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2_unbound as lsc2;

/// The bytes below its own frame that each entry wipes (`wipeBelow`).
const WIPE: usize = 8192;

/// The byte the probe paints the region with (stack-probe.lsc, `probePaint`).
const PAINT: u8 = 0xa5;

/// The first word of a record (stack-probe.lsc, `probeMagic`).
const MAGIC: u64 = u64::from_le_bytes(*b"lsc2prob");

/// A record's bytes before its region (stack-probe.lsc, `probeHeadBytes`).
const HEAD: usize = 1088;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-secrets")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn succeeded(what: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// How the probe changes one file of runtime/: the export taken off each
/// entry, as (symbol, function); a line put after each anchor, a line
/// that occurs once in the file (a function's head, or a line of its
/// body), as (anchor, line), for a negative control; and the files of
/// tests/compiler_lsc2_secrets/ appended to it.
struct Patch {
    file: &'static str,
    entries: &'static [(&'static str, &'static str)],
    inserted: &'static [(&'static str, &'static str)],
    appended: &'static [&'static str],
}

const ED25519_ENTRIES: &[(&str, &str)] =
    &[("lsc_ed25519_key", "keyEntry"), ("lsc_ed25519_sign", "signEntry")];

const ED25519_STACK: Patch = Patch {
    file: "ed25519.lsc",
    entries: ED25519_ENTRIES,
    inserted: &[],
    appended: &["stack-probe.lsc", "ed25519-stack.lsc"],
};

const CRYPTO_ENTRIES: &[(&str, &str)] = &[
    ("lsc_crypto_x25519", "x25519Entry"),
    ("lsc_crypto_seal", "sealEntry"),
    ("lsc_crypto_open", "openEntry"),
    ("lsc_crypto_cbc", "cbcEntry"),
    ("lsc_crypto_p256", "p256Entry"),
    ("lsc_crypto_rsa", "rsaEntry"),
];

const CRYPTO_STACK: Patch = Patch {
    file: "crypto.lsc",
    entries: CRYPTO_ENTRIES,
    inserted: &[],
    appended: &["stack-probe.lsc", "crypto-stack.lsc"],
};

const ED25519_CTGRIND: Patch = Patch {
    file: "ed25519.lsc",
    entries: ED25519_ENTRIES,
    inserted: &[],
    appended: &["ctgrind.lsc", "ed25519-ctgrind.lsc"],
};

const CRYPTO_CTGRIND: Patch = Patch {
    file: "crypto.lsc",
    entries: CRYPTO_ENTRIES,
    inserted: &[],
    appended: &["ctgrind.lsc", "crypto-ctgrind.lsc"],
};

/// The tasks unit of every build of the constant-time check: each task
/// segment and each worker's stack registered with Valgrind
/// (tests/compiler_lsc2_secrets/tasks-ctgrind.lsc), so that memcheck takes
/// a task switch between two segments that lie within 2 MB of each other
/// for a switch, not for a frame whose memory is new and undefined. Without
/// it the check failed in 1 run of 3 on a CI host on a value no secret
/// reached.
const TASKS_CTGRIND: Patch = Patch {
    file: "tasks.lsc",
    entries: &[],
    inserted: &[
        ("fn workerMain(worker: Addr) -> Addr:\n", "  ctgrindWorkerStack(stackPointer())\n"),
        (
            "  job.offset(48).storeAligned(Addr, taskAllocate(segment, rt.null()))\n",
            "  ctgrindSegment(job.offset(48).loadAligned(Addr))\n",
        ),
        (
            "    now buffer = stackMust(stackAllocateRange(bytes, minimum, rt.null()))\n",
            "    ctgrindSegment(buffer)\n",
        ),
        ("fn stackFreeList(blocks: Addr):\n", "  ctgrindForgetSegments(blocks)\n"),
        (
            "  top = worker.loadAligned(uint64).sub(256, wrap).bitAnd(18446744073709551600)\n",
            "  ctgrindInPlaceCall(top)\n",
        ),
    ],
    appended: &["ctgrind.lsc", "tasks-ctgrind.lsc"],
};

/// The head of `feCswap`, in the ed25519 unit and in X25519's, whose `b`
/// is a bit of the secret scalar.
const FE_CSWAP: &str = "fn feCswap(f: Addr, g: Addr, b: int):\n";

/// A negative control of the constant-time check: one line put into a
/// function of a unit, after an anchor line of it (its head, or a line of
/// its body), which makes it branch on a secret or index memory with one.
const fn control(file: &'static str, inserted: &'static [(&'static str, &'static str)]) -> Patch {
    Patch { file, entries: &[], inserted, appended: &[] }
}

/// The constant-time check's negative controls, as (name, program, patches,
/// report): in the ed25519 unit, `feCswap` returning early when `b` is 0, a
/// branch on a secret, and reading a table at `b`, a secret index, and a
/// branch on the secret input of `keyStep` and of `signStep`; in the
/// `crypto` unit, a branch on a secret in code that only one of its six
/// entries calls: `feCswap` (x25519), `chachaSeal` (seal), `aesGcmOpen`
/// (open), `pkcs7Valid` (cbc), `montMul` (p256), `p256Ecdh` (p256's op 5,
/// ECDH) and `rsaSelect` (rsa);
/// and, shared by more than one entry, `chachaState` and `aesSbox`. Each must be reported.
/// Valgrind goes on past the first report and the test asks only that the
/// report appears, so it is each entry's own control that shows that
/// entry's secrets are marked. That holds because each wrapper in
/// crypto-ctgrind.lsc marks its inputs defined again when its entry
/// returns: no mark outlives its call into another entry that takes the
/// same `Bytes`, as the open's key would otherwise carry the seals' mark.
/// The ed25519 unit is the same: `feCswap`'s two controls are shared by
/// both entries, and each entry has its own in `keyStep` and `signStep`.
/// There the carry is through an entry's output, not a shared input: the
/// key entry copies the seed into the key, which the sign takes. So each
/// wrapper in ed25519-ctgrind.lsc marks defined again both what it marked
/// and what its entry made from it (the key's 64 bytes).
const CTGRIND_CONTROLS: [(&str, &str, &[&Patch], &str); 13] = [
    (
        "ed25519 branch",
        "ed25519-program.lsc",
        &[&ED25519_CTGRIND, &control("ed25519.lsc", &[(FE_CSWAP, "  if b == 0: return\n")])],
        "Conditional jump or move depends on uninitialised value",
    ),
    (
        "ed25519 index",
        "ed25519-program.lsc",
        &[
            &ED25519_CTGRIND,
            &control(
                "ed25519.lsc",
                &[(
                    FE_CSWAP,
                    "  rt.global(uint8, 1, \"lsc.ed25519.ctgrind_seen\").store(uint8, rt.global(uint8, 2, \"lsc.ed25519.ctgrind_table\").offset(b).load(uint8))\n",
                )],
            ),
        ],
        "Use of uninitialised value of size 8",
    ),
    // Only `lsc_ed25519_key` runs `keyStep`, and only `lsc_ed25519_sign`
    // runs `signStep`, so a branch on each one's secret input shows that
    // its own wrapper marks it: when its entry returns, each wrapper marks
    // defined again what it marked and what its entry made from it, and
    // `keyGrind`'s define of all 64 bytes of the key is what keeps the
    // key's copy of the seed from carrying a mark into the sign; restoring
    // the seed alone would not. (Both entries reach `feCswap`, so the two
    // controls above show nothing of one entry.)
    (
        "ed25519 key branch",
        "ed25519-program.lsc",
        &[
            &ED25519_CTGRIND,
            &control(
                "ed25519.lsc",
                &[("fn keyStep(packet: Addr):\n", "  if packet.load(Addr).load(uint8) == 0: return\n")],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    (
        "ed25519 sign branch",
        "ed25519-program.lsc",
        &[
            &ED25519_CTGRIND,
            &control(
                "ed25519.lsc",
                &[("fn signStep(packet: Addr):\n", "  if packet.load(Addr).load(uint8) == 0: return\n")],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    (
        "X25519 branch",
        "crypto-program.lsc",
        &[&CRYPTO_CTGRIND, &control("crypto-x25519.lsc", &[(FE_CSWAP, "  if b == 0: return\n")])],
        "Conditional jump or move depends on uninitialised value",
    ),
    (
        "ChaCha20 branch",
        "crypto-program.lsc",
        &[
            &CRYPTO_CTGRIND,
            &control(
                "crypto-chacha20.lsc",
                &[(
                    "fn chachaState(s: Addr, key: Addr, counter: uint32, nonce: Addr):\n",
                    "  if key.load(uint8) == 0: return\n",
                )],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    (
        "AES branch",
        "crypto-program.lsc",
        &[
            &CRYPTO_CTGRIND,
            &control(
                "crypto-aes.lsc",
                &[("fn aesSbox(q: Addr):\n", "  if q.loadAligned(uint64) == 0: return\n")],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    (
        "P-256 branch",
        "crypto-program.lsc",
        &[
            &CRYPTO_CTGRIND,
            &control(
                "crypto-p256.lsc",
                &[(
                    "fn montMul(out: Addr, a: Addr, b: Addr, m: Addr, minv: uint64):\n",
                    "  if a.loadAligned(uint64) == 0: return\n",
                )],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    // Only op 5 reaches `p256Ecdh`, so a branch on its scalar shows that
    // crypto-ctgrind.lsc marks ECDH's private key (`op == 5` in its marks).
    // The `montMul` control above shows nothing of op 5: ops 1 and 2
    // reach `montMul` first.
    (
        "P-256 ECDH branch",
        "crypto-program.lsc",
        &[
            &CRYPTO_CTGRIND,
            &control(
                "crypto-p256.lsc",
                &[(
                    "fn p256Ecdh(out: Addr, scalar: Addr, point: Addr) -> uint64:\n",
                    "  if scalar.load(uint8) == 0: return uint64(0)\n",
                )],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    // Only `lsc_crypto_rsa` runs `rsaSelect`, on the nibbles of dp, dq and
    // p - 2, so a branch on its window shows that `rsaGrind` marks the
    // key's secret parts (the key op 1 signs with is op 4's copy, whose
    // source run `rsaGrind` marks too).
    (
        "RSA branch",
        "crypto-program.lsc",
        &[
            &CRYPTO_CTGRIND,
            &control(
                "crypto-rsa.lsc",
                &[("fn rsaSelect(out: Addr, table: Addr, w: uint64, n: int):\n", "  if w == 0: return\n")],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    // Only `lsc_crypto_cbc` runs `pkcs7Valid`, on a plaintext that the
    // inverse cipher made under the marked key, so this shows that
    // `cbcGrind` marks its secrets. (Seal, open and cbc all reach
    // `aesSbox`, so the AES control above shows nothing of one entry.)
    (
        "CBC branch",
        "crypto-program.lsc",
        &[
            &CRYPTO_CTGRIND,
            &control(
                "crypto-aes.lsc",
                &[(
                    "fn pkcs7Valid(text: Addr, size: int) -> uint64:\n",
                    "  if text.offset(size.sub(1, wrap)).load(uint8) == 0: return uint64(0)\n",
                )],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    // Only `lsc_crypto_open` runs `aesGcmOpen` (runtime/crypto.lsc,
    // `openStep`), so a branch on its key shows that `openGrind` marks the
    // key: the seals before it under the same key leave it defined again.
    // (The ChaCha20 and AES controls above show nothing of one entry:
    // seals and opens both reach `chachaState` and `aesSbox`.)
    (
        "open branch",
        "crypto-program.lsc",
        &[
            &CRYPTO_CTGRIND,
            &control(
                "crypto-aes.lsc",
                &[(
                    "  // gcmStart writes the first three, and gcmTag all 16 bytes of the tag.\n",
                    "  if key.load(uint8) == 0: return 0\n",
                )],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
    // Only `lsc_crypto_seal` runs `chachaSeal` (runtime/crypto.lsc,
    // `sealStep`), so a branch on its key shows that `sealGrind` marks the
    // key.
    (
        "seal branch",
        "crypto-program.lsc",
        &[
            &CRYPTO_CTGRIND,
            &control(
                "crypto-chacha20.lsc",
                &[(
                    "  chachaXor(out, input, size, key, nonce, 1, 18446744073709551615)\n",
                    "  if key.load(uint8) == 0: return\n",
                )],
            ),
        ],
        "Conditional jump or move depends on uninitialised value",
    ),
];

/// lsc2 in a home of its own, `name`, whose runtime/ is this checkout's
/// with `patches` made (tests/support/patched_runtime.rs, `runtime_home`).
fn patched_lsc2(name: &str, patches: &[&Patch]) -> PathBuf {
    patched_runtime::runtime_home(&scratch(name).join("home"), |runtime| {
        for patch in patches {
            // The home's copy, so that two patches of one file both hold.
            let path = runtime.join(patch.file);
            let text = patched(&std::fs::read_to_string(&path).unwrap(), patch);
            std::fs::write(path, text).unwrap();
        }
    })
}

/// `text`, `patch.file`'s, with `patch` made.
fn patched(text: &str, patch: &Patch) -> String {
    let mut text = text.to_string();
    for (symbol, function) in patch.entries {
        let exported = format!("@export(\"{symbol}\")\nfn {function}(");
        assert_eq!(text.matches(&exported).count(), 1, "runtime/{} exports {function} once", patch.file);
        text = text.replace(&exported, &format!("fn {function}("));
    }
    for (head, line) in patch.inserted {
        assert_eq!(text.matches(head).count(), 1, "runtime/{} has `{}` once", patch.file, head.trim());
        text = text.replace(head, &format!("{head}{line}"));
    }
    for file in patch.appended {
        let added = std::fs::read_to_string(root().join("tests/compiler_lsc2_secrets").join(file)).unwrap();
        text.push('\n');
        text.push_str(&added);
    }
    text
}

/// `program`, built by `compiler` for `target`, with the register allocator
/// on or off.
fn build(compiler: &Path, target: &str, allocator: bool, program: &str, out: &Path) {
    build_inlined(compiler, target, allocator, true, program, out);
}

/// `build`, with lsc2's leaf inlining on or off (`--inline off`).
fn build_inlined(compiler: &Path, target: &str, allocator: bool, inline: bool, program: &str, out: &Path) {
    let mut command = Command::new(compiler);
    command.current_dir(root());
    // `--inline` comes before `--target` (compiler/lsc2/main.lsc).
    if !inline {
        command.args(["--inline", "off"]);
    }
    command.args(["--target", target]);
    if !allocator {
        command.args(["--regalloc", "off"]);
    }
    let output =
        command.arg(format!("tests/compiler_lsc2_secrets/{program}")).arg("-o").arg(out).checked_output();
    succeeded(
        &format!("lsc2 --target {target} (allocator on: {allocator}, inlining on: {inline}) {program}"),
        &output,
    );
}

/// `program`'s output, or `None` where the kernel refuses its code (an
/// arm64 program on a machine that cannot run one, ENOEXEC) and
/// `LSC_ARM64_RUNS` is not set, as tests/compiler_lsc2_n9.rs skips.
fn run(program: &Path) -> Option<Output> {
    let mut tries = 0;
    loop {
        match Command::new(program).stdin(Stdio::null()).output() {
            Ok(output) => {
                shared_lsc2::cpu_limit::check_fault(program.as_os_str(), &output);
                return Some(output);
            }
            // Another test thread's fork may hold the file open for a moment.
            Err(error) if error.raw_os_error() == Some(26) && tries < 100 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(error) if error.raw_os_error() == Some(8) && std::env::var_os("LSC_ARM64_RUNS").is_none() => {
                eprintln!("skipping: this machine cannot run {} ({error})", program.display());
                return None;
            }
            Err(error) => panic!("cannot run {}: {error}", program.display()),
        }
    }
}

/// One run's record (stack-probe.lsc).
struct Record {
    call: u64,
    kind: u64,
    detail: u64,
    /// The general registers as the call left them, an address record's
    /// addresses, a size record's k and capacity, or a zeros record's op,
    /// verdict and count.
    words: Vec<u64>,
    /// The general registers just before the call.
    before: Vec<u64>,
    /// The vector registers as the call left them, each as its 16 bytes in
    /// memory order.
    vectors: Vec<[u8; 16]>,
    region: Vec<u8>,
}

fn word(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// The records on `stderr`, which holds nothing else.
fn records(stderr: &[u8]) -> Vec<Record> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < stderr.len() {
        assert!(
            stderr.len() >= at + HEAD && word(stderr, at) == MAGIC,
            "standard error holds something other than a record at byte {at}:\n{}",
            String::from_utf8_lossy(&stderr[at..stderr.len().min(at + 400)])
        );
        let region = word(stderr, at + 32) as usize;
        let count = word(stderr, at + 40) as usize;
        let vectors = word(stderr, at + 48) as usize;
        assert!(stderr.len() >= at + HEAD + region, "a record is cut short at byte {at}");
        out.push(Record {
            call: word(stderr, at + 8),
            kind: word(stderr, at + 16),
            detail: word(stderr, at + 24),
            words: (0..count).map(|i| word(stderr, at + 64 + 8 * i)).collect(),
            before: (0..count).map(|i| word(stderr, at + 320 + 8 * i)).collect(),
            vectors: (0..vectors)
                .map(|i| stderr[at + 576 + 16 * i..at + 592 + 16 * i].try_into().unwrap())
                .collect(),
            region: stderr[at + HEAD..at + HEAD + region].to_vec(),
        });
        at += HEAD + region;
    }
    out
}

/// The secret words, as 8 bytes in memory order, and their 4-byte halves.
#[derive(Default)]
struct Secrets {
    words: HashSet<[u8; 8]>,
    halves: HashSet<[u8; 4]>,
}

impl Secrets {
    /// Each 8-byte word of `bytes`, in both byte orders, since SHA-512
    /// works on big-endian words.
    fn add(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut forward = [0u8; 8];
            forward.copy_from_slice(chunk);
            let mut backward = forward;
            backward.reverse();
            for word in [forward, backward] {
                self.words.insert(word);
                self.halves.insert(word[..4].try_into().unwrap());
                self.halves.insert(word[4..].try_into().unwrap());
            }
        }
    }

    /// How many 8-byte windows of `region` are secret words.
    fn left(&self, region: &[u8]) -> usize {
        region.windows(8).filter(|window| self.words.contains(*window)).count()
    }

    /// Whether register value `value` is a secret word, or a secret half
    /// with its top 32 bits clear.
    fn holds(&self, value: u64) -> bool {
        let bytes = value.to_le_bytes();
        self.words.contains(&bytes) || (value >> 32 == 0 && self.halves.contains(&bytes[..4]))
    }
}

/// What the test reads of a run's record.
struct Run {
    name: String,
    kind: u64,
    peak: usize,
    left: usize,
    /// Each general register that holds a secret, as `name=value`, and
    /// each vector register that holds a secret word, as `name=bytes`.
    registers: Vec<String>,
    /// Each register a call may change that did not hold its seed just
    /// before the call (`seed`), as `name=value`.
    unseeded: Vec<String>,
    /// Each register that breaks the wipe's rule (`wipe_breaks`).
    unwiped: Vec<String>,
    /// The vector registers as the call left them, as the record has them.
    vectors: Vec<[u8; 16]>,
    /// For an entry: whether its lowest written byte is the first of 8,192
    /// zeros, the wipe's, so that no step wrote below the wipe.
    wiped: bool,
}

/// The names of the general registers, in the order `probeCall` stores
/// them.
fn register_name(target: &str, index: usize) -> String {
    const X86: [&str; 16] = [
        "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
        "r14", "r15",
    ];
    if target == "x86_64-linux" {
        return X86[index].to_string();
    }
    if index == 31 { "sp".to_string() } else { format!("x{index}") }
}

/// The name of vector register `index`: `xmm<n>` or `v<n>`.
fn vector_name(target: &str, index: usize) -> String {
    if target == "x86_64-linux" { format!("xmm{index}") } else { format!("v{index}") }
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The registers that break the rule the wipe keeps after an entry
/// (runtime/crypto.lsc, `wipeBelow`), as `name=value`, or `name=before->after`
/// for one a call keeps: each general register a call may change must be
/// 0, or hold what it held before the call, the caller's own value (an
/// entry may push a register to align its frame and pop it before it
/// returns, as clang's x86_64 entries did with rax when the Rust lsc built
/// the unit). Each one a call keeps must hold what it held before, x18 on
/// arm64 Linux among them, which lsc2 leaves alone in these units; x30,
/// the return address, is neither. Each vector register must be 0, but for
/// the low halves of arm64's v8 to v15, d8 to d15, which a call keeps: each
/// must hold what `probeCall` put there before the call (`kept_vector`).
fn wipe_breaks(target: &str, record: &Record) -> Vec<String> {
    let x86 = target == "x86_64-linux";
    let mut broken = Vec::new();
    for (i, (&after, &before)) in record.words.iter().zip(&record.before).enumerate() {
        let kept = if x86 { [3, 4, 5, 12, 13, 14, 15].contains(&i) } else { i >= 18 };
        let name = register_name(target, i);
        if !x86 && i == 30 {
            continue;
        }
        if kept && after != before {
            broken.push(format!("{name}={before:#x}->{after:#x}"));
        }
        if !kept && after != 0 && after != before {
            broken.push(format!("{name}={after:#x}"));
        }
    }
    for (i, value) in record.vectors.iter().enumerate() {
        let mut wiped = [0u8; 16];
        if let Some(low) = kept_vector(target, i) {
            wiped[..8].copy_from_slice(&low.to_le_bytes());
        }
        if *value != wiped {
            broken.push(format!("{}={}", vector_name(target, i), hex_of(value)));
        }
    }
    broken
}

/// What `probeCall` puts in the low half of vector register `index`
/// before the call, where a call keeps it: 0x5eedd000 plus n in dn, d8 to
/// d15, on arm64 (stack-probe.lsc), a pattern no step leaves by chance.
/// None elsewhere.
fn kept_vector(target: &str, index: usize) -> Option<u64> {
    (target != "x86_64-linux" && (8..16).contains(&index)).then_some(0x5eed_d000 + index as u64)
}

/// What the control plants in the low half of vector register `index`,
/// besides the first, with zeros above it: 0x5eedf000 plus n
/// (stack-probe.lsc, `probeVector`), apart from `kept_vector`'s and
/// `seed`'s.
fn planted_vector(index: usize) -> u64 {
    0x5eed_f000 + index as u64
}

/// The seed `probeCall` puts in each register a call may change before
/// the call, but the one that holds the packet (rdi, x0): 0x5eed0000 plus
/// the register's number in its record (stack-probe.lsc), on x86_64 rax,
/// rcx, rdx, rsi and r8 to r11, and on arm64 x1 to x17. None for another
/// register.
fn seed(target: &str, index: usize) -> Option<u64> {
    let seeded = if target == "x86_64-linux" {
        [0, 1, 2, 6, 8, 9, 10, 11].contains(&index)
    } else {
        (1..=17).contains(&index)
    };
    seeded.then_some(0x5eed_0000 + index as u64)
}

fn call_name(record: &Record) -> String {
    let step = match (record.call, record.detail) {
        (1, _) => "key",
        (2, _) => "sign",
        (3, _) => "x25519",
        (4, 1) => "seal",
        (4, 2) => "aes-seal",
        (5, 1) => "open",
        (5, 2) => "aes-open",
        (6, 1) => "p256-public",
        (6, 2) => "p256-sign",
        (6, 3) => "p256-load",
        (6, 5) => "p256-ecdh",
        (7, 1) => "cbc-encrypt",
        (7, 2) => "cbc-decrypt",
        (7, 3) => "fernet-open",
        (7, 4) => "fernet-seal",
        (7, 5) => "fernet-key",
        (8, 1) => "rsa-sign",
        (8, 2) => "rsa-verify",
        (8, 3) => "rsa-decode",
        (8, 4) => "rsa-copy",
        _ => "unknown",
    };
    match record.kind {
        1 => "control".to_string(),
        2 => format!("{step}-step"),
        _ => step.to_string(),
    }
}

fn read_run(target: &str, record: &Record, secrets: &Secrets) -> Run {
    let size = record.region.len();
    let low = record.region.iter().position(|&b| b != PAINT).unwrap_or(size);
    let general = record
        .words
        .iter()
        .enumerate()
        .filter(|(_, value)| secrets.holds(**value))
        .map(|(i, value)| format!("{}={value:#x}", register_name(target, i)));
    let vectors = record
        .vectors
        .iter()
        .enumerate()
        .filter(|(_, value)| secrets.left(&value[..]) > 0)
        .map(|(i, value)| format!("{}={}", vector_name(target, i), hex_of(value)));
    let wiped = size >= low + WIPE && record.region[low..low + WIPE].iter().all(|&b| b == 0);
    let unseeded = record
        .before
        .iter()
        .enumerate()
        .filter(|(i, value)| seed(target, *i).is_some_and(|seed| **value != seed))
        .map(|(i, value)| format!("{}={value:#x}", register_name(target, i)))
        .collect();
    Run {
        name: call_name(record),
        kind: record.kind,
        peak: size - low,
        left: secrets.left(&record.region),
        registers: general.chain(vectors).collect(),
        unseeded,
        unwiped: wipe_breaks(target, record),
        vectors: record.vectors.clone(),
        wiped,
    }
}

/// The ed25519 program's secrets (ed25519-program.lsc): the seed, its
/// SHA-512 before and after clamping, and for the signature the nonce's
/// hash, SHA-512 of the prefix and the message, and the nonce, that hash
/// reduced, as the Rust lsc's stack check of clang's build searched for
/// them.
fn ed25519_secrets() -> (Secrets, [u8; 32], Vec<u8>) {
    let seed: [u8; 32] = std::array::from_fn(|i| (i * 7 + 3) as u8);
    let message: Vec<u8> = (0..100).map(|i| (i * 13 + 1) as u8).collect();
    let hashed = reference::sha512(&seed);
    let mut expanded = hashed;
    expanded[0] &= 248;
    expanded[31] &= 127;
    expanded[31] |= 64;
    let mut nonce_input = expanded[32..].to_vec();
    nonce_input.extend_from_slice(&message);
    let nonce_hash = reference::sha512(&nonce_input);
    let nonce = reference::reduce(&nonce_hash);
    let mut secrets = Secrets::default();
    for bytes in [&seed[..], &hashed[..], &expanded[..], &nonce_hash[..], &nonce[..]] {
        secrets.add(bytes);
    }
    (secrets, seed, message)
}

/// What the ed25519 program must print (ed25519-program.lsc): the key and
/// the signature that tests/ed25519/reference.rs makes of its seed and
/// message, and the verdict on them.
fn ed25519_expected() -> String {
    let (_, seed, message) = ed25519_secrets();
    format!(
        "public {}\nsignature {}\nverify true\n",
        reference::to_hex(&reference::public_key(&seed)),
        reference::to_hex(&reference::sign(&seed, &message))
    )
}

/// The ed25519 program built by the probe's lsc2 for `target`, run: its
/// runs, and the address of `hiddenMask` in it. `None` where this machine
/// cannot run the target's code.
fn ed25519_runs(
    compiler: &Path,
    target: &str,
    allocator: bool,
    inline: bool,
) -> Option<(Vec<Run>, u64, PathBuf)> {
    let (secrets, _, _) = ed25519_secrets();
    let directory = scratch(&format!("ed25519-{target}-{allocator}-{inline}"));
    let program = directory.join("probe");
    build_inlined(compiler, target, allocator, inline, "ed25519-program.lsc", &program);
    let by = ed25519_by(allocator, inline);
    let output = run(&program)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{target}, {by}: the probe failed: {:?}\n{stdout}", output.status);
    assert_eq!(stdout, ed25519_expected(), "{target}, {by}: the probe's key and signature");
    let all = records(&output.stderr);
    let addresses: Vec<&Record> = all.iter().filter(|r| r.kind == 9).collect();
    assert_eq!(addresses.len(), 1, "{target}, {by}: one address record");
    let hidden_mask = addresses[0].words[0];
    let runs = all.iter().filter(|r| r.kind != 9).map(|r| read_run(target, r, &secrets)).collect();
    Some((runs, hidden_mask, program))
}

/// The calls of each unit's probe program, each run as its step alone and
/// as its entry.
const ED25519_CALLS: [&str; 2] = ["key", "sign"];
const CRYPTO_CALLS: [&str; 18] = [
    "x25519",
    "seal",
    "open",
    "aes-seal",
    "aes-open",
    "cbc-encrypt",
    "cbc-decrypt",
    "fernet-key",
    "fernet-seal",
    "fernet-open",
    "p256-public",
    "p256-sign",
    "p256-load",
    "p256-ecdh",
    "rsa-sign",
    "rsa-verify",
    "rsa-decode",
    "rsa-copy",
];

/// How lsc2 built a program, for the report.
fn built_by(allocator: bool) -> &'static str {
    if allocator { "allocator on" } else { "allocator off" }
}

/// The checks on a program's runs for `target`, built as `label` says, and
/// its lines for the report.
fn check_runs(target: &str, label: &str, runs: &[Run], entries: &[&str]) {
    let label = format!("{target}, {label}");
    for run in runs {
        eprintln!(
            "{label}: {} peak {} left {} registers [{}]{}",
            run.name,
            run.peak,
            run.left,
            run.registers.join(" "),
            if run.kind == 3 {
                format!(" wiped {} unwiped [{}]", run.wiped, run.unwiped.join(" "))
            } else {
                String::new()
            }
        );
    }
    let control: Vec<&Run> = runs.iter().filter(|r| r.kind == 1).collect();
    assert_eq!(control.len(), 1, "{label}: one control");
    assert!(
        (4096..4096 + 512).contains(&control[0].peak),
        "{label}: the control's 4 KiB frame measured {}",
        control[0].peak
    );
    assert!(
        control[0].left >= 8,
        "{label}: the control left 8 secret words, and the search found {}",
        control[0].left
    );
    // The control returns its first secret word, and leaves its second in
    // the first vector register: the search finds each, and the wipe's
    // rule finds each register not wiped, on every build, so the vector
    // records and the rule's check of them are seen to work.
    let (returned, vector) = if target == "x86_64-linux" { ("rax=", "xmm0=") } else { ("x0=", "v0=") };
    for (register, how) in [(returned, "returned"), (vector, "left")] {
        for (found, what) in [(&control[0].registers, "the search"), (&control[0].unwiped, "the wipe's rule")]
        {
            assert!(
                found.iter().any(|r| r.starts_with(register)),
                "{label}: the control {how} a secret word in {}, and {what} did not find it: [{}]",
                register.trim_end_matches('='),
                found.join(" ")
            );
        }
    }
    // The control also plants a word of its own in every other vector
    // register (stack-probe.lsc, `probeVector`): each must be in its own
    // register's place in the record, and the wipe's rule must find it, so
    // that the capture of every vector register is seen to work, not only
    // the first's.
    let count = if target == "x86_64-linux" { 16 } else { 32 };
    assert_eq!(control[0].vectors.len(), count, "{label}: the control's record of the vector registers");
    for (i, value) in control[0].vectors.iter().enumerate().skip(1) {
        let name = vector_name(target, i);
        let mut planted = [0u8; 16];
        planted[..8].copy_from_slice(&planted_vector(i).to_le_bytes());
        assert_eq!(
            hex_of(value),
            hex_of(&planted),
            "{label}: the control planted {:#x} in {name}, and the record does not hold it there",
            planted_vector(i)
        );
        assert!(
            control[0].unwiped.iter().any(|r| r.starts_with(&format!("{name}="))),
            "{label}: the control planted a word in {name}, and the wipe's rule did not find it: [{}]",
            control[0].unwiped.join(" ")
        );
    }
    // Each register a call may change held its own seed before each call,
    // so that one the call leaves as it was is told from 0 and the paint.
    for run in runs {
        assert!(
            run.unseeded.is_empty(),
            "{label}: before the {} call, {} did not hold its seed",
            run.name,
            run.unseeded.join(", ")
        );
    }
    for name in entries {
        let step = format!("{name}-step");
        assert!(runs.iter().any(|r| r.name == step), "{label}: no run of {step}");
        assert!(runs.iter().any(|r| r.name == *name), "{label}: no run of the {name} entry");
    }
    for run in runs.iter().filter(|r| r.kind == 2) {
        assert!(
            run.peak < WIPE,
            "{label}: {} reaches {} bytes below its call, past the {WIPE}-byte wipe",
            run.name,
            run.peak
        );
    }
    for run in runs.iter().filter(|r| r.kind == 3) {
        assert!(run.peak >= WIPE, "{label}: the {} entry's wipe did not run: peak {}", run.name, run.peak);
        assert!(run.wiped, "{label}: the {} entry wrote below its wipe, or its wipe did not run", run.name);
        assert_eq!(run.left, 0, "{label}: the {} entry left a secret word on the stack", run.name);
        assert!(
            run.registers.is_empty(),
            "{label}: the {} entry left a secret in {}",
            run.name,
            run.registers.join(", ")
        );
        assert!(
            run.unwiped.is_empty(),
            "{label}: the {} entry left {}, which the wipe should have zeroed or kept",
            run.name,
            run.unwiped.join(", ")
        );
    }
}

/// The llvm-objdump that reads the probes: `LSC_OBJDUMP`, else the one of
/// clang (`CC`, else `clang`). A missing tool fails the test.
fn llvm_objdump() -> String {
    let objdump = match std::env::var("LSC_OBJDUMP") {
        Ok(path) => path,
        Err(_) => {
            let clang = std::env::var("CC").unwrap_or_else(|_| "clang".to_string());
            let output = Command::new(&clang).arg("-print-prog-name=llvm-objdump").output().unwrap();
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
    };
    let runs = Command::new(&objdump).arg("--version").output().is_ok_and(|o| o.status.success());
    assert!(runs, "`{objdump}`, clang's llvm-objdump, does not run; set LSC_OBJDUMP");
    objdump
}

/// The instructions of the function at `address` in `program`, up to its
/// first `ret`, from llvm-objdump: each as its text, with x86_64 in Intel
/// syntax. lsc2's programs have no symbols, so the probe's address record
/// says where the function is.
fn function_at(program: &Path, target: &str, address: u64) -> Vec<String> {
    let mut command = Command::new(llvm_objdump());
    command.args(["-d", "--no-show-raw-insn"]);
    command.arg(format!("--start-address={address:#x}")).arg(format!("--stop-address={:#x}", address + 2048));
    if target == "x86_64-linux" {
        command.args(["-M", "intel"]);
    }
    let output = command.arg(program).output().unwrap();
    succeeded("llvm-objdump", &output);
    let mut code = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some((at, rest)) = line.trim_start().split_once(':') else { continue };
        if at.is_empty() || !at.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        // A comment: `# 0x405040` on x86_64, `// =0x40` on arm64.
        let text = if target == "x86_64-linux" { rest.split('#').next() } else { rest.split("//").next() };
        let text = text.unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        let done = text == "ret";
        code.push(text);
        if done {
            break;
        }
    }
    code
}

/// What `instruction` does to memory through a pointer, a base register
/// other than the frame's (rbp, rsp, rip; x29, sp): a store or a load, and
/// how many bits. `None` for any other instruction.
fn pointer_access(instruction: &str, target: &str) -> Option<(bool, u32)> {
    let (mnemonic, operands) = instruction.split_once(' ')?;
    let inside = operands.split_once('[')?.1.split(']').next()?;
    let base = inside.split([' ', ',']).next()?;
    if ["rbp", "rsp", "rip", "x29", "sp"].contains(&base) {
        return None;
    }
    if target == "x86_64-linux" {
        let store = operands.find('[')? < operands.find(',')?;
        let bits = if operands.contains("dword ptr") {
            32
        } else if operands.contains("qword ptr") {
            64
        } else {
            return None;
        };
        return Some((store, bits));
    }
    let store = mnemonic.starts_with("st");
    if !store && !mnemonic.starts_with("ld") {
        return None;
    }
    let bits = if mnemonic.ends_with("sw") || operands.starts_with('w') { 32 } else { 64 };
    Some((store, bits))
}

/// `hiddenMask` and `hiddenMask64` hand a mask through a volatile store and
/// load, so that no compiler can see it is 0 or -1 and branch on it
/// (runtime/crypto.lsc). Their code in lsc2's `program` keeps both: the
/// last store of `bits` through a pointer, and after it a load of `bits`
/// through one, before the function returns. lsc2 has no pass that would
/// drop them, so this guards the day one comes.
fn check_mask(program: &Path, target: &str, by: &str, name: &str, address: u64, bits: u32) {
    let label = format!("{target}, {by}");
    let code = function_at(program, target, address);
    assert_eq!(
        code.last().map(String::as_str),
        Some("ret"),
        "{label}: {name} at {address:#x} has no `ret`:\n{code:?}"
    );
    let accesses: Vec<(usize, bool, u32)> = code
        .iter()
        .enumerate()
        .filter_map(|(i, text)| pointer_access(text, target).map(|(store, width)| (i, store, width)))
        .filter(|(_, _, width)| *width == bits)
        .collect();
    let store = accesses.iter().rev().find(|(_, store, _)| *store).map(|(i, _, _)| *i);
    let load =
        store.and_then(|s| accesses.iter().find(|(i, store, _)| *i > s && !*store).map(|(i, _, _)| *i));
    let (Some(store), Some(load)) = (store, load) else {
        panic!("{label}: {name} lost its volatile store or load:\n{}", code.join("\n"));
    };
    eprintln!("{label}: {name} keeps `{}` and then `{}`", code[store], code[load]);
}

/// The ed25519 unit as lsc2 builds it, with the allocator on and off, and
/// with leaf inlining on (lsc2's default) and off (`--inline off`), for
/// `target`. Inlining can move a leaf's secret into its caller's frame,
/// so each step must still fit the depth its entry wipes either way.
fn ed25519_probe(target: &str) {
    let compiler = patched_lsc2(&format!("ed25519-lsc2-{target}"), &[&ED25519_STACK]);
    for inline in [true, false] {
        for allocator in [true, false] {
            let Some((runs, hidden_mask, program)) = ed25519_runs(&compiler, target, allocator, inline)
            else {
                return;
            };
            let by = ed25519_by(allocator, inline);
            check_runs(target, &by, &runs, &ED25519_CALLS);
            check_mask(&program, target, &by, "hiddenMask", hidden_mask, 32);
        }
    }
}

/// How an ed25519 probe build was made, for its runs' and checks' labels:
/// the allocator and leaf inlining, each on or off.
fn ed25519_by(allocator: bool, inline: bool) -> String {
    format!("{} (inlining {})", built_by(allocator), if inline { "on" } else { "off" })
}

/// The bytes of `text`, in hex.
fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// What the crypto program prints, as lsc2 builds it against this
/// checkout's own runtime/ for the Linux this test runs on (x86_64, or
/// arm64 on an arm64 host, where an x86_64 build can't run): the probe's
/// results must be these.
fn crypto_expected() -> &'static str {
    static EXPECTED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    EXPECTED.get_or_init(|| {
        let program = scratch("crypto-plain").join("plain");
        let host = if cfg!(target_arch = "aarch64") { "arm64-linux" } else { "x86_64-linux" };
        build(lsc2(), host, true, "crypto-program.lsc", &program);
        let output = Command::new(&program).stdin(Stdio::null()).checked_output();
        succeeded("the crypto program, built against runtime/", &output);
        assert!(output.stderr.is_empty(), "the crypto program wrote on standard error");
        let stdout = String::from_utf8(output.stdout).unwrap();
        // Each open gives back what was sealed, and P-256's key and its
        // signature of "sample" are RFC 6979's, A.2.5.
        let opened = format!("open {}\n", "5a".repeat(200));
        assert!(stdout.contains(&opened) && stdout.contains(&format!("aes-{opened}")), "{stdout}");
        // So does each CBC decryption and Fernet open.
        let decrypted = "3c".repeat(200);
        for name in ["cbc-decrypt", "fernet-open"] {
            assert!(stdout.contains(&format!("\n{name} {decrypted}\n")), "{name}: {stdout}");
        }
        assert!(
            stdout.contains(
                "\np256-public 0460fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb67903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299\n"
            ),
            "{stdout}"
        );
        assert!(
            stdout.contains(
                "\np256-sign efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8\n"
            ),
            "{stdout}"
        );
        // The key loaded from its JWK (op 3) is the key.
        assert!(
            stdout.contains(
                "\np256-load c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721\n"
            ),
            "{stdout}"
        );
        // ECDH of RFC 5903 section 8.1's i and g^r: the x of g^(ir).
        assert!(
            stdout.contains(
                "\np256-ecdh d6840f6b42f6edafd13116e0e12565202fef8e9ece7dce03812464d04b9442de\n"
            ),
            "{stdout}"
        );
        // RFC 7515 A.2's RS256 signature, which then checks out.
        assert!(
            stdout.contains(&format!("\nrsa-sign {RFC7515_RS256}\nrsa-verify true\nrsa-pem true\nrsa-short refused\nrsa-short-4096 refused\nrsa-bad-pem refused\n")),
            "{stdout}"
        );
        stdout
    })
}

/// RFC 7515 appendix A.2's RS256 signature of its JWS Signing Input.
const RFC7515_RS256: &str = "702e218943e88fd11eb5d82dbf7845f34106ae1b81fff7731116add1717d83656d420afd3c96eedd73a2663e5166687b000b87226e0187ed1073f945e582adfcef16d85a798ee8c66ddb3db8975b17d09402beedd5d9d97007108db28160d5f8040ca7445762b81fbe7ff9d92e0ae76f24f25b33bbe6f44ae61eb1040acb20044d3ef9128ed40130795bd4bd3b41eecad066ab651981fde48df77f372dc38b9fafdd3befb18b5da3cc3c2eb02f9e3a41d612caad15911273a05f23b9e838faaf849d698429ef5a1e88798236c3d40e604522a544c8f27a7a2db80663d16cf7caea56de405cb2215a45b2c25566b55ac1a748a070dfc8a32a469543d019eefb47";

/// The CRT parts of RFC 7515 A.2's RSA key, p, q, dp, dq and qInv, each
/// 128 big-endian bytes in hex.
const RFC7515_RSA_SECRETS: [&str; 5] = [
    "e01cc410eb48a6655d54464d0aa4bb6da0b872b774a6a9d11ffe480778f0ddb7311a7e902ef9c4b5f75476262ba8176cb35979f014372a1a2829e4136bd001d07c3f3f2e4f25d4c934f63c7109fba2e67628a0dc9a73c6058e6def22dcd50950e711ddc16d5586f2a7fa75ea8494c18083e0b65742f8a0d5e73fb2d970f01947",
    "b903c47e0995b632f4532cb1f3c199145d5f3ae9c7dfeedc7a92a6b47e29c61b42a07aa95a64fc600999c5a7b01e01c08cb62ca756527bbcc56078fb0baba5ed38de2d07990ff6300faeadeb6c039a97bf1e507e4e7040fa78db8257c8b112ed5e59c3cd092fe5d4e5b51275d41281072a5e785ebaf3dae3709203133f5159d7",
    "07029f577024ab9fcc1590c56429d6fb0ce5f820a8f375a866f9cb430093783bfcbb396e4529e6ef52374022dd86ba84d9ef58931beec5d05fa53fcf23b633f8538a9eed51e87b097830a39f5d92937be6024b55db36f7e0c09dcbb72975387f615afbb6cb36bbabe7793c2b03ceab66dbb931baf50b55ec9af9311d001d628d",
    "87ff7afa62b547fee0961b2e9bcd5d6718d39d8ca73db6691f38998de78771762c5da68cc243a5383b166bb23dc570e84706ca801ef5f6bae6236a0aafa3770e8f54d1a8da1c5f8d2899f082331ddb0f5c8f3dfffa4c8d97102bdafe082a118da6633988880e4b55599ce67af26ebfa5b2c14a9de7b2c4dd96abddd2d2224c75",
    "21877b0c73a1ad6bf19303d0b11336b4e82b8db72b7efb50262a5df8395cc7256eb8cf6c40b7608d5936a32dba174126a527062ead8ca305fb7e177f409437c9dcb9718ed82018bcef0f7720a2c475f9db26da0e3cb516d084eb25178e828d5cabd49bb3161ac0181fa7f821e80e7ad37936f9943054ad092921ee2c592e4375",
];

/// The crypto program's secrets (crypto-program.lsc), as the Rust lsc's
/// stack check of clang's build searched for them: the scalar before and after
/// clamping; each AEAD's key and the key stream of its first 256 bytes,
/// which the program's seal of zeros printed; AES-256-CBC's key, the
/// Fernet key's 32 bytes and the plaintext they both take; and P-256's
/// private key and RFC 6979's nonce for "sample", and RFC 5903 section
/// 8.1's ECDH private key i and shared secret, each as the 32 big-endian bytes the unit
/// reads and as its four little-endian limbs; and RFC 7515 A.2's RSA p,
/// q, dp, dq and qInv, the same way, as 128 bytes and 16 limbs.
fn crypto_secrets(printed: &str) -> Secrets {
    let line = |name: &str| -> Vec<u8> {
        let found = printed.lines().find_map(|l| l.strip_prefix(&format!("{name} "))).unwrap();
        hex(found)
    };
    let scalar: Vec<u8> = (0..32).map(|i| (i * 7 + 3) as u8).collect();
    let mut clamped = scalar.clone();
    clamped[0] &= 248;
    clamped[31] &= 127;
    clamped[31] |= 64;
    let key: Vec<u8> = (0..32).map(|i| (i * 11 + 5) as u8).collect();
    let aes_key: Vec<u8> = (0..16).map(|i| (i * 17 + 9) as u8).collect();
    let cbc_key: Vec<u8> = (0..32).map(|i| (i * 7 + 7) as u8).collect();
    // The Fernet spec's key, its 44 characters decoded.
    let fernet_key = hex("730ff4c7af3d46923e8ed451ee813c87f790b0a226bc96a92de49b5e9c05e1ee");
    let mut secrets = Secrets::default();
    for bytes in [
        &scalar,
        &clamped,
        &key,
        &line("stream")[..256].to_vec(),
        &aes_key,
        &line("aes-stream")[..256].to_vec(),
        &cbc_key,
        &fernet_key,
        &vec![0x3c; 200],
    ] {
        secrets.add(bytes);
    }
    for value in [
        "c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721",
        "a6e3c57dd01abe90086538398355dd4c3b17aa873382b0f24d6129493d8aad60",
        // RFC 5903 section 8.1's i, the ECDH private key, and the shared
        // secret, the x of g^ir.
        "c88f01f510d9ac3f70a292daa2316de544e9aab8afe84049c62a9c57862d1433",
        "d6840f6b42f6edafd13116e0e12565202fef8e9ece7dce03812464d04b9442de",
    ]
    .into_iter()
    .chain(RFC7515_RSA_SECRETS)
    {
        let mut bytes = hex(value);
        secrets.add(&bytes);
        bytes.reverse();
        secrets.add(&bytes);
    }
    secrets
}

/// The crypto program built by the probe's lsc2 for `target`, run: its
/// runs, and the addresses of `hiddenMask` and `hiddenMask64` in it.
fn crypto_runs(compiler: &Path, target: &str, allocator: bool) -> Option<(Vec<Run>, Vec<u64>, PathBuf)> {
    let directory = scratch(&format!("crypto-{target}-{allocator}"));
    let program = directory.join("probe");
    build(compiler, target, allocator, "crypto-program.lsc", &program);
    let output = run(&program)?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(output.status.success(), "{target}: the probe failed: {:?}\n{stdout}", output.status);
    assert_eq!(stdout, crypto_expected(), "{target}: the probe's results");
    let secrets = crypto_secrets(&stdout);
    let all = records(&output.stderr);
    let addresses: Vec<&Record> = all.iter().filter(|r| r.kind == 9).collect();
    // Each RSA signature's output holds its 32 k + 8 bytes (crypto-stack.lsc,
    // `rsaSizes`), the two short DERs' included: without the lowering's
    // 16,400 bytes past ten times the key, the 2048-bit one's 2,910 would
    // not hold 8,200, and the 4096-bit one's 5,470 would need 10,922 more
    // to hold 16,392, so a smaller constant fails here too.
    let sizes: Vec<&Record> = all.iter().filter(|r| r.kind == 10).collect();
    assert!(sizes.len() >= 5, "{target}: the RSA signatures' size records: {}", sizes.len());
    assert!(
        sizes.iter().any(|size| size.words[0] == 512),
        "{target}: no size record of a 4096-bit key's signature"
    );
    for size in &sizes {
        let (k, capacity) = (size.words[0], size.words[1]);
        assert!(
            [256, 384, 512].contains(&k) && capacity >= 32 * k + 8,
            "{target}: an RSA signature's output holds {capacity} bytes, short of 32 k + 8 for k = {k}"
        );
    }
    // After each RSA entry, the output holds nothing past its result
    // (crypto-stack.lsc, `rsaZeros`): a refused signature and a refused
    // decoding leave only zeros, and a signature's workspace is zeroed. The
    // program has each: signatures that pass, the short DERs' refused, and
    // a PEM whose decoding is refused.
    let zeros: Vec<&Record> = all.iter().filter(|r| r.kind == 11).collect();
    for zero in &zeros {
        let (op, verdict, left) = (zero.words[0], zero.words[1], zero.words[2]);
        assert_eq!(left, 0, "{target}: RSA op {op} (verdict {verdict}) left {left} bytes past its result");
    }
    for (op, verdict) in [(1, 1), (1, 0), (2, 1), (3, 1), (3, 0), (4, 1)] {
        assert!(
            zeros.iter().any(|z| z.words[0] == op && z.words[1] == verdict),
            "{target}: no zeros record of RSA op {op} with verdict {verdict}"
        );
    }
    assert_eq!(addresses.len(), 1, "{target}: one address record");
    let masks = addresses[0].words.clone();
    let runs = all
        .iter()
        .filter(|r| r.kind != 9 && r.kind != 10 && r.kind != 11)
        .map(|r| read_run(target, r, &secrets))
        .collect();
    Some((runs, masks, program))
}

/// The `crypto` unit as lsc2 builds it, with the allocator on and off, for
/// `target`.
fn crypto_probe(target: &str) {
    let compiler = patched_lsc2(&format!("crypto-lsc2-{target}"), &[&CRYPTO_STACK]);
    for allocator in [true, false] {
        let Some((runs, masks, program)) = crypto_runs(&compiler, target, allocator) else { return };
        check_runs(target, built_by(allocator), &runs, &CRYPTO_CALLS);
        check_mask(&program, target, built_by(allocator), "hiddenMask", masks[0], 32);
        check_mask(&program, target, built_by(allocator), "hiddenMask64", masks[1], 64);
    }
}

/// A fault in an RSA signature: a bit of each one flipped just before the
/// unit checks it with e, as a glitch in the arithmetic would. The check
/// refuses every signature, so RFC 7515 A.2's key is refused at load and
/// no signature leaves the unit; without the check the faulted one would.
const RSA_FAULT: Patch = control(
    "crypto-rsa.lsc",
    &[(
        "  // The fault check, then the signature, or zeros where it failed.\n",
        "  rsaAt(s, 0).storeAligned(uint64, rsaAt(s, 0).loadAligned(uint64).bitXor(1))\n",
    )],
);

#[test]
fn an_rsa_signature_with_a_fault_is_refused() {
    let compiler = patched_lsc2("rsa-fault-lsc2", &[&RSA_FAULT]);
    let program = scratch("rsa-fault").join("faulted");
    build(&compiler, "x86_64-linux", true, "crypto-program.lsc", &program);
    let Some(output) = run(&program) else { return };
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(output.status.success(), "the faulted program failed: {:?}\n{stdout}", output.status);
    assert!(
        stdout.contains("\nrsa-load error crypto.rsaPrivateKeyFromPkcs1: the RSA operation was refused"),
        "the faulted signature was not refused:\n{stdout}"
    );
    assert!(!stdout.contains("\nrsa-sign "), "a faulted signature left the unit:\n{stdout}");
}

/// Faults in P-256's ECDH (op 5), each inserted in `p256Ecdh` after
/// `checkPoint` (compiler/lsc2/carried/crypto.lsc) has passed RFC 5903's
/// point through op 4: y's last byte flipped, so the point is off the
/// curve (`ptFromAffine`); its first byte made 02 (`first`); and d * Q's
/// Z zeroed after `ptMul`, the point at infinity (the test of Z). The
/// engine's own checks refuse each, so the call is a CryptoError and no
/// shared secret leaves the unit; without them the faulted one would.
const P256_ECDH_FAULTS: [(&str, Patch); 3] = [
    (
        "y off the curve",
        control(
            "crypto-p256.lsc",
            &[(
                "fn p256Ecdh(out: Addr, scalar: Addr, point: Addr) -> uint64:\n",
                "  point.offset(64).store(uint8, point.offset(64).load(uint8).bitXor(uint8(1)))\n",
            )],
        ),
    ),
    (
        "a first byte of 02",
        control(
            "crypto-p256.lsc",
            &[(
                "fn p256Ecdh(out: Addr, scalar: Addr, point: Addr) -> uint64:\n",
                "  point.store(uint8, uint8(2))\n",
            )],
        ),
    ),
    (
        "d * Q at infinity",
        control(
            "crypto-p256.lsc",
            &[(
                "  ptMul(shared, q, d)\n",
                "  ptZ(shared).storeAligned(uint64, uint64(0))\n  ptZ(shared).offset(8).storeAligned(uint64, uint64(0))\n  ptZ(shared).offset(16).storeAligned(uint64, uint64(0))\n  ptZ(shared).offset(24).storeAligned(uint64, uint64(0))\n",
            )],
        ),
    ),
];

#[test]
fn a_p256_ecdh_with_a_fault_is_refused() {
    for (i, (name, fault)) in P256_ECDH_FAULTS.iter().enumerate() {
        let compiler = patched_lsc2(&format!("p256-fault-lsc2-{i}"), &[fault]);
        let program = scratch(&format!("p256-fault-{i}")).join("faulted");
        build(&compiler, "x86_64-linux", true, "crypto-program.lsc", &program);
        let Some(output) = run(&program) else { return };
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        assert!(output.status.success(), "{name}: the faulted program failed: {:?}\n{stdout}", output.status);
        assert!(
            stdout.contains(
                "\np256-ecdh error crypto.p256Ecdh: the private key is not in [1, n - 1], or the engine refused the public key or d * Q\n"
            ),
            "{name}: the faulted ECDH was not refused:\n{stdout}"
        );
        assert!(
            !stdout.lines().any(|l| l.starts_with("p256-ecdh ") && !l.starts_with("p256-ecdh error ")),
            "{name}: a faulted ECDH's shared secret left the unit:\n{stdout}"
        );
    }
}

/// Each step of the `crypto` unit's entries, X25519, both AEADs' seal and
/// open, CBC and Fernet, P-256's public key, signature and ECDH, and RSA's
/// four ops, as lsc2 builds the unit for x86_64 Linux, fits the 8 KiB its
/// entry wipes; after each entry no secret word is left on the stack or in a
/// register; `hiddenMask` and `hiddenMask64` keep their volatile store and
/// load; each RSA signature's output holds its 32 k + 8 bytes; and after
/// each RSA entry its output holds nothing past its result (zeros
/// records), a refused short DER's signature and a refused PEM's decoding
/// included.
#[test]
fn crypto_on_x86_64_leaves_no_secret_on_the_stack_or_in_a_register() {
    crypto_probe("x86_64-linux");
}

/// The same for arm64 Linux, where this machine runs its code.
#[test]
fn crypto_on_arm64_leaves_no_secret_on_the_stack_or_in_a_register() {
    crypto_probe("arm64-linux");
}

/// Each step of `lsc_ed25519_key` and `lsc_ed25519_sign`, as lsc2 builds
/// the ed25519 unit for x86_64 Linux, fits the 8 KiB its entry wipes;
/// after each entry no secret word is left on the stack or in a register;
/// and `hiddenMask` keeps its volatile store and load.
#[test]
fn ed25519_on_x86_64_leaves_no_secret_on_the_stack_or_in_a_register() {
    ed25519_probe("x86_64-linux");
}

/// The same for arm64 Linux, where this machine runs its code (QEMU's
/// binfmt_misc on the build hosts).
#[test]
fn ed25519_on_arm64_leaves_no_secret_on_the_stack_or_in_a_register() {
    ed25519_probe("arm64-linux");
}

/// `program` under Valgrind's memcheck, which reports a use of a value
/// marked undefined as an error and then exits with 1.
fn valgrind(program: &Path) -> Output {
    Command::new("valgrind")
        .args(["--error-exitcode=1", "--track-origins=yes"])
        .arg(program)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("cannot run valgrind: {e}"))
}

/// Whether a host without Valgrind fails the constant-time check instead of
/// skipping it: with `LSC_REQUIRE_VALGRIND=1`, or on CI: `CI` set, or a
/// CI runner, whose env file sets `LSC_CI_HOME`, as
/// tests/browser_host_v2.rs checked for Chrome (it moved out with the browser host on Nov 28 2026). Every CI runner and
/// every build host has Valgrind 3.22 since Nov 8 2026.
fn valgrind_required() -> bool {
    std::env::var_os("LSC_REQUIRE_VALGRIND").is_some_and(|v| v == "1")
        || std::env::var_os("CI").is_some()
        || std::env::var_os("LSC_CI_HOME").is_some()
}

/// `program`, built by lsc2 with `patches` and `TASKS_CTGRIND` made to its
/// runtime/, for x86_64 Linux with the allocator on or off, as `name`.
fn ctgrind_build(name: &str, patches: &[&Patch], allocator: bool, program: &str) -> PathBuf {
    let mut patches = patches.to_vec();
    patches.push(&TASKS_CTGRIND);
    let compiler = patched_lsc2(&format!("{name}-lsc2"), &patches);
    let out = scratch(name).join("program");
    build(&compiler, "x86_64-linux", allocator, program, &out);
    out
}

/// Whether the ctgrind check can run here: false, with a line that says
/// why, off x86_64 Linux and where Valgrind is not installed (which fails
/// where `valgrind_required`).
fn ctgrind_can_run() -> bool {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        eprintln!("the ctgrind check: skipped, it runs on x86_64 Linux only");
        return false;
    }
    let version = Command::new("valgrind").arg("--version").output();
    if !version.is_ok_and(|v| v.status.success()) {
        assert!(
            !valgrind_required(),
            "the ctgrind check cannot run: valgrind is not installed (apt-get install valgrind). \
             LSC_REQUIRE_VALGRIND=1, CI or LSC_CI_HOME is set, so this fails instead of skipping"
        );
        eprintln!(
            "the ctgrind check: skipped, valgrind is not installed (LSC_REQUIRE_VALGRIND=1 fails \
             instead of skipping)"
        );
        return false;
    }
    true
}

/// `CTGRIND_CONTROLS`' control number `index`: built and run under
/// Valgrind, it must be reported.
fn ctgrind_control(index: usize) {
    if !ctgrind_can_run() {
        return;
    }
    let (name, program, patches, report) = &CTGRIND_CONTROLS[index];
    let program =
        ctgrind_build(&format!("ctgrind-control-{}", name.replace(' ', "-")), patches, true, program);
    let output = valgrind(&program);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success() && stderr.contains(report),
        "the {name} control was not reported:\n{stderr}"
    );
    eprintln!("the {name} control: reported");
}

/// One unit of the check, `ed25519` or `crypto`, with the register allocator
/// on or off: its program must run clean under Valgrind with the expected
/// results.
fn ctgrind_unit(unit: &str, allocator: bool) {
    if !ctgrind_can_run() {
        return;
    }
    let (patch, program, expected) = match unit {
        "ed25519" => (&ED25519_CTGRIND, "ed25519-program.lsc", ed25519_expected()),
        "crypto" => (&CRYPTO_CTGRIND, "crypto-program.lsc", crypto_expected().to_string()),
        other => panic!("no ctgrind unit {other}"),
    };
    let built = ctgrind_build(&format!("ctgrind-{unit}-{allocator}"), &[patch], allocator, program);
    let output = valgrind(&built);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let label = format!("{unit}, allocator {}", if allocator { "on" } else { "off" });
    assert!(output.status.success(), "{label}: ctgrind found a secret-dependent branch or index:\n{stderr}");
    assert!(stderr.contains("ERROR SUMMARY: 0 errors"), "{label}:\n{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "{label}: the program's results under Valgrind"
    );
    eprintln!("{label}: ctgrind passed");
}

/// Monocypher's ctgrind check, as tests/ed25519.rs and tests/l8_crypto.rs
/// ran it on clang's build until the Rust lsc went, on the ed25519 and
/// `crypto` units as lsc2 builds them for x86_64 Linux, with its register
/// allocator on and off:
/// each entry's secrets are marked undefined before it runs
/// (tests/compiler_lsc2_secrets/ctgrind.lsc), so a branch or a memory index
/// that depends on one is an error. Its controls (`CTGRIND_CONTROLS`), a
/// branch on a secret in each engine and a table read at one, must each be
/// reported, each in its own test; a unit's test does not wait on them.
/// arm64 needs Valgrind on an arm64 Linux host, which none
/// of ours has (gbox-1 has none, Nov 6).
///
/// It is the only check of the constant time of lsc2's code for the
/// units, so it runs with the rest of the suite, wherever lsc2's tests run
/// (a change to compiler/ or runtime/ runs them in a pull's run, and
/// our CI runs every test on main), not only when asked for: on
/// Nov 8 2026, as one test, it took about 52 s after the shared lsc2 build. A host
/// without Valgrind skips it with a line that says so, but on CI it fails
/// (`valgrind_required`).
///
/// One `#[test]` for each control and each unit and allocator setting, so
/// that nextest runs them side by side: as one test it ran the 13 controls
/// and the four units one after another, each a build of a patched lsc2
/// and a Valgrind run, 463 to 537 s of main's ~10 minutes.
/// The names all begin `the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_`,
/// which .config/nextest.toml's priority filter matches.
macro_rules! ctgrind_tests {
    ($($name:ident => $body:expr;)*) => {
        $(
            #[test]
            fn $name() {
                $body
            }
        )*
    };
}

ctgrind_tests! {
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_0 => ctgrind_control(0);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_1 => ctgrind_control(1);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_2 => ctgrind_control(2);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_3 => ctgrind_control(3);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_4 => ctgrind_control(4);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_5 => ctgrind_control(5);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_6 => ctgrind_control(6);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_7 => ctgrind_control(7);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_8 => ctgrind_control(8);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_9 => ctgrind_control(9);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_10 => ctgrind_control(10);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_11 => ctgrind_control(11);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_control_12 => ctgrind_control(12);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_ed25519_allocator_on => ctgrind_unit("ed25519", true);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_ed25519_allocator_off => ctgrind_unit("ed25519", false);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_crypto_allocator_on => ctgrind_unit("crypto", true);
    the_units_as_lsc2_builds_them_pass_ctgrind_on_x86_64_crypto_allocator_off => ctgrind_unit("crypto", false);
}

/// `CTGRIND_CONTROLS` has as many controls as `ctgrind_tests!` names: a
/// control added there without a test above would never run.
#[test]
fn every_ctgrind_control_has_its_own_test() {
    assert_eq!(CTGRIND_CONTROLS.len(), 13, "add or remove a control_<n> test in ctgrind_tests!");
}

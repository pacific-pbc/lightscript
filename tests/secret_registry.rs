//! The runtime's registry of secret values (runtime/secrets.lsc), which
//! scrub-on-write reads. Only `stdio.readSecret` registers,
//! and no program can read the set, so these
//! checks build their programs against a copy of runtime/ of their own
//! (tests/secret_registry/): there `stdio.error.write(b)` registers `b` as
//! `readSecret`'s line registers, and writes the registry's state on
//! standard error in place of `b` (probe.lsc, print-probe.lsc). Every value
//! here is made up.
//!
//! 1. A value's needles are its forms, in order, each as this file works it
//!    out on its own (`expected_forms`): plain, hex, base64 and base64url
//!    at the three alignments, JSON, `\x` and URL escapes.
//! 2. The strength floor, a value's lines, a line over 4 KiB and a value
//!    already in the set.
//! 3. The cap: 4,096 registration attempts, then the counted line on
//!    standard error, and from then on every registration refused, a
//!    value already in the set too; and the cap reached as soon by one
//!    value registered 4,097 times (membership-blind).
//! 4. Registration racing scans of both descriptors' hazard slots from 8
//!    tasks: no scan reads a snapshot that is not whole, no more than two
//!    retired snapshots are left after a registration, and at least one
//!    scan was overlapped by a registration (else the test fails, having
//!    raced nothing); natively and, where it can run, on arm64 Linux. A
//!    scan of a descriptor other than 1 or 2 is refused, not empty.
//! 5. node's registry (carried/jsgen-runtime-bytes.js) gives the same
//!    needles and the same full line, for a program whose `readSecret` is
//!    never reached, called from code put after the build's own.
//! 6. The full line names the cap that tripped: needle bytes too, on
//!    native and node.
//! 7. On a pty, `stdio.readSecret` itself registers what was typed, on
//!    native and on node.
//! 8. A refused allocation at either native site keeps the old snapshot
//!    and fills the registry (later duplicate, weak and empty lines each
//!    refused). On node, a registration that throws during a real
//!    `readSecret` on a pty goes through `$secretEnd`'s own catch, which
//!    refuses it and still hands the task its line.
//! 9. One snapshot held across several publications stays whole.
//!
//! The arm64 lowering the hazard slots' ordering rests on is held by
//! compiler/lsc/secret_ordering.test.lsc.

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::ffi::{CStr, c_char, c_int};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2_unbound as lsc2;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("secret-registry")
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

/// `text` with the export of `function`, `symbol`'s, taken off it.
fn unexported(text: &str, file: &str, symbol: &str, function: &str) -> String {
    let exported = format!("@export(\"{symbol}\")\nfn {function}(");
    assert_eq!(text.matches(&exported).count(), 1, "runtime/{file} exports {function} once");
    text.replace(&exported, &format!("fn {function}("))
}

const SWITCH_ON: &str = "fn scrubOn() -> bool:\n  true\n";
const SWITCH_OFF: &str = "fn scrubOn() -> bool:\n  false\n";
const NODE_SWITCH_ON: &str = "function $scrubOn() {\n  return true;\n}";
const NODE_SWITCH_OFF: &str = "function $scrubOn() {\n  return false;\n}";

/// lsc2 in a home of its own whose runtime/ is this checkout's with the
/// probe in: secrets.lsc with probe.lsc after it, streams.lsc whose
/// `streamWriteAll` gives its export to tests/secret_routes/streams-hook.lsc's,
/// and print.lsc whose `logBytesWait` gives its export to print-probe.lsc's,
/// with print-probe.lsc's Stream hook after it. lsc2 reads its
/// units from the runtime/ of the nearest directory above its executable
/// that has one (compiler/lsc/home.lsc); its home is `runtime_home`'s
/// (tests/support/patched_runtime.rs).
fn probed_lsc2() -> PathBuf {
    let home = scratch("home");
    patched_runtime::runtime_home(&home, |runtime| {
        let probe =
            |name: &str| std::fs::read_to_string(root().join("tests/secret_registry").join(name)).unwrap();
        let secrets = runtime.join("secrets.lsc");
        let mut text = std::fs::read_to_string(&secrets).unwrap();
        // `registerLocked`'s two allocations go through the probe's
        // `probeAlloc`, which a test can make fail (`FAIL:1`, `FAIL:2`).
        for (call, site) in [
            ("buffer = rt.tryAlloc(", "buffer = probeAlloc(1, "),
            ("made = rt.tryAlloc(", "made = probeAlloc(2, "),
        ] {
            assert_eq!(text.matches(call).count(), 1, "runtime/secrets.lsc has `{call}` once");
            text = text.replace(call, site);
        }
        std::fs::write(&secrets, format!("{text}\n{}", probe("probe.lsc"))).unwrap();
        // Scrub-on-write is on: its stderr
        // scan would redact the probe's own report, whose hex is one of a
        // value's registered forms. These checks are of the registry, which
        // registers the same with the switch off, so their home turns it off.
        let scrub = runtime.join("scrub.lsc");
        let text = std::fs::read_to_string(&scrub).unwrap();
        assert_eq!(text.matches(SWITCH_ON).count(), 1, "runtime/scrub.lsc holds the switch once");
        std::fs::write(&scrub, text.replacen(SWITCH_ON, SWITCH_OFF, 1)).unwrap();
        // Standard error's Stream writes ask print-probe.lsc's hook first
        // (tests/secret_routes/streams-hook.lsc).
        let streams = runtime.join("streams.lsc");
        let text = unexported(
            &std::fs::read_to_string(&streams).unwrap(),
            "streams.lsc",
            "lsc_stream_write",
            "streamWriteAll",
        );
        let hook = std::fs::read_to_string(root().join("tests/secret_routes/streams-hook.lsc")).unwrap();
        std::fs::write(&streams, format!("{text}\n{hook}")).unwrap();
        let print = runtime.join("print.lsc");
        let text = unexported(
            &std::fs::read_to_string(&print).unwrap(),
            "print.lsc",
            "lsc.log_bytes_wait",
            "logBytesWait",
        );
        std::fs::write(&print, format!("{text}\n{}", probe("print-probe.lsc"))).unwrap();
    })
}

fn compiler() -> &'static Path {
    static COMPILER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    COMPILER.get_or_init(probed_lsc2)
}

/// `source`, built with the probe for `target` (the host's when `None`):
/// the executable.
fn probed_build(name: &str, source: &str, target: Option<&str>) -> PathBuf {
    let dir = scratch(name);
    let program = dir.join("main.lsc");
    std::fs::write(&program, source).unwrap();
    let out = dir.join("main");
    let mut command = Command::new(compiler());
    command.current_dir(&dir);
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    let built = command.arg(&program).arg("-o").arg(&out).checked_output();
    succeeded(&format!("lsc2 {name}"), &built);
    out
}

/// `source`, built with the probe and run: its standard error.
fn probed(name: &str, source: &str) -> String {
    let out = probed_build(name, source, None);
    let ran = Command::new(&out).stdin(Stdio::null()).env("LSC_CPU_WORKERS", "4").checked_output();
    succeeded(&format!("{name}'s run"), &ran);
    String::from_utf8(ran.stderr).unwrap()
}

/// The last `probe <name>=<n>` line's number.
fn probe_count(stderr: &str, name: &str) -> Option<u64> {
    let head = format!("probe {name}=");
    stderr.lines().filter_map(|l| l.strip_prefix(&head)).next_back().map(|n| n.parse().unwrap())
}

/// A program that hands each of `values` to the registry, then `DUMP`.
fn registering(values: &[&str]) -> String {
    let mut source = String::from("fn main[stdio.error]():\n");
    for value in values {
        source.push_str(&format!("  _ <= stdio.error.write({}.bytes())\n", literal(value)));
    }
    source.push_str("  _ <= stdio.error.write(\"DUMP\".bytes())\n");
    source
}

/// `value` as a LightScript string literal.
fn literal(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The last state the probe wrote: its `probe entries=...` line and the
/// needles after it, in hex.
fn last_state(stderr: &str) -> (String, Vec<String>) {
    let mut head = String::new();
    let mut needles = Vec::new();
    for line in stderr.lines() {
        if line.starts_with("probe entries=") {
            head = line.to_string();
            needles.clear();
        } else if let Some(hex) = line.strip_prefix("probe needle ") {
            needles.push(hex.to_string());
        }
    }
    (head, needles)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

const LIMIT: usize = 4096;

fn cut(mut form: Vec<u8>) -> Vec<u8> {
    form.truncate(LIMIT);
    form
}

/// Base64 of `bytes`, with no padding: each 6 bits, the last ones filled
/// with zero bits.
fn base64(bytes: &[u8], url: bool) -> Vec<u8> {
    let alphabet: &[u8] = if url {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    let bits = bytes.len() * 8;
    let mut out = Vec::new();
    let mut at = 0;
    while at < bits {
        let mut v = 0usize;
        for k in 0..6 {
            let bit = at + k;
            let set = bit < bits && bytes[bit / 8] & (0x80 >> (bit % 8)) != 0;
            v = v * 2 + usize::from(set);
        }
        out.push(alphabet[v]);
        at += 6;
    }
    out
}

/// The characters of the base64 of `align` zero bytes and then `piece`
/// that only the piece's bits decide.
fn base64_middle(piece: &[u8], align: usize, url: bool) -> Vec<u8> {
    let mut padded = vec![0u8; align];
    padded.extend_from_slice(piece);
    let encoded = base64(&padded, url);
    let first = (align * 8).div_ceil(6);
    let last = (align + piece.len()) * 8 / 6;
    cut(encoded[first..last].to_vec())
}

fn escaped(piece: &[u8], escape: impl Fn(u8) -> Option<String>) -> Vec<u8> {
    let mut out = Vec::new();
    for &b in piece {
        let next = match escape(b) {
            Some(text) => text.into_bytes(),
            None => vec![b],
        };
        if out.len() + next.len() > LIMIT {
            break;
        }
        out.extend(next);
    }
    out
}

/// A piece's needles, in order, with an empty one or one equal to an
/// earlier one left out (runtime/secrets.lsc, `emitForms`).
fn expected_forms(piece: &[u8]) -> Vec<Vec<u8>> {
    let hex_of = |upper: bool| {
        let text: String =
            piece.iter().map(|b| if upper { format!("{b:02X}") } else { format!("{b:02x}") }).collect();
        cut(text.into_bytes())
    };
    let json = escaped(piece, |b| match b {
        b'"' => Some("\\\"".into()),
        b'\\' => Some("\\\\".into()),
        8 => Some("\\b".into()),
        12 => Some("\\f".into()),
        10 => Some("\\n".into()),
        13 => Some("\\r".into()),
        9 => Some("\\t".into()),
        b if b < 32 => Some(format!("\\u{b:04x}")),
        _ => None,
    });
    let control = escaped(piece, |b| match b {
        9 => Some("\\t".into()),
        10 => Some("\\n".into()),
        b if b < 32 || b == 127 => Some(format!("\\x{b:02x}")),
        _ => None,
    });
    let url = |upper: bool| {
        escaped(piece, |b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                None
            } else if upper {
                Some(format!("%{b:02X}"))
            } else {
                Some(format!("%{b:02x}"))
            }
        })
    };
    let all = vec![
        cut(piece.to_vec()),
        hex_of(false),
        hex_of(true),
        base64_middle(piece, 0, false),
        base64_middle(piece, 1, false),
        base64_middle(piece, 2, false),
        base64_middle(piece, 0, true),
        base64_middle(piece, 1, true),
        base64_middle(piece, 2, true),
        json,
        control,
        url(false),
        url(true),
    ];
    let mut out: Vec<Vec<u8>> = Vec::new();
    for form in all {
        if !form.is_empty() && !out.contains(&form) {
            out.push(form);
        }
    }
    out
}

/// A value of a key's shape with every escape: a quote, a backslash, a
/// tab, a slash, `+`, `%` and a byte that is not ASCII.
const ODD_KEY: &str = "tok_A1b2C3d4/\"e+f?g%h\\i\tj~ü-end";

#[test]
fn a_value_registers_its_forms() {
    let stderr = probed("forms", &registering(&[ODD_KEY]));
    let (head, needles) = last_state(&stderr);
    let forms = expected_forms(ODD_KEY.as_bytes());
    let bytes: usize = forms.iter().map(Vec::len).sum();
    assert_eq!(head, format!("probe entries=1 needles={} bytes={bytes} refused=0", forms.len()), "{stderr}");
    let want: Vec<String> = forms.iter().map(|f| hex(f)).collect();
    assert_eq!(needles, want, "{stderr}");
}

/// A value holding ESC (0x1b), which JSON escapes as `\u001b`: its JSON
/// needle is that text in lower-case hex, the bytes `json.quote` writes for
/// it since then (lib/json/tests/main.lsc, `writerCases`, pins
/// `json.quote` of every control byte, ESC among them), so a secret written through `json.quote`,
/// `json.encode` or `JsonWriter` is still scrubbed. With upper-case hex
/// here it would not be.
const ESC_KEY: &str = "tok_esc\u{1b}[31m_red_K9q2Lx7vB4";

#[test]
fn a_control_byte_value_has_the_json_needle_json_quote_writes() {
    let stderr = probed("esc-forms", &registering(&[ESC_KEY]));
    let (_head, needles) = last_state(&stderr);
    let json_form = b"tok_esc\\u001b[31m_red_K9q2Lx7vB4".to_vec();
    assert!(needles.contains(&hex(&json_form)), "no lower-case JSON needle: {stderr}");
    let upper = b"tok_esc\\u001B[31m_red_K9q2Lx7vB4".to_vec();
    assert!(!needles.contains(&hex(&upper)), "an upper-case JSON needle: {stderr}");
    let want: Vec<String> = expected_forms(ESC_KEY.as_bytes()).iter().map(|f| hex(f)).collect();
    assert_eq!(needles, want, "{stderr}");
}

#[test]
fn a_typical_key_has_about_nine_needles() {
    // Made up, and put together at run time so no file holds a whole
    // key shape for the repo's leak check to flag.
    let made_up = format!("{}_{}_{}", "sk", "live", "51Hq8ZtExampleOnlyNotARealKey00");
    let key = made_up.as_str();
    let stderr = probed("typical", &registering(&[key]));
    let (head, needles) = last_state(&stderr);
    let want: Vec<String> = expected_forms(key.as_bytes()).iter().map(|f| hex(f)).collect();
    assert_eq!(needles, want, "{stderr}");
    assert!((6..=10).contains(&needles.len()), "{head}: {} needles", needles.len());
}

#[test]
fn the_floor_keeps_out_short_and_weak_values() {
    let weak = ["abc1234", "aaaabbbbccc", "abcdefghijkl", "123456789012345", ""];
    let stderr = probed("floor", &registering(&weak));
    assert_eq!(last_state(&stderr).0, "probe entries=0 needles=0 bytes=0 refused=0", "{stderr}");
    let strong = ["abcdefghijklmnop", "1234567890123456", "a-b-c-d-e"];
    let stderr = probed("floor-strong", &registering(&strong));
    assert!(last_state(&stderr).0.starts_with("probe entries=3 "), "{stderr}");
}

#[test]
fn each_line_registers_once() {
    let whole = "first-line-key\nsecond-line-key\r\n";
    let values = [whole, whole, "first-line-key"];
    let stderr = probed("lines", &registering(&values));
    let (head, needles) = last_state(&stderr);
    // Each line, then the whole value, once.
    assert!(head.starts_with("probe entries=3 "), "{stderr}");
    assert_eq!(needles, needles_of(&["first-line-key", "second-line-key", whole]), "{stderr}");
}

/// The needles, in hex, of `pieces` in order: each piece's forms.
fn needles_of(pieces: &[&str]) -> Vec<String> {
    let mut want: Vec<String> = Vec::new();
    for piece in pieces {
        want.extend(expected_forms(piece.as_bytes()).iter().map(|f| hex(f)));
    }
    want
}

/// A value whose lines are each too weak to register but whose whole is
/// strong registers the whole value: its plain form, and the forms that
/// hold no line break, such as hex and base64, which a print of the whole
/// value or of its encoding shows (of the secrets design, "Values with
/// newlines"). A value whose lines are strong too
/// registers both kinds of piece. Native.
#[test]
fn a_strong_whole_value_registers_though_its_lines_are_weak() {
    let weak_lines = "abc1\nDEF2";
    let stderr = probed("whole-weak", &registering(&[weak_lines]));
    let (head, needles) = last_state(&stderr);
    assert!(head.starts_with("probe entries=1 "), "{stderr}");
    assert_eq!(needles, needles_of(&[weak_lines]), "{stderr}");
    assert!(needles.contains(&hex(weak_lines.as_bytes())), "the whole value's plain form");
    assert!(needles.contains(&hex(hex(weak_lines.as_bytes()).as_bytes())), "the whole value's hex form");
    let strong = "strong-line-Ka1\nstrong-line-Kb2";
    let stderr = probed("whole-strong", &registering(&[strong]));
    let (head, needles) = last_state(&stderr);
    assert!(head.starts_with("probe entries=3 "), "{stderr}");
    assert_eq!(needles, needles_of(&["strong-line-Ka1", "strong-line-Kb2", strong]), "{stderr}");
}

/// A line ends at CR, at LF and at CRLF, as the scrub releases a line at
/// CR as well as LF: a value of two lines split by
/// CR, or by CRLF, registers both lines and the whole. Native.
#[test]
fn a_carriage_return_ends_a_piece() {
    for (name, value) in [("cr", "alpha-Key-123\rbravo-Key-456"), ("crlf", "alpha-Key-123\r\nbravo-Key-456")]
    {
        let stderr = probed(&format!("pieces-{name}"), &registering(&[value]));
        let (head, needles) = last_state(&stderr);
        assert!(head.starts_with("probe entries=3 "), "{name}: {stderr}");
        assert_eq!(needles, needles_of(&["alpha-Key-123", "bravo-Key-456", value]), "{name}: {stderr}");
    }
}

/// Two lines of 3,000 bytes with a break between them: the value is over
/// 4 KiB though neither line is.
fn long_value_with_a_break() -> (String, String, String) {
    let line = |shift: usize| -> String {
        (0..3000)
            .map(|i| {
                char::from(
                    b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
                        [(i * 7 + i / 62 + shift) % 62],
                )
            })
            .collect()
    };
    let first = line(3);
    let second = line(41);
    let value = format!("{first}\n{second}");
    (first, second, value)
}

/// A value over 4 KiB that holds a line break registers its lines, then
/// the whole's first and last 4 KiB, in that order, and is one attempt:
/// after 4,095 short keys it takes the 4,096th place, and the next attempt
/// is refused. Native and node.
#[test]
fn a_long_value_with_a_break_is_its_lines_then_its_ends_in_one_attempt() {
    let (first, second, value) = long_value_with_a_break();
    let bytes = value.as_bytes();
    let head = std::str::from_utf8(&bytes[..LIMIT]).unwrap();
    let tail = std::str::from_utf8(&bytes[bytes.len() - LIMIT..]).unwrap();
    let want = needles_of(&[&first, &second, head, tail]);
    let stderr = probed("long-break", &registering(&[&value]));
    let (state, needles) = last_state(&stderr);
    assert!(state.starts_with("probe entries=4 ") && state.ends_with(" refused=0"), "{state}");
    assert_eq!(needles, want, "native");
    let source = format!(
        "fn main[stdio.error]():\n  let i = 0\n  while i < 4095:\n    _ <= stdio.error.write(f'cap-${{i.add(10000, saturate)}}-x'.bytes())\n    now i = i.add(1, saturate)\n  _ <= stdio.error.write({}.bytes())\n  _ <= stdio.error.write(\"DUMP\".bytes())\n  _ <= stdio.error.write(\"cap-99999-x\".bytes())\n  _ <= stdio.error.write(\"DUMP\".bytes())\n",
        literal(&value)
    );
    let stderr = probed("long-break-cap", &source);
    let heads: Vec<&str> = stderr.lines().filter(|l| l.starts_with("probe entries=")).collect();
    // The first `DUMP`'s state, before the 4,097th attempt, is third from
    // the end (the probe writes one after every registration too).
    assert!(heads[heads.len() - 3].ends_with(" refused=0"), "{stderr}");
    assert!(heads[heads.len() - 1].ends_with(" refused=1"), "{stderr}");
    assert_eq!(stderr.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(), [FULL_LINE]);
    if !node_available() {
        return;
    }
    let node = node_registry(
        "node-long-break",
        &format!("$secretRegister({});\n$probeDump();\n", js_string(&value)),
    );
    let (state, needles) = last_state(&node);
    assert!(state.starts_with("probe entries=4 ") && state.ends_with(" refused=0"), "{state}");
    assert_eq!(needles, want, "node");
    let tail_js = format!(
        "for (let i = 0; i < 4095; i++) $secretRegister(\"cap-\" + (i + 10000) + \"-x\");\n$secretRegister({});\n$probeDump();\n$secretRegister(\"cap-99999-x\");\n$probeDump();\n",
        js_string(&value)
    );
    let node = node_registry("node-long-break-cap", &tail_js);
    let heads: Vec<&str> = node.lines().filter(|l| l.starts_with("probe entries=")).collect();
    assert!(heads[heads.len() - 2].ends_with(" refused=0"), "{node}");
    assert!(heads[heads.len() - 1].ends_with(" refused=1"), "{node}");
    assert_eq!(node.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(), [FULL_LINE]);
}

/// The node runtime's JSON needle for a value holding ESC is the native
/// one: lower-case `\u001b`, the bytes `json.quote` writes on node too.
/// With upper-case hex in
/// compiler/lsc/carried/jsgen-runtime-bytes.js's `$secretJson` this fails.
#[test]
fn node_registers_a_control_byte_values_json_needle_as_native_does() {
    if !node_available() {
        return;
    }
    let node = node_registry(
        "node-esc-forms",
        &format!("$secretRegister({});\n$probeDump();\n", js_string(ESC_KEY)),
    );
    let native = probed("node-esc-forms-native", &registering(&[ESC_KEY]));
    assert_eq!(last_state(&node), last_state(&native), "node:\n{node}\nnative:\n{native}");
    let (_head, needles) = last_state(&node);
    let lower = b"tok_esc\\u001b[31m_red_K9q2Lx7vB4".to_vec();
    let upper = b"tok_esc\\u001B[31m_red_K9q2Lx7vB4".to_vec();
    assert!(needles.contains(&hex(&lower)) && !needles.contains(&hex(&upper)), "{node}");
}

/// The same on node: the whole value of weak lines, and lines split by CR
/// and by CRLF, give the needles native gives.
#[test]
fn node_registers_whole_values_and_cr_pieces_as_native_does() {
    if !node_available() {
        return;
    }
    let values = [
        "abc1\nDEF2",
        "strong-line-Ka1\nstrong-line-Kb2",
        "alpha-Key-123\rbravo-Key-456",
        "alpha-Key-777\r\nbravo-Key-888",
    ];
    let calls: String = values.iter().map(|v| format!("$secretRegister({});\n", js_string(v))).collect();
    let node = node_registry("node-whole-cr", &format!("{calls}$probeDump();\n"));
    let native = probed("node-whole-cr-native", &registering(&values));
    assert_eq!(last_state(&node), last_state(&native), "node:\n{node}\nnative:\n{native}");
    let (head, needles) = last_state(&native);
    assert!(head.starts_with("probe entries=10 ") && head.ends_with(" refused=0"), "{head}");
    let want = needles_of(&[
        values[0],
        "strong-line-Ka1",
        "strong-line-Kb2",
        values[1],
        "alpha-Key-123",
        "bravo-Key-456",
        values[2],
        "alpha-Key-777",
        "bravo-Key-888",
        values[3],
    ]);
    assert_eq!(needles, want, "{native}");
}

#[test]
fn a_long_line_registers_its_first_and_last_4_kib() {
    let long: String = (0..5000)
        .map(|i| char::from(b"0123456789abcdefghijklmnopqrstuvwxyz"[(i * 7 + i / 36) % 36]))
        .collect();
    let stderr = probed("long", &registering(&[&long]));
    let (head, needles) = last_state(&stderr);
    assert!(head.starts_with("probe entries=2 "), "{stderr}");
    let mut want: Vec<String> = Vec::new();
    for piece in [&long.as_bytes()[..LIMIT], &long.as_bytes()[long.len() - LIMIT..]] {
        want.extend(expected_forms(piece).iter().map(|f| hex(f)));
    }
    assert_eq!(needles, want);
    assert!(needles.iter().all(|n| n.len() <= 2 * LIMIT));
}

/// The cap's program: 4,097 values, then the first again, then `DUMP`.
const CAP_PROGRAM: &str = "fn main[stdio.error]():
  let i = 0
  while i < 4097:
    _ <= stdio.error.write(f'cap-${i.add(10000, saturate)}-x'.bytes())
    now i = i.add(1, saturate)
  _ <= stdio.error.write(\"cap-10000-x\".bytes())
  _ <= stdio.error.write(\"DUMP\".bytes())
";

/// The attempts cap's line: it names the budget that ran out, not the
/// values held, and counts attempts after the cap, not secrets left
/// unscrubbed (of the secrets design, as amended,
/// a68d47b8).
const FULL_LINE: &str = "secret registry full (4,096 registration attempts): 1 attempt after the cap";

/// The bytes cap's line, which names its budget the same way.
const BYTES_FULL_LINE: &str = "secret registry full (1 MiB of form bytes): 1 attempt after the cap";

#[test]
fn past_the_cap_every_registration_is_refused_and_counted() {
    let stderr = probed("cap", CAP_PROGRAM);
    assert_eq!(stderr.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(), [FULL_LINE]);
    let (head, _) = last_state(&stderr);
    // The 4,097th value and then one already in the set: both refused.
    assert!(head.starts_with("probe entries=4096 ") && head.ends_with(" refused=2"), "{head}");
}

/// The same value 4,097 times: the cap counts each registration as it
/// counts a new value's, so the 4,097th is refused with the same line,
/// though the set holds one entry (membership-blind).
const SAME_PROGRAM: &str = "fn main[stdio.error]():
  let i = 0
  while i < 4097:
    _ <= stdio.error.write(\"same-key-0001\".bytes())
    now i = i.add(1, saturate)
  _ <= stdio.error.write(\"DUMP\".bytes())
";

#[test]
fn a_value_the_set_holds_counts_toward_the_cap_as_a_new_one_does() {
    // The value's forms fit 256 bytes, so 4,097 attempts reach the
    // attempts cap long before the 1 MiB byte budget.
    let form_bytes: usize = expected_forms(b"same-key-0001").iter().map(Vec::len).sum();
    assert!(form_bytes <= 256 && form_bytes * 4097 < 1048576, "{form_bytes} bytes of forms");
    let stderr = probed("same", SAME_PROGRAM);
    assert_eq!(stderr.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(), [FULL_LINE]);
    let (head, _) = last_state(&stderr);
    assert!(head.starts_with("probe entries=1 ") && head.ends_with(" refused=1"), "{head}");
}

/// One value registered up to the cap fills the registry with a single
/// entry, so the full line names the attempts budget, never a count of
/// values held: native and node give the same
/// line, and neither says "values".
#[test]
fn a_single_value_up_to_the_cap_names_attempts() {
    let native = probed("single-to-cap", SAME_PROGRAM);
    let native_full: Vec<&str> = native.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(native_full, [FULL_LINE]);
    assert!(last_state(&native).0.starts_with("probe entries=1 "), "{native}");
    assert!(!native_full[0].contains("value"), "{native_full:?}");
    if !node_available() {
        return;
    }
    let tail = "for (let i = 0; i < 4097; i++) $secretRegister(\"same-key-0001\");\n$probeDump();\n";
    let node = node_registry("node-single-to-cap", tail);
    let node_full: Vec<&str> = node.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(node_full, [FULL_LINE]);
    assert!(last_state(&node).0.starts_with("probe entries=1 "), "{node}");
}

#[test]
fn registration_racing_scans_never_frees_a_held_snapshot() {
    let stderr = probed("stress", STRESS_PROGRAM);
    stress_held(&stderr);
}

/// 8 tasks, each registering 300 values between scans of both hazard
/// slots (probe.lsc's `STRESS:` path), then `DUMP`.
const STRESS_PROGRAM: &str = "fn stress[stdio.error](base: int):
  let i = 0
  while i < 300:
    _ <= stdio.error.write(f'STRESS:${base}:${i}:key'.bytes())
    now i = i.add(1, saturate)

fn main[task, stdio.error]():
  tasks.all:
    for n in [1, 2, 3, 4, 5, 6, 7, 8]:
      task stress(n)
  _ <= stdio.error.write(\"DUMP\".bytes())
";

/// The stress run held: no torn scan, no snapshot left unfreed, every
/// value in, and at least one scan that a registration overlapped (else
/// the run proved nothing about the hazard slots, and fails).
fn stress_held(stderr: &str) {
    let bad: Vec<&str> =
        stderr.lines().filter(|l| *l == "probe torn" || l.starts_with("probe retired")).collect();
    assert!(bad.is_empty(), "{bad:?}");
    assert!(last_state(stderr).0.starts_with("probe entries=2400 "), "{stderr}");
    let overlaps = probe_count(stderr, "overlaps").expect("the dump's overlap count");
    assert!(overlaps > 0, "no scan overlapped a registration, so the race was never run");
    eprintln!("stress: {overlaps} scans overlapped a registration");
}

/// The stress on arm64 Linux, whose weaker memory order is the one the
/// hazard protocol's ordering matters on. There is no arm64 build
/// host today (Nov 13), so where the kernel can't run an arm64 program
/// (ENOEXEC) it skips, unless `LSC_ARM64_RUNS` is set, as
/// tests/compiler_arm64.rs does; under qemu-user on an x86_64 host it runs
/// the arm64 code with the host's stronger order.
#[test]
fn registration_racing_scans_holds_on_arm64() {
    let out = probed_build("stress-arm64", STRESS_PROGRAM, Some("arm64-linux"));
    let ran = Command::new(&out).stdin(Stdio::null()).env("LSC_CPU_WORKERS", "4").output();
    let ran = match ran {
        Err(e) if e.raw_os_error() == Some(8) && std::env::var_os("LSC_ARM64_RUNS").is_none() => {
            eprintln!("skipped: this machine can't run an arm64 program");
            return;
        }
        other => other.unwrap(),
    };
    succeeded("the arm64 stress run", &ran);
    stress_held(&String::from_utf8(ran.stderr).unwrap());
}

/// A refused allocation at either of `registerLocked`'s two sites (the
/// forms' buffer, 1; the new snapshot, 2) keeps the old snapshot, writes
/// the out-of-memory line, and fills the registry: a value already in the
/// set, a weak one and an empty line after it are each refused and
/// counted, with the old snapshot still whole, once the allocations work
/// again.
#[test]
fn a_refused_allocation_keeps_the_old_set_and_fills_the_registry() {
    let kept = "alloc-key-AAAA-1";
    for site in ["1", "2"] {
        let source = format!(
            "fn main[stdio.error]():\n  _ <= stdio.error.write({}.bytes())\n  _ <= stdio.error.write(\"FAIL:{site}\".bytes())\n  _ <= stdio.error.write(\"alloc-key-BBBB-2\".bytes())\n  _ <= stdio.error.write(\"FAIL:0\".bytes())\n  _ <= stdio.error.write({}.bytes())\n  _ <= stdio.error.write(\"abc\".bytes())\n  _ <= stdio.error.write(\"EMPTY\".bytes())\n  _ <= stdio.error.write(\"DUMP\".bytes())\n",
            literal(kept),
            literal(kept)
        );
        let stderr = probed(&format!("alloc-{site}"), &source);
        let full: Vec<&str> = stderr.lines().filter(|l| l.starts_with("secret registry")).collect();
        assert_eq!(
            full,
            ["secret registry out of memory (1 registration attempt): 1 attempt refused"],
            "site {site}"
        );
        let (head, needles) = last_state(&stderr);
        let want: Vec<String> = expected_forms(kept.as_bytes()).iter().map(|f| hex(f)).collect();
        assert!(
            head.starts_with("probe entries=1 ") && head.ends_with(" refused=4"),
            "site {site}: {stderr}"
        );
        assert_eq!(needles, want, "site {site}: the old snapshot");
    }
}

/// node's registration that throws goes through `$secretEnd`'s own catch
/// (jsgen-runtime-caps.js), driven by a real `readSecret` on a pty. With
/// `$secretRegisterValue` swapped for one that throws, in the test's own
/// build only, the catch must refuse the registration with the
/// out-of-memory line, register nothing, still hand the task the line it
/// read, and never write the typed key. Deleting that catch makes the read
/// fail, so this test fails.
#[test]
fn node_counts_a_registration_that_throws() {
    if !node_available() {
        return;
    }
    let source = READ_PROGRAM
        .replace("fn main[stdio]", "fn main[stdio, log]")
        .replace("_ <= stdio.error.write(\"DUMP\".bytes())", "log.error(\"read\")");
    let tail = "$secretRegisterValue = () => { throw new Error(\"no memory\"); };\nprocess.on(\"exit\", () => $probeDump());\n";
    let js = node_script("node-throw", &source, tail);
    let mut node = Command::new("node");
    node.arg(&js);
    let stderr = read_on_pty(node, "Key: ", TYPED_KEY);
    assert!(stderr.lines().any(|l| l == "read"), "the task got no result: {stderr}");
    let full: Vec<&str> = stderr.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(full.len(), 1, "{stderr}");
    assert_eq!(
        full[0], "secret registry out of memory (0 registration attempts): 1 attempt refused",
        "{stderr}"
    );
    let (head, needles) = last_state(&stderr);
    assert!(head.starts_with("probe entries=0 ") && head.ends_with(" refused=1"), "{stderr}");
    assert!(needles.is_empty(), "{stderr}");
    assert!(!stderr.contains(TYPED_KEY), "the typed key reached standard error: {stderr}");
}

/// A scan that holds one snapshot while several registrations publish and
/// retire others: the snapshot stays whole the whole time (probe.lsc's
/// `HOLD`), as the hazard slot promises, coordinated rather than raced.
#[test]
fn a_held_snapshot_survives_several_publications() {
    let values: Vec<String> = (0..6).map(|i| format!("held-key-{i}-Zq9")).collect();
    let mut source = String::from(
        "fn main[stdio.error]():\n  _ <= stdio.error.write(\"held-key-first-Zq9\".bytes())\n  _ <= stdio.error.write(\"HOLD\".bytes())\n",
    );
    for value in &values {
        source.push_str(&format!("  _ <= stdio.error.write({}.bytes())\n", literal(value)));
    }
    source
        .push_str("  _ <= stdio.error.write(\"DROP\".bytes())\n  _ <= stdio.error.write(\"DUMP\".bytes())\n");
    let stderr = probed("held", &source);
    assert_eq!(probe_count(&stderr, "held-whole"), Some(1), "{stderr}");
    assert_eq!(probe_count(&stderr, "held-publications"), Some(6), "{stderr}");
    assert!(!stderr.lines().any(|l| l.starts_with("probe retired")), "{stderr}");
    assert!(last_state(&stderr).0.starts_with("probe entries=7 "), "{stderr}");
}

#[test]
fn a_scan_of_another_descriptor_fails_closed() {
    let stderr = probed("fd3", &registering(&[ODD_KEY]));
    assert_eq!(probe_count(&stderr, "fd3"), Some(0), "{stderr}");
}

/// 60 lines of 4,000 bytes, each different, and the full line they give:
/// each costs 20 to 37 KiB of needles, so the 1 MiB of needle bytes trips
/// long before 4,096 values, and the line names the bytes budget.
fn bytes_cap_values() -> (Vec<String>, String) {
    let alphabet = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let values: Vec<String> = (0..60)
        .map(|v| (0..4000).map(|i| char::from(alphabet[(i * 7 + i / 62 + v * 13) % 62])).collect())
        .collect();
    let mut admitted = 0;
    let mut refused_at = None;
    for (n, value) in values.iter().enumerate() {
        let bytes: usize = expected_forms(value.as_bytes()).iter().map(Vec::len).sum();
        if admitted + bytes > 1048576 {
            refused_at = Some(n);
            break;
        }
        admitted += bytes;
    }
    assert!(refused_at.is_some(), "60 values of 4,000 bytes reach 1 MiB of needles");
    (values, BYTES_FULL_LINE.to_string())
}

#[test]
fn the_full_line_names_the_bytes_cap() {
    let (values, line) = bytes_cap_values();
    let refs: Vec<&str> = values.iter().map(String::as_str).collect();
    let stderr = probed("bytes-cap", &registering(&refs));
    let full: Vec<&str> = stderr.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(full, [line]);
}

/// The values that fill the needle bytes to just under 1 MiB, and two
/// attempts that cross it there: a duplicate of one of them, and the new
/// value after them, each with forms too large for the room left
/// (of the secrets design, as amended: past the cap or
/// not by size alone).
fn bytes_crossing() -> (Vec<String>, String, String) {
    let (values, _) = bytes_cap_values();
    let size = |v: &String| -> usize { expected_forms(v.as_bytes()).iter().map(Vec::len).sum() };
    let mut admitted = 0;
    let mut k = 0;
    while admitted + size(&values[k]) <= 1048576 {
        admitted += size(&values[k]);
        k += 1;
    }
    let room = 1048576 - admitted;
    let fresh = values[k].clone();
    let duplicate = values[..k].iter().max_by_key(|v| size(v)).unwrap().clone();
    assert!(size(&duplicate) > room && size(&fresh) > room, "both attempts cross the cap");
    (values[..k].to_vec(), duplicate, fresh)
}

/// A program that registers `values`, then `last`, then `DUMP`.
fn registering_then(values: &[String], last: &str) -> String {
    let mut all: Vec<&str> = values.iter().map(String::as_str).collect();
    all.push(last);
    registering(&all)
}

/// The full lines, the state, and the publications of `stderr`.
fn crossing_outcome(stderr: &str) -> (Vec<String>, String, Option<u64>) {
    let full = stderr.lines().filter(|l| l.starts_with("secret registry")).map(str::to_string).collect();
    (full, last_state(stderr).0, probe_count(stderr, "publications"))
}

/// At the cap's crossing a duplicate and a new value give the same
/// outcome: the same refusal and line, the same counts, and no
/// publication for either, at the needle bytes cap and at the 4,097th
/// value (of the secrets design, as amended, and
/// its FU1): whether the
/// set holds the value never shows.
#[test]
fn a_duplicate_and_a_new_value_cross_the_cap_alike() {
    let (values, duplicate, fresh) = bytes_crossing();
    let a = crossing_outcome(&probed("cross-bytes-dup", &registering_then(&values, &duplicate)));
    let b = crossing_outcome(&probed("cross-bytes-new", &registering_then(&values, &fresh)));
    assert_eq!(a, b, "the duplicate's outcome against the new value's");
    assert_eq!(a.0.len(), 1, "one full line: {a:?}");
    assert_eq!(a.0, [BYTES_FULL_LINE], "{a:?}");
    assert!(a.1.ends_with(" refused=1"), "{a:?}");
    assert_eq!(a.2, Some(values.len() as u64), "only the values before the crossing published");
    // The attempts cap: 4,096 attempts in, then the first again or a new one.
    let program = |last: &str| {
        format!(
            "fn main[stdio.error]():\n  let i = 0\n  while i < 4096:\n    _ <= stdio.error.write(f'cap-${{i.add(10000, saturate)}}-x'.bytes())\n    now i = i.add(1, saturate)\n  _ <= stdio.error.write({}.bytes())\n  _ <= stdio.error.write(\"DUMP\".bytes())\n",
            literal(last)
        )
    };
    let a = crossing_outcome(&probed("cross-values-dup", &program("cap-10000-x")));
    let b = crossing_outcome(&probed("cross-values-new", &program("cap-99999-x")));
    assert_eq!(a, b, "the duplicate's outcome against the new value's");
    assert_eq!(a.0, [FULL_LINE]);
    assert_eq!(a.2, Some(4096));
}

/// The same on node: at the needle bytes cap a duplicate and a new value
/// give the same line and counts, and neither publishes a snapshot.
#[test]
fn node_crosses_the_cap_alike() {
    if !node_available() {
        return;
    }
    let (values, duplicate, fresh) = bytes_crossing();
    let run = |name: &str, last: &str| {
        let mut tail: String =
            values.iter().map(|v| format!("$secretRegister({});\n", js_string(v))).collect();
        tail.push_str(&format!(
            "const $probeBefore = $secretSnapshot;\n$secretRegister({});\nprocess.stderr.write(\"probe published=\" + ($probeBefore === $secretSnapshot ? 0 : 1) + \"\\n\");\n$probeDump();\n",
            js_string(last)
        ));
        let stderr = node_registry(name, &tail);
        (crossing_outcome(&stderr).0, last_state(&stderr).0, probe_count(&stderr, "published"))
    };
    let a = run("node-cross-dup", &duplicate);
    let b = run("node-cross-new", &fresh);
    assert_eq!(a, b, "the duplicate's outcome against the new value's");
    assert_eq!(a.2, Some(0), "neither attempt publishes");
    assert!(a.1.ends_with(" refused=1"), "{a:?}");
}

/// The attempts cap counts attempts, not entries: with 4,095 values in, a guess the set holds
/// and a guess it doesn't each take the 4,096th place, so the fresh value
/// after either is the 4,097th and refused. The two sequences give the
/// same lines, refusals and publications.
fn guess_program(guess: &str) -> String {
    format!(
        "fn main[stdio.error]():\n  let i = 0\n  while i < 4095:\n    _ <= stdio.error.write(f'cap-${{i.add(10000, saturate)}}-x'.bytes())\n    now i = i.add(1, saturate)\n  _ <= stdio.error.write({}.bytes())\n  _ <= stdio.error.write(\"fresh-key-7Qz-after\".bytes())\n  _ <= stdio.error.write(\"DUMP\".bytes())\n",
        literal(guess)
    )
}

/// The outcome a program can see of a sequence: the full lines, the
/// refusals and the publications; not the set's entries, which only the
/// probe reads.
fn seen_outcome(stderr: &str) -> (Vec<String>, String, Option<u64>) {
    let (full, head, publications) = crossing_outcome(stderr);
    let refused = head.rsplit(' ').next().unwrap_or("").to_string();
    (full, refused, publications)
}

#[test]
fn a_present_and_an_absent_guess_use_the_same_capacity() {
    let present = seen_outcome(&probed("guess-present", &guess_program("cap-10000-x")));
    let absent = seen_outcome(&probed("guess-absent", &guess_program("cap-99999-x")));
    assert_eq!(present, absent, "a present guess against an absent one");
    assert_eq!(present.0, [FULL_LINE]);
    assert_eq!(present.1, "refused=1");
    assert_eq!(present.2, Some(4096));
}

#[test]
fn node_charges_a_present_and_an_absent_guess_alike() {
    if !node_available() {
        return;
    }
    let run = |name: &str, guess: &str| {
        let tail = format!(
            "for (let i = 0; i < 4095; i++) $secretRegister(\"cap-\" + (i + 10000) + \"-x\");\nlet $probeSeen = $secretSnapshot;\nlet $probePubs = 0;\n$secretRegister({});\nif ($probeSeen !== $secretSnapshot) $probePubs++;\n$probeSeen = $secretSnapshot;\n$secretRegister(\"fresh-key-7Qz-after\");\nif ($probeSeen !== $secretSnapshot) $probePubs++;\nprocess.stderr.write(\"probe published=\" + $probePubs + \"\\n\");\n$probeDump();\n",
            js_string(guess)
        );
        let stderr = node_registry(name, &tail);
        let (full, refused, _) = seen_outcome(&stderr);
        (full, refused, probe_count(&stderr, "published"))
    };
    let present = run("node-guess-present", "cap-10000-x");
    let absent = run("node-guess-absent", "cap-99999-x");
    assert_eq!(present, absent, "a present guess against an absent one");
    assert_eq!(present.0, [FULL_LINE]);
    assert_eq!(present.1, "refused=1");
    assert_eq!(present.2, Some(1), "the guess publishes, the fresh value doesn't");
}

/// A line of 5,000 bytes, each different from the short keys: two pieces,
/// its first and last 4 KiB, but one registration attempt.
fn long_line() -> String {
    (0..5000).map(|i| char::from(b"0123456789abcdefghijklmnopqrstuvwxyz"[(i * 11 + i / 36) % 36])).collect()
}

/// The needle bytes `values` bring, each piece's forms (`expected_forms`),
/// a long line's first and last 4 KiB both.
fn needle_bytes(values: &[String]) -> usize {
    let mut total = 0;
    for value in values {
        let bytes = value.as_bytes();
        let pieces: Vec<&[u8]> = if bytes.len() > LIMIT {
            vec![&bytes[..LIMIT], &bytes[bytes.len() - LIMIT..]]
        } else {
            vec![bytes]
        };
        for piece in pieces {
            total += expected_forms(piece).iter().map(Vec::len).sum::<usize>();
        }
    }
    total
}

/// The attempts cap counts attempts, not pieces: one long
/// line, two pieces, then 4,095 short keys are 4,096 attempts, all
/// admitted, with every piece's bytes; the next attempt is refused with
/// the attempts line. A refused allocation after the long line names one
/// attempt admitted. Native.
#[test]
fn a_long_line_is_one_attempt_of_two_pieces() {
    let long = long_line();
    let mut shorts: Vec<String> = (0..4095).map(|i| format!("cap-{}-x", i + 10000)).collect();
    let mut all = vec![long.clone()];
    all.append(&mut shorts);
    let source = format!(
        "fn main[stdio.error]():\n  _ <= stdio.error.write({}.bytes())\n  let i = 0\n  while i < 4095:\n    _ <= stdio.error.write(f'cap-${{i.add(10000, saturate)}}-x'.bytes())\n    now i = i.add(1, saturate)\n  _ <= stdio.error.write(\"DUMP\".bytes())\n  _ <= stdio.error.write(\"cap-99999-x\".bytes())\n  _ <= stdio.error.write(\"DUMP\".bytes())\n",
        literal(&long)
    );
    let stderr = probed("long-attempt", &source);
    let heads: Vec<&str> = stderr.lines().filter(|l| l.starts_with("probe entries=")).collect();
    // The probe writes the state after every registration and at each
    // `DUMP`: the first `DUMP`'s, before the 4,097th attempt, is the third
    // from the end.
    let at_cap = heads[heads.len() - 3];
    assert_eq!(
        at_cap,
        format!(
            "probe entries=4097 needles={} bytes={} refused=0",
            at_cap_needles(at_cap),
            needle_bytes(&all)
        ),
        "the 4,096th attempt is admitted with every piece's bytes"
    );
    assert!(heads[heads.len() - 1].ends_with(" refused=1"), "{stderr}");
    assert_eq!(stderr.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(), [FULL_LINE]);
    // A refused allocation after the long line alone: one attempt admitted.
    let source = format!(
        "fn main[stdio.error]():\n  _ <= stdio.error.write({}.bytes())\n  _ <= stdio.error.write(\"FAIL:1\".bytes())\n  _ <= stdio.error.write(\"alloc-key-BBBB-2\".bytes())\n  _ <= stdio.error.write(\"DUMP\".bytes())\n",
        literal(&long)
    );
    let stderr = probed("long-oom", &source);
    let full: Vec<&str> = stderr.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(full, ["secret registry out of memory (1 registration attempt): 1 attempt refused"]);
    assert!(last_state(&stderr).0.starts_with("probe entries=2 "), "{stderr}");
}

/// The `needles=` of a state line, which the test reads rather than works
/// out: the forms each piece keeps are `expected_forms`' to check, not
/// this test's.
fn at_cap_needles(head: &str) -> String {
    head.split(' ').find_map(|f| f.strip_prefix("needles=")).unwrap_or("").to_string()
}

/// The same on node: one long line and 4,095 short keys are all admitted,
/// the next attempt is refused with the attempts line, and an error after
/// the long line names one attempt.
#[test]
fn node_counts_a_long_line_as_one_attempt() {
    if !node_available() {
        return;
    }
    let long = long_line();
    let mut all = vec![long.clone()];
    all.extend((0..4095).map(|i| format!("cap-{}-x", i + 10000)));
    let tail = format!(
        "$secretRegister({});\nfor (let i = 0; i < 4095; i++) $secretRegister(\"cap-\" + (i + 10000) + \"-x\");\n$probeDump();\n$secretRegister(\"cap-99999-x\");\n$probeDump();\n",
        js_string(&long)
    );
    let node = node_registry("node-long-attempt", &tail);
    let heads: Vec<&str> = node.lines().filter(|l| l.starts_with("probe entries=")).collect();
    let at_cap = heads[heads.len() - 2];
    assert!(at_cap.starts_with("probe entries=4097 ") && at_cap.ends_with(" refused=0"), "{at_cap}");
    assert!(at_cap.contains(&format!(" bytes={} ", needle_bytes(&all))), "{at_cap}");
    assert!(heads[heads.len() - 1].ends_with(" refused=1"), "{node}");
    assert_eq!(node.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(), [FULL_LINE]);
    let tail = format!(
        "$secretRegister({});\n$secretRegisterValue = () => {{ throw new Error(\"no memory\"); }};\ntry {{ $secretRegister(\"alloc-key-BBBB-2\"); }} catch (e) {{ $secretRefuse(\"error\"); }}\n",
        js_string(&long)
    );
    let node = node_registry("node-long-oom", &tail);
    let full: Vec<&str> = node.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(full, ["secret registry out of memory (1 registration attempt): 1 attempt refused"]);
}

/// The second line, at the 1,000th refusal: after the attempts cap, 999
/// more attempts, native and node, give "...: 1000 attempts after the
/// cap".
#[test]
fn the_thousandth_refusal_writes_the_second_line() {
    let second = "secret registry full (4,096 registration attempts): 1000 attempts after the cap";
    let source = "fn main[stdio.error]():\n  let i = 0\n  while i < 5096:\n    _ <= stdio.error.write(f'cap-${i.add(10000, saturate)}-x'.bytes())\n    now i = i.add(1, saturate)\n  _ <= stdio.error.write(\"DUMP\".bytes())\n";
    let stderr = probed("thousandth", source);
    let lines: Vec<&str> = stderr.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(lines, [FULL_LINE, second]);
    assert!(last_state(&stderr).0.ends_with(" refused=1000"), "{stderr}");
    if !node_available() {
        return;
    }
    let tail =
        "for (let i = 0; i < 5096; i++) $secretRegister(\"cap-\" + (i + 10000) + \"-x\");\n$probeDump();\n";
    let node = node_registry("node-thousandth", tail);
    let lines: Vec<&str> = node.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(lines, [FULL_LINE, second]);
}

/// A guess of the same form size as `values[0]` that is not among
/// `values`: from the same family as `bytes_cap_values`, found by size.
fn same_size_absent_guess(values: &[String]) -> String {
    let alphabet = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let size = |v: &str| -> usize { expected_forms(v.as_bytes()).iter().map(Vec::len).sum() };
    let want = size(&values[0]);
    for v in 61..4000 {
        let guess: String = (0..4000).map(|i| char::from(alphabet[(i * 5 + i / 62 + v * 7) % 62])).collect();
        if !values.contains(&guess) && size(&guess) == want {
            return guess;
        }
    }
    panic!("no absent guess with {want} bytes of forms");
}

/// At the bytes cap, a guess the set holds and a guess it doesn't, of the
/// same form size and placed early, followed by the same fresh values up
/// to and past the cap, give the same lines, refusals and publications.
/// Native.
#[test]
fn a_present_and_an_absent_guess_reach_the_bytes_cap_alike() {
    let (values, _) = bytes_cap_values();
    let absent = same_size_absent_guess(&values);
    let sequence = |guess: &str| {
        let mut all: Vec<&str> = vec![values[0].as_str(), guess];
        all.extend(values[1..].iter().map(String::as_str));
        registering(&all)
    };
    let present = crossing_outcome(&probed("bytes-guess-present", &sequence(&values[0])));
    let absent = crossing_outcome(&probed("bytes-guess-absent", &sequence(&absent)));
    let refused = |o: &(Vec<String>, String, Option<u64>)| o.1.rsplit(' ').next().unwrap_or("").to_string();
    assert_eq!((&present.0, refused(&present), present.2), (&absent.0, refused(&absent), absent.2));
    assert_eq!(present.0, [BYTES_FULL_LINE]);
}

/// The same on node, with the publications counted around each call.
#[test]
fn node_present_and_absent_guesses_reach_the_bytes_cap_alike() {
    if !node_available() {
        return;
    }
    let (values, _) = bytes_cap_values();
    let absent = same_size_absent_guess(&values);
    let run = |name: &str, guess: &str| {
        let mut all: Vec<&str> = vec![values[0].as_str(), guess];
        all.extend(values[1..].iter().map(String::as_str));
        let mut tail = String::from(
            "let $probePubs = 0;\nfunction $probeReg(v) { const s = $secretSnapshot; $secretRegister(v); if (s !== $secretSnapshot) $probePubs++; }\n",
        );
        for value in all {
            tail.push_str(&format!("$probeReg({});\n", js_string(value)));
        }
        tail.push_str(
            "process.stderr.write(\"probe publications=\" + $probePubs + \"\\n\");\n$probeDump();\n",
        );
        let stderr = node_registry(name, &tail);
        let full: Vec<String> =
            stderr.lines().filter(|l| l.starts_with("secret registry")).map(str::to_string).collect();
        let refused = last_state(&stderr).0.rsplit(' ').next().unwrap_or("").to_string();
        (full, refused, probe_count(&stderr, "publications"))
    };
    let present = run("node-bytes-guess-present", &values[0]);
    let absent = run("node-bytes-guess-absent", &absent);
    assert_eq!(present, absent);
    assert_eq!(present.0, [BYTES_FULL_LINE]);
}

/// Native's registry stays full after the bytes cap, as node's does
/// (`node_stays_full_after_the_cap`): a later new value small enough to
/// fit and a later duplicate are both refused and counted, and nothing
/// registers or publishes.
#[test]
fn native_stays_full_after_the_cap() {
    let (values, duplicate, fresh) = bytes_crossing();
    let mut all: Vec<&str> = values.iter().map(String::as_str).collect();
    all.push(&fresh);
    all.push("late-key-Q7x9-small");
    all.push(&duplicate);
    let stderr = probed("native-stays-full", &registering(&all));
    let (head, _) = last_state(&stderr);
    assert!(head.starts_with(&format!("probe entries={} ", values.len())), "{stderr}");
    assert!(head.ends_with(" refused=3"), "{head}");
    assert_eq!(probe_count(&stderr, "publications"), Some(values.len() as u64), "{stderr}");
    assert_eq!(
        stderr.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(),
        [BYTES_FULL_LINE]
    );
}

/// Once node's registry is full it stays full (`$secretRegister`'s check
/// of `$secretFull`): after the needle bytes cap refuses a
/// value, a later new value small enough to fit and a later duplicate are
/// both refused and counted, and nothing registers or publishes.
#[test]
fn node_stays_full_after_the_cap() {
    if !node_available() {
        return;
    }
    let (values, duplicate, fresh) = bytes_crossing();
    let mut tail: String = values.iter().map(|v| format!("$secretRegister({});\n", js_string(v))).collect();
    tail.push_str(&format!(
        "$secretRegister({});\nconst $probeFull = $secretSnapshot;\n$secretRegister(\"late-key-Q7x9-small\");\n$secretRegister({});\nprocess.stderr.write(\"probe published=\" + ($probeFull === $secretSnapshot ? 0 : 1) + \"\\n\");\n$probeDump();\n",
        js_string(&fresh),
        js_string(&duplicate)
    ));
    let stderr = node_registry("node-stays-full", &tail);
    let (head, _) = last_state(&stderr);
    assert!(head.starts_with(&format!("probe entries={} ", values.len())), "{stderr}");
    assert!(head.ends_with(" refused=3"), "{head}");
    assert_eq!(probe_count(&stderr, "published"), Some(0), "{stderr}");
}

/// node names the bytes cap with the same line, for the same values.
#[test]
fn node_names_the_bytes_cap_too() {
    if !node_available() {
        return;
    }
    let (values, line) = bytes_cap_values();
    let calls: String = values.iter().map(|v| format!("$secretRegister({});\n", js_string(v))).collect();
    let node = node_registry("node-bytes-cap", &calls);
    let full: Vec<&str> = node.lines().filter(|l| l.starts_with("secret registry")).collect();
    assert_eq!(full, [line]);
}

fn node_available() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    if !found {
        eprintln!("skipping: node is not installed");
    }
    found
}

/// The node build of a program whose `readSecret` never runs (standard
/// input is not a terminal), so the registry stays in the build, with
/// `tail` put after it: JS that calls `$secretRegister` and writes the
/// state as the probe does.
fn node_registry(name: &str, tail: &str) -> String {
    let js = node_script(
        name,
        "fn main[stdio, log]():\n  if stdio.input.isTerminal():\n    s <= stdio.readSecret(\"> \")\n    if s is str: log(\"read\")\n",
        tail,
    );
    let ran = Command::new("node").arg(&js).stdin(Stdio::null()).checked_output();
    succeeded(&format!("node {name}"), &ran);
    String::from_utf8(ran.stderr).unwrap()
}

/// The node build of `source`, with `NODE_DUMP` and `tail` after it.
fn node_script(name: &str, source: &str, tail: &str) -> PathBuf {
    let dir = scratch(name);
    let program = dir.join("main.lsc");
    std::fs::write(&program, source).unwrap();
    let js = dir.join("main.mjs");
    let built = Command::new(lsc2())
        .current_dir(&dir)
        .args(["build", "--target", "node", "--main"])
        .arg(&program)
        .arg("-o")
        .arg(&js)
        .checked_output();
    succeeded(&format!("lsc2 --target node {name}"), &built);
    let mut text = std::fs::read_to_string(&js).unwrap();
    // The switch off, as in `probed_lsc2`.
    assert_eq!(text.matches(NODE_SWITCH_ON).count(), 1, "{name}'s module holds the switch once");
    text = text.replacen(NODE_SWITCH_ON, NODE_SWITCH_OFF, 1);
    text.push_str(NODE_DUMP);
    text.push_str(tail);
    std::fs::write(&js, text).unwrap();
    js
}

unsafe extern "C" {
    fn posix_openpt(flags: c_int) -> c_int;
    fn grantpt(fd: c_int) -> c_int;
    fn unlockpt(fd: c_int) -> c_int;
    fn ptsname(fd: c_int) -> *const c_char;
}

#[cfg(target_os = "linux")]
const O_NOCTTY: c_int = 0o400;
#[cfg(target_os = "macos")]
const O_NOCTTY: c_int = 0x20000;

/// Runs `command` with standard input on a fresh pty, as
/// tests/stdio_terminal.rs does: once `prompt` is on standard error it
/// types `secret` and Return. Its standard error, once it ends.
fn read_on_pty(mut command: Command, prompt: &str, secret: &str) -> String {
    let fd = unsafe { posix_openpt(2 | O_NOCTTY) };
    assert!(fd >= 0, "posix_openpt: {}", std::io::Error::last_os_error());
    let mut master = unsafe { <File as std::os::fd::FromRawFd>::from_raw_fd(fd) };
    assert_eq!(unsafe { grantpt(fd) }, 0, "grantpt");
    assert_eq!(unsafe { unlockpt(fd) }, 0, "unlockpt");
    // `ptsname` writes one static buffer: the lookup and the copy hold a
    // lock, so two tests on threads of this binary never read each
    // other's name (as tests/stdio_terminal.rs's `open_pty` does).
    static NAMING: Mutex<()> = Mutex::new(());
    let name = {
        let _naming = NAMING.lock().unwrap();
        let found = unsafe { ptsname(fd) };
        assert!(!found.is_null(), "ptsname");
        unsafe { CStr::from_ptr(found) }.to_str().unwrap().to_string()
    };
    let slave = OpenOptions::new().read(true).write(true).custom_flags(O_NOCTTY).open(&name).unwrap();
    command.stdin(slave).stdout(Stdio::null()).stderr(Stdio::piped()).process_group(0);
    // From here on every way out, a timeout's panic or a failed assertion
    // included, kills and reaps the child (`Reaped`), so a hung program
    // under test never outlives its test, and its stderr reader ends.
    let mut child = Reaped(command.spawn().unwrap());
    let child = &mut child.0;
    let stderr = Arc::new(Mutex::new(Vec::new()));
    let sink = stderr.clone();
    let mut pipe = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                return;
            }
            sink.lock().unwrap().extend_from_slice(&chunk[..n]);
        }
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    while !String::from_utf8_lossy(&stderr.lock().unwrap()).contains(prompt) {
        assert!(Instant::now() < deadline, "no prompt on standard error");
        std::thread::sleep(Duration::from_millis(10));
    }
    master.write_all(format!("{secret}\r").as_bytes()).unwrap();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() <= deadline, "the program did not end in time");
        std::thread::sleep(Duration::from_millis(10));
    };
    reader.join().unwrap();
    let stderr = String::from_utf8_lossy(&stderr.lock().unwrap()).into_owned();
    assert!(status.success(), "{status:?}: {stderr}");
    stderr
}

/// A child that is killed and reaped when it goes out of scope, whatever
/// way the test leaves: once it has exited, the kill fails harmlessly and
/// the wait returns its status at once.
struct Reaped(Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A made-up key that the pty tests type.
const TYPED_KEY: &str = "pty-Key_7x9Q2mZ";

/// Reads a secret on the terminal, then asks for the registry's state.
const READ_PROGRAM: &str = "fn main[stdio]():
  s <= stdio.readSecret(\"Key: \")
  if s is str: _ <= stdio.error.write(\"DUMP\".bytes())
";

/// `stdio.readSecret` itself registers its line, natively: the state after
/// the read holds the typed key's needles (a dropped call in
/// runtime/capabilities.lsc's `readSecret` leaves the set empty).
#[test]
fn read_secret_registers_its_line_natively() {
    let out = probed_build("pty-native", READ_PROGRAM, None);
    let stderr = read_on_pty(Command::new(&out), "Key: ", TYPED_KEY);
    let (head, needles) = last_state(&stderr);
    assert!(head.starts_with("probe entries=1 "), "{stderr}");
    let want: Vec<String> = expected_forms(TYPED_KEY.as_bytes()).iter().map(|f| hex(f)).collect();
    assert_eq!(needles, want, "{stderr}");
}

/// The same on node: the state, written as the process exits, holds the
/// typed key's needles (a dropped call in jsgen-runtime-caps.js's
/// `$secretEnd` leaves it empty).
#[test]
fn read_secret_registers_its_line_on_node() {
    if !node_available() {
        return;
    }
    // node's `stdio.error.write` writes, so the state comes at the exit.
    let source = READ_PROGRAM
        .replace("fn main[stdio]", "fn main[stdio, log]")
        .replace("_ <= stdio.error.write(\"DUMP\".bytes())", "log(\"read\")");
    let js = node_script("pty-node", &source, "process.on(\"exit\", () => $probeDump());\n");
    let mut node = Command::new("node");
    node.arg(&js);
    let stderr = read_on_pty(node, "Key: ", TYPED_KEY);
    let (head, needles) = last_state(&stderr);
    assert!(head.starts_with("probe entries=1 "), "{stderr}");
    let want: Vec<String> = expected_forms(TYPED_KEY.as_bytes()).iter().map(|f| hex(f)).collect();
    assert_eq!(needles, want, "{stderr}");
}

const NODE_DUMP: &str = r#"
function $probeDump() {
  // A build whose runtime never registers drops the registry: it reads as
  // empty.
  const s = typeof $secretSnapshot === "undefined" ? null : $secretSnapshot;
  const refused = typeof $secretRefused === "undefined" ? 0 : $secretRefused;
  const n = s === null ? 0 : s.needles.length;
  const e = s === null ? 0 : s.entries.length;
  const b = s === null ? 0 : s.bytes;
  let out = "probe entries=" + e + " needles=" + n + " bytes=" + b + " refused=" + refused + "\n";
  if (e <= 16) {
    for (let i = 0; i < n; i++) {
      let h = "";
      for (const x of s.needles[i]) h += (x < 16 ? "0" : "") + x.toString(16);
      out += "probe needle " + h + "\n";
    }
  }
  process.stderr.write(out);
}
"#;

#[test]
fn node_registers_the_same_needles_and_refuses_the_same_way() {
    if !node_available() {
        return;
    }
    let values =
        [ODD_KEY, "first-line-key\nsecond-line-key\r\n", "abc1234", "abcdefghijkl", "abcdefghijklmnop"];
    let calls: String = values.iter().map(|v| format!("$secretRegister({});\n", js_string(v))).collect();
    let node = node_registry("node-forms", &format!("{calls}$probeDump();\n"));
    let native = probed("node-forms-native", &registering(&values));
    assert_eq!(last_state(&node), last_state(&native), "node:\n{node}\nnative:\n{native}");
    let tail = "for (let i = 0; i < 4097; i++) $secretRegister(\"cap-\" + (i + 10000) + \"-x\");\n$secretRegister(\"cap-10000-x\");\n$probeDump();\n";
    let node = node_registry("node-cap", tail);
    assert_eq!(node.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(), [FULL_LINE]);
    let (head, _) = last_state(&node);
    assert!(head.starts_with("probe entries=4096 ") && head.ends_with(" refused=2"), "{head}");
    let tail = "for (let i = 0; i < 4097; i++) $secretRegister(\"same-key-0001\");\n$probeDump();\n";
    let node = node_registry("node-same", tail);
    assert_eq!(node.lines().filter(|l| l.starts_with("secret registry")).collect::<Vec<_>>(), [FULL_LINE]);
    let (head, _) = last_state(&node);
    assert!(head.starts_with("probe entries=1 ") && head.ends_with(" refused=1"), "{head}");
}

/// `value` as a JS string literal.
fn js_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

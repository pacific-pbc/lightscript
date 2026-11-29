//! The runtime's map hash as lsc2 builds it: SipHash-1-3 on native targets
//! (docs/m22-interfaces.md, item 8), checked on SipHash-2-4's reference
//! vectors' messages and key. runtime/maps.lsc writes each rotation in
//! `sipRounds` as two shifts by literal counts, which lsc2 lowers with
//! immediate counts. A wrong count would still give working maps,
//! only with a weaker hash, so no golden would notice. Node's hasher stays
//! SipHash-2-4, and no test checks its values at this head: the node
//! vector test went with the Rust lsc's sources (24e4e74718,
//! tests/golden_node.rs's header).
//!
//! lsc2 writes no object to link into a Rust driver, and a program can't
//! give the hasher a key of its own. So, as tests/compiler_lsc2_secrets.rs
//! does, the test builds a program (tests/compiler_lsc2_map_hash/program.lsc)
//! against a copy of runtime/ whose maps.lsc carries a probe
//! (tests/compiler_lsc2_map_hash/probe.lsc): the program's first map hash
//! runs it, and it writes the 64 hashes on standard error. For x86_64
//! Linux, and for arm64 Linux where the machine runs it (QEMU), skipping as
//! tests/compiler_lsc2_n9.rs does. The probe then hashes 64 8-byte keys as
//! `hashKey` hashes an `int` key, in locals with the map's own SipHash-1-3
//! (`wordKeyHashFrom`), under the same key, and the test checks each
//! against a SipHash-1-3 of its own, which it checks in turn against the
//! SipHash-2-4 vectors with 2 and 4 rounds. Then the probe writes the
//! index word's packing at its edges (`indexWord`, `wordPosition`,
//! `deleted`) and `maxCapacity()`, which the test checks by value. Then
//! `hasherAdd`'s hashes: lengths 0 to 8, 15 to 17, 64 and 1000, short ones
//! from an unaligned offset, bytes above 127, and two adds in a row; then
//! `bytesHashKeyed`'s, the fused hash a text key takes, on the same 23
//! cases; each against SipHash-1-3 of the bytes `hashByte` would feed.
//! Then two lines from `sameBytes` called directly (a map reaches it only
//! once two keys' whole hashes agree): equal bytes and one byte changed at
//! each position, lengths 0 to 40, aligned and unaligned starts, the number
//! of checks and the number with the wrong answer; then two so from
//! `findText`, a text key's probe, given another key's hash, on the same
//! cases and on the same bytes one longer and one shorter. Last,
//! `textHash`, a text key's hash, first, then `bytesHash`, under the
//! process's own seed against the `Hasher` (`probeSeedPath`).
//!
//! The shared lsc2 is stage 1, not stage 2, which ships. Both run the same source, and N12
//! (tests/compiler_lsc2_n12.rs) checks that they build lsc2 itself,
//! runtime units included, into the same bytes for x86_64 Linux and arm64
//! macOS. That supports stage 1 here without proving it for every program;
//! building stage 2 in this test would add minutes to each run.

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use shared_lsc2::cpu_limit::CheckedOutput;

/// SipHash-2-4's reference outputs, `vectors_sip64` of
/// https://github.com/veorq/SipHash/blob/master/vectors.h: key bytes 0 to
/// 15, and message bytes 0 to `length - 1` for each length 0 to 63.
const EXPECTED: [u64; 64] = [
    0x726fdb47dd0e0e31,
    0x74f839c593dc67fd,
    0x0d6c8009d9a94f5a,
    0x85676696d7fb7e2d,
    0xcf2794e0277187b7,
    0x18765564cd99a68d,
    0xcbc9466e58fee3ce,
    0xab0200f58b01d137,
    0x93f5f5799a932462,
    0x9e0082df0ba9e4b0,
    0x7a5dbbc594ddb9f3,
    0xf4b32f46226bada7,
    0x751e8fbc860ee5fb,
    0x14ea5627c0843d90,
    0xf723ca908e7af2ee,
    0xa129ca6149be45e5,
    0x3f2acc7f57c29bdb,
    0x699ae9f52cbe4794,
    0x4bc1b3f0968dd39c,
    0xbb6dc91da77961bd,
    0xbed65cf21aa2ee98,
    0xd0f2cbb02e3b67c7,
    0x93536795e3a33e88,
    0xa80c038ccd5ccec8,
    0xb8ad50c6f649af94,
    0xbce192de8a85b8ea,
    0x17d835b85bbb15f3,
    0x2f2e6163076bcfad,
    0xde4daaaca71dc9a5,
    0xa6a2506687956571,
    0xad87a3535c49ef28,
    0x32d892fad841c342,
    0x7127512f72f27cce,
    0xa7f32346f95978e3,
    0x12e0b01abb051238,
    0x15e034d40fa197ae,
    0x314dffbe0815a3b4,
    0x027990f029623981,
    0xcadcd4e59ef40c4d,
    0x9abfd8766a33735c,
    0x0e3ea96b5304a7d0,
    0xad0c42d6fc585992,
    0x187306c89bc215a9,
    0xd4a60abcf3792b95,
    0xf935451de4f21df2,
    0xa9538f0419755787,
    0xdb9acddff56ca510,
    0xd06c98cd5c0975eb,
    0xe612a3cb9ecba951,
    0xc766e62cfcadaf96,
    0xee64435a9752fe72,
    0xa192d576b245165a,
    0x0a8787bf8ecb74b2,
    0x81b3e73d20b49b6f,
    0x7fa8220ba3b2ecea,
    0x245731c13ca42499,
    0xb78dbfaf3a8d83bd,
    0xea1ad565322a1a0b,
    0x60e61c23a3795013,
    0x6606d7e446282b93,
    0x6ca4ecb15c5f91e1,
    0x9f626da15c9625f3,
    0xe51b38608ef25f57,
    0x958a324ceb064572,
];

/// The head of runtime/maps.lsc's `textHash`, a text key's hash, after
/// which the copy calls the probe.
const TEXT_HASH: &str = "fn textHash(buffer: Addr, word: uint64) -> uint64:\n";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-map-hash")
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

/// lsc2 in a home of its own (`runtime_home`, tests/support/patched_runtime.rs)
/// whose runtime/ is this checkout's, with the probe in maps.lsc.
fn probed_lsc2() -> PathBuf {
    let home = scratch("home").join("home");
    patched_runtime::runtime_home(&home, |runtime| {
        let maps = runtime.join("maps.lsc");
        let text = std::fs::read_to_string(&maps).unwrap();
        assert_eq!(text.matches(TEXT_HASH).count(), 1, "runtime/maps.lsc has `{}` once", TEXT_HASH.trim());
        let probe = std::fs::read_to_string(root().join("tests/compiler_lsc2_map_hash/probe.lsc")).unwrap();
        let probed = text.replace(TEXT_HASH, &format!("{TEXT_HASH}  probeOnce()\n"));
        std::fs::write(&maps, format!("{probed}\n{probe}")).unwrap();
    })
}

/// `program`'s output, or `None` where the kernel refuses its code (an
/// arm64 program on a machine that cannot run one, ENOEXEC) and
/// `LSC_ARM64_RUNS` is not set, as tests/compiler_lsc2_n9.rs skips. A
/// program just written can be busy for a moment (ETXTBSY): another test
/// thread's fork may hold it open (a known rust-lang issue).
fn run(program: &Path) -> Option<Output> {
    for _ in 0..100 {
        match Command::new(program).stdin(Stdio::null()).output() {
            Ok(output) => {
                shared_lsc2::cpu_limit::check_fault(program.as_os_str(), &output);
                return Some(output);
            }
            Err(error) if error.raw_os_error() == Some(26) => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(error) if error.raw_os_error() == Some(8) && std::env::var_os("LSC_ARM64_RUNS").is_none() => {
                eprintln!("skipping: this machine cannot run {} ({error})", program.display());
                return None;
            }
            Err(error) => panic!("cannot run {}: {error}", program.display()),
        }
    }
    panic!("{} stayed busy", program.display());
}

/// The hashes the program writes, built by `compiler` for `target`, or
/// `None` where this machine cannot run it.
fn hashes(compiler: &Path, target: &str) -> Option<Vec<u64>> {
    let program = scratch(target).join("program");
    let built = Command::new(compiler)
        .current_dir(root())
        .args(["--target", target, "tests/compiler_lsc2_map_hash/program.lsc", "-o"])
        .arg(&program)
        .checked_output();
    succeeded(&format!("lsc2 --target {target}, with the probe"), &built);
    let output = run(&program)?;
    succeeded(&format!("the program for {target}"), &output);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ana 31\n", "{target}: the program's own output");
    let stderr = String::from_utf8(output.stderr).unwrap();
    Some(
        stderr
            .lines()
            .map(|line| {
                u64::from_str_radix(line, 16).unwrap_or_else(|_| panic!("{target}: not a hash: {line:?}"))
            })
            .collect(),
    )
}

#[test]
fn lsc2s_native_map_hash_matches_siphash_1_3() {
    let compiler = probed_lsc2();
    for target in ["x86_64-linux", "arm64-linux"] {
        let Some(actual) = hashes(&compiler, target) else { continue };
        let keys = word_keys();
        let adds = add_cases();
        assert_eq!(
            actual.len(),
            EXPECTED.len() + 1 + keys.len() + 10 + 1 + adds.len() + TWO_ADDS.len() + adds.len() + 2 + 2 + 1,
            "{target}: the probe's line count"
        );
        // Native maps hash with SipHash-1-3, so the reference vectors'
        // messages are checked against the test's SipHash-1-3, which
        // `the_tests_siphash_matches_the_reference_vectors` checks with 2
        // and 4 rounds against SipHash-2-4's published outputs.
        let (vectors, words) = actual.split_at(EXPECTED.len());
        for (length, actual) in vectors.iter().enumerate() {
            let message: Vec<u8> = (0..length as u8).collect();
            let expected = siphash(1, 3, &message);
            assert_eq!(
                *actual, expected,
                "{target}: SipHash-1-3 of {length} bytes: {actual:#018x}, not {expected:#018x}"
            );
        }
        // `hashKey` hashes an 8-byte key in locals with the map's own
        // SipHash-1-3 (`wordKeyHashFrom`): of the key's length, 8, then
        // the key, as `hasherAdd` would feed them.
        assert_eq!(words[0], keys.len() as u64, "{target}: the 8-byte keys hashed");
        for (key, actual) in keys.iter().zip(&words[1..]) {
            let mut message = 8u64.to_le_bytes().to_vec();
            message.extend(key.to_le_bytes());
            let expected = siphash(1, 3, &message);
            assert_eq!(
                *actual, expected,
                "{target}: SipHash-1-3 of the key {key:#018x}: {actual:#018x}, not {expected:#018x}"
            );
        }
        // The index word's packing at its edges (probe.lsc,
        // `probeIndexWords`): the hash's high half over the position plus
        // one, read back to the position, and never `deleted()`; then
        // `maxCapacity()`, 2^31, on which `deleted()`'s low half relies.
        let packed = &words[1 + keys.len()..1 + keys.len() + 10];
        let expected: [u64; 10] = [
            0x0000_0000_0000_0001,
            0,
            0x0000_0000_8000_0000,
            0x7fff_ffff,
            0xffff_ffff_0000_0001,
            0,
            0xffff_ffff_8000_0000,
            0x7fff_ffff,
            u64::MAX,
            0x8000_0000,
        ];
        assert_eq!(packed, expected, "{target}: index words at their edges");
        for word in [packed[0], packed[2], packed[4], packed[6]] {
            assert_ne!(word, packed[8], "{target}: an index word is not the removed mark");
            assert_ne!(word, 0, "{target}: an index word is not the empty mark");
        }
        // `hasherAdd` onto a fresh state (probe.lsc, `probeAdds`):
        // SipHash-1-3 of each add's length as 8 little-endian bytes, then
        // its data, the bytes `hashByte` would feed one at a time. These are
        // the values a program's `Hasher` gives, and `textHash` must give a
        // text key the same (below), so every one must stay.
        let added = &words[1 + keys.len() + 10..];
        assert_eq!(added[0], adds.len() as u64, "{target}: the adds hashed");
        let data = add_data();
        for ((offset, length), actual) in adds.iter().zip(&added[1..]) {
            let expected = siphash(1, 3, &fed(&[&data[*offset..offset + length]]));
            assert_eq!(
                *actual, expected,
                "{target}: hasherAdd of {length} bytes from {offset}: {actual:#018x}, not {expected:#018x}"
            );
        }
        for ((first, second), actual) in TWO_ADDS.iter().zip(&added[1 + adds.len()..]) {
            let expected = siphash(1, 3, &fed(&[&data[..*first], &data[*first..first + second]]));
            assert_eq!(
                *actual, expected,
                "{target}: hasherAdd of {first} then {second} bytes: {actual:#018x}, not {expected:#018x}"
            );
        }
        // The fused hash a text key takes (`bytesHashKeyed`), on the same
        // cases: the same values as one `hasherAdd`.
        let fused = &added[1 + adds.len() + TWO_ADDS.len()..1 + adds.len() + TWO_ADDS.len() + adds.len()];
        for ((offset, length), actual) in adds.iter().zip(fused) {
            let expected = siphash(1, 3, &fed(&[&data[*offset..offset + length]]));
            assert_eq!(
                *actual, expected,
                "{target}: bytesHashKeyed of {length} bytes from {offset}: {actual:#018x}, not {expected:#018x}"
            );
        }
        // `sameBytes` directly (probe.lsc, `probeSameBytes`): a map
        // reaches it only once two keys' whole hashes agree, so only a
        // direct call shows it telling keys apart. Three pairs of start
        // offsets, lengths 0 to 40: the same bytes, then one byte changed
        // at each position.
        let compared = &added[1 + adds.len() + TWO_ADDS.len() + adds.len()..];
        let checks: u64 = 3 * (0..=40u64).map(|length| 1 + length).sum::<u64>();
        assert_eq!(compared[0], checks, "{target}: the sameBytes checks run");
        assert_eq!(compared[1], 0, "{target}: sameBytes checks with the wrong answer");
        // `findText` given the held key's hash (probe.lsc, `probeFindText`):
        // the same bytes from another start find the entry; the same bytes
        // one longer, or one shorter (lengths from 1), and each with one
        // byte changed, find the empty slot, on the same cases.
        let found_checks: u64 =
            3 * (0..=40u64).map(|length| 1 + length + 1 + u64::from(length > 0)).sum::<u64>();
        assert_eq!(compared[2], found_checks, "{target}: the findText checks run");
        assert_eq!(compared[3], 0, "{target}: findText checks with the wrong answer");
        // `textHash`, a text key's hash, then `bytesHash`, which
        // `otherKeyHash` calls, under the process's own seed (probe.lsc,
        // `probeSeedPath`): `textHash`, called first while the seed is
        // undrawn (bit 0), must agree with the `Hasher` on 37 bytes 3 into a
        // buffer (bit 1) and on an empty text (bit 2), so its seed guard and
        // the key words it reads are checked, not only `bytesHashKeyed`;
        // then `bytesHash` on 5 bytes (bit 3) and 37 (bit 4).
        assert_eq!(
            compared[4], 31,
            "{target}: the seed path (bits: undrawn, a text's agree, an empty text's agree, 5 bytes agree, 37 agree)"
        );
    }
}

/// The (offset, length) pairs probe.lsc's `probeAddCase` lists.
fn add_cases() -> Vec<(usize, usize)> {
    let mut cases: Vec<(usize, usize)> = (0..=8).map(|length| (0, length)).collect();
    cases.extend([15, 16, 17, 64, 1000].map(|length| (0, length)));
    cases.extend([1, 2, 3, 4, 5, 6, 7, 9, 13].map(|length| (3, length)));
    cases
}

/// probe.lsc's `probeTwoAdds` runs: the first add's length from 0, then
/// the second's from where the first ended.
const TWO_ADDS: [(usize, usize); 3] = [(3, 17), (5, 8), (8, 3)];

/// probe.lsc's data, `probeByte` of 0 to 1039.
fn add_data() -> Vec<u8> {
    (0..1040u64).map(|i| (i.wrapping_mul(167).wrapping_add(13) & 0xff) as u8).collect()
}

/// The bytes the hasher takes for adds of `parts`: each one's length as
/// 8 little-endian bytes, then the part.
fn fed(parts: &[&[u8]]) -> Vec<u8> {
    let mut message = Vec::new();
    for part in parts {
        message.extend((part.len() as u64).to_le_bytes());
        message.extend(*part);
    }
    message
}

/// The keys tests/compiler_lsc2_map_hash/probe.lsc's `probeWordKeys`
/// hashes: 0, 1, 2^63 and 2^64 - 1, then a linear congruential sequence.
fn word_keys() -> Vec<u64> {
    let mut x: u64 = 0x9e3779b97f4a7c15;
    let mut keys = Vec::new();
    for i in 0..64 {
        keys.push(match i {
            0 => 0,
            1 => 1,
            2 => 1 << 63,
            3 => u64::MAX,
            _ => x,
        });
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    }
    keys
}

/// SipHash-`c`-`d` of `message` under the key of bytes 0 to 15, from the
/// paper's description (https://www.aumasson.jp/siphash/siphash.pdf).
fn siphash(c: usize, d: usize, message: &[u8]) -> u64 {
    let k0 = 0x0706050403020100u64;
    let k1 = 0x0f0e0d0c0b0a0908u64;
    let mut v =
        [k0 ^ 0x736f6d6570736575, k1 ^ 0x646f72616e646f6d, k0 ^ 0x6c7967656e657261, k1 ^ 0x7465646279746573];
    fn rounds(v: &mut [u64; 4], count: usize) {
        for _ in 0..count {
            v[0] = v[0].wrapping_add(v[1]);
            v[1] = v[1].rotate_left(13) ^ v[0];
            v[0] = v[0].rotate_left(32);
            v[2] = v[2].wrapping_add(v[3]);
            v[3] = v[3].rotate_left(16) ^ v[2];
            v[0] = v[0].wrapping_add(v[3]);
            v[3] = v[3].rotate_left(21) ^ v[0];
            v[2] = v[2].wrapping_add(v[1]);
            v[1] = v[1].rotate_left(17) ^ v[2];
            v[2] = v[2].rotate_left(32);
        }
    }
    let mut words: Vec<u64> = message
        .chunks(8)
        .filter(|chunk| chunk.len() == 8)
        .map(|chunk| u64::from_le_bytes(chunk.try_into().unwrap()))
        .collect();
    let mut last = (message.len() as u64) << 56;
    for (i, byte) in message[message.len() / 8 * 8..].iter().enumerate() {
        last |= (*byte as u64) << (8 * i);
    }
    words.push(last);
    for m in words {
        v[3] ^= m;
        rounds(&mut v, c);
        v[0] ^= m;
    }
    v[2] ^= 0xff;
    rounds(&mut v, d);
    v[0] ^ v[1] ^ v[2] ^ v[3]
}

/// The test's own SipHash is SipHash-2-4 with 2 and 4 rounds.
#[test]
fn the_tests_siphash_matches_the_reference_vectors() {
    for (length, expected) in EXPECTED.iter().enumerate() {
        let message: Vec<u8> = (0..length as u8).collect();
        assert_eq!(siphash(2, 4, &message), *expected, "SipHash-2-4 of {length} bytes");
    }
}

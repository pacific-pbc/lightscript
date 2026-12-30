//! Stage 2's Mach-O writer, written in LightScript and built
//! with this repository's `lsc`: `compiler/macho` lays out and signs an
//! arm64 macOS executable, for dyld, that lists libSystem and imports
//! nothing from it.
//!
//! `compiler/macho/examples` writes `hi`, whose code makes the raw system
//! calls `write(1, "hi\n", 3)` and `exit(0)`. These tests read its bytes:
//! the header, every load command, the segments, the code and data, the
//! empty chained fixups, and the ad-hoc signature, whose page hashes must
//! be the SHA-256 that `sha256sum` (or `shasum -a 256`) gives for each 4 KiB
//! page. Without either tool the hash check fails in CI (`CI` or `LSC_CI_HOME` set and non-empty) and
//! skips elsewhere.
//!
//! The layout matches what `ld64.lld` 18 gives for the same program, less
//! the exports, function starts, data-in-code and UUID, and the
//! signature's fields and hashes match `ld64.lld`'s byte for byte.
//! dyld halts a program that loads no libSystem, so `hi` lists it and
//! never calls it. Nothing here runs `hi`: the macOS startup check
//! runs that shape on the Mac first.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-macho")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn succeeded(what: &str, output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// The `hi` executable that `compiler/macho/examples` writes, made once.
fn hi() -> &'static Path {
    static HI: OnceLock<PathBuf> = OnceLock::new();
    HI.get_or_init(|| {
        let directory = scratch("hi");
        let writer = directory.join("hi-writer");
        let output = Command::new(lsc_test_compiler::path())
            .current_dir(root())
            .args(["build", "compiler/macho/examples", "-o"])
            .arg(&writer)
            .output()
            .unwrap();
        succeeded("lsc build compiler/macho/examples", output);
        let hi = directory.join("hi");
        let output = Command::new(&writer).arg(&hi).output().unwrap();
        succeeded("hi-writer", output);
        hi
    })
}

fn bytes() -> Vec<u8> {
    std::fs::read(hi()).unwrap()
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

fn u32_be_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn u64_be_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// A 16-byte name field, without its NUL padding.
fn name_at(bytes: &[u8], at: usize) -> String {
    let field = &bytes[at..at + 16];
    let end = field.iter().position(|&b| b == 0).unwrap_or(16);
    String::from_utf8(field[..end].to_vec()).unwrap()
}

/// Each load command's kind and file offset, in order.
fn load_commands(bytes: &[u8]) -> Vec<(u32, usize)> {
    let mut at = 32;
    let mut commands = Vec::new();
    for _ in 0..u32_at(bytes, 16) {
        commands.push((u32_at(bytes, at), at));
        at += u32_at(bytes, at + 4) as usize;
    }
    assert_eq!(at, 32 + u32_at(bytes, 20) as usize, "the commands fill sizeofcmds exactly");
    commands
}

fn command(bytes: &[u8], kind: u32) -> usize {
    let found: Vec<usize> =
        load_commands(bytes).into_iter().filter(|&(k, _)| k == kind).map(|(_, at)| at).collect();
    assert_eq!(found.len(), 1, "one load command {kind:#x}");
    found[0]
}

/// 33248 bytes, mode 0755: a 32-byte header and 720 bytes of load commands,
/// zeros to the code at 752, 36 bytes of code, zeros to __DATA at 0x4000,
/// `hi\n` and zeros to __LINKEDIT at 0x8000, 56 bytes of chained fixups,
/// 8 zeros, and a 416-byte signature at 0x8040.
#[test]
fn hi_has_the_stated_size_mode_header_and_load_commands() {
    use std::os::unix::fs::PermissionsExt;
    let bytes = bytes();
    assert_eq!(bytes.len(), 33248);
    assert_eq!(std::fs::metadata(hi()).unwrap().permissions().mode() & 0o7777, 0o755);
    assert_eq!(u32_at(&bytes, 0), 0xfeedfacf, "MH_MAGIC_64");
    assert_eq!(u32_at(&bytes, 4), 0x0100000c, "CPU_TYPE_ARM64");
    assert_eq!(u32_at(&bytes, 8), 0, "CPU_SUBTYPE_ARM64_ALL");
    assert_eq!(u32_at(&bytes, 12), 2, "MH_EXECUTE");
    assert_eq!(u32_at(&bytes, 20), 720, "sizeofcmds");
    assert_eq!(u32_at(&bytes, 24), 0x200085, "MH_NOUNDEFS | MH_DYLDLINK | MH_TWOLEVEL | MH_PIE");
    let kinds: Vec<u32> = load_commands(&bytes).into_iter().map(|(kind, _)| kind).collect();
    assert_eq!(
        kinds,
        [
            0x19, 0x19, 0x19, 0x19,       // LC_SEGMENT_64, four times
            0x80000034, // LC_DYLD_CHAINED_FIXUPS
            0x2,        // LC_SYMTAB
            0xb,        // LC_DYSYMTAB
            0xe,        // LC_LOAD_DYLINKER
            0x32,       // LC_BUILD_VERSION
            0x80000028, // LC_MAIN
            0xc,        // LC_LOAD_DYLIB
            0x1d,       // LC_CODE_SIGNATURE
        ]
    );
    let dylinker = command(&bytes, 0xe);
    assert_eq!(u32_at(&bytes, dylinker + 8), 12, "the name's offset");
    assert_eq!(&bytes[dylinker + 12..dylinker + 32], b"/usr/lib/dyld\0\0\0\0\0\0\0");
    let dylib = command(&bytes, 0xc);
    assert_eq!(
        (1..6).map(|k| u32_at(&bytes, dylib + 4 * k)).collect::<Vec<_>>(),
        [56, 24, 2, 0x10000, 0x10000],
        "cmdsize, the name's offset, timestamp, current and compatibility version 1.0.0"
    );
    assert_eq!(&bytes[dylib + 24..dylib + 56], b"/usr/lib/libSystem.B.dylib\0\0\0\0\0\0");
    let build = command(&bytes, 0x32);
    assert_eq!(
        (1..5).map(|k| u32_at(&bytes, build + 4 + 4 * k)).collect::<Vec<_>>(),
        [1, 0xb0000, 0xb0000, 0],
        "macOS, minos 11.0, sdk 11.0, no tools"
    );
    let main = command(&bytes, 0x80000028);
    assert_eq!(u64_at(&bytes, main + 8), 752, "LC_MAIN's entryoff: the first code byte");
    assert_eq!(u64_at(&bytes, main + 16), 0, "LC_MAIN's stacksize: the default");
    let symtab = command(&bytes, 0x2);
    assert_eq!(u32_at(&bytes, symtab + 12), 0, "nsyms");
    assert_eq!(u32_at(&bytes, symtab + 20), 0, "strsize");
    let dysymtab = command(&bytes, 0xb);
    assert!(bytes[dysymtab + 8..dysymtab + 80].iter().all(|&b| b == 0), "LC_DYSYMTAB: all zero");
}

/// __PAGEZERO maps nothing over the low 4 GiB. __TEXT maps the header and
/// the code at 0x100000000, read and execute; __DATA maps `hi\n` at
/// 0x100004000, read and write; __LINKEDIT maps the fixups and signature
/// read only. Each section starts where its segment's contents do.
#[test]
fn hi_maps_four_segments_on_16_kib_pages() {
    let bytes = bytes();
    let segments: Vec<_> = load_commands(&bytes)
        .into_iter()
        .filter(|&(kind, _)| kind == 0x19)
        .map(|(_, at)| {
            (
                name_at(&bytes, at + 8),
                u64_at(&bytes, at + 24),
                u64_at(&bytes, at + 32),
                u64_at(&bytes, at + 40),
                u64_at(&bytes, at + 48),
                u32_at(&bytes, at + 56),
                u32_at(&bytes, at + 60),
                u32_at(&bytes, at + 64),
            )
        })
        .collect();
    let s = |name: &str| name.to_string();
    assert_eq!(
        segments,
        [
            (s("__PAGEZERO"), 0, 0x100000000, 0, 0, 0, 0, 0),
            (s("__TEXT"), 0x100000000, 0x4000, 0, 0x4000, 5, 5, 1),
            (s("__DATA"), 0x100004000, 0x4000, 0x4000, 0x4000, 3, 3, 1),
            (s("__LINKEDIT"), 0x100008000, 0x4000, 0x8000, 480, 1, 1, 0),
        ],
        "name, vmaddr, vmsize, fileoff, filesize, maxprot, initprot, nsects"
    );
    // The section headers follow their segments' commands: 72 + 80 bytes.
    let section = |at: usize| {
        (
            name_at(&bytes, at),
            name_at(&bytes, at + 16),
            u64_at(&bytes, at + 32),
            u64_at(&bytes, at + 40),
            u32_at(&bytes, at + 48),
            u32_at(&bytes, at + 52),
            u32_at(&bytes, at + 64),
        )
    };
    assert_eq!(
        section(32 + 72 + 72),
        (s("__text"), s("__TEXT"), 0x1000002f0, 36, 752, 2, 0x80000400),
        "__text: S_ATTR_PURE_INSTRUCTIONS | S_ATTR_SOME_INSTRUCTIONS"
    );
    assert_eq!(section(32 + 72 + 152 + 72), (s("__data"), s("__DATA"), 0x100004000, 3, 0x4000, 0, 0));
}

/// The code is the nine words below; the `adrp` at 0x1000002f4 reaches the
/// data's page, four pages up, and the `add` its offset in that page, 0.
#[test]
fn hi_has_the_stated_code_and_data() {
    let bytes = bytes();
    let code: Vec<u32> = (0..9).map(|k| u32_at(&bytes, 752 + 4 * k)).collect();
    assert_eq!(
        code,
        [
            0xd2800020, // mov x0, #1
            0x90000021, // adrp x1, 0x100004000
            0x91000021, // add x1, x1, #0
            0xd2800062, // mov x2, #3
            0xd2800090, // mov x16, #4: SYS_write
            0xd4001001, // svc #0x80
            0xd2800000, // mov x0, #0
            0xd2800030, // mov x16, #1: SYS_exit
            0xd4001001, // svc #0x80
        ]
    );
    assert!(bytes[32 + 720..752].iter().all(|&b| b == 0), "padding to the code");
    assert!(bytes[752 + 36..0x4000].iter().all(|&b| b == 0), "padding to __DATA");
    assert_eq!(&bytes[0x4000..0x4003], b"hi\n");
    assert!(bytes[0x4003..0x8000].iter().all(|&b| b == 0), "padding to __LINKEDIT");
}

/// LC_DYLD_CHAINED_FIXUPS names 56 bytes at 0x8000: a header with no
/// imports, then starts for four segments, none with fixups.
#[test]
fn hi_has_empty_chained_fixups() {
    let bytes = bytes();
    let fixups = command(&bytes, 0x80000034);
    assert_eq!((u32_at(&bytes, fixups + 8), u32_at(&bytes, fixups + 12)), (0x8000, 56));
    let header: Vec<u32> = (0..14).map(|k| u32_at(&bytes, 0x8000 + 4 * k)).collect();
    assert_eq!(header, [0, 32, 56, 56, 0, 1, 0, 0, 4, 0, 0, 0, 0, 0]);
}

/// The SHA-256 of `data`, in hex, from `sha256sum` or `shasum -a 256`;
/// `None` if neither runs.
fn sha256_hex(data: &[u8]) -> Option<String> {
    for tool in [&["sha256sum"][..], &["shasum", "-a", "256"][..]] {
        let Ok(mut child) = Command::new(tool[0])
            .args(&tool[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        child.stdin.take().unwrap().write_all(data).unwrap();
        let output = child.wait_with_output().unwrap();
        if output.status.success() {
            return Some(String::from_utf8(output.stdout).unwrap()[..64].to_string());
        }
    }
    None
}

/// LC_CODE_SIGNATURE names 416 bytes at 0x8040, the end of the file: a
/// SuperBlob holding one CodeDirectory, version 0x20400, ad-hoc and
/// linker-signed, identifier `lsc`, with the SHA-256 of each 4 KiB page of
/// the file before the signature.
#[test]
fn hi_has_an_ad_hoc_signature_over_every_page() {
    let bytes = bytes();
    let signature = command(&bytes, 0x1d);
    assert_eq!((u32_at(&bytes, signature + 8), u32_at(&bytes, signature + 12)), (0x8040, 416));
    let blob = 0x8040;
    assert_eq!(
        (0..6).map(|k| u32_be_at(&bytes, blob + 4 * k)).collect::<Vec<_>>(),
        [0xfade0cc0, 416, 1, 0, 24, 0],
        "SuperBlob: magic, length, count, CSSLOT_CODEDIRECTORY at 24, padding"
    );
    let directory = blob + 24;
    let pages = 0x8040_usize.div_ceil(4096);
    assert_eq!(pages, 9);
    assert_eq!(
        (0..10).map(|k| u32_be_at(&bytes, directory + 4 * k)).collect::<Vec<_>>(),
        [0xfade0c02, 104 + 32 * pages as u32, 0x20400, 0x20002, 104, 88, 0, pages as u32, 0x8040, 0x2002000c],
        "magic, length, version, flags, hashOffset, identOffset, nSpecialSlots, nCodeSlots, codeLimit, \
         hashSize 32, hashType SHA-256, platform 0, pageSize 2^12"
    );
    assert_eq!(u64_be_at(&bytes, directory + 64), 0, "execSegBase");
    assert_eq!(u64_be_at(&bytes, directory + 72), 0x4000, "execSegLimit: __TEXT's file size");
    assert_eq!(u64_be_at(&bytes, directory + 80), 1, "execSegFlags: CS_EXECSEG_MAIN_BINARY");
    assert_eq!(&bytes[directory + 88..directory + 104], b"lsc\0\0\0\0\0\0\0\0\0\0\0\0\0");
    assert_eq!(directory + 104 + 32 * pages, bytes.len(), "the hashes end the file");
    let Some(_) = sha256_hex(b"") else {
        assert!(!ci::on_ci(), "neither `sha256sum` nor `shasum` runs, and `CI` or `LSC_CI_HOME` is set");
        eprintln!("skipping the page hash check: neither `sha256sum` nor `shasum` runs");
        return;
    };
    for page in 0..pages {
        let start = page * 4096;
        let end = (start + 4096).min(0x8040);
        let expected = sha256_hex(&bytes[start..end]).unwrap();
        let hash = directory + 104 + 32 * page;
        let found: String = bytes[hash..hash + 32].iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(found, expected, "the hash of page {page}");
    }
}

/// `compiler/macho/tests` prints one `<case>: <outcome>` line per `executable`
/// call it makes with a good or a bad entry, made once.
fn error_cases() -> &'static str {
    static OUTPUT: OnceLock<String> = OnceLock::new();
    OUTPUT.get_or_init(|| {
        let directory = scratch("error-cases");
        let program = directory.join("macho-tests");
        let output = Command::new(lsc_test_compiler::path())
            .current_dir(root())
            .args(["build", "--dev", "compiler/macho/tests", "-o"])
            .arg(&program)
            .output()
            .unwrap();
        succeeded("lsc build compiler/macho/tests", output);
        let output = Command::new(&program).output().unwrap();
        String::from_utf8(succeeded("macho-tests", output)).unwrap()
    })
}

/// `executable` refuses an entry that isn't a multiple of 4: arm64 fetches
/// instructions 4 aligned, so LC_MAIN must point at one.
#[test]
fn executable_refuses_a_misaligned_or_out_of_range_entry() {
    let lines: Vec<&str> = error_cases().lines().collect();
    assert!(lines.contains(&"aligned entry: ok"), "a 4-aligned entry is accepted:\n{}", error_cases());
    assert!(lines.contains(&"zero entry: ok"), "a zero entry is accepted:\n{}", error_cases());
    assert!(
        lines.contains(&"unaligned entry: the entry point 2 is not a multiple of 4"),
        "an unaligned entry is refused:\n{}",
        error_cases()
    );
    assert!(
        lines.contains(&"entry past text: the entry point 16 is outside the 16 bytes of text"),
        "an out-of-range entry is refused:\n{}",
        error_cases()
    );
}

/// `withSymbols` (lsc's `--no-traps`) with no symbols writes the file
/// `executable` wrote, byte for byte; with symbols in the text it writes
/// one, and refuses a symbol at the text's end. A file with symbols is
/// not one `executable` wrote, so neither `withSymbols` nor `withSegment`
/// takes it, rather than drop its symbols. tests/compiler_lsc_no_traps.rs
/// reads lsc's symbol tables back from outside.
#[test]
fn with_symbols_keeps_a_plain_file_and_refuses_what_it_cannot_lay_out() {
    let lines: Vec<&str> = error_cases().lines().collect();
    for expected in [
        "no symbols: same",
        "two symbols: ok",
        "symbols twice: the executable is not one compiler/macho wrote",
        "region after symbols: the executable is not one compiler/macho wrote",
        "symbol past text: the symbol `g` lies outside the text",
    ] {
        assert!(lines.contains(&expected), "no line `{expected}`:\n{}", error_cases());
    }
}

/// `importing` (S2-05, the keychain unit's imports of Apple's, #688) with
/// nothing to load or import writes `executable`'s file byte for byte;
/// one import of a library it loads is written; and it refuses an import
/// whose word is not its own inside the data, one of a library the file
/// doesn't load, a name twice, and more than four libraries. A file that
/// imports is not one `withSymbols` can lay out again. tests/keychain.rs
/// reads a keychain program's imports back from outside.
#[test]
fn importing_writes_nothing_new_without_imports_and_refuses_what_dyld_could_not_bind() {
    let lines: Vec<&str> = error_cases().lines().collect();
    for expected in [
        "importing nothing: same",
        "one import: ok",
        "symbols after imports: the executable is not one compiler/macho wrote",
        "import past data: the import `SecItemAdd` has no word of its own in the data",
        "import of no library: the import `SecItemAdd` names no library the file loads",
        "import twice: the import `SecItemAdd` is empty, holds a NUL or comes twice",
        "five libraries: a file loads at most 4 libraries besides libSystem",
        "long import name: the name of an import is longer than 1024 bytes",
    ] {
        assert!(lines.contains(&expected), "no line `{expected}`:\n{}", error_cases());
    }
}

/// `signedAs`, which lsc calls to name each macOS program for its file,
/// as ld64 names it: under the identifier a file has, it is the same file;
/// under another and back under `lsc`, it is the file `executable`,
/// `withSegment`, `withSymbols` or `importing` wrote, byte for byte, for
/// a short name and for names that move the hashes (1024 bytes, the most
/// it takes); and it refuses a name with a NUL, a longer one and a file
/// compiler/macho did not write. tests/compiler_lsc_driver.rs reads a
/// named program's signature from outside, every page hash included.
#[test]
fn signed_as_names_a_file_and_gives_it_back() {
    let lines: Vec<&str> = error_cases().lines().collect();
    for expected in [
        "signed as lsc: same",
        "signed as hello: ok",
        "signed as hello twice: same",
        "signed back as lsc: same",
        "signed as 1024 bytes: ok",
        "long back as lsc: same",
        "signed as nothing: ok",
        "signed with a NUL: the identifier holds a NUL",
        "signed as 1025 bytes: the identifier is longer than 1024 bytes",
        "signed text: the executable is not one compiler/macho wrote",
        "a changed page signed again: same",
        "signed region: ok",
        "region back as lsc: same",
        "signed symbols: ok",
        "symbols back as lsc: same",
        "signed imports: ok",
        "imports back as lsc: same",
    ] {
        assert!(lines.contains(&expected), "no line `{expected}`:\n{}", error_cases());
    }
}

/// Embedding `__TEXT,__info_plist` adds the second section to `__TEXT`,
/// writes exact plist bytes on a 16-byte offset, binds its SHA-256 into
/// CodeDirectory special slot -1 (`cdInfoSlot`), round-trips through
/// `signedAs`, advances `__DATA` across 16 KiB boundaries for large plists,
/// combines with imports and symbols, refuses an empty plist, and leaves
/// null output byte-for-byte identical.
#[test]
fn info_plist_embeds_section_binds_code_directory_and_refuses_empty() {
    let lines: Vec<&str> = error_cases().lines().collect();
    for expected in [
        "plist null: same",
        "plist empty: the Info.plist is empty",
        "plist executable: ok",
        "plist sizeofcmds: 800",
        "plist text segment: 232 2",
        "plist section: __info_plist __TEXT aligned=true align=0 flags=0 exact=true",
        "plist cdInfoSlot: special=1 match=true",
        "signed info_plist: ok",
        "info_plist back as lsc: same",
        "signed high plist size: the executable is not one compiler/macho wrote",
        "region after plist: the executable is not one compiler/macho wrote",
        "symbols after plist: the executable is not one compiler/macho wrote",
        "plist large: ok",
        "plist large data_offset: 32768 matches=true",
        "plist importing+symbols: ok",
        "signed imports_symbols_plist: ok",
        "imports_symbols_plist back as lsc: same",
    ] {
        assert!(lines.contains(&expected), "no line `{expected}`:\n{}", error_cases());
    }
}

/// `prepareSignedAs` + split `pageHashesRange` + `finishSigned` matches
/// `signedAs` byte-for-byte across plain, region, symbols, imports, Info.plist,
/// large Info.plist, combined executables, and mutated __DATA pages (including
/// 1024-byte identifiers and error cases), and `pageHashesRange` +
/// `layoutUnsigned`/`withSegmentUnsigned` + `finishSigned` match serial signing
/// across empty, exact 4 KiB boundary, and partial last page inputs.
#[test]
fn prepare_signed_as_and_parallel_sign_match_serial_signing_byte_for_byte() {
    let lines: Vec<&str> = error_cases().lines().collect();
    for expected in [
        "prepareSignedAs plain: same",
        "prepareSignedAs region: same",
        "prepareSignedAs symbols: same",
        "prepareSignedAs imports: same",
        "prepareSignedAs info_plist: same",
        "prepareSignedAs large_plist: same",
        "prepareSignedAs imports_symbols_plist: same",
        "prepareSignedAs changed page: same",
        "prepareSignedAs with a NUL: the identifier holds a NUL",
        "prepareSignedAs as 1025 bytes: the identifier is longer than 1024 bytes",
        "prepareSignedAs text: the executable is not one compiler/macho wrote",
        "range hash 0: same",
        "range hash 4096: same",
        "range hash 8192: same",
        "range hash 8193: same",
        "range hash 12287: same",
        "unsigned plain: same",
        "unsigned region: same",
    ] {
        assert!(lines.contains(&expected), "no line `{expected}`:\n{}", error_cases());
    }
}

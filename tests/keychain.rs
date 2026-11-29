//! S2-05: `keychain.get`, `keychain.set` and `keychain.remove`
//! (docs/reference.md, "Keychain").
//!
//! 1. On every host, `lsc check` passes a program that uses the keychain.
//! 2. On macOS, native programs use the login keychain itself, but only
//!    with `LSC_KEYCHAIN_LIVE=1`: each test makes its own service,
//!    `lsc-test-<pid>-<n>`, and removes every item it made, also when an
//!    assertion fails. A run without it, or a host with no unlocked login
//!    keychain (a CI box over ssh), skips the live tests with a note.
//! 3. On macOS, refused calls cross to the keychain's thread and back with
//!    no keychain touched (`thread`).
//! 4. A native build on Linux refuses such a program
//!    (tests/node_keychain.rs holds the node target's refusal).
//! 5. On every host, a build for arm64 macOS (cross-built off a Mac) of
//!    each call writes a Mach-O that loads Security.framework and
//!    CoreFoundation and imports, through chained fixups dyld binds, only
//!    what runtime/keychain.lsc declares, each from its own library; a
//!    program that makes no keychain call imports nothing (`macos_build`).
//!    lsc2 lost this lowering with the Rust lsc's sources on Nov 10, and
//!    only `check` ran on Linux, so nothing caught it.
//!
//! The tests through the unit's test seams, which rewrote the Rust
//! lsc's IR, and the freestanding build's refusal went with the Rust lsc's
//! sources. The seams themselves (`lsc_keychain_test`,
//! `lsc_keychain_test_start`), which no build lsc2 makes calls, were
//! deleted as dead code.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[cfg(target_os = "macos")]
#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use std::path::PathBuf;
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-keychain-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `exe args...`, killed after a minute: its output, or `None` when it did
/// not end in time.
#[cfg(target_os = "macos")]
fn run_within_a_minute(exe: &std::path::Path, args: &[&str]) -> Option<Output> {
    let mut child = Command::new(exe)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > std::time::Duration::from_secs(60) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Some(child.wait_with_output().unwrap())
}

/// A program that runs one operation per run, chosen by its arguments: the
/// operation, the service, the account and, for `set`, the secret. `tag`
/// changes the binary, so that two builds are two programs to the keychain.
fn program(tag: &str) -> String {
    format!(
        "// {tag}\n\
         fn main[keychain, args, random]() -> null | IoError:\n  \
         list = args.list()\n  \
         op = list.get(0) ?: \"\"\n  \
         place = list.get(1) ?: \"\"\n  \
         who = list.get(2) ?: \"\"\n  \
         if op == \"get\":\n    \
         r <= keychain.get(place, who)\n    \
         if r is Bytes:\n      \
         print(f'secret ${{r.textLossy()}}')\n    \
         else:\n      \
         print(r)\n  \
         elif op == \"set\":\n    \
         r <= keychain.set(place, who, list.get(3) ?: \"\")\n    \
         print(r)\n  \
         elif op == \"remove\":\n    \
         r <= keychain.remove(place, who)\n    \
         print(r)\n  \
         elif op == \"binary\":\n    \
         secret <= random.bytes(64)!\n    \
         await keychain.set(place, who, secret)!\n    \
         back <= keychain.get(place, who)\n    \
         print(back! == secret)\n  \
         null\n"
    )
}

/// The `keychain` capability's programs here check on any host.
#[test]
fn a_keychain_program_checks_on_every_host() {
    let dir = fresh("check");
    let source = dir.join("main.lsc");
    std::fs::write(&source, program("check")).unwrap();
    let out = lsc(&["check", "--dev", source.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Builds for arm64 macOS, on every host: lsc cross-builds them off a Mac,
/// so our CI's Linux runs build each keychain call, not only check it.
mod macos_build {
    use super::*;

    const LC_SEGMENT_64: u32 = 0x19;
    const LC_LOAD_DYLIB: u32 = 0xc;
    const LC_SYMTAB: u32 = 0x2;
    const LC_DYSYMTAB: u32 = 0xb;
    const LC_DYLD_CHAINED_FIXUPS: u32 = 0x8000_0034;
    const LIB_SYSTEM: &str = "/usr/lib/libSystem.B.dylib";
    const SECURITY: &str = "/System/Library/Frameworks/Security.framework/Versions/A/Security";
    const CORE_FOUNDATION: &str =
        "/System/Library/Frameworks/CoreFoundation.framework/Versions/A/CoreFoundation";

    fn u16_at(b: &[u8], at: usize) -> usize {
        u16::from_le_bytes(b[at..at + 2].try_into().unwrap()) as usize
    }

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    fn u64_at(b: &[u8], at: usize) -> u64 {
        u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
    }

    fn c_string(b: &[u8], at: usize) -> String {
        let end = at + b[at..].iter().position(|&c| c == 0).unwrap();
        String::from_utf8(b[at..end].to_vec()).unwrap()
    }

    /// What dyld reads of a Mach-O to bind it: its libraries, in the order
    /// their ordinals count from 1; each chained-fixups import, its name and
    /// its library's ordinal; the ordinals of the bind pointers that the
    /// chains in each segment reach, in the order they reach them; and the
    /// undefined symbols of its symbol table, which `nm -u` lists, each with
    /// the library ordinal in its `n_desc`'s high byte, as `nm -m` reads it.
    ///
    /// `binds` reads only within the bounds the file gives: the load
    /// commands within `sizeofcmds`, the chained-fixups blob within the
    /// command's `datasize`, and each chain's pointers within their page
    /// and their segment's file bytes.
    struct Binds {
        dylibs: Vec<String>,
        imports: Vec<(String, usize)>,
        bound: Vec<usize>,
        undefined: Vec<String>,
        undefined_ordinals: Vec<(String, usize)>,
    }

    fn binds(b: &[u8]) -> Binds {
        assert_eq!(u32_at(b, 0), 0xfeed_facf, "not a 64-bit Mach-O file");
        assert_eq!(u32_at(b, 4), 0x0100_000c, "not arm64");
        let mut dylibs = Vec::new();
        // Each segment's file offset, its size and its address.
        let mut segments: Vec<(usize, usize, u64)> = Vec::new();
        let mut fixups = None;
        let mut symtab = None;
        let mut dysymtab = None;
        let mut at = 32;
        let commands_end = 32 + u32_at(b, 20) as usize;
        assert!(commands_end <= b.len(), "sizeofcmds runs past the file");
        for k in 0..u32_at(b, 16) {
            assert!(at + 8 <= commands_end, "load command {k} starts past sizeofcmds");
            let (cmd, size) = (u32_at(b, at), u32_at(b, at + 4) as usize);
            assert!(size >= 8 && size % 8 == 0, "load command {k}'s cmdsize is {size}");
            assert!(at + size <= commands_end, "load command {k} runs past sizeofcmds");
            match cmd {
                LC_SEGMENT_64 => segments.push((
                    u64_at(b, at + 40) as usize,
                    u64_at(b, at + 48) as usize,
                    u64_at(b, at + 24),
                )),
                LC_LOAD_DYLIB => dylibs.push(c_string(b, at + u32_at(b, at + 8) as usize)),
                LC_DYLD_CHAINED_FIXUPS => {
                    fixups = Some((u32_at(b, at + 8) as usize, u32_at(b, at + 12) as usize))
                }
                LC_SYMTAB => symtab = Some(at),
                LC_DYSYMTAB => dysymtab = Some(at),
                _ => {}
            }
            at += size;
        }
        assert_eq!(at, commands_end, "the load commands do not fill sizeofcmds");
        for (k, segment) in segments.iter().enumerate() {
            assert!(segment.0 + segment.1 <= b.len(), "segment {k}'s file bytes run past the file");
        }
        let base = segments.iter().find(|s| s.0 == 0 && s.1 > 0).expect("no __TEXT").2;
        let (blob, datasize) = fixups.expect("no LC_DYLD_CHAINED_FIXUPS");
        let blob_end = blob + datasize;
        assert!(datasize >= 28 && blob_end <= b.len(), "the fixups' datasize {datasize} runs past the file");
        // Each of the blob's parts, `len` bytes at `at`, lies within it.
        let within = |at: usize, len: usize, what: &str| {
            assert!(at >= blob && at + len <= blob_end, "{what} runs past the fixups' datasize");
        };
        let starts = blob + u32_at(b, blob + 4) as usize;
        let imports_at = blob + u32_at(b, blob + 8) as usize;
        let symbols = blob + u32_at(b, blob + 12) as usize;
        let count = u32_at(b, blob + 16) as usize;
        assert_eq!(u32_at(b, blob + 20), 1, "imports_format is not DYLD_CHAINED_IMPORT");
        within(starts, 4, "starts_offset");
        within(imports_at, 4 * count, "the imports");
        let mut imports = Vec::new();
        for k in 0..count {
            let word = u32_at(b, imports_at + 4 * k);
            assert_eq!((word >> 8) & 1, 0, "import {k} is weak");
            let name = c_string(b, symbols + (word >> 9) as usize);
            within(symbols + (word >> 9) as usize, name.len() + 1, &format!("import {k}'s name"));
            imports.push((name, (word & 0xff) as usize));
        }
        let seg_count = u32_at(b, starts) as usize;
        within(starts, 4 + 4 * seg_count, "seg_info_offset");
        assert_eq!(seg_count, segments.len(), "seg_count is not the file's segment count");
        let mut bound = Vec::new();
        for (index, segment) in segments.iter().enumerate() {
            let info = u32_at(b, starts + 4 + 4 * index) as usize;
            if info == 0 {
                continue;
            }
            let info = starts + info;
            within(info, 22, &format!("segment {index}'s starts"));
            let page_size = u16_at(b, info + 4);
            let format = u16_at(b, info + 6);
            assert!(format == 2 || format == 6, "pointer_format {format}");
            assert_eq!(u64_at(b, info + 8), segment.2 - base, "segment_offset of segment {index}");
            let pages = u16_at(b, info + 20);
            within(info, 22 + 2 * pages, &format!("segment {index}'s page starts"));
            let info_size = u32_at(b, info) as usize;
            assert!(info_size >= 22 + 2 * pages, "segment {index}'s starts' size {info_size} is short");
            within(info, info_size, &format!("segment {index}'s starts' size"));
            assert!(pages * page_size >= segment.1, "segment {index}'s pages miss its end");
            for page in 0..pages {
                let start = u16_at(b, info + 22 + 2 * page);
                if start == 0xffff {
                    continue;
                }
                let page_start = segment.0 + page * page_size;
                let page_end = (page_start + page_size).min(segment.0 + segment.1);
                let mut fixup = page_start + start;
                loop {
                    assert!(
                        fixup + 8 <= page_end,
                        "segment {index}, page {page}: a chain's pointer at {fixup:#x} runs past its page"
                    );
                    let pointer = u64_at(b, fixup);
                    assert_eq!(pointer >> 63, 1, "a rebase where only binds were written");
                    assert_eq!((pointer >> 24) & 0xff, 0, "a bind with an addend");
                    bound.push((pointer & 0xff_ffff) as usize);
                    let next = ((pointer >> 51) & 0xfff) as usize;
                    if next == 0 {
                        break;
                    }
                    fixup += 4 * next;
                }
            }
        }
        let symtab = symtab.expect("no LC_SYMTAB");
        let dysymtab = dysymtab.expect("no LC_DYSYMTAB");
        let (symoff, stroff) = (u32_at(b, symtab + 8) as usize, u32_at(b, symtab + 16) as usize);
        let first = u32_at(b, dysymtab + 24) as usize;
        let mut undefined = Vec::new();
        let mut undefined_ordinals = Vec::new();
        for k in first..first + u32_at(b, dysymtab + 28) as usize {
            let entry = symoff + 16 * k;
            assert!(entry + 16 <= b.len(), "symbol {k} runs past the file");
            assert_eq!(b[entry + 4], 0x01, "symbol {k} is not N_UNDF | N_EXT");
            let name = c_string(b, stroff + u32_at(b, entry) as usize);
            undefined_ordinals.push((name.clone(), u16_at(b, entry + 6) >> 8));
            undefined.push(name);
        }
        Binds { dylibs, imports, bound, undefined, undefined_ordinals }
    }

    /// What runtime/keychain.lsc declares from Apple's code, as
    /// tests/no_c.rs reads it: each `@extern` that no unit exports, and each
    /// `rt.external`, with Mach-O's leading underscore.
    fn declared() -> Vec<String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let unit = std::fs::read_to_string(root.join("runtime/keychain.lsc")).unwrap();
        unit.lines()
            .filter(|line| line.starts_with("@extern(\"") || line.trim_start().starts_with("rt.external("))
            .filter_map(|line| line.split('"').nth(1))
            .filter(|name| !name.starts_with("lsc_"))
            .map(|name| format!("_{name}"))
            .collect()
    }

    /// The library that `name`, an import, must come from.
    fn library_of(name: &str) -> &'static str {
        if name.starts_with("_CF") || name.starts_with("_kCF") {
            CORE_FOUNDATION
        } else if name.starts_with("_Sec") || name.starts_with("_kSec") {
            SECURITY
        } else if name.starts_with("_pthread_") {
            LIB_SYSTEM
        } else {
            panic!("`{name}` is no import the keychain unit may make")
        }
    }

    /// `source` built for arm64 macOS: the executable's bytes.
    fn built(dir: &std::path::Path, name: &str, source: &str) -> Vec<u8> {
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, source).unwrap();
        let exe = dir.join(name);
        let out =
            lsc(&["build", "--target", "arm64-macos", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
        std::fs::read(&exe).unwrap()
    }

    /// One program per call, each result type with it: `get`'s `Bytes |
    /// null | IoError`, `set`'s `null | IoError` for a String and for a
    /// Bytes secret, and `remove`'s `bool | IoError`; and all three from
    /// tasks. Each names the functions of Apple's that its call needs.
    const CALLS: [(&str, &str, &[&str]); 5] = [
        (
            "get",
            "fn main[keychain, log]() -> null | IoError:\n  r <= keychain.get(\"lsc-build-test\", \"a\")\n  if r is Bytes: _ <= log.out(r.length())\n  if r is IoError: return r\n  null\n",
            &["_SecItemCopyMatching", "_CFDataGetBytePtr", "_CFDataGetLength"],
        ),
        (
            "set-text",
            "fn main[keychain]() -> null | IoError:\n  await keychain.set(\"lsc-build-test\", \"a\", \"text\")!\n  null\n",
            &["_SecItemAdd", "_SecItemUpdate", "_CFDataCreate"],
        ),
        (
            "set-bytes",
            "fn main[keychain, log]() -> null | IoError:\n  r <= keychain.set(\"lsc-build-test\", \"a\", \"b\".bytes())\n  r!\n  _ <= log.out(\"set\")\n  null\n",
            &["_SecItemAdd", "_SecItemUpdate"],
        ),
        (
            "remove",
            "fn main[keychain, log]() -> null | IoError:\n  gone <= keychain.remove(\"lsc-build-test\", \"a\")\n  _ <= log.out(gone!)\n  null\n",
            &["_SecItemDelete"],
        ),
        (
            "tasks",
            "fn load[keychain](account: str) -> Bytes | null | IoError:\n  secret <= keychain.get(\"lsc-build-test\", account)\n  secret\n\nfn store[keychain](account: str, secret: Bytes) -> null | IoError:\n  r <= keychain.set(\"lsc-build-test\", account, secret)\n  r\n\nfn forget[keychain](account: str) -> bool | IoError:\n  gone <= keychain.remove(\"lsc-build-test\", account)\n  gone\n\nfn main[keychain, task, log]() -> null | IoError:\n  a = task load(\"a\")\n  b = task store(\"b\", \"c\".bytes())\n  c = task forget(\"d\")\n  x <= a\n  y <= b\n  z <= c\n  if x is Bytes: _ <= log.out(x.length())\n  y!\n  _ <= log.out(z!)\n  null\n",
            &["_SecItemCopyMatching", "_SecItemAdd", "_SecItemDelete"],
        ),
    ];

    /// Each call builds, and the program loads both frameworks and binds
    /// every import it makes, each from its own library, through a chain
    /// dyld walks: the keychain's thread's pthread calls, and only what
    /// runtime/keychain.lsc declares (tests/no_c.rs holds the same bound on
    /// a Mac, through `nm -u`).
    #[test]
    fn each_call_builds_for_arm64_macos_and_imports_only_what_the_unit_declares() {
        let dir = fresh("macos-build");
        let declared = declared();
        for (name, source, needs) in CALLS {
            let b = binds(&built(&dir, name, source));
            for library in [LIB_SYSTEM, CORE_FOUNDATION, SECURITY] {
                assert_eq!(
                    b.dylibs.iter().filter(|d| *d == library).count(),
                    1,
                    "{name}: {library} in {:?}",
                    b.dylibs
                );
            }
            let names: Vec<&str> = b.imports.iter().map(|(n, _)| n.as_str()).collect();
            for needed in needs.iter().chain(&["_pthread_create", "_pthread_sigmask", "_kSecClass"]) {
                assert!(names.contains(needed), "{name}: no import of {needed} in {names:?}");
            }
            for (import, ordinal) in &b.imports {
                assert!(declared.contains(import), "{name}: {import} is not in runtime/keychain.lsc");
                let library = b.dylibs.get(ordinal.wrapping_sub(1)).map(String::as_str);
                assert_eq!(library, Some(library_of(import)), "{name}: {import}'s library");
            }
            let mut unique = names.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), names.len(), "{name}: an import listed twice: {names:?}");
            let mut bound = b.bound.clone();
            bound.sort_unstable();
            assert_eq!(bound, (0..b.imports.len()).collect::<Vec<_>>(), "{name}: binds {:?}", b.bound);
            let mut undefined = b.undefined.clone();
            undefined.sort_unstable();
            assert_eq!(undefined, unique, "{name}: the symbol table's undefined symbols");
            // Each undefined symbol names, in its n_desc, the library its
            // chained-fixups import binds it from.
            for (symbol, ordinal) in &b.undefined_ordinals {
                let import = b.imports.iter().find(|(n, _)| n == symbol).map(|(_, o)| *o);
                assert_eq!(Some(*ordinal), import, "{name}: {symbol}'s library ordinal in n_desc");
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A program that makes no keychain call, one that only names
    /// `keychain` among them, loads no framework and imports nothing, as on
    /// every Mac build before (tests/no_c.rs): the exception is the
    /// keychain's alone.
    #[test]
    fn a_program_with_no_keychain_call_imports_nothing() {
        let dir = fresh("macos-plain");
        for (name, source) in [
            ("plain", "fn main[log]():\n  _ <= log.out(\"plain\")\n"),
            ("names", "fn later[keychain]():\n  pass\n\nfn main[log]():\n  _ <= log.out(\"names\")\n"),
        ] {
            let b = binds(&built(&dir, name, source));
            assert_eq!(b.dylibs, [LIB_SYSTEM], "{name}");
            assert!(b.imports.is_empty(), "{name}: {:?}", b.imports);
            assert!(b.bound.is_empty() && b.undefined.is_empty(), "{name}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// A native Linux build refuses a program that calls the keychain, at the
/// call, and one that only names it, at the function; it writes nothing.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_native_build_on_linux_refuses_the_keychain() {
    const REFUSAL: &str =
        "`keychain` needs macOS: the keychain is Apple's, and this native build is for Linux";
    let dir = fresh("linux");
    for (name, source, at) in [
        ("calls", program("linux"), "main.lsc:8:"),
        ("names", "fn later[keychain]():\n  pass\n\nfn main(): pass\n".to_string(), "main.lsc:1:"),
    ] {
        let src = dir.join("main.lsc");
        std::fs::write(&src, source).unwrap();
        let exe = dir.join(name);
        let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{name}: built");
        assert!(stderr.contains(at) && stderr.contains(REFUSAL), "{name}: {stderr}");
        assert!(stderr.contains("help: no other target has a keychain"), "{name}: {stderr}");
        assert!(stderr.contains("`lsc doc keychain`"), "{name}: {stderr}");
        assert!(!exe.exists(), "{name}: wrote {}", exe.display());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// The keychain's thread, on macOS, with no keychain touched: every call
/// here is refused before any query, by the keychain's own thread.
#[cfg(target_os = "macos")]
mod thread {
    use super::*;

    /// Tasks that make refused calls, many at once: each call goes to the
    /// keychain's thread, which libSystem made before `main` switched to
    /// LightScript's thread state, and back, and two tasks are stopped in
    /// theirs. With "idle", it makes no call at all.
    const SOURCE: &str = r#"fn refuse[keychain](name: str, rounds: int in 0..10000000) -> str:
  let refused = 0
  let first = ""
  let i = 0
  while i < rounds:
    g <= keychain.get("", name)
    if g is IoError:
      if g is InvalidError: now refused = refused.add(1, wrap)
      if first == "": now first = g.message
    s <= keychain.set("", name, "never-stored")
    if s is IoError:
      if s is InvalidError: now refused = refused.add(1, wrap)
    d <= keychain.remove(name, "a\u{0}b")
    if d is IoError:
      if d is InvalidError: now refused = refused.add(1, wrap)
    now i = i.add(1, wrap)
  f'refused ${refused} ${first}'

fn main[keychain, task, log, args]() -> null:
  if (args.list().get(0) ?: "") == "idle":
    _ <= log.out("idle")
    return null
  a = task refuse("a", 100)
  b = task refuse("b", 100)
  c = task refuse("c", 100)
  d = task refuse("d", 1000000)
  e = task refuse("e", 1000000)
  x <= a
  _ <= log.out(x)
  y <= b
  _ <= log.out(y)
  z <= c
  _ <= log.out(z)
  _ <= d.cancel()
  _ <= e.cancel()
  _ <= log.out("stopped")
  null
"#;

    #[test]
    fn refused_calls_cross_to_the_keychains_thread_and_back() {
        let dir = fresh("thread");
        let src = dir.join("refuse.lsc");
        std::fs::write(&src, SOURCE).unwrap();
        let exe = dir.join("refuse");
        let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let idle = run_within_a_minute(&exe, &["idle"]).expect("an idle keychain program never ended");
        assert!(idle.status.success(), "{}", text(&idle.stderr));
        assert_eq!(text(&idle.stdout), "idle\n");
        let busy = run_within_a_minute(&exe, &[]).expect("refused keychain calls never ended");
        assert!(busy.status.success(), "{}", text(&busy.stderr));
        let line = "refused 300 keychain: the service name is empty";
        assert_eq!(text(&busy.stdout), format!("{line}\n{line}\n{line}\nstopped\n"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// The live tests, on macOS: they use the login keychain only with
/// `LSC_KEYCHAIN_LIVE=1` (`usable`).
#[cfg(target_os = "macos")]
mod live {
    use super::*;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A service of this test's own, so that runs and tests never share an
    /// item.
    fn service() -> String {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        format!("lsc-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// A built program, and the items it may have made, which it removes when
    /// it is dropped.
    struct Built {
        exe: PathBuf,
        made: std::cell::RefCell<Vec<(String, String)>>,
    }

    impl Built {
        fn new(dir: &Path, tag: &str) -> Built {
            let src = dir.join(format!("{tag}.lsc"));
            std::fs::write(&src, program(tag)).unwrap();
            let exe = dir.join(tag);
            let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
            assert!(out.status.success(), "{tag}: {}", text(&out.stderr));
            Built { exe, made: Default::default() }
        }

        /// The program's one line for `op`.
        fn run(&self, op: &str, place: &str, who: &str, secret: Option<&str>) -> String {
            if matches!(op, "set" | "binary") {
                self.made.borrow_mut().push((place.to_string(), who.to_string()));
            }
            let mut command = Command::new(&self.exe);
            command.args([op, place, who]);
            if let Some(secret) = secret {
                command.arg(secret);
            }
            let out = command.output().unwrap();
            assert!(out.status.success(), "{op}: {}", text(&out.stderr));
            text(&out.stdout).trim_end().to_string()
        }
    }

    impl Drop for Built {
        fn drop(&mut self) {
            for (place, who) in self.made.borrow().iter() {
                let _ = Command::new(&self.exe).args(["remove", place, who]).output();
            }
        }
    }

    /// Whether this run may use the login keychain, and this host lets a
    /// program use it without a dialog. Where it does not, the live tests
    /// say so and pass. ☑️ They use it only when asked, with
    /// `LSC_KEYCHAIN_LIVE=1`: the login keychain is a person's own, and the
    /// capability cannot name another keychain file. The
    /// tests outside `live` run on every Mac and touch no keychain.
    fn usable(built: &Built, place: &str) -> bool {
        if std::env::var("LSC_KEYCHAIN_LIVE").as_deref() != Ok("1") {
            eprintln!(
                "skipping: the live keychain tests use the login keychain; set LSC_KEYCHAIN_LIVE=1 to run them"
            );
            return false;
        }
        let line = built.run("get", place, "probe", None);
        let usable = line == "null";
        if !usable {
            eprintln!("skipping: the login keychain is not usable here: {line}");
        }
        usable
    }

    /// `get` of a missing item is null, `set` adds and then replaces, `get`
    /// gives the secret, `remove` gives true and then false, and an empty
    /// service is an IoError of kind "invalid".
    #[test]
    fn get_set_and_remove_use_the_login_keychain() {
        let dir = fresh("round-trip");
        let built = Built::new(&dir, "round_trip");
        let place = service();
        if !usable(&built, &place) {
            return;
        }
        assert_eq!(built.run("get", &place, "pat", None), "null");
        assert_eq!(built.run("set", &place, "pat", Some("first secret")), "null");
        assert_eq!(built.run("get", &place, "pat", None), "secret first secret");
        assert_eq!(built.run("set", &place, "pat", Some("second ✓")), "null");
        assert_eq!(built.run("get", &place, "pat", None), "secret second ✓");
        // Another account under the same service is another item.
        assert_eq!(built.run("get", &place, "sam", None), "null");
        assert_eq!(built.run("set", &place, "", Some("empty account")), "null");
        assert_eq!(built.run("get", &place, "", None), "secret empty account");
        assert_eq!(built.run("remove", &place, "", None), "true");
        assert_eq!(built.run("remove", &place, "pat", None), "true");
        assert_eq!(built.run("remove", &place, "pat", None), "false");
        assert_eq!(built.run("get", &place, "pat", None), "null");
        for op in ["get", "set", "remove"] {
            assert_eq!(
                built.run(op, "", "pat", Some("x")),
                "InvalidError(message: \"keychain: the service name is empty\", path: null)",
                "{op}"
            );
        }
        // Any bytes round-trip, zero bytes and bytes that are not UTF-8 among them.
        assert_eq!(built.run("binary", &place, "bytes", None), "true");
        assert_eq!(built.run("remove", &place, "bytes", None), "true");
        drop(built);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Another build is another program to the keychain: it may not read,
    /// replace or remove the item, gets an IoError of kind "permission" that
    /// names the status, and leaves the item as it was. No dialog shows.
    #[test]
    fn another_build_may_not_use_the_item() {
        let dir = fresh("two-builds");
        let owner = Built::new(&dir, "owner");
        let other = Built::new(&dir, "other");
        let place = service();
        if !usable(&owner, &place) {
            return;
        }
        assert_eq!(owner.run("set", &place, "pat", Some("owned")), "null");
        let refused = |op: &str, status: &str| {
            let line = other.run(op, &place, "pat", Some("stolen"));
            assert!(
                line.starts_with("PermissionError(message: \"keychain: ")
                    && line.contains(status)
                    && line.ends_with("path: null)"),
                "{op}: {line}"
            );
        };
        refused("get", "(errSecAuthFailed, -25293)");
        refused("set", "(errSecAuthFailed, -25293)");
        refused("remove", "(errSecInvalidOwnerEdit, -25244)");
        assert_eq!(owner.run("get", &place, "pat", None), "secret owned");
        assert_eq!(owner.run("remove", &place, "pat", None), "true");
        drop(owner);
        drop(other);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A built program of its own source.
    fn build_source(dir: &Path, name: &str, source: &str) -> PathBuf {
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, source).unwrap();
        let exe = dir.join(name);
        let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
        exe
    }

    /// Runs `exe <place> cleanup` when dropped, so a program removes the
    /// items it made, also when an assertion fails: another build may not.
    struct Cleanup<'a> {
        exe: &'a Path,
        place: &'a str,
    }

    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let _ = Command::new(self.exe).args([self.place, "cleanup"]).output();
        }
    }

    /// `exe args...`, killed after `limit`: its output, or `None` when it did
    /// not end in time.
    fn run_within(exe: &Path, args: &[&str], limit: std::time::Duration) -> Option<Output> {
        let mut child = Command::new(exe)
            .args(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let started = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            if started.elapsed() > limit {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Some(child.wait_with_output().unwrap())
    }

    /// The deadlock that two threads in Security.framework met: one task
    /// rotates an item (set, remove, set) while three others read it, and a
    /// fifth reads a file meanwhile. The keychain's calls run one at a time
    /// on the unit's own thread, so every call ends, none fails, and the
    /// file reads go on. Before, 3 of 4 such runs stopped for good within
    /// seconds, with all four I/O threads in Security.framework's locks.
    #[test]
    fn a_rotation_beside_readers_never_stalls() {
        const SOURCE: &str = r#"fn rotate[keychain, log](place: str, rounds: int in 0..100000) -> null:
  let errors = 0
  let first = ""
  let i = 0
  while i < rounds:
    a <= keychain.set(place, "one", f'v-${i}')
    b <= keychain.remove(place, "one")
    c <= keychain.set(place, "one", f'w-${i}')
    for r in [a, c]:
      if r is IoError:
        now errors = errors.add(1, wrap)
        if first == "": now first = r.message
    if b is IoError:
      now errors = errors.add(1, wrap)
      if first == "": now first = b.message
    now i = i.add(1, wrap)
  _ <= log.out(f'rotate errors ${errors} ${first}')
  null

fn read[keychain, log](place: str, rounds: int in 0..100000) -> null:
  let errors = 0
  let first = ""
  let i = 0
  while i < rounds:
    g <= keychain.get(place, "one")
    if g is IoError:
      now errors = errors.add(1, wrap)
      if first == "": now first = g.message
    now i = i.add(1, wrap)
  _ <= log.out(f'read errors ${errors} ${first}')
  null

fn beat[fs.read, log](rounds: int in 0..100000) -> null:
  let read = 0
  let i = 0
  while i < rounds:
    t <= fs.readTextStrict("/etc/hosts")
    if t is str: now read = read.add(1, wrap)
    now i = i.add(1, wrap)
  _ <= log.out(f'files read ${read}')
  null

fn main[keychain, fs.read, task, log, args]() -> null | IoError:
  place = args.list().get(0) ?: ""
  if (args.list().get(1) ?: "") == "cleanup":
    _ <= keychain.remove(place, "one")
    return null
  tasks.all:
    task rotate(place, 150)
    task read(place, 400)
    task read(place, 400)
    task read(place, 400)
    task beat(2000)
  gone <= keychain.remove(place, "one")
  _ <= log.out(f'removed ${gone!}')
  null
"#;
        let dir = fresh("rotation");
        let probe = Built::new(&dir, "probe");
        let place = service();
        if !usable(&probe, &place) {
            return;
        }
        let exe = build_source(&dir, "rotation", SOURCE);
        let cleanup = Cleanup { exe: &exe, place: &place };
        for run in 0..3 {
            let Some(out) = run_within(&exe, &[&place], std::time::Duration::from_secs(300)) else {
                panic!("run {run}: the program stalled");
            };
            let stdout = text(&out.stdout);
            assert!(out.status.success(), "run {run}: {stdout}{}", text(&out.stderr));
            let mut lines: Vec<&str> = stdout.lines().map(str::trim_end).collect();
            lines.sort_unstable();
            assert_eq!(
                lines,
                [
                    "files read 2000",
                    "read errors 0",
                    "read errors 0",
                    "read errors 0",
                    "removed true",
                    "rotate errors 0",
                ],
                "run {run}"
            );
        }
        drop(cleanup);
        drop(probe);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A test-only stand-in for a securityd that does not answer: a
    /// SecItemCopyMatching whose service starts with "lsc-stall-" sleeps
    /// LSC_TEST_STALL_MS first. It declares what it calls, so it needs no
    /// SDK headers, and dyld puts it in place of the framework's function
    /// in a program started with DYLD_INSERT_LIBRARIES.
    const STALL_C: &str = r#"typedef const void *CFTypeRef;
typedef const struct __CFDictionary *CFDictionaryRef;
typedef const struct __CFString *CFStringRef;
typedef int OSStatus;
extern const CFStringRef kSecAttrService;
extern const void *CFDictionaryGetValue(CFDictionaryRef, const void *);
extern unsigned char CFStringGetCString(CFStringRef, char *, long, unsigned int);
extern OSStatus SecItemCopyMatching(CFDictionaryRef, CFTypeRef *);
extern int usleep(unsigned int);
extern char *getenv(const char *);
extern int atoi(const char *);
extern int strncmp(const char *, const char *, unsigned long);
static OSStatus stalled(CFDictionaryRef query, CFTypeRef *result) {
  CFStringRef service = (CFStringRef)CFDictionaryGetValue(query, kSecAttrService);
  char name[256];
  if (service && CFStringGetCString(service, name, sizeof name, 0x08000100)
      && strncmp(name, "lsc-stall-", 10) == 0) {
    const char *ms = getenv("LSC_TEST_STALL_MS");
    usleep((unsigned int)(ms ? atoi(ms) : 3000) * 1000u);
  }
  return SecItemCopyMatching(query, result);
}
__attribute__((used)) static struct { const void *replacement; const void *replacee; } interposed
    __attribute__((section("__DATA,__interpose"))) = { (const void *)&stalled, (const void *)&SecItemCopyMatching };
"#;

    /// A keychain call that securityd does not answer holds the unit's
    /// thread, and every later call waits behind it, but no task's wait is
    /// held: `within` and `h.cancel()` end each at once, the waiter of the
    /// stalled call itself too, and file reads go on. A queued call whose
    /// task left never runs; a running `set` whose task left still lands.
    /// Before, a cancel of a call queued behind an 8 s stall took 7.8 s.
    #[test]
    fn a_stalled_call_holds_no_task_that_stops() {
        const SOURCE: &str = concat!(
            r#"fn look[keychain](place: str, account: str) -> Bytes | null | IoError:
  r <= keychain.get(place, account)
  r

fn put[keychain](place: str, account: str, value: str) -> null | IoError:
  r <= keychain.set(place, account, value)
  r

fn beat[fs.read, clock](until: int) -> int:
  let n = 0
  while clock.monoMs() < until:
    t <= fs.readTextStrict("/etc/hosts")
    if t is str: now n = n.add(1, wrap)
    await clock.sleepMs(20)
  n

fn show(r: Bytes | null | IoError) -> str:
  if r is TimedOutError: return "TimedOut"
  if r is IoError: return "IoError " + kindOf(r) + ": " + r.message
  if r is null: return "null"
  "Bytes " + r.textLossy()

fn main[keychain, fs.read, clock, task, log, args]() -> null | IoError:
  place = args.list().get(0) ?: ""
  stalled = "lsc-stall-" + place
  if (args.list().get(1) ?: "") == "cleanup":
    _ <= keychain.remove(place, "y")
    _ <= keychain.remove(stalled, "a")
    return null
  await keychain.set(place, "y", "old")!
  hb = task beat(clock.monoMs().add(1500, saturate))
  t0 = clock.monoMs()
  w <= within(ms: 200, look(stalled, "x"))
  _ <= log.out(f'stalled get: ${show(w)} ${clock.monoMs() - t0}')
  h = task look(place, "y")
  await clock.sleepMs(50)
  t1 = clock.monoMs()
  c <= h.cancel()
  _ <= log.out(f'cancel of a queued get: ${if c is CancelledError: "Cancelled" else: "ended"} ${clock.monoMs() - t1}')
  t2 = clock.monoMs()
  s <= within(ms: 200, put(place, "y", "new"))
  _ <= log.out(f'queued set: ${if s is TimedOutError: "TimedOut" else: "ended"} ${clock.monoMs() - t2}')
  n <= hb
  _ <= log.out(f'files read: ${if n > 20: "yes" else: "no"}')
  t3 = clock.monoMs()
  g <= keychain.get(place, "y")
  _ <= log.out(f'after the stall: ${show(g)} ${clock.monoMs() - t3}')
  t4 = clock.monoMs()
  p <= within(ms: 200, put(stalled, "a", "landed"))
  _ <= log.out(f'running set: ${if p is TimedOutError: "TimedOut" else: "ended"} ${clock.monoMs() - t4}')
  a <= keychain.get(stalled, "a")
  _ <= log.out(f'its item: ${show(a)}')
  await keychain.remove(stalled, "a")!
  gone <= keychain.remove(place, "y")
  _ <= log.out(f'removed ${gone!}')
  null
"#,
            kind_of!()
        );
        let dir = fresh("stalled");
        let probe = Built::new(&dir, "probe");
        let place = service();
        if !usable(&probe, &place) {
            return;
        }
        let c = dir.join("stall.c");
        std::fs::write(&c, STALL_C).unwrap();
        let dylib = dir.join("stall.dylib");
        let compiled = Command::new(std::env::var("CC").unwrap_or_else(|_| "clang".to_string()))
            .args(["-dynamiclib", "-framework", "Security", "-framework", "CoreFoundation", "-o"])
            .arg(&dylib)
            .arg(&c)
            .output()
            .unwrap();
        assert!(compiled.status.success(), "{}", text(&compiled.stderr));
        let exe = build_source(&dir, "stalled", SOURCE);
        let cleanup = Cleanup { exe: &exe, place: &place };
        let mut command = Command::new(&exe);
        command.arg(&place).env("DYLD_INSERT_LIBRARIES", &dylib).env("LSC_TEST_STALL_MS", "2500");
        let out = command.output().unwrap();
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
        // Each line, and its time in milliseconds where it has one.
        let lines: Vec<(&str, Option<u64>)> = stdout
            .lines()
            .map(|line| match line.rsplit_once(' ') {
                Some((head, ms)) if ms.parse::<u64>().is_ok() => (head, ms.parse().ok()),
                _ => (line, None),
            })
            .collect();
        let heads: Vec<&str> = lines.iter().map(|(head, _)| *head).collect();
        assert_eq!(
            heads,
            [
                "stalled get: TimedOut",
                "cancel of a queued get: Cancelled",
                "queued set: TimedOut",
                "files read: yes",
                "after the stall: Bytes old",
                "running set: TimedOut",
                "its item: Bytes landed",
                "removed true",
            ],
            "{stdout}"
        );
        let ms = |index: usize| lines[index].1.unwrap();
        // The waits that stop end long before the 2.5 s stall does; the get
        // after them waits for it, which shows that the stall took hold.
        for index in [0, 1, 2, 5] {
            assert!(ms(index) < 1200, "{}: {} ms\n{stdout}", lines[index].0, ms(index));
        }
        assert!(ms(4) >= 600, "the stall did not take hold: {stdout}");
        drop(cleanup);
        drop(probe);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A NUL byte in the service or the account is refused, of kind
    /// "invalid": the file keychain compares names as C strings, so
    /// "alice\0mallory" would reach alice's item, and `place + "\0other"`
    /// the item under `place`. Alice's item stays as it was.
    #[test]
    fn a_nul_in_a_name_is_refused() {
        const SOURCE: &str = concat!(
            r#"fn show(r: Bytes | null | IoError) -> str:
  if r is Bytes: return "Bytes " + r.textLossy()
  if r is null: return "null"
  "IoError " + kindOf(r) + ": " + r.message

fn main[keychain, log, args]() -> null | IoError:
  place = args.list().get(0) ?: ""
  if (args.list().get(1) ?: "") == "cleanup":
    _ <= keychain.remove(place, "alice")
    return null
  await keychain.set(place, "alice", "alice-token")!
  a <= keychain.get(place, "alice\u{0}mallory")
  _ <= log.out(show(a))
  w <= keychain.set(place, "alice\u{0}mallory", "mallory-token")
  _ <= log.out(if w is IoError: kindOf(w) + ": " + w.message else: "null")
  d <= keychain.remove(place, "alice\u{0}mallory")
  _ <= log.out(if d is IoError: kindOf(d) + ": " + d.message else: f'${d}')
  s <= keychain.get(place + "\u{0}other", "alice")
  _ <= log.out(show(s))
  b <= keychain.get(place, "alice")
  _ <= log.out(show(b))
  gone <= keychain.remove(place, "alice")
  _ <= log.out(f'${gone!}')
  null
"#,
            kind_of!()
        );
        let dir = fresh("nul");
        let probe = Built::new(&dir, "probe");
        let place = service();
        if !usable(&probe, &place) {
            return;
        }
        let exe = build_source(&dir, "nul", SOURCE);
        let cleanup = Cleanup { exe: &exe, place: &place };
        let out = Command::new(&exe).arg(&place).output().unwrap();
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
        let account = "invalid: keychain: the account name contains a NUL byte";
        assert_eq!(
            stdout.lines().collect::<Vec<_>>(),
            [
                format!("IoError {account}").as_str(),
                account,
                account,
                "IoError invalid: keychain: the service name contains a NUL byte",
                "Bytes alice-token",
                "true",
            ],
        );
        drop(cleanup);
        drop(probe);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A program that names `keychain` links Security.framework; one that does
    /// not, does not.
    #[test]
    fn only_a_keychain_program_links_the_security_framework() {
        let dir = fresh("link");
        let with = Built::new(&dir, "with");
        let plain = dir.join("plain.lsc");
        std::fs::write(&plain, "fn main(): print(1)\n").unwrap();
        let without = dir.join("plain");
        let out = lsc(&["build", "--dev", plain.to_str().unwrap(), "-o", without.to_str().unwrap()]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let libraries = |exe: &Path| text(&Command::new("otool").arg("-L").arg(exe).output().unwrap().stdout);
        assert!(libraries(&with.exe).contains("Security.framework"), "{}", libraries(&with.exe));
        assert!(!libraries(&without).contains("Security.framework"), "{}", libraries(&without));
        drop(with);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

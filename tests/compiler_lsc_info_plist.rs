//! End-to-end tests for `lsc build --info-plist <file>` (embedding
//! `__TEXT,__info_plist` in `arm64-macos` Mach-O executables, binding
//! `cdInfoSlot` in the ad-hoc CodeDirectory, build-cache keying,
//! `lsc sources` accounting, and target/file/overwrite refusals).

#[path = "support/sha256.rs"]
mod sha256;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bin;

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-info-plist")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn output_of(command: &mut Command) -> Output {
    for _ in 0..100 {
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            other => {
                let output = other.unwrap();
                shared_lsc::cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
        }
    }
    command.checked_output()
}

fn lsc_cached(directory: &Path, args: &[&str]) -> Output {
    output_of(
        Command::new(lsc_bin())
            .current_dir(directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_RUN_CACHE")
            .args(args),
    )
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

fn name_at(bytes: &[u8], at: usize) -> String {
    let field = &bytes[at..at + 16];
    let end = field.iter().position(|&b| b == 0).unwrap_or(16);
    String::from_utf8(field[..end].to_vec()).unwrap()
}

struct ParsedMacho {
    text_nsects: u32,
    text_filesize: u64,
    info_plist: Option<Vec<u8>>,
    info_plist_offset: Option<u32>,
    info_plist_align: Option<u32>,
    info_plist_flags: Option<u32>,
    entry_offset: u64,
    identifier: String,
    n_special_slots: u32,
    info_slot_hash: Option<Vec<u8>>,
}

/// Parses an arm64 macOS Mach-O executable written by `lsc`, verifying its
/// header, load commands, `__TEXT` sections, `LC_CODE_SIGNATURE` SuperBlob
/// and CodeDirectory, and every 4 KiB page SHA-256 hash.
fn inspect_macho(bytes: &[u8]) -> ParsedMacho {
    assert_eq!(u32_at(bytes, 0), 0xfeedfacf, "MH_MAGIC_64");
    assert_eq!(u32_at(bytes, 4), 0x0100000c, "CPU_TYPE_ARM64");
    assert_eq!(u32_at(bytes, 12), 2, "MH_EXECUTE");
    let ncmds = u32_at(bytes, 16);
    let sizeofcmds = u32_at(bytes, 20) as usize;
    let mut at = 32usize;
    let mut text_nsects = 0u32;
    let mut text_filesize = 0u64;
    let mut text_section_offset = 0u32;
    let mut info_plist: Option<Vec<u8>> = None;
    let mut info_plist_offset: Option<u32> = None;
    let mut info_plist_align: Option<u32> = None;
    let mut info_plist_flags: Option<u32> = None;
    let mut entry_offset = 0u64;
    let mut sig_off = 0usize;
    let mut sig_size = 0usize;
    let mut linkedit_off = 0u64;
    let mut linkedit_filesize = 0u64;

    for _ in 0..ncmds {
        let cmd = u32_at(bytes, at);
        let cmdsize = u32_at(bytes, at + 4) as usize;
        if cmd == 0x19 {
            let segname = name_at(bytes, at + 8);
            if segname == "__TEXT" {
                let vmaddr = u64_at(bytes, at + 24);
                let vmsize = u64_at(bytes, at + 32);
                let fileoff = u64_at(bytes, at + 40);
                let filesize = u64_at(bytes, at + 48);
                let nsects = u32_at(bytes, at + 64);
                assert_eq!(vmaddr, 0x100000000);
                assert_eq!(fileoff, 0);
                assert_eq!(vmsize, filesize);
                assert_eq!(filesize % 16384, 0, "__TEXT filesize is page-aligned");
                assert_eq!(cmdsize, 72 + 80 * nsects as usize);
                text_nsects = nsects;
                text_filesize = filesize;
                for s in 0..nsects as usize {
                    let sec = at + 72 + 80 * s;
                    let sectname = name_at(bytes, sec);
                    let sec_seg = name_at(bytes, sec + 16);
                    assert_eq!(sec_seg, "__TEXT");
                    let sec_addr = u64_at(bytes, sec + 32);
                    let sec_size = u64_at(bytes, sec + 40);
                    let sec_off = u32_at(bytes, sec + 48);
                    let sec_align = u32_at(bytes, sec + 52);
                    let sec_flags = u32_at(bytes, sec + 64);
                    assert_eq!(sec_addr, 0x100000000 + sec_off as u64);
                    assert!(sec_off as u64 + sec_size <= filesize, "section {sectname} lies inside __TEXT");
                    if s == 0 {
                        assert_eq!(sectname, "__text");
                        assert_eq!(sec_align, 2);
                        assert_eq!(sec_flags, 0x80000400);
                        text_section_offset = sec_off;
                    } else if sectname == "__info_plist" {
                        info_plist_offset = Some(sec_off);
                        info_plist_align = Some(sec_align);
                        info_plist_flags = Some(sec_flags);
                        info_plist =
                            Some(bytes[sec_off as usize..sec_off as usize + sec_size as usize].to_vec());
                    }
                }
            } else if segname == "__LINKEDIT" {
                linkedit_off = u64_at(bytes, at + 40);
                linkedit_filesize = u64_at(bytes, at + 48);
            }
        } else if cmd == 0x80000028 {
            entry_offset = u64_at(bytes, at + 8);
        } else if cmd == 0x1d {
            sig_off = u32_at(bytes, at + 8) as usize;
            sig_size = u32_at(bytes, at + 12) as usize;
        }
        at += cmdsize;
    }
    assert_eq!(at, 32 + sizeofcmds, "load commands fill sizeofcmds");
    assert_eq!(entry_offset, text_section_offset as u64, "LC_MAIN points to __text start");
    assert_eq!(sig_off + sig_size, bytes.len(), "signature ends the file");
    assert_eq!(linkedit_off + linkedit_filesize, bytes.len() as u64, "__LINKEDIT ends the file");

    // Verify SuperBlob and CodeDirectory.
    assert_eq!(u32_be_at(bytes, sig_off), 0xfade0cc0, "CSMAGIC_EMBEDDED_SIGNATURE");
    assert_eq!(u32_be_at(bytes, sig_off + 4) as usize, sig_size);
    assert_eq!(u32_be_at(bytes, sig_off + 8), 1);
    let cd = sig_off + 24;
    assert_eq!(u32_be_at(bytes, cd), 0xfade0c02, "CSMAGIC_CODEDIRECTORY");
    assert_eq!(u32_be_at(bytes, cd + 8), 0x20400, "version");
    let hash_offset = u32_be_at(bytes, cd + 16) as usize;
    let ident_offset = u32_be_at(bytes, cd + 20) as usize;
    let n_special_slots = u32_be_at(bytes, cd + 24);
    let n_code_slots = u32_be_at(bytes, cd + 28) as usize;
    let code_limit = u32_be_at(bytes, cd + 32) as usize;
    assert_eq!(ident_offset, 88);
    assert_eq!(code_limit, sig_off);
    assert_eq!(n_code_slots, sig_off.div_ceil(4096));
    assert_eq!(24 + hash_offset + 32 * n_code_slots, sig_size);
    assert_eq!(u64_be_at(bytes, cd + 72), text_filesize, "execSegLimit matches __TEXT filesize");

    let ident_region = &bytes[cd + 88..cd + hash_offset - 32 * n_special_slots as usize];
    let nul = ident_region.iter().position(|&b| b == 0).expect("identifier NUL");
    let identifier = String::from_utf8(ident_region[..nul].to_vec()).unwrap();

    let info_slot_hash = if n_special_slots >= 1 {
        Some(bytes[cd + hash_offset - 32..cd + hash_offset].to_vec())
    } else {
        None
    };

    // Verify every 4 KiB page hash matches SHA-256.
    for page in 0..n_code_slots {
        let start = page * 4096;
        let end = (start + 4096).min(sig_off);
        let expected = sha256::digest(&bytes[start..end]);
        let got = &bytes[cd + hash_offset + 32 * page..cd + hash_offset + 32 * (page + 1)];
        assert_eq!(got, &expected, "page {page} SHA-256 mismatch");
    }

    ParsedMacho {
        text_nsects,
        text_filesize,
        info_plist,
        info_plist_offset,
        info_plist_align,
        info_plist_flags,
        entry_offset,
        identifier,
        n_special_slots,
        info_slot_hash,
    }
}

const SAMPLE_PLIST_V1: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key>
	<string>bike.pny.office.test</string>
	<key>NSAppleEventsUsageDescription</key>
	<string>Office automates local applications on your behalf.</string>
</dict>
</plist>
"#;

const SAMPLE_PLIST_V2: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key>
	<string>bike.pny.office.test.v2</string>
	<key>NSAppleEventsUsageDescription</key>
	<string>Updated usage description for AppleEvents.</string>
</dict>
</plist>
"#;

#[test]
fn build_embeds_info_plist_binds_signature_and_busts_cache_on_change() {
    let dir = scratch("embed-and-cache");
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  log(\"hello from plist test\")\n").unwrap();
    std::fs::write(dir.join("Info.plist"), SAMPLE_PLIST_V1).unwrap();

    // 1. Plain build without --info-plist has only __text and nSpecialSlots == 0.
    let plain_out = lsc_cached(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", "plain"]);
    assert!(plain_out.status.success(), "plain build failed:\n{}", text(&plain_out.stderr));
    let plain_bytes = std::fs::read(dir.join("plain")).unwrap();
    let plain_info = inspect_macho(&plain_bytes);
    assert_eq!(plain_info.text_nsects, 1);
    assert!(plain_info.info_plist.is_none());
    assert_eq!(plain_info.n_special_slots, 0);
    assert_eq!(plain_info.identifier, "plain");

    // 2. Build with --info-plist Info.plist -> cache miss, embeds exact v1 bytes.
    let first = lsc_cached(
        &dir,
        &["build", "--target", "arm64-macos", "--info-plist", "Info.plist", "main.lsc", "-o", "office"],
    );
    assert!(first.status.success(), "first plist build failed:\n{}", text(&first.stderr));
    assert!(
        text(&first.stderr).contains("cache miss"),
        "expected cache miss on first plist build:\n{}",
        text(&first.stderr)
    );
    let v1_bytes = std::fs::read(dir.join("office")).unwrap();
    let v1_info = inspect_macho(&v1_bytes);
    assert_eq!(v1_info.text_nsects, 2);
    assert_eq!(v1_info.info_plist.as_deref(), Some(SAMPLE_PLIST_V1.as_bytes()));
    assert_eq!(v1_info.info_plist_offset.unwrap() % 16, 0);
    assert_eq!(v1_info.info_plist_align, Some(0));
    assert_eq!(v1_info.info_plist_flags, Some(0));
    assert_eq!(v1_info.identifier, "office");
    assert_eq!(v1_info.n_special_slots, 1);
    assert_eq!(
        v1_info.info_slot_hash.as_deref(),
        Some(sha256::digest(SAMPLE_PLIST_V1.as_bytes()).as_slice())
    );
    assert!(v1_info.text_filesize > 0);
    assert!(v1_info.entry_offset > 0);

    // 3. Second build with unchanged Info.plist (using --info-plist=...) -> cache hit, identical bytes.
    let second = lsc_cached(
        &dir,
        &["build", "--target", "arm64-macos", "--info-plist=Info.plist", "main.lsc", "-o", "office"],
    );
    assert!(second.status.success(), "second plist build failed:\n{}", text(&second.stderr));
    assert!(
        text(&second.stderr).contains("cache hit"),
        "expected cache hit on unchanged plist:\n{}",
        text(&second.stderr)
    );
    assert_eq!(std::fs::read(dir.join("office")).unwrap(), v1_bytes);

    // 4. Modify Info.plist -> cache miss and updated embedded section & cdInfoSlot.
    std::fs::write(dir.join("Info.plist"), SAMPLE_PLIST_V2).unwrap();
    let third = lsc_cached(
        &dir,
        &["build", "--target", "arm64-macos", "--info-plist", "Info.plist", "main.lsc", "-o", "office"],
    );
    assert!(third.status.success(), "third plist build failed:\n{}", text(&third.stderr));
    assert!(
        text(&third.stderr).contains("cache miss"),
        "expected cache miss after editing Info.plist:\n{}",
        text(&third.stderr)
    );
    let v2_bytes = std::fs::read(dir.join("office")).unwrap();
    assert_ne!(v2_bytes, v1_bytes);
    let v2_info = inspect_macho(&v2_bytes);
    assert_eq!(v2_info.text_nsects, 2);
    assert_eq!(v2_info.info_plist.as_deref(), Some(SAMPLE_PLIST_V2.as_bytes()));
    assert_eq!(v2_info.n_special_slots, 1);
    assert_eq!(
        v2_info.info_slot_hash.as_deref(),
        Some(sha256::digest(SAMPLE_PLIST_V2.as_bytes()).as_slice())
    );

    // 5. Building with --symbols and --info-plist works together.
    let sym = lsc_cached(
        &dir,
        &[
            "build",
            "--target",
            "arm64-macos",
            "--symbols",
            "--info-plist",
            "Info.plist",
            "main.lsc",
            "-o",
            "office-sym",
        ],
    );
    assert!(sym.status.success(), "--symbols + --info-plist failed:\n{}", text(&sym.stderr));
    let sym_info = inspect_macho(&std::fs::read(dir.join("office-sym")).unwrap());
    assert_eq!(sym_info.text_nsects, 2);
    assert_eq!(sym_info.info_plist.as_deref(), Some(SAMPLE_PLIST_V2.as_bytes()));
    assert_eq!(sym_info.identifier, "office-sym");

    // 6. Plain build again hits the plain cache entry and leaves no __info_plist.
    let plain_again = lsc_cached(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", "plain"]);
    assert!(plain_again.status.success());
    assert!(
        text(&plain_again.stderr).contains("cache hit"),
        "expected cache hit for plain build:\n{}",
        text(&plain_again.stderr)
    );
    assert_eq!(std::fs::read(dir.join("plain")).unwrap(), plain_bytes);

    // 7. On macOS, verify with Apple's otool, codesign, and execution.
    if cfg!(target_os = "macos") {
        let otool = Command::new("otool").arg("-P").arg(dir.join("office")).checked_output();
        assert!(otool.status.success(), "otool -P failed: {}", text(&otool.stderr));
        assert!(
            text(&otool.stdout).contains("Updated usage description for AppleEvents."),
            "otool -P output:\n{}",
            text(&otool.stdout)
        );
        let verify =
            Command::new("codesign").args(["--verify", "--strict"]).arg(dir.join("office")).checked_output();
        assert!(verify.status.success(), "codesign --verify --strict failed:\n{}", text(&verify.stderr));
        let desc = Command::new("codesign").arg("-dvvv").arg(dir.join("office")).checked_output();
        assert!(desc.status.success(), "codesign -dvvv failed:\n{}", text(&desc.stderr));
        let desc_err = text(&desc.stderr);
        assert!(desc_err.contains("Identifier=office"), "codesign -dvvv:\n{desc_err}");
        assert!(desc_err.contains("Info.plist entries=2"), "codesign -dvvv:\n{desc_err}");
        let ran = Command::new(dir.join("office")).checked_output();
        assert!(ran.status.success(), "running office failed: {}", text(&ran.stderr));
        assert!(text(&ran.stderr).contains("hello from plist test"));
    }
}

#[test]
fn sources_includes_info_plist_digest_and_aligns_target_checks() {
    let dir = scratch("sources");
    std::fs::write(dir.join("main.lsc"), "fn main():\n  pass\n").unwrap();
    std::fs::write(dir.join("page.dom.lsc"), "fn main():\n  pass\n").unwrap();
    std::fs::write(dir.join("Info.plist"), SAMPLE_PLIST_V1).unwrap();

    let expected_hex = sha256::hex(&sha256::digest(SAMPLE_PLIST_V1.as_bytes()));
    let expected_line = format!("{expected_hex}  Info.plist");

    // Explicit `--target arm64-macos` works on any host (Linux or macOS).
    let listed =
        lsc_cached(&dir, &["sources", "--target", "arm64-macos", "--info-plist", "Info.plist", "main.lsc"]);
    assert!(listed.status.success(), "lsc sources failed:\n{}", text(&listed.stderr));
    let out = text(&listed.stdout);
    assert!(
        out.lines().any(|line| line == expected_line),
        "expected `{expected_line}` in lsc sources output:\n{out}"
    );

    // Native targets without `--info-plist` list the same native sources as bare `lsc sources`.
    let bare = lsc_cached(&dir, &["sources", "main.lsc"]);
    assert!(bare.status.success(), "bare lsc sources failed:\n{}", text(&bare.stderr));
    for native in ["x86_64-linux", "arm64-linux", "arm64-macos"] {
        let native_out = lsc_cached(&dir, &["sources", "--target", native, "main.lsc"]);
        assert!(native_out.status.success(), "--target {native} failed:\n{}", text(&native_out.stderr));
        assert_eq!(text(&native_out.stdout), text(&bare.stdout), "--target {native}");
    }

    // Non-arm64-macos targets refuse `--info-plist`, matching `lsc build`.
    for target in ["x86_64-linux", "arm64-linux", "node", "js", "dom", "script"] {
        let refused =
            lsc_cached(&dir, &["sources", "--target", target, "--info-plist", "Info.plist", "main.lsc"]);
        assert!(!refused.status.success(), "expected refusal on --target {target}");
        let err = text(&refused.stderr);
        assert!(
            err.contains("--info-plist") && err.contains("arm64-macos"),
            "expected descriptive error for --target {target}:\n{err}"
        );
    }

    // `--callable` implies `dom`, so it refuses `--info-plist`.
    let refused_callable =
        lsc_cached(&dir, &["sources", "--callable", "--info-plist", "Info.plist", "page.dom.lsc"]);
    assert!(!refused_callable.status.success(), "expected refusal on --callable");
    let err_callable = text(&refused_callable.stderr);
    assert!(
        err_callable.contains("--info-plist") && err_callable.contains("arm64-macos"),
        "expected descriptive error for --callable:\n{err_callable}"
    );

    // Default host target without `--target`: refuses on non-Apple-Silicon hosts
    // (consistent with `lsc build`), succeeds on Apple Silicon macOS.
    let no_target = lsc_cached(&dir, &["sources", "--info-plist", "Info.plist", "main.lsc"]);
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        assert!(
            no_target.status.success(),
            "expected success on Apple Silicon macOS:\n{}",
            text(&no_target.stderr)
        );
        assert!(
            text(&no_target.stdout).lines().any(|line| line == expected_line),
            "expected `{expected_line}` on Apple Silicon macOS:\n{}",
            text(&no_target.stdout)
        );
    } else {
        assert!(!no_target.status.success(), "expected refusal on non-arm64-macos host");
        let err = text(&no_target.stderr);
        assert!(
            err.contains("--info-plist") && err.contains("arm64-macos"),
            "expected descriptive error on non-arm64-macos host:\n{err}"
        );
    }
}

#[test]
fn build_refuses_non_macho_targets_bad_files_bad_flags_and_overwrite() {
    let dir = scratch("refusals");
    std::fs::write(dir.join("main.lsc"), "fn main():\n  pass\n").unwrap();
    std::fs::write(dir.join("Info.plist"), SAMPLE_PLIST_V1).unwrap();
    std::fs::write(dir.join("empty.plist"), "").unwrap();
    std::fs::create_dir(dir.join("adir")).unwrap();

    // Non-Mach-O targets are refused before compiling.
    for target in ["x86_64-linux", "arm64-linux", "node", "js", "dom", "script", "wasm32", "aarch64-none"] {
        let out = lsc_cached(
            &dir,
            &["build", "--target", target, "--info-plist", "Info.plist", "main.lsc", "-o", "out"],
        );
        assert!(!out.status.success(), "expected refusal for --target {target}, but succeeded");
        let err = text(&out.stderr);
        assert!(
            err.contains("--info-plist") && err.contains("arm64-macos"),
            "unexpected error for --target {target}:\n{err}"
        );
    }

    // Default non-arm64-macos host target refuses --info-plist.
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        let out = lsc_cached(&dir, &["build", "--info-plist", "Info.plist", "main.lsc", "-o", "out"]);
        assert!(!out.status.success(), "expected refusal on default Linux host");
        let err = text(&out.stderr);
        assert!(
            err.contains("--info-plist") && err.contains("arm64-macos"),
            "unexpected error on default Linux host:\n{err}"
        );
    }

    // Missing file.
    let missing = lsc_cached(
        &dir,
        &["build", "--target", "arm64-macos", "--info-plist", "no-such.plist", "main.lsc", "-o", "out"],
    );
    assert!(!missing.status.success());
    assert!(
        text(&missing.stderr).contains("cannot read Info.plist"),
        "missing file error:\n{}",
        text(&missing.stderr)
    );

    // Directory instead of file.
    let is_dir = lsc_cached(
        &dir,
        &["build", "--target", "arm64-macos", "--info-plist", "adir", "main.lsc", "-o", "out"],
    );
    assert!(!is_dir.status.success());
    assert!(
        text(&is_dir.stderr).contains("cannot read Info.plist"),
        "directory error:\n{}",
        text(&is_dir.stderr)
    );

    // Empty file.
    let empty = lsc_cached(
        &dir,
        &["build", "--target", "arm64-macos", "--info-plist", "empty.plist", "main.lsc", "-o", "out"],
    );
    assert!(!empty.status.success());
    assert!(text(&empty.stderr).contains("is empty"), "empty file error:\n{}", text(&empty.stderr));

    // Duplicate --info-plist.
    let dup = lsc_cached(
        &dir,
        &[
            "build",
            "--target",
            "arm64-macos",
            "--info-plist",
            "Info.plist",
            "--info-plist",
            "Info.plist",
            "main.lsc",
            "-o",
            "out",
        ],
    );
    assert!(!dup.status.success());
    assert!(text(&dup.stderr).contains("given twice"), "duplicate flag error:\n{}", text(&dup.stderr));

    // Missing value / empty value / flag-like value.
    for (label, args) in [
        ("missing value", vec!["build", "--target", "arm64-macos", "main.lsc", "--info-plist"]),
        ("empty =", vec!["build", "--target", "arm64-macos", "--info-plist=", "main.lsc"]),
        ("flag value", vec!["build", "--target", "arm64-macos", "--info-plist", "--dev", "main.lsc"]),
        ("double dash", vec!["build", "--target", "arm64-macos", "--info-plist", "--", "main.lsc"]),
    ] {
        let out = lsc_cached(&dir, &args);
        assert!(!out.status.success(), "{label} should fail");
        assert!(text(&out.stderr).contains("--info-plist"), "{label} error:\n{}", text(&out.stderr));
    }

    // `--home` + `--info-plist` is refused before compiling.
    let with_home = lsc_cached(
        &dir,
        &[
            "build",
            "--target",
            "arm64-macos",
            "--info-plist",
            "Info.plist",
            "--home",
            "Info.plist",
            "main.lsc",
            "-o",
            "out",
        ],
    );
    assert!(!with_home.status.success(), "--info-plist with --home should be refused");
    assert!(
        text(&with_home.stderr).contains("--home") && text(&with_home.stderr).contains("--info-plist"),
        "--home refusal error:\n{}",
        text(&with_home.stderr)
    );

    // Overwrite guard: -o Info.plist is refused without touching Info.plist.
    let overwrite = lsc_cached(
        &dir,
        &["build", "--target", "arm64-macos", "--info-plist", "Info.plist", "main.lsc", "-o", "Info.plist"],
    );
    assert!(!overwrite.status.success(), "overwrite should be refused");
    assert!(
        text(&overwrite.stderr).contains("would overwrite it"),
        "overwrite error:\n{}",
        text(&overwrite.stderr)
    );
    assert_eq!(std::fs::read_to_string(dir.join("Info.plist")).unwrap(), SAMPLE_PLIST_V1);
}

#[test]
fn raw_build_embeds_info_plist_and_enforces_target_and_overwrite_guards() {
    let dir = scratch("raw-build");
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  log(\"raw plist\")\n").unwrap();
    std::fs::write(dir.join("Info.plist"), SAMPLE_PLIST_V1).unwrap();

    // 1. Raw form embeds __TEXT,__info_plist and binds CodeDirectory special slot -1.
    let built = lsc_cached(
        &dir,
        &["--target", "arm64-macos", "--info-plist", "Info.plist", "main.lsc", "-o", "raw-office"],
    );
    assert!(built.status.success(), "raw build failed:\n{}", text(&built.stderr));
    let bytes = std::fs::read(dir.join("raw-office")).unwrap();
    let info = inspect_macho(&bytes);
    assert_eq!(info.text_nsects, 2);
    assert_eq!(info.info_plist.as_deref(), Some(SAMPLE_PLIST_V1.as_bytes()));
    assert_eq!(info.info_plist_align, Some(0));
    assert_eq!(info.info_plist_flags, Some(0));
    assert_eq!(info.n_special_slots, 1);
    assert_eq!(info.info_slot_hash.as_deref(), Some(sha256::digest(SAMPLE_PLIST_V1.as_bytes()).as_slice()));
    assert_eq!(info.identifier, "raw-office");

    // 2. Raw form refuses non-Mach-O target.
    let linux = lsc_cached(
        &dir,
        &["--target", "x86_64-linux", "--info-plist", "Info.plist", "main.lsc", "-o", "raw-linux"],
    );
    assert!(!linux.status.success(), "raw build on x86_64-linux should be refused");
    let linux_err = text(&linux.stderr);
    assert!(
        linux_err.contains("--info-plist") && linux_err.contains("arm64-macos"),
        "raw linux error:\n{linux_err}"
    );

    // 3. Raw form refuses -o overwriting Info.plist without modifying it.
    let overwrite = lsc_cached(
        &dir,
        &["--target", "arm64-macos", "--info-plist", "Info.plist", "main.lsc", "-o", "Info.plist"],
    );
    assert!(!overwrite.status.success(), "raw build overwrite should be refused");
    assert!(
        text(&overwrite.stderr).contains("would overwrite it"),
        "raw overwrite error:\n{}",
        text(&overwrite.stderr)
    );
    assert_eq!(std::fs::read_to_string(dir.join("Info.plist")).unwrap(), SAMPLE_PLIST_V1);
}

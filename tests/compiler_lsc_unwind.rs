//! lsc's x86_64 unwind tables (compiler/codegen/unwind_x86.lsc): gdb unwinds a program lsc built
//! through its `.eh_frame`, and names every caller in order, wherever the
//! program stops in its leaf:
//!
//! - at a checked entry's test, which has no frame (`leaf.entry`);
//! - at the leaf's first byte, before its `push %rbp`;
//! - inside it, after its prologue (gdb's own `break leaf`);
//! - at its `ret`, after `pop %rbp`;
//! - in `rarely`, a function with a frame region: at its first byte and its frameless `ret`, on its common path,
//!   which builds no frame;
//! - and in `keeps`, whose frame region also saves a register a call keeps:
//!   its saves come with the frame, so the same two stops on its
//!   common path see neither.
//!
//! It also checks that the scheduled `lsc.own.alloc`, which reads its
//! thread's chunk through a thread-local before anything needs its frame,
//! starts with no frame (a `ThreadAddr` needs none).
//!
//! A second test builds tests/programs/crypto-engines.lsc, whose
//! crypto entries call the runtime's `wipeBelow`, an `asm` function with
//! no frame that moves rsp down over the frames below it and back. Its
//! code must get no FDE, so a tool guesses there rather than trusting
//! CFA = rsp + 8, while `main` keeps its FDE. codegen decides that from
//! the `asm` text (`x86NoFde`), not the bytes. It builds through
//! `lsc build`, as tests/compiler_lsc_encode_cache.rs does, so the encode
//! cache's path (compile.lsc's `executableRuns`) runs: a first build fills
//! the caches, and a copy whose source differs by a comment misses the
//! build cache and takes every unit from the encode cache, spliced in or
//! encoded again to check it (its log says `kept H of N units and checked
//! C`, with H + C = N), so `wipeBelow` built from the encode cache must get
//! no FDE either. The
//! addresses come from a `--symbols` build of the same source, whose text
//! is asserted to be the same bytes.
//!
//! A third builds the same program with `LSC_OBJECT_LINK` on (lsc's
//! linker, which links the code generator's objects) and off (the code
//! generator's own link), fresh and from the encode cache, and checks the
//! files are the same bytes.
//!
//! The preamble's print routines (`writeAll`, `printInt`, ...) are not
//! stopped in here: an lsc program prints through the runtime
//! (runtime/print.lsc), so they never run in one (only codegen's own test
//! programs call them). compiler/lsc/unwind_x86.test.lsc checks their
//! rules against the rows their emitters note.
//!
//! The first two and the last are where a walk of the saved rbp chain
//! alone gets the caller wrong: rbp there still holds the caller's frame,
//! or already does again. The program is tests/compiler_lsc_unwind/
//! chain.lsc, built with `--dev` (for its `print`), `--inline off`, so
//! each call stays a call, and `--symbols`, so gdb names each function.
//! The test needs gdb, objdump and readelf; where any is missing it says
//! so and passes off CI, as a box without them can't run it (`cargo test
//! --test compiler_lsc_unwind` on a build host that has them; our PR
//! hosts do). Under our CI (`CI` or `LSC_CI_HOME` set and non-empty, `ciTestVar`) a
//! missing tool fails the test instead, so CI never passes it unchecked.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use shared_lsc::cpu_limit::{CheckedOutput, CheckedStatus};
use shared_lsc::lsc_stage_2;

/// `readelf <flag> <exe>`: the one run of readelf in this file, which
/// BARE_RUNS_ALLOWED (tests/cpu_limit_faults.rs) names; readelf is not lsc,
/// lsc2 or a program they built.
fn readelf(flag: &str, exe: &Path) -> std::process::Output {
    Command::new("readelf").arg(flag).arg(exe).output().expect("readelf runs")
}
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// The address of symbol `name` in `exe`, as readelf lists it.
fn symbol(exe: &Path, name: &str) -> u64 {
    let out = readelf("-sW", exe);
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 8 && fields[7] == name {
            return u64::from_str_radix(fields[1], 16).expect("a hex address");
        }
    }
    panic!("no symbol `{name}` in {}", exe.display());
}

/// The address of each symbol of `exe` whose name ends with `suffix`.
fn symbols_ending(exe: &Path, suffix: &str) -> Vec<(String, u64)> {
    let out = readelf("-sW", exe);
    let text = String::from_utf8_lossy(&out.stdout);
    let mut found = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 8 && fields[7].ends_with(suffix) {
            found.push((fields[7].to_string(), u64::from_str_radix(fields[1], 16).expect("a hex address")));
        }
    }
    found
}

/// Each FDE's code range in `exe`, as readelf decodes `.eh_frame`.
fn fde_ranges(exe: &Path) -> Vec<(u64, u64)> {
    let out = readelf("--debug-dump=frames", exe);
    let text = String::from_utf8_lossy(&out.stdout);
    let mut ranges = Vec::new();
    for line in text.lines() {
        let Some(at) = line.find("pc=") else { continue };
        let Some((from, rest)) = line[at + 3..].split_once("..") else { continue };
        let to = rest.split_whitespace().next().unwrap_or("");
        if let (Ok(from), Ok(to)) = (u64::from_str_radix(from.trim(), 16), u64::from_str_radix(to, 16)) {
            ranges.push((from, to));
        }
    }
    ranges
}

/// objdump's disassembly of `exe` from `start` to `stop`, without raw
/// bytes where `raw` is false.
fn disassembly(exe: &Path, start: u64, stop: u64, raw: bool) -> String {
    let plain: &[&str] = if raw { &[] } else { &["--no-show-raw-insn"] };
    let out = Command::new("objdump")
        .arg("-d")
        .args(plain)
        .arg(format!("--start-address=0x{start:x}"))
        .arg(format!("--stop-address=0x{stop:x}"))
        .arg(exe)
        .output()
        .expect("objdump runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The address of the first `ret` in `exe` from `start`, `size` bytes on.
fn first_ret(exe: &Path, start: u64, size: u64) -> u64 {
    let text = disassembly(exe, start, start + size, true);
    for line in text.lines() {
        if line.contains("\tret") {
            let address = line.trim().split(':').next().expect("an address");
            return u64::from_str_radix(address.trim(), 16).expect("a hex address");
        }
    }
    panic!("no `ret` in {} from 0x{start:x}", exe.display());
}

/// The address of the first `ret` in `exe` from `start`, `size` bytes on,
/// that no `pop %rbp` comes just before: a return with no frame to undo.
fn bare_ret(exe: &Path, start: u64, size: u64) -> u64 {
    let text = disassembly(exe, start, start + size, false);
    let mut before = "";
    for line in text.lines() {
        if line.contains("\tret") && !(before.contains("pop") && before.contains("%rbp")) {
            let address = line.trim().split(':').next().expect("an address");
            return u64::from_str_radix(address.trim(), 16).expect("a hex address");
        }
        if line.contains(":\t") {
            before = line;
        }
    }
    panic!("no `ret` without a frame in {} from 0x{start:x}", exe.display());
}

/// The first instruction of `exe` at `start`, as objdump shows it.
fn first_instruction(exe: &Path, start: u64) -> String {
    let text = disassembly(exe, start, start + 16, false);
    for line in text.lines() {
        if let Some((address, rest)) = line.split_once(':')
            && u64::from_str_radix(address.trim(), 16).ok() == Some(start)
        {
            return rest.trim().to_string();
        }
    }
    panic!("no instruction in {} at 0x{start:x}", exe.display());
}

/// The function names of gdb's backtrace in `exe` at breakpoint `at`.
fn backtrace(exe: &Path, at: &str) -> Vec<String> {
    let out = Command::new("gdb")
        .arg("-batch")
        .arg("-nx")
        .arg("-ex")
        .arg(format!("break {at}"))
        .arg("-ex")
        .arg("run")
        .arg("-ex")
        .arg("bt")
        .arg(exe)
        .stdin(Stdio::null())
        .output()
        .expect("gdb runs");
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .filter(|line| line.starts_with('#'))
        .filter_map(|line| line.split(" in ").nth(1).or_else(|| line.split_whitespace().nth(1)))
        .map(|rest| rest.split(" (").next().unwrap_or(rest).trim().to_string())
        .collect()
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn gdb_names_every_caller_from_inside_a_leaf() {
    let missing: Vec<&str> = ["gdb", "objdump", "readelf"].into_iter().filter(|tool| !have(tool)).collect();
    if !missing.is_empty() {
        assert!(
            !ci::on_ci(),
            "compiler_lsc_unwind: {} missing on a CI runner, which must have them",
            missing.join(", ")
        );
        eprintln!("compiler_lsc_unwind: {} missing; nothing checked", missing.join(", "));
        return;
    }
    let dir = std::env::temp_dir().join(format!("lsc-unwind-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let exe = dir.join("chain");
    let source = root().join("tests/compiler_lsc_unwind/chain.lsc");
    let status = Command::new(lsc_stage_2())
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_FRONT_DOOR", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .args(["--dev", "--inline", "off", "--symbols"])
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .checked_status();
    assert!(status.success(), "lsc built {}", source.display());
    let entry = symbol(&exe, "leaf.entry");
    let leaf = symbol(&exe, "leaf");
    let ret = first_ret(&exe, leaf, 160);
    let callers = ["middle", "outer", "main"];
    for (at, top) in [
        (format!("*0x{entry:x}"), "leaf[entry]"),
        (format!("*0x{leaf:x}"), "leaf"),
        ("leaf".to_string(), "leaf"),
        (format!("*0x{ret:x}"), "leaf"),
    ] {
        let frames = backtrace(&exe, &at);
        let mut want = vec![top.to_string()];
        want.extend(callers.iter().map(|name| name.to_string()));
        assert_eq!(frames, want, "gdb's backtrace at {at}");
    }
    // Step 5 of the unwind design: `rarely` returns at once on its common
    // path with no frame (its frame region starts at its call), so it
    // starts with no `push %rbp`; stopped at its first byte or its
    // frameless `ret`, which is out of line after its frame's return
    // (`emitFrameless`), gdb still names `middle`, its caller, then the
    // rest, where a walk of the rbp chain would skip `middle`.
    let rarely = symbol(&exe, "rarely");
    let first = first_instruction(&exe, rarely);
    assert!(
        !first.starts_with("push") || !first.contains("%rbp"),
        "rarely starts with no frame, not `{first}`"
    );
    let rarely_ret = bare_ret(&exe, rarely, 160);
    for at in [format!("*0x{rarely:x}"), format!("*0x{rarely_ret:x}")] {
        let frames = backtrace(&exe, &at);
        let want: Vec<String> =
            ["rarely", "middle", "outer", "main"].iter().map(|name| name.to_string()).collect();
        assert_eq!(frames, want, "gdb's backtrace in rarely's frameless path at {at}");
    }
    // `keeps` saves a register a call keeps (rbx, r12 to r15) on
    // its rare path, in its frame's prologue, and starts with neither.
    let keeps = symbol(&exe, "keeps");
    let first = first_instruction(&exe, keeps);
    assert!(
        !first.starts_with("push") || !first.contains("%rbp"),
        "keeps starts with no frame, not `{first}`"
    );
    let body = disassembly(&exe, keeps, keeps + 200, false);
    assert!(
        ["%rbx", "%r12", "%r13", "%r14", "%r15"]
            .iter()
            .any(|reg| body.lines().any(|line| line.contains("mov") && line.contains(&format!("{reg},-0x")))),
        "keeps saves a register a call keeps in its frame:\n{body}"
    );
    let keeps_ret = bare_ret(&exe, keeps, 200);
    for at in [format!("*0x{keeps:x}"), format!("*0x{keeps_ret:x}")] {
        let frames = backtrace(&exe, &at);
        let want: Vec<String> =
            ["keeps", "middle", "outer", "main"].iter().map(|name| name.to_string()).collect();
        assert_eq!(frames, want, "gdb's backtrace in keeps' frameless path at {at}");
    }
    // The scheduled `lsc.own.alloc` takes its thread's cached block
    // through a thread-local (`ThreadAddr`, a load of fs's base) with no
    // frame, so its fast path builds none and saves no register.
    let alloc = symbol(&exe, "lsc.own.alloc");
    let first = first_instruction(&exe, alloc);
    assert!(
        !first.starts_with("push") || !first.contains("%rbp"),
        "lsc.own.alloc starts with no frame, not `{first}`"
    );
    let head = disassembly(&exe, alloc, alloc + 64, false);
    let fs = head.lines().position(|line| line.contains("%fs:"));
    let push = head.lines().position(|line| line.contains("push") && line.contains("%rbp"));
    assert!(
        fs.is_some() && push.is_none_or(|at| fs < Some(at)),
        "lsc.own.alloc reads its thread-local before any frame:\n{head}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `.text` section of `exe`, read through readelf's section table.
fn text_section(exe: &Path) -> Vec<u8> {
    let out = readelf("-SW", exe);
    let table = String::from_utf8_lossy(&out.stdout);
    for line in table.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if let Some(at) = fields.iter().position(|field| *field == ".text") {
            let offset = usize::from_str_radix(fields[at + 3], 16).expect("a hex offset");
            let size = usize::from_str_radix(fields[at + 4], 16).expect("a hex size");
            let bytes = std::fs::read(exe).expect("the executable");
            return bytes[offset..offset + size].to_vec();
        }
    }
    panic!("no `.text` in {}", exe.display());
}

/// `lsc build --dev --target x86_64-linux main.lsc` in `dir`, into `out`,
/// with its caches in `dir/cache` and the cache's log on, as
/// tests/compiler_lsc_encode_cache.rs builds: its stderr. `extra` goes
/// before the source.
fn build_cached(dir: &Path, out: &str, extra: &[&str], vars: &[(&str, &str)]) -> String {
    build_cached_for(dir, "x86_64-linux", out, extra, vars)
}

/// `build_cached` for `target`.
fn build_cached_for(dir: &Path, target: &str, out: &str, extra: &[&str], vars: &[(&str, &str)]) -> String {
    let mut command = Command::new(lsc_stage_2());
    command
        .current_dir(dir)
        .stdin(Stdio::null())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_ENCODE_CACHE")
        .env_remove("LSC_EARLY_CUTOFF");
    for (name, value) in vars {
        command.env(name, value);
    }
    let output = command
        .args(["build", "--dev", "--target", target])
        .args(extra)
        .args(["main.lsc", "-o", out])
        .checked_output();
    let err = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "lsc build {extra:?} -o {out} failed: {err}");
    err
}

#[test]
fn an_asm_function_that_moves_rsp_gets_no_fde_built_or_kept() {
    let missing: Vec<&str> = ["readelf"].into_iter().filter(|tool| !have(tool)).collect();
    if !missing.is_empty() {
        assert!(
            !ci::on_ci(),
            "compiler_lsc_unwind: {} missing on a CI runner, which must have them",
            missing.join(", ")
        );
        eprintln!("compiler_lsc_unwind: {} missing; nothing checked", missing.join(", "));
        return;
    }
    let dir = std::env::temp_dir().join(format!("lsc-unwind-rsp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let text =
        std::fs::read_to_string(root().join("tests/programs/crypto-engines.lsc")).expect("the program");
    let main = dir.join("main.lsc");
    std::fs::write(&main, &text).expect("the program's copy");
    // `--symbols` names the functions, but with names lowering keeps no
    // runs, so that build takes `executable`'s path, not the encode
    // cache's (`executableRuns`). Its text is the same bytes as a build
    // without names, which is asserted below, so its addresses hold for
    // those builds too.
    build_cached(&dir, "named", &["--symbols"], &[("LSC_BUILD_CACHE", "off")]);
    let named = dir.join("named");
    let wipes = symbols_ending(&named, "wipeBelow");
    assert!(!wipes.is_empty(), "the program links `wipeBelow`");
    let main_at = symbol(&named, "main");
    let named_text = text_section(&named);
    // The first build without names fills the caches; the second, of a copy
    // that differs by a comment, misses the build cache and takes every unit
    // from the encode cache: it splices most in, skipping codegen, and
    // encodes a sample again to check it.
    build_cached(&dir, "fresh", &[], &[]);
    std::fs::write(&main, format!("{text}\n// A copy that misses the build cache, not the encode cache.\n"))
        .expect("the second copy");
    let log = build_cached(&dir, "kept", &[], &[]);
    let kept_line = log
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: encode cache: kept "))
        .unwrap_or_else(|| panic!("no `encode cache: kept` line: {log}"));
    let words: Vec<&str> = kept_line.split_whitespace().collect();
    // `kept <hits> of <units> units and checked <checked>, ...`: the cache
    // encodes a sample of the units it could keep again to check them
    // (keep_x86.lsc), so every unit is kept or checked, none new.
    let hits: usize = words[0].parse().expect("a count");
    let units: usize = words[2].parse().expect("a count");
    let checked: usize = words[6].trim_end_matches(',').parse().expect("a count");
    assert!(
        hits > 0 && hits + checked == units,
        "the second build kept or checked every unit, none new: {kept_line}"
    );
    // `named` covers `executable`'s path; `fresh` and `kept`, the encode
    // cache's.
    for out in ["named", "fresh", "kept"] {
        let exe = dir.join(out);
        assert!(text_section(&exe) == named_text, "{out}'s text is the named build's, byte for byte");
        let ranges = fde_ranges(&exe);
        let covered = |at: u64| ranges.iter().any(|&(from, to)| from <= at && at < to);
        for (name, at) in &wipes {
            assert!(!covered(*at), "`{name}` moves rsp in its `asm`, yet an FDE covers it in {out}");
        }
        assert!(covered(main_at), "`main` has an FDE in {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// lsc's linker (compiler/lsc/lsc_link.lsc), which every native x86_64
/// Linux build links through, writes the file the code generator's own
/// link writes (`LSC_OBJECT_LINK=off`, the kill switch), byte for byte, for
/// a real program: tests/programs/crypto-engines.lsc, with the runtime's
/// threads and thread-locals and an `asm` function with no FDE. Its builds
/// keep no build cache (the switch keys none, so a build-cache hit would
/// copy the other build's file), and they share an encode cache: the first
/// fills it, so the others take their units from it, kept FDEs and all
/// (compile.lsc's `executableRuns`), and a copy whose source differs by a
/// comment checks the same with both switches again.
#[test]
fn the_object_link_writes_the_code_generators_file() {
    object_link_parity("x86_64-linux", "lsc-object-link", &[]);
}

/// The same for arm64 Linux, cross-built (its objects: compiler/lsc/
/// lsco_arm64.lsc), and for a `--symbols` build too, which takes
/// `executable`'s path rather than the runs' (compile.lsc), and whose
/// symbol table is read from the entries the linker placed.
#[test]
fn the_arm64_object_link_writes_the_code_generators_file() {
    object_link_parity("arm64-linux", "lsc-object-link-arm64", &[]);
    object_link_parity("arm64-linux", "lsc-object-link-arm64-symbols", &["--symbols"]);
}

/// The same for arm64 macOS, cross-built: the signed Mach-O lsc's linker
/// lays out from the macOS objects (compiler/lsc/lsco_arm64.lsc,
/// `lscLinkArm64Macos`) and the build signs, plain and with `--symbols`.
/// Both builds of a pair write the same `-o` name, in folders of their own,
/// as the code signature names the file.
#[test]
fn the_arm64_macos_object_link_writes_the_code_generators_file() {
    object_link_parity("arm64-macos", "lsc-object-link-macos", &[]);
    object_link_parity("arm64-macos", "lsc-object-link-macos-symbols", &["--symbols"]);
}

/// Builds tests/programs/crypto-engines.lsc for `target` with `extra`
/// flags, `LSC_OBJECT_LINK` on and off, fresh and from warm caches, in a
/// scratch folder named for `scratch`, and asserts each pair of files equal.
fn object_link_parity(target: &str, scratch: &str, extra: &[&str]) {
    let dir = std::env::temp_dir().join(format!("{scratch}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let text =
        std::fs::read_to_string(root().join("tests/programs/crypto-engines.lsc")).expect("the program");
    let main = dir.join("main.lsc");
    std::fs::write(&main, &text).expect("the program's copy");
    let read = |out: &str| std::fs::read(dir.join(out)).expect("the built file");
    for (round, first) in [("fresh", "on"), ("edited", "off")] {
        if round == "edited" {
            std::fs::write(&main, format!("{text}\n// A copy the encode cache keeps.\n")).expect("the copy");
        }
        let second = if first == "on" { "off" } else { "on" };
        let mut files = Vec::new();
        for mode in [first, second] {
            // One `-o` name for both, each in its own folder: a Mach-O's
            // code signature names the file it was written as.
            std::fs::create_dir_all(dir.join(mode)).expect("a folder for the switch's file");
            let out = format!("{mode}/{round}");
            build_cached_for(
                &dir,
                target,
                &out,
                extra,
                &[("LSC_BUILD_CACHE", "off"), ("LSC_OBJECT_LINK", mode)],
            );
            files.push((mode, read(&out)));
        }
        assert!(
            files[0].1 == files[1].1,
            "{target} {extra:?} {round}: LSC_OBJECT_LINK={} and ={} wrote other files ({} and {} bytes)",
            files[0].0,
            files[1].0,
            files[0].1.len(),
            files[1].1.len()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
